//! Resolve each diff anchor against the buffer and window that own its address.
use super::DiffTabs;
use crate::{options::load, upcalls_l4_eval::reovim_upcall_l4e_get_address as reovim_get_address};
use core::{ffi::c_void, ptr};
use reovim_base::typed_refs::LiveBuffer;
use reovim_state::typed_refs::win;

pub(super) const MAX_ANCHORS: usize = 20;
pub(super) const ANCHOR: i32 = 0x20000;

pub(super) struct Anchors {
    pub tabs: &'static DiffTabs,
    pub(super) local: usize,
    pub(super) global: *const *mut u8,
    pub(super) error: fn(i32),
}

pub(super) fn reovim_parse_diffanchors(
    check_only: bool,
    buf: *mut c_void,
    mut anchors: Option<&mut [i32; MAX_ANCHORS]>,
    h: &Anchors,
) -> Option<usize> {
    // SAFETY: Caller passes a live `buf` pointer and valid `h` descriptor on the main thread.
    unsafe {
        let mut text = load::<*mut u8>(buf, h.local);
        if *text == 0 {
            text = *h.global;
        }
        let saved_win = *crate::value::window::host::current_win();
        let saved_buf = *crate::value::window::host::current_buf();
        let mut win = saved_win;
        if !check_only {
            win = crate::value::window::host::windows_live_iter()
                .find(|w| w.read(win::BUFFER) == buf && w.read(win::DIFF) != 0)
                .map_or(ptr::null_mut(), |w| w.as_ptr());
            if win.is_null() && *text != 0 {
                (h.error)(0);
                return None;
            }
        }
        let line_count = LiveBuffer::from_raw(buf).map_or(0, LiveBuffer::line_count);
        let mut n = 0usize;
        while n < MAX_ANCHORS && *text != 0 {
            if *text == b',' {
                return None;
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
                return None;
            }
            if !check_only
                && (line == i32::MAX || line <= 0 || i64::from(line) > i64::from(line_count) + 1)
            {
                (h.error)(1);
                return None;
            }
            if let Some(out) = anchors.as_deref_mut() {
                out[n] = line;
            }
            if *text == b',' {
                text = text.add(1);
            }
            n += 1;
        }
        if *text != 0 {
            (h.error)(2);
            return None;
        }
        Some(n)
    }
}

pub(super) fn reovim_diffanchors_changed(local: bool, h: &Anchors) -> i32 {
    let Some(cur_buf) = crate::value::window::host::curbuf_live() else {
        return 0;
    };
    if reovim_parse_diffanchors(true, cur_buf.as_ptr(), None, h).is_none() {
        return 0;
    }
    if super::retired::diff_flags() & ANCHOR != 0 {
        let mut tab = crate::value::window::host::firsttab_live_mut();
        while let Some(mut t) = tab {
            if !local || h.tabs.slot(t.as_ref(), cur_buf.as_ptr()).is_some() {
                t.write(h.tabs.invalid_field(), 1);
            }
            tab = t.into_next();
        }
    }
    1
}
