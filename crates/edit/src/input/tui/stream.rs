//! Route raw terminal chunks through focus, bracketed paste, or libtermkey.
pub mod controller;
pub(crate) mod replies;
pub use controller::{tinput_destroy, tinput_start, tinput_stop};

use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
use crate::event::{
    loop_state::{read, write},
    rpc_channel,
};
use core::{
    ffi::{CStr, c_void},
    ptr, slice,
};

type Input = *mut c_void;

/// Validated live `TermInput *` handle constructed at the TUI FFI boundary.
#[derive(Clone, Copy)]
pub(crate) struct InputRef(Input);

impl InputRef {
    /// # Safety
    /// `ptr` must point to a live Neovim `TermInput` for the duration of the call.
    #[inline]
    pub(crate) unsafe fn from_raw(ptr: Input) -> Self {
        Self(ptr)
    }

    #[inline]
    pub(crate) fn as_ptr(self) -> Input {
        self.0
    }
}

#[repr(C)]
struct Layout {
    paste: usize,
    tk: usize,
    key_buffer: usize,
    key_buffer_len: usize,
    key_buffer_size: usize,
    initial_buffer_size: usize,
    tui: usize,
    primary_cb: usize,
    key_encoding: usize,
    bg_timer: usize,
    in_fd: usize,
    timeout: usize,
    timeoutlen: usize,
    hook: usize,
    timer: usize,
    loop_: usize,
    stream: usize,
    ttimeout_opt: *const i32,
    ttm_opt: *const i64,
}

use super::termkey::TermKey;

#[inline]
fn tk_mut(input: InputRef) -> &'static mut TermKey {
    // SAFETY: `InputRef` carries a live `TermInput` whose `tk` field points to its owned `TermKey`.
    unsafe {
        let ptr: *mut TermKey = read(input.as_ptr(), tinput_layout().tk);
        &mut *ptr
    }
}

#[inline]
fn tinput_layout() -> &'static Layout {
    // SAFETY: `reovim_upcall_l6g_tui_tinput_layout` returns a pointer to the static `Layout`.
    unsafe { &*crate::upcalls_l6_grid::reovim_upcall_l6g_tui_tinput_layout().cast::<Layout>() }
}

pub fn boolean(n: bool) -> ApiObject {
    ApiObject {
        kind: 1,
        data: ApiData { boolean: n },
    }
}
fn integer(n: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData { integer: n },
    }
}
pub fn string(data: *const u8, size: usize) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData {
            string: ApiString {
                data: data.cast_mut(),
                size,
            },
        },
    }
}
pub fn send(name: &CStr, args: &mut [ApiObject]) {
    let array = ApiArray {
        size: args.len(),
        capacity: args.len(),
        items: args.as_mut_ptr(),
    };
    // SAFETY: `name` is a valid `&CStr`, `args` backs `array` for the call, and `ui_client_channel_id` is live.
    unsafe {
        rpc_channel::reovim_rpc_channel_rpc_send_event(
            *crate::startup::globals_retired::ui_client_channel_id
                .get()
                .cast_const()
                .cast::<u64>(),
            name.as_ptr().cast(),
            array,
        );
    }
}

fn reovim_tinput_flush(input: InputRef) {
    let h = tinput_layout();
    // SAFETY: `InputRef` carries a live `TermInput` with valid `key_buffer`, `key_buffer_len`, and `paste`.
    unsafe {
        let len: usize = read(input.as_ptr(), h.key_buffer_len);
        let keys = string(input.as_ptr().byte_add(h.key_buffer).cast(), len);
        let phase: i8 = read(input.as_ptr(), h.paste);
        if phase != 0 {
            send(
                c"nvim_paste",
                &mut [keys, boolean(true), integer(phase.into())],
            );
            if read::<i8>(input.as_ptr(), h.paste) == 1 {
                write(input.as_ptr(), h.paste, 2i8);
            }
        } else if len > 0 {
            send(c"nvim_input", &mut [keys]);
        }
        write(input.as_ptr(), h.key_buffer_len, 0usize);
    }
}

fn reovim_tinput_enqueue(input: InputRef, data: &[u8]) {
    let h = tinput_layout();
    let size = data.len();
    // SAFETY: `InputRef` carries a live `TermInput` with `key_buffer_size` bytes at `key_buffer`.
    unsafe {
        let mut len: usize = read(input.as_ptr(), h.key_buffer_len);
        if len > h.key_buffer_size.wrapping_sub(size) {
            reovim_tinput_flush(input);
            len = read(input.as_ptr(), h.key_buffer_len);
        }
        let count = size.min(h.key_buffer_size - len);
        if count > 0 {
            ptr::copy_nonoverlapping(
                data.as_ptr(),
                input.as_ptr().byte_add(h.key_buffer + len).cast(),
                count,
            );
        }
        write(input.as_ptr(), h.key_buffer_len, len + count);
    }
}

fn detect_focus_event(data: &[u8]) -> Option<bool> {
    match data {
        [0x1b, b'[', b'I', ..] => Some(true),
        [0x1b, b'[', b'O', ..] => Some(false),
        _ => None,
    }
}

fn focus(data: &[u8]) -> bool {
    let Some(gained) = detect_focus_event(data) else {
        return false;
    };
    send(c"nvim_ui_set_focus", &mut [boolean(gained)]);
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PasteMarker {
    Consumed,
    Incomplete,
    Literal,
}

fn bracketed_paste(input: InputRef, data: &[u8]) -> PasteMarker {
    const START: &[u8] = b"\x1b[200~";
    const END: &[u8] = b"\x1b[201~";
    let h = tinput_layout();
    // SAFETY: `InputRef` carries a live `TermInput` with a valid `paste` field.
    unsafe {
        let phase: i8 = read(input.as_ptr(), h.paste);
        if data.starts_with(START) {
            if phase != 0 {
                return PasteMarker::Literal;
            }
            reovim_tinput_flush(input);
            write(input.as_ptr(), h.paste, 1i8);
        } else if data.starts_with(END) {
            if phase != 0 {
                write(input.as_ptr(), h.paste, if phase == 2 { 3i8 } else { -1i8 });
                reovim_tinput_flush(input);
                write(input.as_ptr(), h.paste, 0i8);
            }
        } else if START.starts_with(data) || END.starts_with(data) {
            return PasteMarker::Incomplete;
        } else {
            return PasteMarker::Literal;
        }
    }
    PasteMarker::Consumed
}

fn resize(tk: &mut TermKey, size: usize) {
    if !tk.set_buffer_size(size) {
        std::process::abort();
    }
}

fn reovim_tinput_raw(input: InputRef, force: bool, data: &[u8]) -> usize {
    let h = tinput_layout();
    let size = data.len();
    let mut offset = 0;
    loop {
        let bytes = &data[offset..];
        let mut marker = 0;
        if !force {
            if focus(bytes) {
                marker = 3;
            } else {
                match bracketed_paste(input, bytes) {
                    PasteMarker::Incomplete => return offset,
                    PasteMarker::Consumed => marker = 6,
                    PasteMarker::Literal => {}
                }
            }
        }
        if marker > 0 {
            offset += marker;
        } else {
            // Leave the next escape byte at the start of the next iteration.
            let count = bytes
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, b)| **b == 0x1b)
                .map_or(bytes.len(), |(i, _)| i);
            // SAFETY: `InputRef` carries a live `TermInput` with a valid `paste` field.
            let in_paste = unsafe { read::<i8>(input.as_ptr(), h.paste) != 0 };
            if in_paste {
                reovim_tinput_enqueue(input, &bytes[..count]);
                offset += count;
            } else {
                let tk = tk_mut(input);
                let remaining = tk.get_buffer_remaining();
                if count > remaining {
                    let old = tk.get_buffer_size();
                    resize(tk, (old + (count - remaining)).max(old * 2));
                }
                offset += tk.push_bytes(&bytes[..count]);
                controller::getkeys(input, false);
            }
        }
        if offset == size {
            break;
        }
    }
    let tk = tk_mut(input);
    let capacity = tk.get_buffer_size();
    if capacity > h.initial_buffer_size
        && capacity - tk.get_buffer_remaining() < h.initial_buffer_size
    {
        resize(tk, h.initial_buffer_size);
    }
    offset
}

#[cfg(test)]
mod tests {
    use super::detect_focus_event;

    #[test]
    fn detect_focus_event_parses_csi_in_and_out() {
        assert_eq!(detect_focus_event(b"\x1b[Irest"), Some(true));
        assert_eq!(detect_focus_event(b"\x1b[O"), Some(false));
        assert_eq!(detect_focus_event(b"\x1b[200~"), None);
        assert_eq!(detect_focus_event(b""), None);
    }
}
