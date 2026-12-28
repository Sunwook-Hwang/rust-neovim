//! Resolve each diff anchor against the buffer and window that own its address.
use crate::{
    upcalls_l4_eval::reovim_upcall_l4e_get_address as reovim_get_address,
    value::ex_command::AddressRequest,
};
use reovim_base::typed_refs::{LiveBuffer, buf, win};

pub(super) const MAX_ANCHORS: usize = 20;
pub(super) const ANCHOR: i32 = 0x20000;

pub(super) struct Anchors {
    pub(super) error: fn(i32),
}

pub(super) fn reovim_parse_diffanchors(
    check_only: bool,
    buf: LiveBuffer<'_>,
    mut anchors: Option<&mut [i32; MAX_ANCHORS]>,
    h: &Anchors,
) -> Option<usize> {
    let owned = match buf.read_cstr(buf::DIFFANCHORS) {
        Some(local) if !local.is_empty() => local.to_owned(),
        _ => reovim_base::option_values::DIFFANCHORS.read().to_owned(),
    };
    let mut text = owned.as_c_str();
    let saved_win = reovim_base::live_state::current_window();
    let saved_buf = reovim_base::live_state::current_buffer();
    let win = if check_only {
        saved_win
    } else {
        let found = crate::value::window::host::windows_live_iter()
            .find(|w| w.buffer().is_some_and(|b| b.raw() == buf.raw()) && w.read(win::DIFF) != 0);
        if found.is_none() && !text.is_empty() {
            (h.error)(0);
            return None;
        }
        found
    };
    let line_count = buf.line_count();
    let mut n = 0usize;
    while n < MAX_ANCHORS && !text.is_empty() {
        if text.to_bytes()[0] == b',' {
            return None;
        }
        reovim_base::live_state::set_current_buffer(Some(buf));
        reovim_base::live_state::set_current_window(win);
        let request = AddressRequest {
            command: None,
            domain: 0,
            skip: check_only,
            silent: true,
            to_other_file: false,
            count: 1,
        };
        let address = reovim_get_address(text, &request);
        reovim_base::live_state::set_current_buffer(saved_buf);
        reovim_base::live_state::set_current_window(saved_win);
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

pub(super) fn reovim_diffanchors_changed(local: bool, h: &Anchors) -> i32 {
    let Some(cur_buf) = crate::value::window::host::curbuf_live() else {
        return 0;
    };
    if reovim_parse_diffanchors(true, cur_buf, None, h).is_none() {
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
