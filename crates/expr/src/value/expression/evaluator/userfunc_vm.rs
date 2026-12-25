//! Pre-compiled bytecode VM for hot Vimscript user functions (RS-044).
//!
//! Compiles each eligible `Function` body once on first call into a flat
//! `Box<[Stmt]>` with pre-resolved `if`/`elseif`/`else`/`endif`,
//! `while`/`break`/`continue`/`endwhile`, and `try`/`finally`/`endtry` jump
//! targets. Eliminates per-line `get_func_line` `strlen`+`xmalloc`+`memcpy`+`xfree`,
//! `do_cmdline` setup, Ex command-table lookup, dead-branch scanning, and
//! blank/comment lines. Unsupported Ex commands or debug/profile/verbose>=12
//! fall back transparently to `do_cmdline`.

use super::*;
use core::ffi::CStr;
use reovim_features::safe_facade::TypvalMut;
use std::cell::RefCell;
use std::rc::Rc;

#[path = "userfunc_expr.rs"]
mod expr;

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
    /// Locals live in slots (`expr` subset) instead of the `l:` dict.
    slots: bool,
    /// The deepest `eval7` nesting in the parsed expressions; 0 for source text, which
    /// `eval7` counts itself.
    max_depth: i32,
}

type CacheEntry = (usize, usize, i32, Option<Rc<Compiled>>);

thread_local! {
    static COMPILED: RefCell<Vec<CacheEntry>> = const { RefCell::new(Vec::new()) };
    /// Slot locals of the compiled calls now running: (call, `MAX_LOCALS` stack array).
    static SLOT_FRAMES: RefCell<Vec<(*const Call, *const [Value; expr::MAX_LOCALS])>> = const { RefCell::new(Vec::new()) };
}

/// Marks `fc`'s slot locals for garbage collection, as `set_ref_in_funccal` marks `l:`.
pub(super) fn set_ref_in_slots(fc: &Call, id: i32) -> bool {
    let fc_ptr = core::ptr::from_ref(fc);
    SLOT_FRAMES.with(|f| {
        f.borrow()
            .iter()
            .filter(|e| e.0 == fc_ptr)
            .any(|&(_, slots)| {
                // SAFETY: `slots` stays registered only while its `try_run` frame owns the array; zeroed slots are UNKNOWN.
                let slots = unsafe { &*slots };
                slots.iter().any(|v| gc::reovim_gc_item(v, id, None, None))
            })
    })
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
/// or an unquoted `=<<` (heredoc), which require the full `do_cmdline` parser.
fn has_unquoted_bar_or_heredoc(s: &[u8]) -> bool {
    let (mut i, mut quote) = (0, 0u8);
    while i < s.len() {
        let b = s[i];
        let next = s.get(i + 1).copied();
        match (quote, b) {
            (b'\'', b'\'') if next == Some(b'\'') => i += 1,
            (b'"', b'\\') => i += 1,
            (q, c) if q != 0 && c == q => quote = 0,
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

#[inline]
fn is_empty_or_comment(s: &[u8]) -> bool {
    s.is_empty() || s[0] == b'"'
}

/// Source text with no `env`; with one, the `expr` subset or `None`.
/// The source text keeps its trailing blanks: E15 quotes the expression up to the end of the line.
fn compile_expr<'a>(
    rest: &'a [u8],
    env: &mut Option<&mut expr::CompileEnv<'a>>,
    depth: i32,
) -> Option<expr::Expr> {
    match env {
        Some(env) => expr::parse_expr(trim_ascii(rest), env, depth),
        None => Some(expr::Expr::Raw(nul_box(rest))),
    }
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
        let mut s = raw;
        while let Some(&b) = s.first() {
            if matches!(b, b' ' | b'\t' | b':') {
                s = &s[1..];
            } else {
                break;
            }
        }
        s = trim_ascii_start(s);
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

        let block = match kw {
            b"if" | b"elseif" | b"elsei" | b"else" | b"el" | b"endif" | b"endi" | b"en" => b'i',
            b"while" | b"whi" | b"wh" | b"endwhile" | b"endw" => b'w',
            b"try" | b"finally" | b"fina" | b"endtry" | b"endt" => b't',
            _ => 0,
        };
        if block != 0 {
            if matches!(kw, b"if" | b"while" | b"whi" | b"wh" | b"try") {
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
                if rest.is_empty() || !rest.contains(&b'=') {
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
                if rest.is_empty() || rest[0] == b'"' {
                    return None;
                }
                let expr = compile_expr(rest, &mut env, -1)?;
                // ex_call needs a function call.
                if env.is_some()
                    && !matches!(
                        expr,
                        expr::Expr::Call { .. } | expr::Expr::Regex { kind: 0, .. }
                    )
                {
                    return None;
                }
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
                    Some(compile_expr(rest, &mut env, 0)?)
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
                    cond: compile_expr(rest, &mut env, 0)?,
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
                    cond: compile_expr(rest, &mut env, 0)?,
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
                    cond: compile_expr(rest, &mut env, 0)?,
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
    let (data_ptr, len) = (fp.lines.data as usize, fp.lines.len);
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
    let slices: Vec<&[u8]> = super::func_str_array(fp, super::FuncArray::Lines);
    let fixed = (fp.args.len - fp.defaults.len.max(0)).max(0) as usize;
    let mut params: Vec<&[u8]> = super::func_str_array(fp, super::FuncArray::Args);
    params.truncate(fixed);
    let mut env = expr::CompileEnv::new(params);
    // FC_CLOSURE: its `l:` names may live in the outer call (find_var_in_scoped_ht).
    let closure = fp.flags & 8 != 0;
    let compiled = match (!closure)
        .then(|| compile_lines(&slices, Some(&mut env)))
        .flatten()
    {
        Some(stmts) if env.consistent() => Some((stmts, Some(env.max_depth))),
        _ => compile_lines(&slices, None).map(|stmts| (stmts, None)),
    };
    let compiled = compiled.map(|(stmts, parsed_depth)| {
        Rc::new(Compiled {
            stmts: stmts.into_boxed_slice(),
            slots: parsed_depth.is_some(),
            max_depth: parsed_depth.unwrap_or(0),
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

/// Safe `const` zero-initialized [`ExCommand`] (replaces `core::mem::zeroed::<ExCommand>()`).
#[inline]
pub(crate) const fn empty_ex_command() -> ExCommand {
    ExCommand {
        arg: ptr::null_mut(),
        args: ptr::null_mut(),
        arg_lengths: ptr::null_mut(),
        argc: 0,
        next: ptr::null_mut(),
        command: ptr::null_mut(),
        command_line: ptr::null_mut(),
        command_line_free: ptr::null_mut(),
        index: 0,
        argument_flags: 0,
        skip: 0,
        force: 0,
        address_count: 0,
        firstline: 0,
        lastline: 0,
        address_type: 0,
        flags: 0,
        edit_command: ptr::null_mut(),
        edit_line: 0,
        append: 0,
        filter: 0,
        amount: 0,
        register: 0,
        force_binary: 0,
        read_edit: 0,
        mkdir: 0,
        file_format: 0,
        encoding: 0,
        bad_char: 0,
        user_index: 0,
        error: ptr::null_mut(),
        source: crate::value::abi_types::SourceSlot::NONE,
        stack: ptr::null_mut(),
        line_end: ptr::null_mut(),
        line_kept: ptr::null_mut(),
    }
}

/// RAII guard that pushes `(fc, slots)` onto `SLOT_FRAMES` and pops it on drop.
struct SlotFrameGuard;

impl SlotFrameGuard {
    fn push(fc: &Call, slots: &[Value; expr::MAX_LOCALS]) -> Self {
        let fc_ptr = core::ptr::from_ref(fc);
        let slots_ptr = core::ptr::from_ref(slots);
        SLOT_FRAMES.with(|f| f.borrow_mut().push((fc_ptr, slots_ptr)));
        Self
    }
}

impl Drop for SlotFrameGuard {
    fn drop(&mut self) {
        SLOT_FRAMES.with(|f| {
            f.borrow_mut().pop();
        });
    }
}

#[inline]
fn set_source_line(line: i32) {
    // SAFETY: Updates the active `exestack` frame source line on the main editor thread.
    unsafe {
        *retired::reovim_userfunc_source_line() = line;
    }
}

/// Runs `fp`'s body for call `fc`; `false` leaves it to `do_cmdline`.
#[inline(never)]
pub(super) fn try_run(fc: &mut Call, fp: &Function, args: &[Value]) -> bool {
    use compiled_body::{CompiledBody, PendingTry};
    if reovim_base::editor_globals::do_profiling() == 1
        || super::host_verbose() >= 12
        || reovim_base::editor_globals::debug_tick() != 0
        || fc.state.breakpoint.get() != 0
        // `:debug` or a debugger step: each line is stopped at.
        || reovim_base::editor_globals::debug_break_level() >= 0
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
    let Some(mut body) = CompiledBody::begin(fc.state.level.get(), fp.flags & FC_ABORT != 0) else {
        return true;
    };
    let counter = if compiled.slots {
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
    let mut locals: [Value; expr::MAX_LOCALS] = [super::empty_value(); expr::MAX_LOCALS];
    let slot_guard = SlotFrameGuard::push(fc, &locals);
    let mut ctx = expr::EvalCtx::new(&mut locals, args);
    /// An open `:try` region.
    struct OpenTry {
        finally_pc: usize,
        end_line: i32,
        /// Set once its `:finally` is entered.
        pending: Option<PendingTry>,
    }
    let mut tries: Vec<OpenTry> = Vec::new();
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
            }
            match tries.last() {
                Some(t) => {
                    pc = t.finally_pc;
                    continue;
                }
                None => break,
            }
        };
    }
    while pc < stmts.len() {
        let stop = match &stmts[pc] {
            Stmt::Let {
                line_no,
                arg,
                is_const,
            } => {
                set_source_line(*line_no);
                pc += 1;
                body.run(if *is_const { c"const" } else { c"let" }, || {
                    with_mut_cstr(arg, |p| {
                        let mut cstack = ConditionalStack::inside_tries(tries.len() as i32);
                        let mut cmd = empty_ex_command();
                        cmd.arg = p;
                        cmd.stack = (&raw mut cstack).cast();
                        cmd.index = if *is_const {
                            vars::retired::CMD_CONST
                        } else {
                            0
                        };
                        // SAFETY: `cmd` points to NUL-terminated `arg` and live stack `cstack`.
                        unsafe {
                            let cmd = &mut *(&raw mut cmd).cast();
                            vars::ex_let(reovim_features::ex_command::ExCommand::new(cmd));
                        }
                    })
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
                    expr::Expr::Raw(src) => with_mut_cstr(src, |p| {
                        let mut cstack = ConditionalStack::inside_tries(tries.len() as i32);
                        let mut cmd = empty_ex_command();
                        cmd.arg = p;
                        cmd.stack = (&raw mut cstack).cast();
                        cmd.firstline = super::eval_host::cursor_line();
                        cmd.lastline = cmd.firstline;
                        // SAFETY: `cmd` points to NUL-terminated `src` and live stack `cstack`.
                        unsafe { reovim_user_ex_call((&raw mut cmd).cast()) };
                    }),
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
                        // SAFETY: `fc.result` is a live writable return `Value` for this call.
                        unsafe {
                            let res = &mut *fc.result;
                            TypvalMut::from_mut(res).clear();
                            *res = tv;
                        }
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
                let (mut err, mut truthy) = (false, false);
                let stop = body.run(cmd, || match cond {
                    expr::Expr::Raw(src) => with_mut_cstr(src, |p| {
                        // SAFETY: `p` is NUL-terminated and `err` is a valid stack `bool`.
                        truthy = unsafe {
                            reovim_eval_to_bool(p, &mut err, ptr::null_mut(), false, false)
                        };
                    }),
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
                        body.leave_try(left.pending, true) || returning
                    }
                    None => false,
                }
            }
        };
        if !returning && fc.state.finished.get() {
            // `:return` in a command that this line ran, such as with `execute()`: no more lines
            // are read, those of an open `:finally` included.
            for left in tries.drain(..).rev() {
                body.leave_try(left.pending, false);
            }
            break;
        }
        // get_func_line: an `abort` function stops at its first error outside `:try`.
        let stop = stop || super::func_aborted(fp);
        if stop {
            unwind!();
        }
    }
    drop(slot_guard);
    // Most slots were never used.
    for slot in locals.iter_mut().filter(|slot| slot.kind != 0) {
        TypvalMut::from_mut(slot).clear();
    }
    body.end();
    true
}

#[cfg(test)]
mod userfunc_vm_safe_tests {
    use super::{
        empty_ex_command, has_unquoted_bar_or_heredoc, nul_box, trim_ascii, trim_ascii_start,
    };

    #[test]
    fn empty_ex_command_zero_initializes_fields() {
        let cmd = empty_ex_command();
        assert!(cmd.arg.is_null());
        assert!(cmd.next.is_null());
        assert!(cmd.source.get().is_none());
        assert_eq!(cmd.index, 0);
        assert_eq!(cmd.firstline, 0);
        assert_eq!(cmd.lastline, 0);
    }

    #[test]
    fn vm_line_helpers_handle_quotes_bars_and_heredocs() {
        assert_eq!(trim_ascii(b" \t foo \t "), b"foo");
        assert_eq!(trim_ascii(b" \t "), b"");
        assert_eq!(trim_ascii_start(b" \t foo \t "), b"foo \t ");
        assert_eq!(&*nul_box(b"abc"), b"abc\0");
        assert!(!has_unquoted_bar_or_heredoc(b"let x = a || b"));
        assert!(has_unquoted_bar_or_heredoc(b"let x = 1 | return x"));
        assert!(!has_unquoted_bar_or_heredoc(b"let s = 'a | b'"));
        assert!(!has_unquoted_bar_or_heredoc(b"let s = \"a | b\""));
        assert!(has_unquoted_bar_or_heredoc(b"let lines =<< END"));
        assert!(!has_unquoted_bar_or_heredoc(b"let s = '=<<'"));
    }
}

/// State-side handle on `reovim-command`'s `CompiledBody` (the `do_cmdline` shell around a
/// compiled function body), driven through L4 command upcalls.
mod compiled_body {
    use crate::upcalls_l4_eval as up;
    use core::ffi::{CStr, c_void};

    pub(super) struct CompiledBody(*mut c_void);

    /// Pending `:finally` state; dropping it without `leave_try` frees it.
    pub(super) struct PendingTry(*mut c_void);

    impl Drop for PendingTry {
        fn drop(&mut self) {
            // SAFETY: the handle came from `enter_finally` and was not consumed.
            unsafe { up::reovim_upcall_l4e_cmd_body_pending_free(self.0) }
        }
    }

    impl CompiledBody {
        pub(super) fn begin(level: i32, aborts: bool) -> Option<Self> {
            let body = up::reovim_upcall_l4e_cmd_body_begin(level, aborts);
            (!body.is_null()).then_some(Self(body))
        }

        pub(super) fn run(&mut self, name: &CStr, f: impl FnOnce()) -> bool {
            // SAFETY: live handle from `begin`; `name` is NUL-terminated.
            unsafe {
                up::reovim_upcall_l4e_cmd_body_run_pre(self.0);
                f();
                up::reovim_upcall_l4e_cmd_body_run_post(self.0, name.as_ptr().cast())
            }
        }

        pub(super) fn enter_try(&mut self) {
            // SAFETY: live handle from `begin`.
            unsafe { up::reovim_upcall_l4e_cmd_body_enter_try(self.0) }
        }

        pub(super) fn enter_finally(&mut self) -> PendingTry {
            // SAFETY: live handle from `begin`.
            PendingTry(unsafe { up::reovim_upcall_l4e_cmd_body_enter_finally(self.0) })
        }

        pub(super) fn leave_try(&mut self, pending: Option<PendingTry>, resume: bool) -> bool {
            let pending = pending.map_or(core::ptr::null_mut(), |p| {
                let raw = p.0;
                core::mem::forget(p);
                raw
            });
            // SAFETY: live handle from `begin`; the command side takes `pending`.
            unsafe { up::reovim_upcall_l4e_cmd_body_leave_try(self.0, pending, resume) }
        }

        pub(super) fn end(self) {
            // SAFETY: live handle from `begin`; the command side frees it.
            unsafe { up::reovim_upcall_l4e_cmd_body_end(self.0) }
        }
    }
}
