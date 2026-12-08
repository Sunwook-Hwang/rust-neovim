//! Interpret terminal replies and notify the editor through the UI channel.
use super::super::{Key, termkey::csi::CsiParam};
use super::*;
use crate::runtime_rs::uv::legacy;
use crate::upcalls_l6_grid::{
    reovim_upcall_l6g_tui_enable_extended_underline as tui_enable_extended_underline,
    reovim_upcall_l6g_tui_handle_term_mode as tui_handle_term_mode,
    reovim_upcall_l6g_tui_query_bg_color as tui_query_bg_color,
    reovim_upcall_l6g_tui_set_size as tui_set_size,
};
use std::io::Write;

type Callback = unsafe extern "C" fn(Input);

fn response(data: &[u8]) {
    send(
        c"nvim_ui_term_event",
        &mut [
            string(c"termresponse".as_ptr().cast(), 12),
            string(data.as_ptr(), data.len()),
        ],
    );
}

fn term_response_marker(kind: i32) -> Option<u8> {
    match kind {
        6 => Some(b'P'), // DCS
        7 => Some(b']'), // OSC
        8 => Some(b'_'), // APC
        _ => None,
    }
}

pub(super) fn reovim_tinput_term_response(input: InputRef, key: &Key) {
    let h = tinput_layout();
    let Some(text) = tk_mut(input).interpret_string(key) else {
        return;
    };
    let Some(marker) = term_response_marker(key.kind) else {
        return;
    };
    if key.kind == 6 && (text.starts_with(b"1$r4:3m") || text.starts_with(b"1$r0;4:3m")) {
        // SAFETY: `InputRef` carries a live `TermInput` whose `tui` field points to a live `TUIData`.
        unsafe { tui_enable_extended_underline(read(input.as_ptr(), h.tui)) };
    }
    let mut bytes = Vec::with_capacity(2 + text.len());
    bytes.extend_from_slice(&[0x1b, marker]);
    bytes.extend_from_slice(text);
    response(&bytes);
}

fn argument(param: &CsiParam) -> Option<i32> {
    param.interpret(0).map(|(n, _)| n)
}

fn format_primary_da_response(params: &[CsiParam]) -> Option<Vec<u8>> {
    if params.is_empty() {
        return None;
    }
    let mut bytes = Vec::from(&b"\x1b[?"[..]);
    for (i, param) in params.iter().enumerate() {
        let n = argument(param)?;
        if i != 0 {
            bytes.push(b';');
        }
        write!(bytes, "{n}").unwrap();
    }
    bytes.push(b'c');
    Some(bytes)
}

fn primary_device_attr(input: InputRef, params: &[CsiParam]) {
    let h = tinput_layout();
    // SAFETY: `InputRef` carries a live `TermInput` with valid `primary_cb` and `tui` fields.
    unsafe {
        let callback = input
            .as_ptr()
            .byte_add(h.primary_cb)
            .cast::<Option<Callback>>()
            .replace(None);
        if let Some(cb) = callback {
            cb(read(input.as_ptr(), h.tui));
        }
    }
    if let Some(bytes) = format_primary_da_response(params) {
        response(&bytes);
    }
}

pub(super) fn reovim_tinput_modereport(input: InputRef, key: &Key) {
    let h = tinput_layout();
    if let Some((_initial, mode, value)) = tk_mut(input).interpret_modereport(key) {
        // SAFETY: `InputRef` carries a live `TermInput` with a valid `tui` field.
        unsafe { tui_handle_term_mode(read(input.as_ptr(), h.tui), mode, value) };
    }
}

/// # Safety
/// `timer` must point to a live libuv timer whose data pointer is a valid `TermInput *`.
pub(crate) unsafe fn handle_tui_bg_query_timeout(timer: Input) {
    // SAFETY: Caller supplies a live libuv timer attached to a valid `TermInput`.
    unsafe { tui_query_bg_color(read(legacy::handle_data(timer), tinput_layout().tui)) }
}

pub(super) fn reovim_tinput_unknown_csi(input: InputRef, key: &Key) {
    let h = tinput_layout();
    let Some((params, cmd)) = tk_mut(input).interpret_csi(key) else {
        return;
    };
    let initial = (cmd >> 8) as u8;
    match (cmd as u8, params.as_slice()) {
        (b'u', _) if initial == b'?' => {
            // SAFETY: `InputRef` carries a live `TermInput` with a valid `key_encoding` field.
            unsafe { write(input.as_ptr(), h.key_encoding, 1i32) };
        }
        (b'c', _) if initial == b'?' => primary_device_attr(input, &params),
        (b't', [id, height, width, _, _]) if argument(id) == Some(48) => {
            if let (Some(height), Some(width)) = (argument(height), argument(width)) {
                // SAFETY: `InputRef` carries a live `TermInput` with a valid `tui` field.
                unsafe { tui_set_size(read(input.as_ptr(), h.tui), width, height) };
            }
        }
        (b'n', [arg]) => {
            if let Some(status) = argument(arg) {
                response(format!("\x1b[{status}n").as_bytes());
            }
        }
        (b'n', [id, theme]) if argument(id) == Some(997) && argument(theme).is_some() => {
            // SAFETY: `InputRef` carries a live `TermInput` with an initialized `bg_timer`.
            unsafe {
                let timer = input.as_ptr().byte_add(h.bg_timer);
                if legacy::timer_due_in(timer) == 0 {
                    legacy::start_timer(timer, legacy::tui_bg_query_timeout, 100, 0);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::term_response_marker;

    #[test]
    fn term_response_marker_maps_dcs_osc_apc() {
        assert_eq!(term_response_marker(6), Some(b'P'));
        assert_eq!(term_response_marker(7), Some(b']'));
        assert_eq!(term_response_marker(8), Some(b'_'));
        assert_eq!(term_response_marker(0), None);
    }
}
