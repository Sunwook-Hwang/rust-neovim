//! File and string source cookies, line continuations and nested Ex line getters.
use super::{StackEntry, exestack, reovim_allocation_host, reovim_array_host};
use crate::{
    allocation::reovim_xmemdupz,
    command::{
        lines::{Getter, LineHost, reovim_cmd_getline_cookie, reovim_cmd_getline_equal},
        ranges::Exarg,
    },
    garray::{
        GArray, reovim_ga_append_via_ptr, reovim_ga_concat_len, reovim_ga_init,
        reovim_ga_set_growsize,
    },
    options::{field, load},
    text::reovim_text_skipwhite_len,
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
    level: usize,
}
unsafe extern "C" {
    pub(super) static reovim_runtime_cookie: Layout;
    static reovim_ex_line_host: LineHost;
}
unsafe extern "C-unwind" {
    fn getsourceline(c: i32, cookie: *mut c_void, indent: i32, concat: bool) -> *mut u8;
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_source_breakpoint(cookie: *mut c_void) -> *mut i32 {
    unsafe { field(cookie, reovim_runtime_cookie.breakpoint) }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_source_dbg_tick(cookie: *mut c_void) -> *mut i32 {
    unsafe { field(cookie, reovim_runtime_cookie.tick) }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_source_level(cookie: *mut c_void) -> i32 {
    unsafe { load(cookie, reovim_runtime_cookie.level) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_get_sourced_lnum(getter: Option<Getter>, cookie: *mut c_void) -> i32 {
    unsafe {
        if getter.is_some_and(|g| core::ptr::fn_addr_eq(g, getsourceline as Getter)) {
            load(cookie, reovim_runtime_cookie.line)
        } else {
            (*exestack
                .data
                .cast::<StackEntry>()
                .add(exestack.len as usize - 1))
            .line
        }
    }
}
unsafe fn is_source(getter: *const c_void, cookie: *mut c_void) -> bool {
    unsafe {
        reovim_cmd_getline_equal(
            getter,
            cookie,
            getsourceline as *const c_void,
            &raw const reovim_ex_line_host,
        )
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_sourcing_a_script(e: *mut Exarg) -> i32 {
    unsafe { i32::from(is_source((*e).ea_getline, (*e).cookie)) }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_source_finished(
    getter: Option<Getter>,
    cookie: *mut c_void,
) -> bool {
    let func = getter.map_or(ptr::null(), |f| f as *const c_void);
    unsafe {
        is_source(func, cookie)
            && load(
                reovim_cmd_getline_cookie(func, cookie, &raw const reovim_ex_line_host),
                reovim_runtime_cookie.finished,
            )
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_concat_continued_line(
    arr: *mut GArray,
    initial: i32,
    p: *const u8,
    len: usize,
) -> bool {
    unsafe {
        let s = reovim_text_skipwhite_len(p, len);
        let bytes = core::slice::from_raw_parts(s, len - s.offset_from(p) as usize);
        if bytes.starts_with(b"\"\\ ") {
            return true;
        }
        let Some(rest) = bytes.strip_prefix(b"\\") else {
            return false;
        };
        let h = &raw const reovim_array_host;
        if (*arr).len > initial {
            reovim_ga_set_growsize(h, arr, (*arr).len.min(8000));
        }
        reovim_ga_concat_len(h, arr, rest.as_ptr(), rest.len());
        true
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_do_source_str_init(cookie: *mut c_void, text: *const u8) {
    unsafe {
        let h = &reovim_runtime_cookie;
        let arr = field::<GArray>(cookie, h.lines);
        let array = &raw const reovim_array_host;
        reovim_ga_init(array, arr, size_of::<*mut u8>() as i32, 100);
        let mut rest = CStr::from_ptr(text.cast()).to_bytes();
        while !rest.is_empty() {
            let end = rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
            let line =
                reovim_xmemdupz(rest.as_ptr().cast(), end, &raw const reovim_allocation_host);
            reovim_ga_append_via_ptr(array, arr, size_of::<*mut u8>())
                .cast::<*mut c_void>()
                .write(line);
            rest = &rest[(end + usize::from(end < rest.len()))..];
        }
        field::<i32>(cookie, h.buf_line).write(0);
        field::<bool>(cookie, h.from_buffer).write(true);
    }
}

pub(super) unsafe fn cookie(e: *mut Exarg) -> *mut c_void {
    unsafe {
        reovim_cmd_getline_cookie((*e).ea_getline, (*e).cookie, &raw const reovim_ex_line_host)
    }
}

pub(super) unsafe fn buffer_lines(cookie: *mut c_void) -> *mut GArray {
    unsafe { field(cookie, reovim_runtime_cookie.lines) }
}

pub(super) unsafe fn start_buffer(cookie: *mut c_void, first: i32) {
    unsafe {
        let h = &reovim_runtime_cookie;
        field::<i32>(cookie, h.buf_line).write(0);
        field::<bool>(cookie, h.from_buffer).write(true);
        field::<i32>(cookie, h.line).write(first);
    }
}

pub(super) unsafe fn set_finished(cookie: *mut c_void, value: bool) {
    unsafe {
        field::<bool>(cookie, reovim_runtime_cookie.finished).write(value);
    }
}
