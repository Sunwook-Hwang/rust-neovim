//! Ex range scanning keeps the parser's byte rules and optional completion context.
use crate::text::reovim_text_skipwhite;

#[inline(always)]
unsafe fn colon_white(mut p: *const u8, leading: bool) -> *mut u8 {
    // SAFETY: whitespace and colon probes remain inside the terminated input.
    unsafe {
        if leading {
            p = reovim_text_skipwhite(p);
        }
        while *p == b':' {
            p = reovim_text_skipwhite(p.add(1));
        }
        p.cast_mut()
    }
}
/// # Safety
/// p is readable through NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_colon_white(p: *const u8, leading: bool) -> *mut u8 {
    // SAFETY: the host supplies a terminated command line.
    unsafe { colon_white(p, leading) }
}
/// # Safety
/// p is terminated; ctx is null or a writable, disjoint completion context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_range(mut p: *const u8, ctx: *mut i32, nothing: i32) -> *mut u8 {
    // SAFETY: escaped and delimiter probes stop on NUL; output updates retain C's order.
    unsafe {
        while matches!(
            *p,
            b' ' | b'\t' | b'0'
                ..=b'9'
                    | b'.'
                    | b'$'
                    | b'%'
                    | b'\''
                    | b'/'
                    | b'?'
                    | b'-'
                    | b'+'
                    | b','
                    | b';'
                    | b'\\'
        ) {
            match *p {
                b'\\' => {
                    if matches!(*p.add(1), b'?' | b'/' | b'&') {
                        p = p.add(1);
                    } else {
                        break;
                    }
                }
                b'\'' => {
                    p = p.add(1);
                    if *p == 0 && !ctx.is_null() {
                        *ctx = nothing;
                    }
                }
                b'/' | b'?' => {
                    let delim = *p;
                    p = p.add(1);
                    while *p != 0 && *p != delim {
                        let escape = *p == b'\\';
                        p = p.add(1);
                        if escape && *p != 0 {
                            p = p.add(1);
                        }
                    }
                    if *p == 0 && !ctx.is_null() {
                        *ctx = nothing;
                    }
                }
                _ => {}
            }
            if *p != 0 {
                p = p.add(1);
            }
        }
        p = colon_white(p, false);
        if *p == b'*' {
            p = reovim_text_skipwhite(p.add(1));
        }
        p.cast_mut()
    }
}

pub mod arguments;

pub mod lookup;

pub mod ranges;

pub mod lines;

pub mod operations;

pub mod navigation;

pub mod settings;

pub mod display;

pub mod features;

pub mod files;

pub mod services;

pub mod buffer_commands;

pub mod directories;

pub mod redirection;

pub mod lifecycle;

pub mod help;

pub mod substitution;

pub mod printing;

pub mod write_commands;

pub mod filename;

pub mod normal;

pub mod ui;

pub mod dispatch;

pub mod global;

pub mod parser;

pub mod editing;

pub mod sorting;

pub mod line_editing;

pub mod write_controller;

pub mod shell_controller;

pub mod restart;

pub mod execution;

pub mod sub_preview;

pub mod commandline;

pub mod file_edit;

pub mod substitute_controller;

pub mod ex_cmds_retired;
pub mod ex_docmd_retired;
pub(crate) mod upcall_exports;
