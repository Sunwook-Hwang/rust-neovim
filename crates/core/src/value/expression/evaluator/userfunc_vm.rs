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
use std::cell::RefCell;
use std::rc::Rc;

enum Stmt {
    Let {
        line_no: i32,
        arg: Box<[u8]>,
        is_const: bool,
    },
    Call {
        line_no: i32,
        expr: Box<[u8]>,
    },
    Return {
        line_no: i32,
        expr: Option<Box<[u8]>>,
    },
    IfFalse {
        line_no: i32,
        cond: Box<[u8]>,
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

type CacheEntry = (usize, usize, i32, Option<Rc<[Stmt]>>);

thread_local! {
    static COMPILED: RefCell<Vec<CacheEntry>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn invalidate(fp: *const Function) {
    let key = fp as usize;
    COMPILED.with(|c| {
        let mut cache = c.borrow_mut();
        if let Ok(idx) = cache.binary_search_by_key(&key, |e| e.0) {
            cache.remove(idx);
        }
    });
}

fn trim_ascii(s: &[u8]) -> &[u8] {
    let blank = |b: &u8| matches!(b, b' ' | b'\t');
    let start = s.iter().position(|b| !blank(b)).unwrap_or(s.len());
    let end = s.iter().rposition(|b| !blank(b)).map_or(start, |i| i + 1);
    &s[start..end]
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

#[inline(never)]
fn compile_lines(lines: &[&[u8]]) -> Option<Vec<Stmt>> {
    let mut stmts: Vec<Stmt> = Vec::with_capacity(lines.len());
    let mut if_stack: Vec<IfFrame> = Vec::new();
    let mut loop_stack: Vec<LoopFrame> = Vec::new();
    let mut try_stack: Vec<TryFrame> = Vec::new();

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
        s = trim_ascii(s);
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
        let rest = trim_ascii(after_kw);

        match kw {
            b"let" | b"const" => {
                if rest.is_empty() || !rest.contains(&b'=') {
                    return None;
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
                stmts.push(Stmt::Call {
                    line_no,
                    expr: nul_box(rest),
                });
            }
            b"return" | b"retu" | b"ret" => {
                let expr = (!is_empty_or_comment(rest)).then(|| nul_box(rest));
                stmts.push(Stmt::Return { line_no, expr });
            }
            b"if" => {
                if is_empty_or_comment(rest) {
                    return None;
                }
                let cond_idx = stmts.len();
                stmts.push(Stmt::IfFalse {
                    line_no,
                    cond: nul_box(rest),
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
                if is_empty_or_comment(rest) {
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
                    cond: nul_box(rest),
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
                if is_empty_or_comment(rest) {
                    return None;
                }
                let top = stmts.len();
                stmts.push(Stmt::IfFalse {
                    line_no,
                    cond: nul_box(rest),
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
                stmts.push(Stmt::PushFinally { finally_pc: 0 });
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
                if let Stmt::PushFinally { finally_pc: slot } = &mut stmts[frame.push_idx] {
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
unsafe fn get_or_compile(fp: *const Function) -> Option<Rc<[Stmt]>> {
    let key = fp as usize;
    let (data_ptr, len) = unsafe { ((*fp).lines.data as usize, (*fp).lines.len) };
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
    let count = len.max(0) as usize;
    let mut slices: Vec<&[u8]> = Vec::with_capacity(count);
    for i in 0..count {
        // SAFETY: `(*fp).lines.data` holds `count` C-string pointers (or null).
        let p = unsafe { *(*fp).lines.data.cast::<*mut u8>().add(i) };
        if p.is_null() {
            slices.push(&[]);
        } else {
            // SAFETY: Non-null entry is a NUL-terminated Vimscript line.
            slices.push(unsafe { core::slice::from_raw_parts(p, garray::string_len(p)) });
        }
    }
    let compiled: Option<Rc<[Stmt]>> = compile_lines(&slices).map(Rc::from);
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

#[inline(never)]
pub(super) unsafe fn try_run(h: &UserFunctionHost, fc: *mut Call, fp: *mut Function) -> bool {
    use crate::command::commandline::{CompiledBody, PendingTry};
    unsafe {
        if *h.profiling() == 1
            || *h.verbose() >= 12
            || *h.debug_tick() != 0
            || (*fc).breakpoint != 0
        {
            return false;
        }
        let Some(stmts) = get_or_compile(fp) else {
            return false;
        };
        let Some(mut body) = CompiledBody::begin(fc.cast()) else {
            return true;
        };
        // Open `:try` regions: (finally pc, pending state once its `:finally` is entered).
        let mut tries: Vec<(usize, Option<PendingTry>)> = Vec::new();
        let mut returning = false;
        let mut pc = 0usize;
        // Leave the body, or jump to the innermost `:finally` not yet entered.
        macro_rules! unwind {
            () => {
                match tries.iter().rposition(|t| t.1.is_none()) {
                    Some(i) => {
                        tries.truncate(i + 1);
                        pc = tries[i].0;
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
                    *retired::reovim_userfunc_source_line() = *line_no;
                    pc += 1;
                    body.run(if *is_const { c"const" } else { c"let" }, || {
                        with_mut_cstr(arg, |p| {
                            let mut cmd: ExCommand = core::mem::zeroed();
                            cmd.arg = p;
                            cmd.index = if *is_const {
                                vars::retired::CMD_CONST
                            } else {
                                0
                            };
                            vars::retired::entry_ex_let(&mut cmd);
                        })
                    })
                }
                Stmt::Call { line_no, expr } => {
                    *retired::reovim_userfunc_source_line() = *line_no;
                    pc += 1;
                    body.run(c"call", || {
                        with_mut_cstr(expr, |mut p| {
                            let mut tv: Value = core::mem::zeroed();
                            let mut eval = EvalArg::parsing();
                            eval.flags = 1;
                            if reovim_eval1(h.evaluator(), &mut p, &mut tv, &mut eval) != 0 {
                                crate::value::typval_retired::entry_tv_clear(&mut tv);
                            }
                        })
                    })
                }
                Stmt::Return { line_no, expr } => {
                    *retired::reovim_userfunc_source_line() = *line_no;
                    pc += 1;
                    let mut ok = true;
                    let stop = body.run(c"return", || {
                        let res = (*fc).result;
                        let mut tv: Value = core::mem::zeroed();
                        if let Some(expr) = expr {
                            with_mut_cstr(expr, |mut p| {
                                let mut eval = EvalArg::parsing();
                                eval.flags = 1;
                                ok = reovim_eval1(h.evaluator(), &mut p, &mut tv, &mut eval) != 0;
                            });
                        } else {
                            tv.kind = NUMBER;
                            tv.data.number = 0;
                        }
                        // ex_return: a failed expression does not return.
                        if ok {
                            crate::value::typval_retired::entry_tv_clear(res);
                            *res = tv;
                            (*fc).returned = 1;
                        }
                    });
                    if ok {
                        returning = true;
                    }
                    stop || ok
                }
                Stmt::IfFalse {
                    line_no,
                    cond,
                    jump_false,
                    jump_err,
                } => {
                    *retired::reovim_userfunc_source_line() = *line_no;
                    let (mut err, mut truthy) = (false, false);
                    let stop = body.run(c"if", || {
                        with_mut_cstr(cond, |p| {
                            truthy = reovim_eval_to_bool(
                                h.evaluator(),
                                p,
                                &mut err,
                                ptr::null_mut(),
                                false,
                                false,
                            );
                        })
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
                    crate::input::os::reovim_fast_breakcheck(crate::input::prompt::prompt_hf::os());
                    pc = *target;
                    *(*h.values()).got_int()
                }
                Stmt::PushFinally { finally_pc } => {
                    body.enter_try();
                    tries.push((*finally_pc, None));
                    pc += 1;
                    false
                }
                Stmt::EnterFinally => {
                    if let Some(t) = tries.last_mut() {
                        t.1 = Some(body.enter_finally());
                    }
                    pc += 1;
                    false
                }
                Stmt::EndTry => {
                    pc += 1;
                    match tries.pop() {
                        Some((_, Some(pending))) => body.end_try(pending) || returning,
                        _ => false,
                    }
                }
            };
            // get_func_line: an `abort` function stops at its first error outside `:try`.
            let stop =
                stop || ((*fp).flags & 1 != 0 && *h.did_emsg() != 0 && !retired::aborted_in_try());
            if stop {
                unwind!();
            }
        }
        // Unwinding past a `:finally` that never ran its `:endtry` (left by break/return).
        while let Some((_, Some(pending))) = tries.pop() {
            body.end_try(pending);
        }
        body.end();
        true
    }
}
