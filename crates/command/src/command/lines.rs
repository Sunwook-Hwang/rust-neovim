//! Nested Ex line getters and loop storage retain callback reentry and ownership.
use super::ex_docmd_retired::line_native as native;
use crate::{
    allocation::reovim_xstrdup,
    completion::boundary::reovim_getcmdline,
    garray::{GArray, reovim_ga_append_via_ptr},
};
use core::{ffi::c_void, ptr};
pub type Getter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8;
#[repr(C)]
pub struct Cookie {
    pub lines: *mut GArray,
    pub current: i32,
    pub repeating: i32,
    pub getter: Option<Getter>,
    pub cookie: *mut c_void,
}

impl Default for Cookie {
    fn default() -> Self {
        Self {
            lines: ptr::null_mut(),
            current: 0,
            repeating: 0,
            getter: None,
            cookie: ptr::null_mut(),
        }
    }
}
#[repr(C)]
pub struct StoredLine {
    pub line: *mut u8,
    pub number: i32,
}
fn source_line() -> *mut i32 {
    // SAFETY: Main-thread execution stack has an active entry.
    unsafe {
        let stack = native::stack();
        (*stack)
            .data
            .add(((*stack).len - 1) as usize * native::STACK_ENTRY_SIZE + native::STACK_LINE_OFFSET)
            .cast()
    }
}
/// # Safety
/// Getter identities and nested cookies follow Native get_loop_line contracts.
pub unsafe extern "C" fn reovim_cmd_getline_cookie(
    mut getter: *const c_void,
    mut cookie: *mut c_void,
) -> *mut c_void {
    unsafe {
        while getter == native::loop_getter() {
            let c = cookie.cast::<Cookie>();
            getter = (*c).getter.map_or(ptr::null(), |f| f as *const c_void);
            cookie = (*c).cookie;
        }
        cookie
    }
}
/// # Safety
/// Getter identities and nested cookies follow Native get_loop_line contracts.
pub unsafe extern "C" fn reovim_cmd_getline_equal(
    mut getter: *const c_void,
    mut cookie: *mut c_void,
    function: *const c_void,
) -> bool {
    unsafe {
        while getter == native::loop_getter() {
            let c = cookie.cast::<Cookie>();
            getter = (*c).getter.map_or(ptr::null(), |f| f as *const c_void);
            cookie = (*c).cookie;
        }
        getter == function
    }
}
/// # Safety
/// Array owns Native allocations; line is borrowed; execution stack remains live after allocation.
pub unsafe extern "C" fn reovim_cmd_store_line(array: *mut GArray, line: *const u8) {
    unsafe {
        let p = reovim_ga_append_via_ptr(array, core::mem::size_of::<StoredLine>())
            .cast::<StoredLine>();
        (*p).line = reovim_xstrdup(line);
        (*p).number = *source_line();
    }
}
/// # Safety
/// Cookie and borrowed array stay valid across getline callbacks; returned strings are Native-owned.
pub unsafe extern "C-unwind" fn reovim_cmd_loop_line(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    concat: bool,
) -> *mut u8 {
    unsafe {
        let cp = cookie.cast::<Cookie>();
        if (*cp).current + 1 >= (*(*cp).lines).len {
            if (*cp).repeating != 0 {
                return ptr::null_mut();
            }
            let line = if let Some(getter) = (*cp).getter {
                getter(c, (*cp).cookie, indent, concat)
            } else {
                reovim_getcmdline(c, 0, indent)
            };
            if !line.is_null() {
                reovim_cmd_store_line((*cp).lines, line);
                (*cp).current += 1;
            }
            return line;
        }
        reovim_base::editor_globals::set_key_typed(false);
        (*cp).current += 1;
        let p = (*(*cp).lines)
            .data
            .cast::<StoredLine>()
            .add((*cp).current as usize);
        *source_line() = (*p).number;
        reovim_xstrdup((*p).line)
    }
}
