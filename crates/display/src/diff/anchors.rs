//! Resolve each diff anchor against the buffer and window that own its address.
use super::DiffTabs;
use crate::{
    options::{field, load},
    upcalls_l4_eval::reovim_upcall_l4e_get_address as reovim_get_address,
};
use core::{ffi::c_void, ptr};

pub(super) const MAX_ANCHORS: usize = 20;
pub(super) const ANCHOR: i32 = 0x20000;

#[repr(C)]
pub(super) struct Anchors {
    pub tabs: *const DiffTabs,
    pub(super) local: usize,
    pub(super) global: *const *mut u8,
    pub(super) error: fn(i32),
}

pub(super) unsafe fn reovim_parse_diffanchors(
    check_only: bool,
    buf: *mut c_void,
    anchors: *mut i32,
    count: *mut i32,
    h: &Anchors,
) -> i32 {
    // SAFETY: Caller passes a live `buf`, valid `h`, and writable `anchors`/`count` when non-null.
    unsafe {
        let mut text = load::<*mut u8>(buf, h.local);
        if *text == 0 {
            text = *h.global;
        }
        let saved_win = *crate::value::window::host::current_win();
        let saved_buf = *crate::value::window::host::current_buf();
        let mut win = saved_win;
        if !check_only {
            win = *crate::value::window::host::first_win();
            while !win.is_null()
                && (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    != buf
                    || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::DIFF)
                        == 0)
            {
                win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            if win.is_null() && *text != 0 {
                (h.error)(0);
                return 0;
            }
        }
        let mut n = 0;
        while n < MAX_ANCHORS && *text != 0 {
            if *text == b',' {
                return 0;
            }
            *crate::value::window::host::current_buf() = buf;
            *crate::value::window::host::current_win() = win;
            let mut error = ptr::null();
            let line = reovim_get_address(
                ptr::null_mut(),
                &mut text,
                0,
                check_only,
                true,
                0,
                1,
                &mut error,
            );
            *crate::value::window::host::current_buf() = saved_buf;
            *crate::value::window::host::current_win() = saved_win;
            if !error.is_null() {
                crate::message::emsg(error);
            }
            if text.is_null() || !matches!(*text, 0 | b',') {
                return 0;
            }
            if !check_only
                && (line == i32::MAX
                    || line <= 0
                    || i64::from(line)
                        > i64::from(
                            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                                .read(reovim_state::typed_refs::buf::LINES),
                        ) + 1)
            {
                (h.error)(1);
                return 0;
            }
            if !anchors.is_null() {
                *anchors.add(n) = line;
            }
            if *text == b',' {
                text = text.add(1);
            }
            n += 1;
        }
        if *text != 0 {
            (h.error)(2);
            return 0;
        }
        if !count.is_null() {
            *count = n as i32;
        }
        1
    }
}

pub(super) fn reovim_diffanchors_changed(local: bool, h: &Anchors) -> i32 {
    // SAFETY: `h` holds initialized host offsets/globals and main-thread tabpage list is live.
    unsafe {
        let tabs = &*h.tabs;
        let result = reovim_parse_diffanchors(
            true,
            *crate::value::window::host::current_buf(),
            ptr::null_mut(),
            ptr::null_mut(),
            h,
        );
        if result != 0 && super::retired::diff_flags() & ANCHOR != 0 {
            let mut tab = *crate::value::window::host::first_tab();
            while !tab.is_null() {
                if !local
                    || tabs
                        .slot(tab, *crate::value::window::host::current_buf())
                        .is_some()
                {
                    *field::<i32>(tab, tabs.invalid) = 1;
                }
                tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                    .read(reovim_state::typed_refs::tab::NEXT)
                    .cast();
            }
        }
        result
    }
}
