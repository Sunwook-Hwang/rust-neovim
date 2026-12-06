//! File and string source cookies, line continuations and nested Ex line getters.
use super::{StackEntry, exestack};
use crate::{
    allocation::xmemdupz,
    garray::{GArray, ga_append_via_ptr, ga_concat_len, ga_init, ga_set_growsize},
    options::{field, load},
    text::reovim_text_skipwhite_len,
    upcalls_l4_eval::{
        Getter, reovim_upcall_l4e_cmd_getline_cookie as reovim_cmd_getline_cookie,
        reovim_upcall_l4e_cmd_getline_equal as reovim_cmd_getline_equal,
        reovim_upcall_l4e_cmd_source_getter as source_getter,
    },
    value::abi_types::Exarg,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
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
unsafe fn is_source(getter: *const c_void, cookie: *mut c_void) -> bool {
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
pub(super) unsafe fn reovim_concat_continued_line(
    arr: *mut GArray,
    initial: i32,
    p: *const u8,
    len: usize,
) -> bool {
    // SAFETY: `arr` is a valid byte `GArray` and `p` points to `len` valid bytes.
    unsafe {
        let s = reovim_text_skipwhite_len(p, len);
        let bytes = core::slice::from_raw_parts(s, len - s.offset_from(p) as usize);
        if bytes.starts_with(b"\"\\ ") {
            return true;
        }
        let Some(rest) = bytes.strip_prefix(b"\\") else {
            return false;
        };
        if (*arr).len > initial {
            ga_set_growsize(arr, (*arr).len.min(8000));
        }
        ga_concat_len(arr, rest.as_ptr(), rest.len());
        true
    }
}
pub(super) unsafe fn reovim_do_source_str_init(cookie: *mut c_void, text: *const u8) {
    // SAFETY: `cookie` points to a valid `SourceCookie` and `text` is a NUL-terminated C string.
    unsafe {
        let h = super::retired::cookie();
        let arr = field::<GArray>(cookie, h.lines);
        ga_init(arr, size_of::<*mut u8>() as i32, 100);
        let mut rest = CStr::from_ptr(text.cast()).to_bytes();
        while !rest.is_empty() {
            let end = rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
            let line = xmemdupz(rest.as_ptr().cast(), end);
            ga_append_via_ptr(arr, size_of::<*mut u8>())
                .cast::<*mut u8>()
                .write(line);
            rest = &rest[(end + usize::from(end < rest.len()))..];
        }
        field::<i32>(cookie, h.buf_line).write(0);
        field::<bool>(cookie, h.from_buffer).write(true);
    }
}

pub(super) unsafe fn cookie(e: *mut Exarg) -> *mut c_void {
    unsafe { reovim_cmd_getline_cookie((*e).ea_getline, (*e).cookie) }
}

pub(super) unsafe fn buffer_lines(cookie: *mut c_void) -> *mut GArray {
    unsafe { field(cookie, super::retired::cookie().lines) }
}

pub(super) unsafe fn start_buffer(cookie: *mut c_void, first: i32) {
    unsafe {
        let h = super::retired::cookie();
        field::<i32>(cookie, h.buf_line).write(0);
        field::<bool>(cookie, h.from_buffer).write(true);
        field::<i32>(cookie, h.line).write(first);
    }
}

pub(super) unsafe fn set_finished(cookie: *mut c_void, value: bool) {
    unsafe {
        field::<bool>(cookie, super::retired::cookie().finished).write(value);
    }
}
