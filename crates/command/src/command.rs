//! Ex range scanning keeps the parser's byte rules and optional completion context.
use core::ffi::CStr;

#[inline]
fn skip_white_offset(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
        i += 1;
    }
    i
}

/// Skips optional leading spaces/tabs and any sequence of `:` followed by spaces/tabs.
pub(crate) fn skip_colon_white(bytes: &[u8], leading: bool) -> usize {
    let mut i = if leading {
        skip_white_offset(bytes, 0)
    } else {
        0
    };
    while i < bytes.len() && bytes[i] == b':' {
        i = skip_white_offset(bytes, i + 1);
    }
    i
}

/// Scans an Ex command range prefix and trailing `:`/`*` separators.
///
/// Returns `(end_offset, incomplete_range)` where `incomplete_range` is `true` if
/// an unterminated mark (`'`) or search pattern (`/` or `?`) reaches end-of-input.
pub(crate) fn skip_ex_range(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0;
    let mut incomplete = false;
    while i < bytes.len()
        && matches!(
            bytes[i],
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
        )
    {
        match bytes[i] {
            b'\\' => {
                if matches!(bytes.get(i + 1), Some(b'?' | b'/' | b'&')) {
                    i += 1;
                } else {
                    break;
                }
            }
            b'\'' => {
                i += 1;
                if i == bytes.len() {
                    incomplete = true;
                }
            }
            b'/' | b'?' => {
                let delim = bytes[i];
                i += 1;
                while i < bytes.len() && bytes[i] != delim {
                    let escape = bytes[i] == b'\\';
                    i += 1;
                    if escape && i < bytes.len() {
                        i += 1;
                    }
                }
                if i == bytes.len() {
                    incomplete = true;
                }
            }
            _ => {}
        }
        if i < bytes.len() {
            i += 1;
        }
    }
    i += skip_colon_white(&bytes[i..], false);
    if bytes.get(i) == Some(&b'*') {
        i = skip_white_offset(bytes, i + 1);
    }
    (i, incomplete)
}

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
/// p is terminated; ctx is null or a writable, disjoint completion context.
pub unsafe extern "C" fn reovim_ex_range(p: *const u8, ctx: *mut i32, nothing: i32) -> *mut u8 {
    // SAFETY: Caller guarantees `p` is NUL-terminated and `ctx` is null or writable; `offset <= bytes.len()`.
    unsafe {
        let bytes = CStr::from_ptr(p.cast()).to_bytes();
        let (offset, incomplete) = skip_ex_range(bytes);
        if incomplete && !ctx.is_null() {
            *ctx = nothing;
        }
        p.add(offset).cast_mut()
    }
}

/// Returns a typed pointer to field `i` of `p` using an ABI offset table.
///
/// # Safety
/// Caller guarantees `p` is a live host object matching `offsets[i]`.
#[inline]
pub(super) unsafe fn slot_at<T>(
    p: *mut core::ffi::c_void,
    offsets: *const usize,
    i: usize,
) -> *mut T {
    // SAFETY: Caller guarantees `p` is a live host object matching `offsets[i]`.
    unsafe { p.cast::<u8>().add(*offsets.add(i)).cast() }
}

/// Reads a `Copy` field `i` of `p` using an ABI offset table.
///
/// # Safety
/// Caller guarantees `p` is a live host object matching `offsets[i]`.
#[inline]
pub(super) unsafe fn read_at<T: Copy>(
    p: *mut core::ffi::c_void,
    offsets: *const usize,
    i: usize,
) -> T {
    // SAFETY: Caller guarantees `p` is a live host object matching `offsets[i]`.
    unsafe { *slot_at::<T>(p, offsets, i) }
}

/// Returns a typed pointer at byte `offset` within `p`.
///
/// # Safety
/// Caller guarantees `p` is a live host object with a valid `T` at byte `offset`.
#[inline]
pub(super) unsafe fn slot_offset<T>(p: *mut core::ffi::c_void, offset: usize) -> *mut T {
    // SAFETY: Caller guarantees `p` is a live host object with a valid `T` at byte `offset`.
    unsafe { p.cast::<u8>().add(offset).cast() }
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

#[cfg(test)]
mod tests {
    use super::{skip_colon_white, skip_ex_range};

    #[test]
    fn skip_colon_white_respects_leading_flag() {
        assert_eq!(skip_colon_white(b"  : \t:cmd", true), 6);
        assert_eq!(skip_colon_white(b"  :cmd", false), 0);
        assert_eq!(skip_colon_white(b":::  cmd", false), 5);
        assert_eq!(skip_colon_white(b"", true), 0);
    }

    #[test]
    fn skip_ex_range_scans_lines_marks_searches_and_escapes() {
        assert_eq!(skip_ex_range(b"1,5s/a/b/"), (3, false));
        assert_eq!(skip_ex_range(b"'<,'>:  *  write"), (11, false));
        assert_eq!(skip_ex_range(b"/foo\\/bar/,?baz?d"), (16, false));
        assert_eq!(skip_ex_range(b"\\/cmd"), (2, false));
        assert_eq!(skip_ex_range(b"\\xcmd"), (0, false));
        assert_eq!(skip_ex_range(b"'"), (1, true));
        assert_eq!(skip_ex_range(b"/unterminated\\"), (14, true));
    }
}
