//! Nested Ex line getters and loop storage retain callback reentry and ownership.
use crate::{
    allocation::{AllocationHost, reovim_xstrdup},
    completion::boundary::{BoundaryHost, reovim_getcmdline},
    garray::{ArrayHost, GArray, reovim_ga_append_via_ptr},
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
#[repr(C)]
pub struct StoredLine {
    pub line: *mut u8,
    pub number: i32,
}
#[repr(C)]
pub struct LineHost {
    pub array: *const ArrayHost,
    pub allocation: *const AllocationHost,
    pub command: *const BoundaryHost,
    pub stack: *mut GArray,
    pub stack_entry_size: usize,
    pub stack_line_offset: usize,
    pub key_typed: *mut bool,
    pub loop_getter: *const c_void,
}
unsafe fn source_line(h: &LineHost) -> *mut i32 {
    unsafe {
        (*h.stack)
            .data
            .add(((*h.stack).len - 1) as usize * h.stack_entry_size + h.stack_line_offset)
            .cast()
    }
}
/// # Safety
/// Getter identities and nested cookies follow Native get_loop_line contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_getline_cookie(
    mut getter: *const c_void,
    mut cookie: *mut c_void,
    host: *const LineHost,
) -> *mut c_void {
    unsafe {
        while getter == (*host).loop_getter {
            let c = cookie.cast::<Cookie>();
            getter = (*c).getter.map_or(ptr::null(), |f| f as *const c_void);
            cookie = (*c).cookie;
        }
        cookie
    }
}
/// # Safety
/// Getter identities and nested cookies follow Native get_loop_line contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_getline_equal(
    mut getter: *const c_void,
    mut cookie: *mut c_void,
    function: *const c_void,
    host: *const LineHost,
) -> bool {
    unsafe {
        while getter == (*host).loop_getter {
            let c = cookie.cast::<Cookie>();
            getter = (*c).getter.map_or(ptr::null(), |f| f as *const c_void);
            cookie = (*c).cookie;
        }
        getter == function
    }
}
/// # Safety
/// Array owns Native allocations; line is borrowed; execution stack remains live after allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_store_line(
    array: *mut GArray,
    line: *const u8,
    host: *const LineHost,
) {
    unsafe {
        let h = &*host;
        let p = reovim_ga_append_via_ptr(h.array, array, core::mem::size_of::<StoredLine>())
            .cast::<StoredLine>();
        (*p).line = reovim_xstrdup(line, h.allocation);
        (*p).number = *source_line(h);
    }
}
/// # Safety
/// Cookie and borrowed array stay valid across getline callbacks; returned strings are Native-owned.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_loop_line(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    concat: bool,
    host: *const LineHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let cp = cookie.cast::<Cookie>();
        if (*cp).current + 1 >= (*(*cp).lines).len {
            if (*cp).repeating != 0 {
                return ptr::null_mut();
            }
            let line = if let Some(getter) = (*cp).getter {
                getter(c, (*cp).cookie, indent, concat)
            } else {
                reovim_getcmdline(c, 0, indent, h.command)
            };
            if !line.is_null() {
                reovim_cmd_store_line((*cp).lines, line, host);
                (*cp).current += 1;
            }
            return line;
        }
        *h.key_typed = false;
        (*cp).current += 1;
        let p = (*(*cp).lines)
            .data
            .cast::<StoredLine>()
            .add((*cp).current as usize);
        *source_line(h) = (*p).number;
        reovim_xstrdup((*p).line, h.allocation)
    }
}

crate::foundations::layout!(
    reovim_ex_loop_cookie_layout,
    Cookie {
        lines,
        current,
        repeating,
        getter,
        cookie
    }
);

crate::foundations::layout!(reovim_ex_stored_line_layout, StoredLine { line, number });

crate::foundations::layout!(
    reovim_ex_lines_host_layout,
    LineHost {
        array,
        allocation,
        command,
        stack,
        stack_entry_size,
        stack_line_offset,
        key_typed,
        loop_getter
    }
);
