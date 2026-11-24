//! Route raw terminal chunks through focus, bracketed paste, or libtermkey.
pub(crate) mod controller;
mod replies;
pub(crate) use controller::{tinput_destroy, tinput_start, tinput_stop};

use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
use crate::event::rpc_channel::retired::reovim_rpc_channel_host;
use crate::event::{
    loop_state::{read, write},
    rpc_channel,
};
use core::{
    ffi::{CStr, c_void},
    ptr, slice,
};

type Input = *mut c_void;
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

unsafe extern "C" {
    fn termkey_get_buffer_size(tk: *mut c_void) -> usize;
    fn termkey_get_buffer_remaining(tk: *mut c_void) -> usize;
    fn termkey_set_buffer_size(tk: *mut c_void, size: usize) -> i32;
    fn termkey_push_bytes(tk: *mut c_void, data: *const u8, size: usize) -> usize;
}

#[inline]
unsafe fn tinput_layout() -> &'static Layout {
    unsafe { &*(&raw const crate::tui::retired::reovim_tinput_layout).cast::<Layout>() }
}

pub(crate) fn boolean(n: bool) -> ApiObject {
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
pub(crate) fn string(data: *const u8, size: usize) -> ApiObject {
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
pub(crate) unsafe fn send(name: &CStr, args: &mut [ApiObject]) {
    let array = ApiArray {
        size: args.len(),
        capacity: args.len(),
        items: args.as_mut_ptr(),
    };
    unsafe {
        rpc_channel::reovim_rpc_channel_rpc_send_event(
            *(&raw const crate::startup::globals_retired::ui_client_channel_id).cast::<u64>(),
            name.as_ptr().cast(),
            array,
            &raw const reovim_rpc_channel_host,
        );
    }
}

unsafe fn reovim_tinput_flush(input: Input) {
    unsafe {
        let h = tinput_layout();
        let len: usize = read(input, h.key_buffer_len);
        let keys = string(input.byte_add(h.key_buffer).cast(), len);
        let phase: i8 = read(input, h.paste);
        if phase != 0 {
            send(
                c"nvim_paste",
                &mut [keys, boolean(true), integer(phase.into())],
            );
            if read::<i8>(input, h.paste) == 1 {
                write(input, h.paste, 2i8);
            }
        } else if len > 0 {
            send(c"nvim_input", &mut [keys]);
        }
        write(input, h.key_buffer_len, 0usize);
    }
}

unsafe fn reovim_tinput_enqueue(input: Input, data: *const u8, size: usize) {
    unsafe {
        let h = tinput_layout();
        let mut len: usize = read(input, h.key_buffer_len);
        if len > h.key_buffer_size.wrapping_sub(size) {
            reovim_tinput_flush(input);
            len = read(input, h.key_buffer_len);
        }
        let count = size.min(h.key_buffer_size - len);
        if count > 0 {
            ptr::copy_nonoverlapping(data, input.byte_add(h.key_buffer + len).cast(), count);
        }
        write(input, h.key_buffer_len, len + count);
    }
}

unsafe fn focus(data: &[u8]) -> bool {
    let gained = match data {
        [0x1b, b'[', b'I', ..] => true,
        [0x1b, b'[', b'O', ..] => false,
        _ => return false,
    };
    unsafe { send(c"nvim_ui_set_focus", &mut [boolean(gained)]) };
    true
}

enum PasteMarker {
    Consumed,
    Incomplete,
    Literal,
}

unsafe fn bracketed_paste(input: Input, data: &[u8]) -> PasteMarker {
    const START: &[u8] = b"\x1b[200~";
    const END: &[u8] = b"\x1b[201~";
    unsafe {
        let h = tinput_layout();
        let phase: i8 = read(input, h.paste);
        if data.starts_with(START) {
            if phase != 0 {
                return PasteMarker::Literal;
            }
            reovim_tinput_flush(input);
            write(input, h.paste, 1i8);
        } else if data.starts_with(END) {
            if phase != 0 {
                write(input, h.paste, if phase == 2 { 3i8 } else { -1i8 });
                reovim_tinput_flush(input);
                write(input, h.paste, 0i8);
            }
        } else if START.starts_with(data) || END.starts_with(data) {
            return PasteMarker::Incomplete;
        } else {
            return PasteMarker::Literal;
        }
    }
    PasteMarker::Consumed
}

unsafe fn resize(tk: *mut c_void, size: usize) {
    if unsafe { termkey_set_buffer_size(tk, size) } == 0 {
        std::process::abort();
    }
}

unsafe fn reovim_tinput_raw(input: Input, force: bool, data: *const u8, size: usize) -> usize {
    unsafe {
        let h = tinput_layout();
        let mut offset = 0;
        loop {
            let bytes = if size == 0 {
                &[][..]
            } else {
                slice::from_raw_parts(data.add(offset), size - offset)
            };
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
                if read::<i8>(input, h.paste) != 0 {
                    reovim_tinput_enqueue(input, bytes.as_ptr(), count);
                    offset += count;
                } else {
                    let tk = read(input, h.tk);
                    let remaining = termkey_get_buffer_remaining(tk);
                    if count > remaining {
                        let old = termkey_get_buffer_size(tk);
                        resize(tk, (old + (count - remaining)).max(old * 2));
                    }
                    offset += termkey_push_bytes(tk, bytes.as_ptr(), count);
                    controller::getkeys(input, false);
                }
            }
            if offset == size {
                break;
            }
        }
        let tk = read(input, h.tk);
        let capacity = termkey_get_buffer_size(tk);
        if capacity > h.initial_buffer_size
            && capacity - termkey_get_buffer_remaining(tk) < h.initial_buffer_size
        {
            resize(tk, h.initial_buffer_size);
        }
        offset
    }
}
