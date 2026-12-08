//! File and string source cookies, line continuations and nested Ex line getters.
use super::{StackEntry, exestack};
use crate::{
    allocation::xmemdupz,
    garray::{GArray, ga_append_via_ptr, ga_concat_len, ga_init, ga_set_growsize},
    options::{field, load},
    upcalls_l4_eval::Getter,
    value::abi_types::Exarg,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_command::command::{
    commandline::source_getter,
    lines::{reovim_cmd_getline_cookie, reovim_cmd_getline_equal},
};
#[repr(C)]
pub(super) struct Layout {
    pub(super) line: usize,
    pub(super) finished: usize,
    pub(super) from_buffer: usize,
    pub(super) buf_line: usize,
    pub(super) lines: usize,
    pub(super) breakpoint: usize,
    pub(super) tick: usize,
    pub(super) level: usize,
}
pub unsafe fn reovim_source_breakpoint(cookie: *mut c_void) -> *mut i32 {
    // SAFETY: `cookie` points to a valid `SourceCookie`.
    unsafe { field(cookie, super::retired::cookie().breakpoint) }
}
pub unsafe fn reovim_source_dbg_tick(cookie: *mut c_void) -> *mut i32 {
    // SAFETY: `cookie` points to a valid `SourceCookie`.
    unsafe { field(cookie, super::retired::cookie().tick) }
}
pub unsafe fn reovim_source_level(cookie: *mut c_void) -> i32 {
    // SAFETY: `cookie` points to a valid `SourceCookie`.
    unsafe { load(cookie, super::retired::cookie().level) }
}
pub(crate) unsafe fn reovim_get_sourced_lnum(getter: Option<Getter>, cookie: *mut c_void) -> i32 {
    // SAFETY: `cookie` is valid when `getter` is `source_getter`, and `exestack` is non-empty on the main thread.
    unsafe {
        if getter.is_some_and(|g| core::ptr::eq(g as *const c_void, source_getter())) {
            load(cookie, super::retired::cookie().line)
        } else {
            (*(*exestack.get())
                .data
                .cast::<StackEntry>()
                .add((*exestack.get()).len as usize - 1))
            .line
        }
    }
}
fn is_source(getter: *const c_void, cookie: *mut c_void) -> bool {
    // SAFETY: `reovim_cmd_getline_equal` only compares function/cookie identities.
    unsafe { reovim_cmd_getline_equal(getter, cookie, source_getter()) }
}
pub(crate) unsafe fn reovim_sourcing_a_script(e: *mut Exarg) -> i32 {
    // SAFETY: `e` points to a valid `Exarg`.
    unsafe { i32::from(is_source((*e).ea_getline, (*e).cookie)) }
}
pub unsafe fn reovim_source_finished(getter: Option<Getter>, cookie: *mut c_void) -> bool {
    let func = getter.map_or(ptr::null(), |f| f as *const c_void);
    // SAFETY: `cookie` matches `getter` and points to a valid `SourceCookie` when `is_source` is true.
    unsafe {
        is_source(func, cookie)
            && load(
                reovim_cmd_getline_cookie(func, cookie),
                super::retired::cookie().finished,
            )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LineContinuation<'a> {
    Comment,
    Continued(&'a [u8]),
    NotContinued,
}

pub(super) fn classify_continued_line(line: &[u8]) -> LineContinuation<'_> {
    let start = line
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(line.len());
    let trimmed = &line[start..];
    if trimmed.starts_with(b"\"\\ ") {
        LineContinuation::Comment
    } else if let Some(rest) = trimmed.strip_prefix(b"\\") {
        LineContinuation::Continued(rest)
    } else {
        LineContinuation::NotContinued
    }
}

fn next_growsize(current_len: i32, initial: i32) -> Option<i32> {
    (current_len > initial).then(|| current_len.min(8000))
}

fn split_source_lines(mut rest: &[u8]) -> impl Iterator<Item = &[u8]> {
    core::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
        let line = &rest[..end];
        rest = &rest[(end + usize::from(end < rest.len()))..];
        Some(line)
    })
}

pub(super) fn reovim_concat_continued_line(arr: &mut GArray, initial: i32, raw: &[u8]) -> bool {
    match classify_continued_line(raw) {
        LineContinuation::Comment => true,
        LineContinuation::NotContinued => false,
        LineContinuation::Continued(rest) => {
            // SAFETY: `arr` is a valid byte `GArray` and `rest` is a live byte slice.
            unsafe {
                if let Some(growsize) = next_growsize(arr.len, initial) {
                    ga_set_growsize(arr, growsize);
                }
                ga_concat_len(arr, rest.as_ptr(), rest.len());
            }
            true
        }
    }
}
pub(super) fn reovim_do_source_str_init(cookie: &mut super::engine::Cookie, text: &CStr) {
    // SAFETY: `cookie.lines` is initialized as a `*mut u8` `GArray` and filled with `xmemdupz` copies.
    unsafe {
        let arr = &mut cookie.lines;
        ga_init(arr, size_of::<*mut u8>() as i32, 100);
        for segment in split_source_lines(text.to_bytes()) {
            let line = xmemdupz(segment.as_ptr().cast(), segment.len());
            ga_append_via_ptr(arr, size_of::<*mut u8>())
                .cast::<*mut u8>()
                .write(line);
        }
    }
    cookie.buffer_line = 0;
    cookie.from_memory = true;
}

pub(super) fn cookie(e: &Exarg) -> *mut c_void {
    // SAFETY: `reovim_cmd_getline_cookie` inspects `e.ea_getline` and `e.cookie`.
    unsafe { reovim_cmd_getline_cookie(e.ea_getline, e.cookie) }
}

pub(super) fn buffer_lines(cookie: &mut super::engine::Cookie) -> &mut GArray {
    &mut cookie.lines
}

pub(super) fn start_buffer(cookie: &mut super::engine::Cookie, first: i32) {
    cookie.buffer_line = 0;
    cookie.from_memory = true;
    cookie.line = first;
}

pub(super) fn set_finished(cookie: &mut super::engine::Cookie, value: bool) {
    cookie.finished = value;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_continued_line_distinguishes_comment_continuation_and_plain() {
        assert_eq!(
            classify_continued_line(b"  \t\"\\ comment"),
            LineContinuation::Comment
        );
        assert_eq!(
            classify_continued_line(b"\t \\ + 1"),
            LineContinuation::Continued(b" + 1")
        );
        assert_eq!(
            classify_continued_line(b"\\"),
            LineContinuation::Continued(b"")
        );
        assert_eq!(
            classify_continued_line(b"  \"\\no-space"),
            LineContinuation::NotContinued
        );
        assert_eq!(
            classify_continued_line(b"let x = 1"),
            LineContinuation::NotContinued
        );
        assert_eq!(classify_continued_line(b""), LineContinuation::NotContinued);
    }

    #[test]
    fn next_growsize_caps_at_8000_only_when_above_initial() {
        assert_eq!(next_growsize(10, 10), None);
        assert_eq!(next_growsize(5, 10), None);
        assert_eq!(next_growsize(11, 10), Some(11));
        assert_eq!(next_growsize(12000, 10), Some(8000));
    }

    #[test]
    fn split_source_lines_matches_vim_source_str_splitting() {
        fn collect(s: &[u8]) -> Vec<&[u8]> {
            split_source_lines(s).collect()
        }
        assert_eq!(collect(b""), Vec::<&[u8]>::new());
        assert_eq!(collect(b"echo 1"), vec![b"echo 1".as_slice()]);
        assert_eq!(collect(b"echo 1\n"), vec![b"echo 1".as_slice()]);
        assert_eq!(
            collect(b"a\nb\nc"),
            vec![b"a".as_slice(), b"b".as_slice(), b"c".as_slice()]
        );
        assert_eq!(collect(b"\n\n"), vec![b"".as_slice(), b"".as_slice()]);
    }
}
