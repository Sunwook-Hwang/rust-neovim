//! Resolve each diff anchor against the buffer and window that own its address.
use crate::{
    options::load, upcalls_l4_eval::reovim_upcall_l4e_get_address as reovim_get_address,
    value::ex_command::AddressRequest,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::arena::TabpageId;
use reovim_base::typed_refs::LiveBuffer;
use reovim_state::typed_refs::win;

pub(super) const MAX_ANCHORS: usize = 20;
pub(super) const ANCHOR: i32 = 0x20000;

pub(super) struct Anchors {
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
        let mut text = CStr::from_ptr(text.cast());
        let saved_win = reovim_base::live_state::current_window_ptr();
        let saved_buf = reovim_base::live_state::current_buffer_ptr();
        let mut win = saved_win;
        if !check_only {
            win = crate::value::window::host::windows_live_iter()
                .find(|w| w.read(win::BUFFER) == buf && w.read(win::DIFF) != 0)
                .map_or(ptr::null_mut(), |w| w.as_ptr());
            if win.is_null() && !text.is_empty() {
                (h.error)(0);
                return None;
            }
        }
        let line_count = LiveBuffer::from_raw(buf).map_or(0, LiveBuffer::line_count);
        let mut n = 0usize;
        while n < MAX_ANCHORS && !text.is_empty() {
            if text.to_bytes()[0] == b',' {
                return None;
            }
            reovim_base::live_state::set_current_buffer(
                reovim_base::typed_refs::LiveBuffer::from_raw(buf),
            );
            reovim_base::live_state::set_current_window(
                reovim_base::typed_refs::LiveWindow::from_raw(win),
            );
            let request = AddressRequest {
                command: None,
                domain: 0,
                skip: check_only,
                silent: true,
                to_other_file: false,
                count: 1,
            };
            let address = reovim_get_address(text, &request);
            reovim_base::live_state::set_current_buffer(
                reovim_base::typed_refs::LiveBuffer::from_raw(saved_buf),
            );
            reovim_base::live_state::set_current_window(
                reovim_base::typed_refs::LiveWindow::from_raw(saved_win),
            );
            let (line, len) = match address {
                Ok(address) => address,
                Err(error) => {
                    if let Some(error) = error {
                        crate::message::emsg_cstr(error);
                    }
                    return None;
                }
            };
            text = &text[len..];
            if !matches!(text.to_bytes().first(), None | Some(b',')) {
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
            if !text.is_empty() {
                text = &text[1..];
            }
            n += 1;
        }
        if !text.is_empty() {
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
    if reovim_base::diff_state::diff_flags() & ANCHOR != 0 {
        for tab in reovim_base::arena::TabpageId::all() {
            tab.update_diff(|diff| {
                if !local || diff.slot(cur_buf.raw()).is_some() {
                    diff.invalid.set(true);
                }
            });
        }
    }
    1
}
