//! The C names of the matcher, for plugin `ffi.cdef` callers (nvim-hlslens).
//!
//! A `regprog_T *` is an owner of a compiled pattern that a caller only hands around: null for a pattern
//! that does not compile, given back with `vim_regfree()`. What is in it is not that of nvim.

use super::{LiveBuffer, LiveWindow, MultiMatch, Place, Pos, Program};
use core::ffi::c_void;
use reovim_base::cstr_arg::CStrArg;

/// `regmmatch_T`.
#[repr(C)]
pub struct CMultiMatch {
    program: Option<Box<Program>>,
    start: [Pos; 10],
    end: [Pos; 10],
    matchcol: i32,
    ic: i32,
    maxcol: i32,
}

#[unsafe(export_name = "vim_regcomp")]
pub extern "C" fn c_vim_regcomp(pattern: CStrArg<'_>, flags: i32) -> Option<Box<Program>> {
    Program::compile(pattern.text(), flags).map(Box::new)
}

#[unsafe(export_name = "vim_regfree")]
pub extern "C" fn c_vim_regfree(program: Option<Box<Program>>) {
    drop(program);
}

#[unsafe(export_name = "vim_regexec_multi")]
pub extern "C" fn c_vim_regexec_multi(
    matched: &mut CMultiMatch,
    window: *const c_void,
    buffer: *const c_void,
    line: i32,
    col: i32,
    limit: Option<&u64>,
    timed_out: Option<&mut i32>,
) -> i32 {
    let (Some(program), Some(buf)) = (&mut matched.program, LiveBuffer::find(buffer)) else {
        return 0;
    };
    let mut lines = MultiMatch {
        prog: Some(Program::clone(program)),
        start: matched.start,
        end: matched.end,
        col: matched.matchcol,
        ic: matched.ic,
        maxcol: matched.maxcol,
    };
    let place = Place {
        win: LiveWindow::find(window),
        buf,
        line,
        col,
    };
    let found = lines.find(place, limit.copied());
    // It is another program when the match went over to the other engine.
    if let Some(used) = lines.prog {
        **program = used;
    }
    (matched.start, matched.end, matched.matchcol) = (lines.start, lines.end, lines.col);
    if found.timed_out
        && let Some(timed_out) = timed_out
    {
        *timed_out = 1;
    }
    found.lines
}
