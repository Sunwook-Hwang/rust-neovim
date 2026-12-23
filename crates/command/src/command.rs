//! Ex range scanning keeps the parser's byte rules.
use core::ffi::CStr;

use reovim_base::ex_scan::{skip_colon_white, skip_ex_range};

#[inline(always)]
pub unsafe extern "C" fn colon_white(p: *const u8, leading: bool) -> *mut u8 {
    // SAFETY: Caller guarantees `p` is NUL-terminated; `offset <= bytes.len()`.
    unsafe {
        let bytes = CStr::from_ptr(p.cast()).to_bytes();
        let offset = skip_colon_white(bytes, leading);
        p.add(offset).cast_mut()
    }
}
/// # Safety
/// p is readable through NUL.
pub use self::colon_white as reovim_ex_colon_white;
/// # Safety
/// p is readable through NUL.
pub unsafe fn reovim_ex_range(p: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees `p` is NUL-terminated; `offset <= bytes.len()`.
    unsafe {
        let (offset, _) = skip_ex_range(CStr::from_ptr(p.cast()).to_bytes());
        p.add(offset).cast_mut()
    }
}

/// Returns a typed pointer to field `i` of `p` using an ABI offset table.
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

mod line_pattern;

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

pub mod job_text;
pub mod shell_controller;

pub mod restart;

pub mod execution;

pub mod sub_preview;

pub mod commandline;

pub mod file_edit;

mod substitute_argument;
mod substitute_confirm;
pub mod substitute_controller;
mod substitute_literal;
mod substitute_matches;

pub mod ex_cmds_retired;
pub mod ex_docmd_retired;
