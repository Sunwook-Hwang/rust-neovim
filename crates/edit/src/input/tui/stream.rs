//! Route raw terminal chunks through focus, bracketed paste, or libtermkey.
pub mod controller;
pub(crate) mod replies;
pub use super::termkey::terminfo::KeyStrings;
pub use controller::{tinput_destroy, tinput_start, tinput_stop};

use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
use crate::event::{
    loop_state::{read, write},
    rpc_channel,
};
use crate::runtime_rs::uv::timer::TimerId;
use core::{
    ffi::{CStr, c_void},
    marker::PhantomData,
    ptr, slice,
};

type Input = *mut c_void;

/// Typed descriptor for a `Copy` field inside `TermInput`.
#[derive(Clone, Copy)]
pub(super) struct InputField<T>(fn(&Layout) -> usize, PhantomData<T>);

pub(super) const PASTE: InputField<i8> = InputField(|h| h.paste, PhantomData);
pub(super) const TK: InputField<*mut TermKey> = InputField(|h| h.tk, PhantomData);
pub(super) const KEY_BUFFER_LEN: InputField<usize> = InputField(|h| h.key_buffer_len, PhantomData);
pub(super) const TUI: InputField<Input> = InputField(|h| h.tui, PhantomData);
pub(super) const KEY_ENCODING: InputField<i32> = InputField(|h| h.key_encoding, PhantomData);
pub(super) const TIMEOUT: InputField<bool> = InputField(|h| h.timeout, PhantomData);
pub(super) const TIMEOUTLEN: InputField<i64> = InputField(|h| h.timeoutlen, PhantomData);

/// Descriptor for an embedded sub-object inside `TermInput`.
#[derive(Clone, Copy)]
pub(super) struct InputSubPtr(fn(&Layout) -> usize);

pub(super) const KEY_BUFFER: InputSubPtr = InputSubPtr(|h| h.key_buffer);
/// The timers live from `tinput_init` to `tinput_destroy`.
pub(super) const BG_TIMER: InputField<Option<TimerId>> = InputField(|h| h.bg_timer, PhantomData);
pub(super) const TIMER: InputField<Option<TimerId>> = InputField(|h| h.timer, PhantomData);
pub(super) const STREAM: InputField<Option<crate::event::stream::StreamId>> =
    InputField(|h| h.stream, PhantomData);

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

    #[inline]
    pub(super) fn read<T: Copy>(self, field: InputField<T>) -> T {
        // SAFETY: `InputRef` carries a live `TermInput`, and `InputField<T>` can only be
        // constructed in this module for matching `Layout` field offsets and types.
        unsafe { read(self.0, (field.0)(tinput_layout())) }
    }

    #[inline]
    pub(super) fn write<T: Copy>(self, field: InputField<T>, value: T) {
        // SAFETY: `InputRef` carries a live `TermInput`, and `InputField<T>` can only be
        // constructed in this module for matching `Layout` field offsets and types.
        unsafe { write(self.0, (field.0)(tinput_layout()), value) }
    }

    #[inline]
    pub(super) fn sub_ptr(self, field: InputSubPtr) -> Input {
        // SAFETY: `InputRef` carries a live `TermInput`, and `InputSubPtr` names an embedded
        // sub-object within the `TermInput` allocation.
        unsafe { self.0.byte_add((field.0)(tinput_layout())) }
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
    timer: usize,
    loop_: usize,
    stream: usize,
}

use super::termkey::TermKey;

#[inline]
fn tk_mut(input: InputRef) -> &'static mut TermKey {
    let ptr = input.read(TK);
    // SAFETY: `InputRef` carries a live `TermInput` whose `tk` field points to its owned `TermKey`.
    unsafe { &mut *ptr }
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
    // SAFETY: `name` is a valid `&CStr` and `args` backs `array` for the call.
    unsafe {
        rpc_channel::reovim_rpc_channel_rpc_send_event(
            reovim_base::editor_globals::ui_client_channel_id(),
            name.as_ptr().cast(),
            array,
        );
    }
}

fn reovim_tinput_flush(input: InputRef) {
    let len = input.read(KEY_BUFFER_LEN);
    let keys = string(input.sub_ptr(KEY_BUFFER).cast(), len);
    let phase = input.read(PASTE);
    if phase != 0 {
        send(
            c"nvim_paste",
            &mut [keys, boolean(true), integer(phase.into())],
        );
        if input.read(PASTE) == 1 {
            input.write(PASTE, 2);
        }
    } else if len > 0 {
        send(c"nvim_input", &mut [keys]);
    }
    input.write(KEY_BUFFER_LEN, 0);
}

fn reovim_tinput_enqueue(input: InputRef, data: &[u8]) {
    let cap = tinput_layout().key_buffer_size;
    let size = data.len();
    let mut len = input.read(KEY_BUFFER_LEN);
    if len > cap.wrapping_sub(size) {
        reovim_tinput_flush(input);
        len = input.read(KEY_BUFFER_LEN);
    }
    let count = size.min(cap - len);
    if count > 0 {
        // SAFETY: `InputRef` carries a live `TermInput` with `cap` writable bytes at `key_buffer`,
        // and `len + count <= cap`.
        unsafe {
            ptr::copy_nonoverlapping(
                data.as_ptr(),
                input.sub_ptr(KEY_BUFFER).byte_add(len).cast(),
                count,
            );
        }
    }
    input.write(KEY_BUFFER_LEN, len + count);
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
    let phase = input.read(PASTE);
    if data.starts_with(START) {
        if phase != 0 {
            return PasteMarker::Literal;
        }
        reovim_tinput_flush(input);
        input.write(PASTE, 1);
    } else if data.starts_with(END) {
        if phase != 0 {
            input.write(PASTE, if phase == 2 { 3 } else { -1 });
            reovim_tinput_flush(input);
            input.write(PASTE, 0);
        }
    } else if START.starts_with(data) || END.starts_with(data) {
        return PasteMarker::Incomplete;
    } else {
        return PasteMarker::Literal;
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
            let in_paste = input.read(PASTE) != 0;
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
