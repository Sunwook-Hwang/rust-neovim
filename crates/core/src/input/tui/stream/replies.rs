//! Interpret terminal replies and notify the editor through the UI channel.
use super::super::Key;
use super::*;
use std::io::Write;

#[repr(C)]
#[derive(Clone, Copy)]
struct Param {
    text: *const u8,
    len: usize,
}
type Callback = unsafe extern "C" fn(Input);

unsafe extern "C" {
    fn termkey_interpret_string(tk: Input, key: *const Key, value: *mut *const u8) -> i32;
    fn termkey_interpret_modereport(
        tk: Input,
        key: *const Key,
        initial: *mut i32,
        mode: *mut i32,
        value: *mut i32,
    ) -> i32;
    fn termkey_interpret_csi(
        tk: Input,
        key: *const Key,
        params: *mut Param,
        count: *mut usize,
        cmd: *mut u32,
    ) -> i32;
    fn termkey_interpret_csi_param(
        param: Param,
        out: *mut i32,
        subparams: *mut i32,
        subcount: *mut usize,
    ) -> i32;
    fn tui_enable_extended_underline(tui: Input);
    fn tui_handle_term_mode(tui: Input, mode: i32, value: i32);
    fn tui_set_size(tui: Input, width: i32, height: i32);
    fn tui_query_bg_color(tui: Input);
    fn uv_timer_get_due_in(timer: Input) -> u64;
    fn uv_timer_start(timer: Input, callback: Callback, timeout: u64, repeat: u64) -> i32;
    fn uv_handle_get_data(handle: Input) -> Input;
}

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

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tinput_term_response(input: Input, key: *const Key) {
    unsafe {
        let h = &reovim_tinput_layout;
        let mut value = ptr::null();
        if termkey_interpret_string(read(input, h.tk), key, &mut value) != 1 {
            return;
        }
        let text = CStr::from_ptr(value.cast()).to_bytes();
        let marker = match (*key).kind {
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

unsafe fn argument(param: Param) -> Option<i32> {
    let mut n = 0;
    (unsafe { termkey_interpret_csi_param(param, &mut n, ptr::null_mut(), ptr::null_mut()) } == 1)
        .then_some(n)
}

unsafe fn primary_device_attr(input: Input, params: &[Param]) {
    unsafe {
        let h = &reovim_tinput_layout;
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
        for (i, &param) in params.iter().enumerate() {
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

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tinput_modereport(input: Input, key: *const Key) {
    unsafe {
        let h = &reovim_tinput_layout;
        let (mut initial, mut mode, mut value) = (0, 0, 0);
        if termkey_interpret_modereport(read(input, h.tk), key, &mut initial, &mut mode, &mut value)
            == 1
        {
            tui_handle_term_mode(read(input, h.tui), mode, value);
        }
    }
}

unsafe extern "C" fn bg_query_timer_cb(timer: Input) {
    unsafe { tui_query_bg_color(read(uv_handle_get_data(timer), reovim_tinput_layout.tui)) }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tinput_unknown_csi(input: Input, key: *const Key) {
    unsafe {
        let h = &reovim_tinput_layout;
        let mut params = [Param {
            text: ptr::null(),
            len: 0,
        }; 16];
        let mut count = params.len();
        let mut cmd = 0;
        if termkey_interpret_csi(
            read(input, h.tk),
            key,
            params.as_mut_ptr(),
            &mut count,
            &mut cmd,
        ) != 1
        {
            return;
        }
        let params = &params[..count];
        let initial = (cmd >> 8) as u8;
        match (cmd as u8, params) {
            (b'u', _) if initial == b'?' => write(input, h.key_encoding, 1i32),
            (b'c', _) if initial == b'?' => primary_device_attr(input, params),
            (b't', [id, height, width, _, _]) if argument(*id) == Some(48) => {
                if let (Some(height), Some(width)) = (argument(*height), argument(*width)) {
                    tui_set_size(read(input, h.tui), width, height);
                }
            }
            (b'n', [arg]) => {
                if let Some(status) = argument(*arg) {
                    response(format!("\x1b[{status}n").as_bytes());
                }
            }
            (b'n', [id, theme]) if argument(*id) == Some(997) && argument(*theme).is_some() => {
                let timer = input.byte_add(h.bg_timer);
                if uv_timer_get_due_in(timer) == 0 {
                    uv_timer_start(timer, bg_query_timer_cb, 100, 0);
                }
            }
            _ => {}
        }
    }
}
