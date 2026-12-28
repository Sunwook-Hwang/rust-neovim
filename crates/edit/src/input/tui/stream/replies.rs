//! Interpret terminal replies and notify the editor through the UI channel.
use super::super::{Key, termkey::csi::CsiParam};
use super::*;
use crate::runtime_rs::uv::timer::{timer_due_in, timer_start};
use crate::upcalls_l6_grid::{
    reovim_upcall_l6g_tui_enable_extended_underline as tui_enable_extended_underline,
    reovim_upcall_l6g_tui_handle_term_mode as tui_handle_term_mode,
    reovim_upcall_l6g_tui_query_bg_color as tui_query_bg_color,
    reovim_upcall_l6g_tui_set_size as tui_set_size,
};
use std::io::Write;

fn response(data: &[u8]) {
    send(
        c"nvim_ui_term_event",
        &[Item::Text(b"termresponse"), Item::Text(data)],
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

pub(super) fn reovim_tinput_term_response(input: &TermInput, key: &Key) {
    let Some(marker) = term_response_marker(key.kind) else {
        return;
    };
    let bytes = input.decode(|tk| {
        tk.interpret_string(key)
            .map(|text| [&[0x1b, marker], text].concat())
    });
    let Some(bytes) = bytes.flatten() else {
        return;
    };
    let text = &bytes[2..];
    if key.kind == 6 && (text.starts_with(b"1$r4:3m") || text.starts_with(b"1$r0;4:3m")) {
        tui_enable_extended_underline();
    }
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

pub(super) fn reovim_tinput_modereport(input: &TermInput, key: &Key) {
    let report = input.decode(|tk| tk.interpret_modereport(key)).flatten();
    if let Some((_initial, mode, value)) = report {
        tui_handle_term_mode(mode, value);
    }
}

/// What a control sequence that is no key tells.
enum Reply {
    KeyEncoding,
    /// The answer as text, `None` for one without parameters or with one that is no number.
    PrimaryAttributes(Option<Vec<u8>>),
    Size {
        width: i32,
        height: i32,
    },
    Status(i32),
    ColorScheme,
}

fn reply(params: &[CsiParam], command: u32) -> Option<Reply> {
    let initial = (command >> 8) as u8;
    match (command as u8, params) {
        (b'u', _) if initial == b'?' => Some(Reply::KeyEncoding),
        (b'c', _) if initial == b'?' => {
            Some(Reply::PrimaryAttributes(format_primary_da_response(params)))
        }
        (b't', [id, height, width, _, _]) if argument(id) == Some(48) => Some(Reply::Size {
            width: argument(width)?,
            height: argument(height)?,
        }),
        (b'n', [status]) => argument(status).map(Reply::Status),
        (b'n', [id, theme]) if argument(id) == Some(997) && argument(theme).is_some() => {
            Some(Reply::ColorScheme)
        }
        _ => None,
    }
}

pub(super) fn reovim_tinput_unknown_csi(input: &TermInput, key: &Key) {
    let state = &*input.0;
    let reply = input.decode(|tk| {
        tk.interpret_csi(key)
            .and_then(|(params, command)| reply(params.as_slice(), command))
    });
    match reply.flatten() {
        Some(Reply::KeyEncoding) => state.key_encoding.set(1),
        Some(Reply::PrimaryAttributes(text)) => {
            if let Some(call) = state.on_primary_attributes.take() {
                call();
            }
            if let Some(text) = text {
                response(&text);
            }
        }
        Some(Reply::Size { width, height }) => tui_set_size(width, height),
        Some(Reply::Status(status)) => response(format!("\x1b[{status}n").as_bytes()),
        Some(Reply::ColorScheme) => {
            if let Some(timer) = state.bg_timer.get()
                && timer_due_in(timer) == 0
            {
                let _ = timer_start(timer, 100, 0, || tui_query_bg_color());
            }
        }
        None => {}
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
