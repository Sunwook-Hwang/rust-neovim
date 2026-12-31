//! Route raw terminal chunks through focus, bracketed paste, or libtermkey.
mod controller;
mod replies;
pub use super::termkey::terminfo::KeyStrings;

use super::termkey::TermKey;
use crate::event::{packer::Item, stream::StreamId};
use crate::runtime_rs::uv::timer::TimerId;
use core::{
    cell::{Cell, RefCell},
    ffi::CStr,
};
use std::rc::Rc;

const KEY_BUFFER_SIZE: usize = 0x1000;
const INITIAL_BUFFER_SIZE: usize = 256;

/// The input of the terminal: its stream, the decoder of its bytes and the keys that wait to be sent.
/// The TUI has one handle, the callbacks of the stream and of the timers have others. A callback calls
/// back into the TUI, which changes the input again, so nothing here stays borrowed during a call out.
#[derive(Clone, Default)]
pub struct TermInput(Rc<State>);

#[derive(Default)]
struct State {
    /// 0 outside of a bracketed paste, 1 for its first chunk, 2 for the others, 3 for the last one
    /// and -1 for a paste of one chunk.
    paste: Cell<i8>,
    key_encoding: Cell<i32>,
    timeout: Cell<bool>,
    timeoutlen: Cell<i64>,
    /// `None` before `init` and after `close`.
    decoder: RefCell<Option<TermKey>>,
    bg_timer: Cell<Option<TimerId>>,
    timer: Cell<Option<TimerId>>,
    stream: Cell<Option<StreamId>>,
    /// Never longer than [`KEY_BUFFER_SIZE`].
    keys: RefCell<Vec<u8>>,
    /// Called once, at the next answer to a request for the primary device attributes.
    on_primary_attributes: Cell<Option<fn()>>,
}

impl TermInput {
    /// 'ttimeout'
    pub fn set_timeout(&self, on: bool) {
        self.0.timeout.set(on);
    }

    /// 'ttimeoutlen'
    pub fn set_timeoutlen(&self, ms: i64) {
        self.0.timeoutlen.set(ms);
    }

    /// 1 when the terminal tells keys in kitty's form, 2 for xterm's modifyOtherKeys, 0 for neither.
    pub fn key_encoding(&self) -> i32 {
        self.0.key_encoding.get()
    }

    pub fn set_key_encoding(&self, encoding: i32) {
        self.0.key_encoding.set(encoding);
    }

    /// What to call when the terminal tells its primary device attributes: it has answered all that
    /// was asked before then.
    pub fn on_primary_attributes(&self, call: fn()) {
        self.0.on_primary_attributes.set(Some(call));
    }

    /// Whether the terminal closed its end of the input.
    pub fn did_eof(&self) -> bool {
        self.0.stream.get().is_some_and(StreamId::is_at_end)
    }

    /// `None` when the decoder is gone: a reply can stop the TUI in the middle of a chunk.
    fn decode<R>(&self, f: impl FnOnce(&mut TermKey) -> R) -> Option<R> {
        self.0.decoder.borrow_mut().as_mut().map(f)
    }
}

/// Sends the notification `name` to the server.
pub fn send(name: &CStr, args: &[Item<'_>]) {
    crate::event::rpc_channel::notify(
        reovim_base::editor_globals::ui_client_channel_id(),
        name,
        args,
    );
}

fn reovim_tinput_flush(input: &TermInput) {
    let state = &*input.0;
    let mut keys = state.keys.take();
    let phase = state.paste.get();
    if phase != 0 {
        send(
            c"nvim_paste",
            &[
                Item::Text(&keys),
                Item::Boolean(true),
                Item::Integer(phase.into()),
            ],
        );
        if state.paste.get() == 1 {
            state.paste.set(2);
        }
    } else if !keys.is_empty() {
        reovim_base::clipboard_screens::before_key_send();
        send(c"nvim_input", &[Item::Text(&keys)]);
    }
    keys.clear();
    state.keys.replace(keys);
}

fn reovim_tinput_enqueue(input: &TermInput, data: &[u8]) {
    let keys = &input.0.keys;
    // One read can give more than the buffer takes, for a paste.
    for part in data.chunks(KEY_BUFFER_SIZE) {
        if keys.borrow().len() + part.len() > KEY_BUFFER_SIZE {
            reovim_tinput_flush(input);
        }
        keys.borrow_mut().extend_from_slice(part);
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
    if gained {
        reovim_base::clipboard_screens::focus_gained();
    }
    send(c"nvim_ui_set_focus", &[Item::Boolean(gained)]);
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PasteMarker {
    Consumed,
    Incomplete,
    Literal,
}

fn bracketed_paste(input: &TermInput, data: &[u8]) -> PasteMarker {
    const START: &[u8] = b"\x1b[200~";
    const END: &[u8] = b"\x1b[201~";
    let phase = input.0.paste.get();
    if data.starts_with(START) {
        if phase != 0 {
            return PasteMarker::Literal;
        }
        reovim_tinput_flush(input);
        input.0.paste.set(1);
    } else if data.starts_with(END) {
        if phase != 0 {
            input.0.paste.set(if phase == 2 { 3 } else { -1 });
            reovim_tinput_flush(input);
            input.0.paste.set(0);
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

fn reovim_tinput_raw(input: &TermInput, force: bool, data: &[u8]) -> usize {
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
            let in_paste = input.0.paste.get() != 0;
            if in_paste {
                reovim_tinput_enqueue(input, &bytes[..count]);
                offset += count;
            } else {
                let pushed = input.decode(|tk| {
                    let remaining = tk.get_buffer_remaining();
                    if count > remaining {
                        let old = tk.get_buffer_size();
                        resize(tk, (old + (count - remaining)).max(old * 2));
                    }
                    tk.push_bytes(&bytes[..count])
                });
                let Some(pushed) = pushed else {
                    return size;
                };
                offset += pushed;
                controller::getkeys(input, false);
            }
        }
        if offset == size {
            break;
        }
    }
    input.decode(|tk| {
        let capacity = tk.get_buffer_size();
        if capacity > INITIAL_BUFFER_SIZE
            && capacity - tk.get_buffer_remaining() < INITIAL_BUFFER_SIZE
        {
            resize(tk, INITIAL_BUFFER_SIZE);
        }
    });
    offset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_focus_event_parses_csi_in_and_out() {
        assert_eq!(detect_focus_event(b"\x1b[Irest"), Some(true));
        assert_eq!(detect_focus_event(b"\x1b[O"), Some(false));
        assert_eq!(detect_focus_event(b"\x1b[200~"), None);
        assert_eq!(detect_focus_event(b""), None);
    }

    #[test]
    fn keys_wait_until_the_buffer_is_full() {
        let input = TermInput::default();
        reovim_tinput_enqueue(&input, b"abc");
        reovim_tinput_enqueue(&input, &[]);
        reovim_tinput_enqueue(&input, &[b'x'; KEY_BUFFER_SIZE - 3]);
        assert_eq!(input.0.keys.borrow().len(), KEY_BUFFER_SIZE);
        assert!(input.0.keys.borrow().starts_with(b"abcx"));
        assert_eq!(input.decode(|_| ()), None);
    }
}
