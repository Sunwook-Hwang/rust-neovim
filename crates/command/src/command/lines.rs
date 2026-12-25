//! Nested Ex line getters and loop storage retain callback reentry and ownership.
use super::ex_docmd_retired::line_native as native;
use crate::{allocation::reovim_xmemdupz, completion::boundary::reovim_getcmdline};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
pub type Getter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8;
#[repr(C)]
pub struct Cookie {
    pub lines: *mut Vec<StoredLine>,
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
/// A line of a `:while` or `:for` loop, kept to run it again.
pub struct StoredLine {
    text: Box<CStr>,
    pub number: i32,
}
impl StoredLine {
    pub(super) fn new(text: &CStr, number: i32) -> Self {
        Self {
            text: text.into(),
            number,
        }
    }
    pub(super) fn text(&self) -> &CStr {
        &self.text
    }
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
/// The getter and the cookie under the loops that `getter` and `cookie` read through.
///
/// # Safety
/// `cookie` belongs to `getter`; the cookie of a loop is alive, and so are the ones inside it.
pub unsafe fn innermost_source(
    mut getter: *const c_void,
    mut cookie: *mut c_void,
) -> (*const c_void, *mut c_void) {
    let loop_getter = native::loop_getter();
    while getter == loop_getter {
        // SAFETY: The caller passes the live loop cookie that belongs to this getter.
        let inner = unsafe { &*cookie.cast::<Cookie>() };
        getter = inner.getter.map_or(ptr::null(), |f| f as *const c_void);
        cookie = inner.cookie;
    }
    (getter, cookie)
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
        if (*cp).current + 1 >= (*(*cp).lines).len() as i32 {
            if (*cp).repeating != 0 {
                return ptr::null_mut();
            }
            let line = if let Some(getter) = (*cp).getter {
                getter(c, (*cp).cookie, indent, concat)
            } else {
                reovim_getcmdline(c, 0, indent)
            };
            if !line.is_null() {
                (*(*cp).lines).push(StoredLine::new(CStr::from_ptr(line.cast()), *source_line()));
                (*cp).current += 1;
            }
            return line;
        }
        reovim_base::editor_globals::set_key_typed(false);
        (*cp).current += 1;
        let stored = &(&*(*cp).lines)[(*cp).current as usize];
        *source_line() = stored.number;
        let text = stored.text().to_bytes();
        reovim_xmemdupz(text.as_ptr().cast(), text.len()).cast()
    }
}
