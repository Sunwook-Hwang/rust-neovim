//! Pre-compiled bytecode VM for hot Vimscript user functions (RS-044).
//!
//! Compiles each eligible `Function` body once on first call into a flat
//! `Box<[Stmt]>` with pre-resolved `if`/`elseif`/`else`/`endif`,
//! `while`/`break`/`continue`/`endwhile`, and `try`/`finally`/`endtry` jump
//! targets. Eliminates per-line `get_func_line` `strlen`+`xmalloc`+`memcpy`+`xfree`,
//! `do_cmdline` setup, Ex command-table lookup, dead-branch scanning, and
//! blank/comment lines. Unsupported Ex commands or debug/profile/verbose>=12
//! fall back transparently to `do_cmdline`: at the call, or behind the line that turned
//! them on ([`resume`]).

use super::*;
use crate::value::execution_stack;
use crate::value::expr_types::PendingTry;
use core::ffi::CStr;
use reovim_features::safe_facade::TypvalMut;
use std::cell::RefCell;
use std::rc::Rc;

#[path = "userfunc_expr.rs"]
mod expr;
#[path = "userfunc_resume.rs"]
mod resume;

enum Stmt {
    Let {
        line_no: i32,
        arg: Box<[u8]>,
        is_const: bool,
    },
    LetLocal {
        line_no: i32,
        let_: expr::LetLocal,
    },
    Call {
        line_no: i32,
        expr: expr::Expr,
    },
    Return {
        line_no: i32,
        expr: Option<expr::Expr>,
    },
    IfFalse {
        line_no: i32,
        /// `if`, `elseif` or `while`, for the `Vim(...)` exception prefix.
        cmd: &'static core::ffi::CStr,
        cond: expr::Expr,
        jump_false: usize,
        jump_err: usize,
    },
    Jump {
        target: usize,
    },
    BackJump {
        target: usize,
    },
    PushFinally {
        finally_pc: usize,
        /// Line of the `:endtry`.
        end_line: i32,
    },
    EnterFinally,
    EndTry,
}

impl Stmt {
    /// The line of a statement that evaluates something, and so can run other commands.
    fn line(&self) -> Option<i32> {
        match self {
            Self::Let { line_no, .. }
            | Self::LetLocal { line_no, .. }
            | Self::Call { line_no, .. }
            | Self::Return { line_no, .. }
            | Self::IfFalse { line_no, .. } => Some(*line_no),
            _ => None,
        }
    }
}

struct IfFrame {
    cond_idx: usize,
    conds: Vec<usize>,
    has_else: bool,
    end_jumps: Vec<usize>,
}

struct LoopFrame {
    top: usize,
    cond_idx: usize,
    breaks: Vec<usize>,
}

struct TryFrame {
    push_idx: usize,
    has_finally: bool,
    loop_depth: usize,
}

struct Compiled {
    stmts: Box<[Stmt]>,
    /// The names of the locals that live in slots (`expr` subset). `None` when they are in the `l:`
    /// dict.
    slots: Option<Box<[Box<[u8]>]>>,
    /// The deepest `eval7` nesting in the parsed expressions; 0 for source text, which
    /// `eval7` counts itself.
    max_depth: i32,
}

type CacheEntry = (usize, usize, usize, Option<Rc<Compiled>>);

thread_local! {
    static COMPILED: RefCell<Vec<CacheEntry>> = const { RefCell::new(Vec::new()) };
}

/// Calls run with slot locals and with the `l:` dict, for `RVI_USERFUNC_STATS_PATH`.
static SLOT_CALLS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static DICT_CALLS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

pub(super) fn call_stats() -> (u64, u64) {
    use core::sync::atomic::Ordering::Relaxed;
    (SLOT_CALLS.load(Relaxed), DICT_CALLS.load(Relaxed))
}

pub(super) fn invalidate(fp: &Function) {
    let key = core::ptr::from_ref(fp) as usize;
    COMPILED.with(|c| {
        let mut cache = c.borrow_mut();
        if let Ok(idx) = cache.binary_search_by_key(&key, |e| e.0) {
            cache.remove(idx);
        }
    });
}

fn trim_ascii(s: &[u8]) -> &[u8] {
    let s = trim_ascii_start(s);
    let end = s.iter().rposition(|b| !matches!(b, b' ' | b'\t'));
    &s[..end.map_or(0, |i| i + 1)]
}

fn trim_ascii_start(s: &[u8]) -> &[u8] {
    let blanks = s.iter().take_while(|b| matches!(b, b' ' | b'\t')).count();
    &s[blanks..]
}

#[inline]
fn nul_box(s: &[u8]) -> Box<[u8]> {
    let mut v = Vec::with_capacity(s.len() + 1);
    v.extend_from_slice(s);
    v.push(0);
    v.into_boxed_slice()
}

/// Returns `true` if `s` contains an unquoted single `|` (Ex command separator)
/// or an unquoted `=<<` (heredoc), which require the full `do_cmdline` parser, or if it is not
/// sure where a quote ends: behind `@"` (the register) and in `$"{"a"}"`.
fn has_unquoted_bar_or_heredoc(s: &[u8]) -> bool {
    if s.contains(&b'\n') {
        // Ends a command too.
        return true;
    }
    let (mut i, mut quote) = (0, 0u8);
    while i < s.len() {
        let b = s[i];
        let next = s.get(i + 1).copied();
        match (quote, b) {
            (b'\'', b'\'') if next == Some(b'\'') => i += 1,
            (b'"', b'\\') => i += 1,
            (q, c) if q != 0 && c == q => quote = 0,
            (0, b'\'' | b'"') if i > 0 && matches!(s[i - 1], b'@' | b'$') => {
                return s[i..].contains(&b'|') || s[i..].windows(3).any(|w| w == b"=<<");
            }
            (0, b'\'' | b'"') => quote = b,
            (0, b'|') if next == Some(b'|') => i += 1,
            (0, b'|') => return true,
            (0, b'=') if s[i + 1..].starts_with(b"<<") => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

/// Whether `||` stands outside of all quotes and brackets of `s`. Where a command wants no expression
/// it is not an operator: it ends the command.
fn has_bare_bars(s: &[u8]) -> bool {
    let (mut i, mut quote, mut depth) = (0, 0u8, 0);
    while i < s.len() {
        match (quote, s[i]) {
            (b'"', b'\\') => i += 1,
            (q, c) if q != 0 && c == q => quote = 0,
            (0, c @ (b'\'' | b'"')) => quote = c,
            (0, b'(' | b'[' | b'{') => depth += 1,
            (0, b')' | b']' | b'}') => depth -= 1,
            (0, b'|') if depth <= 0 => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

#[inline]
fn is_empty_or_comment(s: &[u8]) -> bool {
    s.is_empty() || s[0] == b'"'
}

/// Source text with no `env`; with one, the `expr` subset or `None`.
/// The source text keeps its trailing blanks: E15 quotes the expression up to the end of the line.
fn compile_expr<'a>(
    rest: &'a [u8],
    env: &mut Option<&mut expr::CompileEnv<'a>>,
) -> Option<expr::Expr> {
    match env {
        Some(env) => expr::parse_expr(trim_ascii(rest), env),
        None => Some(expr::Expr::Raw(nul_box(rest))),
    }
}

/// The command of a line, without the blanks and colons before it.
fn command_of(line: &[u8]) -> &[u8] {
    let before = line.iter().take_while(|b| matches!(b, b' ' | b'\t' | b':'));
    &line[before.count()..]
}

/// The kind of block (`i`f, `w`hile, `t`ry) that the command `name` opens, divides or ends; 0 for
/// another command.
fn block_of(name: &[u8]) -> u8 {
    match name {
        b"if" | b"elseif" | b"elsei" | b"else" | b"el" | b"endif" | b"endi" | b"en" => b'i',
        b"while" | b"whi" | b"wh" | b"endwhile" | b"endw" => b'w',
        b"try" | b"finally" | b"fina" | b"endtry" | b"endt" => b't',
        _ => 0,
    }
}

fn opens_block(name: &[u8]) -> bool {
    matches!(name, b"if" | b"while" | b"whi" | b"wh" | b"try")
}

#[inline(never)]
fn compile_lines<'a>(
    lines: &[&'a [u8]],
    mut env: Option<&mut expr::CompileEnv<'a>>,
) -> Option<Vec<Stmt>> {
    let mut stmts: Vec<Stmt> = Vec::with_capacity(lines.len());
    let mut if_stack: Vec<IfFrame> = Vec::new();
    let mut loop_stack: Vec<LoopFrame> = Vec::new();
    let mut try_stack: Vec<TryFrame> = Vec::new();
    // Open blocks innermost last (`i`f, `w`hile, `t`ry): an end or `:else` that does not
    // match the innermost one is left to do_cmdline, which reports E171/E580/...
    let mut blocks: Vec<u8> = Vec::new();

    for (idx, &raw) in lines.iter().enumerate() {
        let line_no = (idx as i32) + 1;
        let s = command_of(raw);
        if s.is_empty() || s[0] == b'"' {
            continue;
        }
        if has_unquoted_bar_or_heredoc(s) {
            return None;
        }
        let kw_len = s.iter().take_while(|b| b.is_ascii_alphabetic()).count();
        if kw_len == 0 {
            return None;
        }
        let (kw, after_kw) = (&s[..kw_len], &s[kw_len..]);
        if !after_kw.is_empty() && !matches!(after_kw[0], b' ' | b'\t' | b'"') {
            return None;
        }
        let rest = trim_ascii_start(after_kw);

        let block = block_of(kw);
        if block != 0 {
            if opens_block(kw) {
                blocks.push(block);
                if blocks.len() >= 50 {
                    // "nesting too deep" is for the command loop to report.
                    return None;
                }
            } else if blocks.last() != Some(&block) {
                return None;
            } else if kw.starts_with(b"en") {
                blocks.pop();
            }
        }

        match kw {
            b"let" | b"const" => {
                let target = rest.iter().position(|&b| b == b'=').map(|at| &rest[..at]);
                if target.is_none_or(has_bare_bars) {
                    return None;
                }
                if let Some(env) = env.as_deref_mut() {
                    if kw == b"const" {
                        return None;
                    }
                    let let_ = expr::parse_let(trim_ascii(rest), env)?;
                    stmts.push(Stmt::LetLocal { line_no, let_ });
                    continue;
                }
                stmts.push(Stmt::Let {
                    line_no,
                    arg: nul_box(rest),
                    is_const: kw == b"const",
                });
            }
            b"call" | b"cal" => {
                if rest.is_empty() || rest[0] == b'"' || has_bare_bars(rest) {
                    return None;
                }
                let expr = match &mut env {
                    Some(env) => expr::parse_call(rest, env)?,
                    None => expr::Expr::Raw(nul_box(rest)),
                };
                stmts.push(Stmt::Call { line_no, expr });
            }
            b"return" | b"retu" => {
                // In Vimscript, `return` takes an expression: a leading `"` starts a
                // double-quoted string literal (e.g. `return "hello"`), not a comment.
                if rest.first() == Some(&b'|') {
                    // The bar ends `:return` here, `||` included: do_cmdline runs what follows.
                    return None;
                }
                let expr = if rest.is_empty() {
                    None
                } else {
                    Some(compile_expr(rest, &mut env)?)
                };
                stmts.push(Stmt::Return { line_no, expr });
            }
            b"if" => {
                if rest.is_empty() {
                    return None;
                }
                let cond_idx = stmts.len();
                stmts.push(Stmt::IfFalse {
                    line_no,
                    cmd: c"if",
                    cond: compile_expr(rest, &mut env)?,
                    jump_false: 0,
                    jump_err: 0,
                });
                if_stack.push(IfFrame {
                    cond_idx,
                    conds: vec![cond_idx],
                    has_else: false,
                    end_jumps: Vec::new(),
                });
            }
            b"elseif" | b"elsei" => {
                if rest.is_empty() {
                    return None;
                }
                let frame = if_stack.last_mut()?;
                if frame.has_else {
                    return None;
                }
                frame.end_jumps.push(stmts.len());
                stmts.push(Stmt::Jump { target: 0 });
                let next_cond = stmts.len();
                if let Stmt::IfFalse { jump_false, .. } = &mut stmts[frame.cond_idx] {
                    *jump_false = next_cond;
                }
                stmts.push(Stmt::IfFalse {
                    line_no,
                    cmd: c"elseif",
                    cond: compile_expr(rest, &mut env)?,
                    jump_false: 0,
                    jump_err: 0,
                });
                frame.cond_idx = next_cond;
                frame.conds.push(next_cond);
            }
            b"else" | b"el" => {
                if !is_empty_or_comment(rest) {
                    return None;
                }
                let frame = if_stack.last_mut()?;
                if frame.has_else {
                    return None;
                }
                frame.end_jumps.push(stmts.len());
                stmts.push(Stmt::Jump { target: 0 });
                let else_start = stmts.len();
                if let Stmt::IfFalse { jump_false, .. } = &mut stmts[frame.cond_idx] {
                    *jump_false = else_start;
                }
                frame.has_else = true;
            }
            b"endif" | b"endi" | b"en" => {
                if !is_empty_or_comment(rest) {
                    return None;
                }
                let frame = if_stack.pop()?;
                let end_pc = stmts.len();
                if !frame.has_else
                    && let Stmt::IfFalse { jump_false, .. } = &mut stmts[frame.cond_idx]
                {
                    *jump_false = end_pc;
                }
                for j in frame.end_jumps {
                    if let Stmt::Jump { target } = &mut stmts[j] {
                        *target = end_pc;
                    }
                }
                // A condition that fails to evaluate skips the rest of the chain (ex_if/ex_else).
                for c in frame.conds {
                    if let Stmt::IfFalse { jump_err, .. } = &mut stmts[c] {
                        *jump_err = end_pc;
                    }
                }
            }
            b"while" | b"whi" | b"wh" => {
                if rest.is_empty() {
                    return None;
                }
                let top = stmts.len();
                stmts.push(Stmt::IfFalse {
                    line_no,
                    cmd: c"while",
                    cond: compile_expr(rest, &mut env)?,
                    jump_false: 0,
                    jump_err: 0,
                });
                loop_stack.push(LoopFrame {
                    top,
                    cond_idx: top,
                    breaks: Vec::new(),
                });
            }
            b"endwhile" | b"endw" => {
                if !is_empty_or_comment(rest) {
                    return None;
                }
                let frame = loop_stack.pop()?;
                stmts.push(Stmt::BackJump { target: frame.top });
                let end_pc = stmts.len();
                if let Stmt::IfFalse {
                    jump_false,
                    jump_err,
                    ..
                } = &mut stmts[frame.cond_idx]
                {
                    *jump_false = end_pc;
                    *jump_err = end_pc;
                }
                for j in frame.breaks {
                    if let Stmt::Jump { target } = &mut stmts[j] {
                        *target = end_pc;
                    }
                }
            }
            b"break" | b"brea" => {
                if !is_empty_or_comment(rest)
                    || try_stack
                        .last()
                        .is_some_and(|t| t.loop_depth == loop_stack.len())
                {
                    return None;
                }
                let frame = loop_stack.last_mut()?;
                frame.breaks.push(stmts.len());
                stmts.push(Stmt::Jump { target: 0 });
            }
            b"continue" | b"cont" | b"con" => {
                if !is_empty_or_comment(rest)
                    || try_stack
                        .last()
                        .is_some_and(|t| t.loop_depth == loop_stack.len())
                {
                    return None;
                }
                stmts.push(Stmt::BackJump {
                    target: loop_stack.last()?.top,
                });
            }
            b"try" => {
                if !is_empty_or_comment(rest) || try_stack.len() >= 8 {
                    return None;
                }
                try_stack.push(TryFrame {
                    push_idx: stmts.len(),
                    has_finally: false,
                    loop_depth: loop_stack.len(),
                });
                stmts.push(Stmt::PushFinally {
                    finally_pc: 0,
                    end_line: 0,
                });
            }
            b"finally" | b"fina" => {
                if !is_empty_or_comment(rest) {
                    return None;
                }
                let frame = try_stack.last_mut()?;
                if frame.has_finally {
                    return None;
                }
                let finally_pc = stmts.len();
                if let Stmt::PushFinally {
                    finally_pc: slot, ..
                } = &mut stmts[frame.push_idx]
                {
                    *slot = finally_pc;
                }
                stmts.push(Stmt::EnterFinally);
                frame.has_finally = true;
            }
            b"endtry" | b"endt" => {
                if !is_empty_or_comment(rest) {
                    return None;
                }
                let frame = try_stack.pop()?;
                if !frame.has_finally {
                    return None;
                }
                if let Stmt::PushFinally { end_line, .. } = &mut stmts[frame.push_idx] {
                    *end_line = line_no;
                }
                stmts.push(Stmt::EndTry);
            }
            _ => return None,
        }
    }

    if !if_stack.is_empty() || !loop_stack.is_empty() || !try_stack.is_empty() {
        return None;
    }
    Some(stmts)
}

#[inline(never)]
fn get_or_compile(fp: &Function) -> Option<Rc<Compiled>> {
    let key = core::ptr::from_ref(fp) as usize;
    let (data_ptr, len) = (fp.lines.as_ptr().addr(), fp.lines.len());
    let hit = COMPILED.with(|c| {
        let cache = c.borrow();
        cache
            .binary_search_by_key(&key, |e| e.0)
            .ok()
            .and_then(|idx| {
                let e = &cache[idx];
                (e.1 == data_ptr && e.2 == len).then(|| e.3.clone())
            })
    });
    if let Some(cached) = hit {
        return cached;
    }
    let slices: Vec<&[u8]> = fp
        .lines
        .iter()
        .map(|line| line.as_deref().map_or(&[][..], CStr::to_bytes))
        .collect();
    let fixed = fp.args.len().saturating_sub(fp.defaults.len());
    let params = fp.args[..fixed]
        .iter()
        .map(|name| name.to_bytes())
        .collect();
    let mut env = expr::CompileEnv::new(params);
    // FC_CLOSURE: its `l:` names may live in the outer call (find_var_in_scoped_ht).
    let closure = fp.flags.get() & 8 != 0;
    let compiled = match (!closure)
        .then(|| compile_lines(&slices, Some(&mut env)))
        .flatten()
    {
        Some(stmts) if env.consistent() => Some((stmts, Some((env.max_depth, env.slot_names())))),
        _ => compile_lines(&slices, None).map(|stmts| (stmts, None)),
    };
    let compiled = compiled.map(|(stmts, parsed)| {
        Rc::new(Compiled {
            stmts: stmts.into_boxed_slice(),
            max_depth: parsed.as_ref().map_or(0, |(depth, _)| *depth),
            slots: parsed.map(|(_, slots)| slots.into()),
        })
    });
    COMPILED.with(|c| {
        let mut cache = c.borrow_mut();
        match cache.binary_search_by_key(&key, |e| e.0) {
            Ok(idx) => cache[idx] = (key, data_ptr, len, compiled.clone()),
            Err(idx) => cache.insert(idx, (key, data_ptr, len, compiled.clone())),
        }
    });
    compiled
}

#[inline]
fn with_mut_cstr<R>(src: &[u8], f: impl FnOnce(*mut u8) -> R) -> R {
    if src.len() <= 256 {
        let mut stack = [0u8; 256];
        stack[..src.len()].copy_from_slice(src);
        f(stack.as_mut_ptr())
    } else {
        let mut owned = src.to_vec();
        f(owned.as_mut_ptr())
    }
}

#[inline]
fn set_source_line(line: i32) {
    execution_stack::set_line(line);
}

/// Releases what a `:return` would have given.
fn forget_result(result: Option<Value>) {
    if let Some(mut result) = result {
        TypvalMut::from_mut(&mut result).clear();
    }
}

/// An open `:try` region.
struct OpenTry {
    finally_pc: usize,
    end_line: i32,
    /// Set once its `:finally` is entered.
    pending: Option<Box<PendingTry>>,
    /// What the `:return` gives that waits until its `:finally` is done.
    returned: Option<Value>,
}

/// Runs `fp`'s body for call `fc`; `false` leaves it to `do_cmdline`.
#[inline(never)]
pub(super) fn try_run(fc: &Call, fp: &Function, args: &[Value]) -> bool {
    if reovim_base::editor_globals::lines_watched()
        || fc.state.breakpoint.get() != 0
        // The caller was interrupted: every line is read and skipped.
        || reovim_base::editor_globals::got_int()
    {
        return false;
    }
    let Some(compiled) = get_or_compile(fp) else {
        return false;
    };
    // This close to E1169 only the source text knows which operand is one too many.
    if !super::parser::ParserRecurseGuard::fits(compiled.max_depth) {
        return false;
    }
    let Some(mut body) = crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_body_begin(
        fc.state.level.get(),
        fp.flags.get() & FC_ABORT != 0,
    ) else {
        return true;
    };
    let counter = if compiled.slots.is_some() {
        &SLOT_CALLS
    } else {
        &DICT_CALLS
    };
    counter.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let stmts = &compiled.stmts;
    if stmts.is_empty() {
        body.end();
        return true;
    }
    let mut ctx = expr::EvalCtx::new(&fc.slots, args);
    let mut tries: Vec<OpenTry> = Vec::new();
    // A `:return` is on its way out, with no `:finally` before it that was not run.
    let mut returning = false;
    let mut pc = 0usize;
    // Leave the body, or jump to the innermost `:finally` not yet entered.
    macro_rules! unwind {
        () => {
            let keep = tries
                .iter()
                .rposition(|t| t.pending.is_none())
                .map_or(0, |i| i + 1);
            for left in tries.drain(keep..).rev() {
                // An exception from a `:finally` block is thrown again at the `:endtry`.
                if reovim_base::editor_globals::did_throw() {
                    set_source_line(left.end_line);
                }
                body.leave_try(left.pending, false);
                forget_result(left.returned);
            }
            match tries.last_mut() {
                Some(t) => {
                    if returning {
                        // The function goes on in the clause as if it never returned.
                        returning = false;
                        fc.state.finished.set(false);
                        let result = fc.result.replace(super::number_value(0));
                        if crate::value::expression::safe_tv::is_aborting() {
                            forget_result(Some(result));
                        } else {
                            t.returned = Some(result);
                        }
                    }
                    pc = t.finally_pc;
                    continue;
                }
                None => break,
            }
        };
    }
    while pc < stmts.len() {
        let at = pc;
        // Whether the condition of this line could not be told, and whether it is true.
        let (mut err, mut truthy) = (false, false);
        let stop = match &stmts[pc] {
            Stmt::Let {
                line_no,
                arg,
                is_const,
            } => {
                set_source_line(*line_no);
                pc += 1;
                body.run(if *is_const { c"const" } else { c"let" }, || {
                    let mut cstack = ConditionalStack::inside_tries(tries.len() as i32);
                    let mut cmd = Exarg::new();
                    cmd.cmdidx = if *is_const {
                        vars::retired::CMD_CONST
                    } else {
                        0
                    };
                    if let Some(mut cmd) = ExCommand::with_line(&mut cmd, arg.to_vec(), 0) {
                        vars::ex_let(cmd.in_loop(&mut cstack));
                    }
                })
            }
            Stmt::LetLocal { line_no, let_ } => {
                set_source_line(*line_no);
                pc += 1;
                body.run(c"let", || expr::assign(&mut ctx, let_))
            }
            Stmt::Call { line_no, expr } => {
                set_source_line(*line_no);
                pc += 1;
                body.run(c"call", || match expr {
                    // Source text: ex_call (E129/E107/E488, range = cursor line).
                    expr::Expr::Raw(src) => {
                        let mut cstack = ConditionalStack::inside_tries(tries.len() as i32);
                        let mut cmd = Exarg::new();
                        cmd.line1 = super::eval_host::cursor_line();
                        cmd.line2 = cmd.line1;
                        if let Some(mut cmd) = ExCommand::with_line(&mut cmd, src.to_vec(), 0) {
                            super::userfunc::ex_call(&mut cmd.in_loop(&mut cstack));
                        }
                    }
                    _ => {
                        let mut tv = super::empty_value();
                        if expr::eval(&mut ctx, expr, &mut tv) {
                            TypvalMut::from_mut(&mut tv).clear();
                        }
                    }
                })
            }
            Stmt::Return { line_no, expr } => {
                set_source_line(*line_no);
                pc += 1;
                let mut ret = true;
                let stop = body.run(c"return", || {
                    let mut tv = super::empty_value();
                    let ok = match expr {
                        Some(expr) => expr::eval(&mut ctx, expr, &mut tv),
                        None => {
                            TypvalMut::from_mut(&mut tv).set_number(0);
                            true
                        }
                    };
                    if ok {
                        super::give_result(fc, tv);
                    } else {
                        // ex_return: also returns on error, unless that error aborts.
                        crate::value::expression::safe_tv::update_force_abort();
                        ret = !crate::value::expression::safe_tv::is_aborting();
                    }
                    if ret {
                        fc.state.finished.set(true);
                    }
                });
                if ret {
                    returning = true;
                }
                stop || ret
            }
            Stmt::IfFalse {
                line_no,
                cmd,
                cond,
                jump_false,
                jump_err,
            } => {
                set_source_line(*line_no);
                let stop = body.run(cmd, || match cond {
                    expr::Expr::Raw(src) => {
                        let text = CStr::from_bytes_until_nul(src).unwrap_or(c"");
                        let condition = super::text_condition(text);
                        (err, truthy) = (condition.is_none(), condition == Some(true));
                    }
                    // eval_to_bool: a failed evaluation or conversion is an error.
                    _ => {
                        let mut tv = super::empty_value();
                        let n = expr::eval(&mut ctx, cond, &mut tv)
                            .then(|| expr::take_number(&mut tv))
                            .flatten();
                        (err, truthy) = (n.is_none(), n.is_some_and(|n| n != 0));
                    }
                });
                pc = if err {
                    *jump_err
                } else if truthy {
                    pc + 1
                } else {
                    *jump_false
                };
                stop
            }
            Stmt::Jump { target } => {
                pc = *target;
                false
            }
            Stmt::BackJump { target } => {
                crate::value::expression::safe_tv::fast_breakcheck();
                pc = *target;
                reovim_base::editor_globals::got_int()
            }
            Stmt::PushFinally {
                finally_pc,
                end_line,
            } => {
                body.enter_try();
                tries.push(OpenTry {
                    finally_pc: *finally_pc,
                    end_line: *end_line,
                    pending: None,
                    returned: None,
                });
                pc += 1;
                false
            }
            Stmt::EnterFinally => {
                if let Some(t) = tries.last_mut() {
                    t.pending = Some(body.enter_finally());
                }
                pc += 1;
                false
            }
            Stmt::EndTry => {
                pc += 1;
                match tries.pop() {
                    Some(left) => {
                        // A pending exception is thrown again here: its call stack names this line.
                        set_source_line(left.end_line);
                        let stop = body.leave_try(left.pending, true);
                        match left.returned {
                            // The `:return` goes on, to the next `:finally` or out.
                            Some(result) if !stop => {
                                super::give_result(fc, result);
                                fc.state.finished.set(true);
                                returning = true;
                            }
                            result => forget_result(result),
                        }
                        stop || returning
                    }
                    None => false,
                }
            }
        };
        if reovim_base::editor_globals::lines_watched()
            && let Some(line) = stmts[at].line()
        {
            let names = compiled.slots.as_deref().unwrap_or_default();
            let behind = resume::Behind {
                line: line as usize,
                condition: (!err).then_some(truthy),
                returning,
                tries,
            };
            resume::go_on_with_lines(fc, names, &mut *body, behind);
            return true;
        }
        // get_func_line: no more lines are read, those of an open `:finally` included, after a
        // `:return` in a command that this line ran, such as with `execute()`, or at the first error
        // of an `abort` function that was not turned into an exception.
        if (!returning && fc.state.finished.get()) || super::func_aborted(fp) {
            for left in tries.drain(..).rev() {
                body.leave_try(left.pending, false);
                forget_result(left.returned);
            }
            break;
        }
        if stop {
            unwind!();
        }
    }
    for slot in &fc.slots[..compiled.slots.as_ref().map_or(0, |names| names.len())] {
        TypvalMut::from_mut(&mut slot.take()).clear();
    }
    body.end();
    true
}

#[cfg(test)]
mod userfunc_vm_safe_tests {
    use super::{
        Exarg, command_of, has_bare_bars, has_unquoted_bar_or_heredoc, nul_box, trim_ascii,
        trim_ascii_start,
    };

    #[test]
    fn a_new_command_record_is_empty() {
        let cmd = Exarg::new();
        assert!(!cmd.has_argument());
        assert!(!cmd.has_next());
        assert_eq!(cmd.cmdidx, 0);
        assert_eq!(cmd.line1, 0);
        assert_eq!(cmd.line2, 0);
    }

    #[test]
    fn vm_line_helpers_handle_quotes_bars_and_heredocs() {
        assert_eq!(trim_ascii(b" \t foo \t "), b"foo");
        assert_eq!(trim_ascii(b" \t "), b"");
        assert_eq!(trim_ascii_start(b" \t foo \t "), b"foo \t ");
        assert_eq!(&*nul_box(b"abc"), b"abc\0");
        assert_eq!(command_of(b" \t: : echo 1"), b"echo 1");
        assert!(!has_unquoted_bar_or_heredoc(b"let x = a || b"));
        assert!(has_unquoted_bar_or_heredoc(b"let x = 1 | return x"));
        assert!(!has_unquoted_bar_or_heredoc(b"let s = 'a | b'"));
        assert!(!has_unquoted_bar_or_heredoc(b"let s = \"a | b\""));
        assert!(has_unquoted_bar_or_heredoc(b"let lines =<< END"));
        assert!(!has_unquoted_bar_or_heredoc(b"let s = '=<<'"));
        assert!(has_unquoted_bar_or_heredoc(b"let s = @\" | echo 'x'"));
        assert!(has_unquoted_bar_or_heredoc(b"let @\" =<< END"));
        assert!(!has_unquoted_bar_or_heredoc(b"let s = @\" .. 'x'"));
        assert!(has_unquoted_bar_or_heredoc(b"let s = 1\necho s"));
        assert!(has_bare_bars(b"F(1) || G()"));
        assert!(!has_bare_bars(b"F(a || b, ')') \" || c"));
    }
}
