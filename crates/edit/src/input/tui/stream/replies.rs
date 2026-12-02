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

unsafe fn response(data: &[u8]) {
    unsafe {
        send(
            c"nvim_ui_term_event",
            &mut [
                string(c"termresponse".as_ptr().cast(), 12),
                string(data.as_ptr(), data.len()),
            ],
        );
    }
}

pub(super) unsafe fn reovim_tinput_term_response(input: Input, key: &Key) {
    unsafe {
        let h = tinput_layout();
        let Some(text) = tk_mut(input).interpret_string(key) else {
            return;
        };
        let marker = match key.kind {
            6 => {
                // DCS, including the reply to the extended underline query.
                if text.starts_with(b"1$r4:3m") || text.starts_with(b"1$r0;4:3m") {
                    tui_enable_extended_underline(read(input, h.tui));
                }
                b'P'
            }
            7 => b']', // OSC
            8 => b'_', // APC
            _ => return,
        };
        let mut bytes = Vec::with_capacity(2 + text.len());
        bytes.extend_from_slice(&[0x1b, marker]);
        bytes.extend_from_slice(text);
        response(&bytes);
    }
}

fn argument(param: &CsiParam) -> Option<i32> {
    param.interpret(0).map(|(n, _)| n)
}

unsafe fn primary_device_attr(input: Input, params: &[CsiParam]) {
    unsafe {
        let h = tinput_layout();
        let callback = input
            .byte_add(h.primary_cb)
            .cast::<Option<Callback>>()
            .replace(None);
        if let Some(cb) = callback {
            cb(read(input, h.tui));
        }
        if params.is_empty() {
            return;
        }
        let mut bytes = Vec::from(&b"\x1b[?"[..]);
        for (i, param) in params.iter().enumerate() {
            let Some(n) = argument(param) else {
                return;
            };
            if i != 0 {
                bytes.push(b';');
            }
            write!(bytes, "{n}").unwrap();
        }
        bytes.push(b'c');
        response(&bytes);
    }
}

pub(super) unsafe fn reovim_tinput_modereport(input: Input, key: &Key) {
    unsafe {
        let h = tinput_layout();
        if let Some((_initial, mode, value)) = tk_mut(input).interpret_modereport(key) {
            tui_handle_term_mode(read(input, h.tui), mode, value);
        }
    }
}

pub(crate) unsafe fn handle_tui_bg_query_timeout(timer: Input) {
    unsafe { tui_query_bg_color(read(legacy::handle_data(timer), tinput_layout().tui)) }
}

pub(super) unsafe fn reovim_tinput_unknown_csi(input: Input, key: &Key) {
    unsafe {
        let h = tinput_layout();
        let Some((params, cmd)) = tk_mut(input).interpret_csi(key) else {
            return;
        };
        let initial = (cmd >> 8) as u8;
        match (cmd as u8, params.as_slice()) {
            (b'u', _) if initial == b'?' => write(input, h.key_encoding, 1i32),
            (b'c', _) if initial == b'?' => primary_device_attr(input, &params),
            (b't', [id, height, width, _, _]) if argument(id) == Some(48) => {
                if let (Some(height), Some(width)) = (argument(height), argument(width)) {
                    tui_set_size(read(input, h.tui), width, height);
                }
            }
            (b'n', [arg]) => {
                if let Some(status) = argument(arg) {
                    response(format!("\x1b[{status}n").as_bytes());
                }
            }
            (b'n', [id, theme]) if argument(id) == Some(997) && argument(theme).is_some() => {
                let timer = input.byte_add(h.bg_timer);
                if legacy::timer_due_in(timer) == 0 {
                    legacy::start_timer(timer, legacy::tui_bg_query_timeout, 100, 0);
                }
            }
            _ => {}
        }
    }
}
