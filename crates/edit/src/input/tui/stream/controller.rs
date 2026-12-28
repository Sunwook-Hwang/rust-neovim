//! Own the terminal read stream, libtermkey decoder, and its escape timeout.
use super::super::{
    Key, reovim_tui_key_bytes, reovim_tui_mouse_bytes,
    termkey::{CANON_DELBS, FLAG_KEEPC0, FLAG_NOSTART, FLAG_UTF8},
};
use super::*;
use crate::event::{loop_state, stream};
use crate::runtime_rs::uv::timer::{timer_close, timer_new, timer_start, timer_stop};
use crate::startup::main_retired::os_exit;
use core::sync::atomic::{AtomicI32, Ordering};

impl TermInput {
    /// `tinput_init()`; only the first call does something. `keys` are the texts of the terminal's keys.
    pub fn init(&self, keys: &KeyStrings<'_>) {
        let state = &*self.0;
        if state.decoder.borrow().is_some() {
            return;
        }
        state.paste.set(0);
        self.set_timeout(reovim_base::option_values::TTIMEOUT.get());
        self.set_timeoutlen(reovim_base::option_values::TTIMEOUTLEN.get());
        let mut tk = TermKey::new_abstract(FLAG_UTF8 | FLAG_NOSTART | FLAG_KEEPC0);
        tk.set_buffer_size(INITIAL_BUFFER_SIZE);
        tk.start(keys);
        let canon = tk.get_canonflags();
        tk.set_canonflags(canon | CANON_DELBS);
        state.decoder.replace(Some(tk));
        state.stream.set(StreamId::from_fd(0).ok());
        state.timer.set(timer_new().ok());
        state.bg_timer.set(timer_new().ok());
    }

    /// `tinput_destroy()`
    pub fn close(&self) {
        let state = &*self.0;
        for timer in [state.timer.take(), state.bg_timer.take()]
            .into_iter()
            .flatten()
        {
            timer_close(timer);
        }
        stream::may_close(state.stream.get());
        state.decoder.take();
    }

    /// `tinput_start()`
    pub fn start(&self) {
        if let Some(stream) = self.0.stream.get() {
            let input = self.clone();
            stream.start(Some(Rc::new(move |bytes: &[u8], eof| {
                read_cb(&input, bytes, eof)
            })));
        }
    }

    /// `tinput_stop()`
    pub fn stop(&self) {
        let state = &*self.0;
        if let Some(stream) = state.stream.get() {
            stream.stop();
        }
        for timer in [state.timer.get(), state.bg_timer.get()]
            .into_iter()
            .flatten()
        {
            let _ = timer_stop(timer);
        }
    }
}

fn arm_timeout(input: &TermInput, ms: u64) {
    if let Some(timer) = input.0.timer.get() {
        let input = input.clone();
        let _ = timer_start(timer, ms, 0, move || handle_tui_input_timeout(&input));
    }
}

fn getkey(tk: &mut TermKey, key: &mut Key, force: bool) -> i32 {
    if force {
        tk.getkey_force(key)
    } else {
        tk.getkey(key)
    }
}

pub(super) fn getkeys(input: &TermInput, mut force: bool) {
    let mut key = Key {
        kind: 0,
        code: 0,
        modifiers: 0,
        event: 0,
        utf8: [0; 7],
    };
    loop {
        match input.decode(|tk| getkey(tk, &mut key, force)) {
            Some(1) => {}
            Some(3) => {
                let (timeout, ms) = (input.0.timeout.get(), input.0.timeoutlen.get());
                if timeout && ms >= 0 {
                    arm_timeout(input, ms as u64);
                    return;
                }
                force = true;
                continue;
            }
            _ => return,
        }
        if !matches!(key.event, 1 | 2) {
            continue;
        }
        let mut buf = [0u8; 64];
        match key.kind {
            0..=2 => {
                let modified = key.kind != 0 || key.modifiers & (1 | 2 | 4 | 8 | 32) != 0;
                let len = input
                    .decode(|tk| reovim_tui_key_bytes(tk, &mut key, modified, &mut buf))
                    .unwrap_or(0);
                reovim_tinput_enqueue(input, &buf[..len]);
            }
            3 => {
                let (ev, button, row, col) = input
                    .decode(|tk| tk.interpret_mouse(&key))
                    .flatten()
                    .map_or((0, 0, 0, 0), |m| (m.event as i32, m.button, m.row, m.col));
                // libtermkey can omit the button on a drag or release.
                static LAST_BUTTON: AtomicI32 = AtomicI32::new(0);
                let mut last = LAST_BUTTON.load(Ordering::Relaxed);
                let len = reovim_tui_mouse_bytes(
                    key.modifiers,
                    ev,
                    button,
                    row,
                    col,
                    &mut last,
                    &mut buf,
                );
                LAST_BUTTON.store(last, Ordering::Relaxed);
                if len != 0 {
                    reovim_tinput_enqueue(input, &buf[..len]);
                }
            }
            5 => replies::reovim_tinput_modereport(input, &key),
            6..=8 => replies::reovim_tinput_term_response(input, &key),
            -1 => replies::reovim_tinput_unknown_csi(input, &key),
            _ => {}
        }
    }
}

fn handle_tui_input_timeout(input: &TermInput) {
    if let Some(stream) = input.0.stream.get() {
        stream.consume_unread(|data| reovim_tinput_raw(input, true, data));
    }
    getkeys(input, true);
    reovim_tinput_flush(input);
}

fn read_cb(input: &TermInput, data: &[u8], eof: bool) -> usize {
    let consumed = reovim_tinput_raw(input, false, data);
    reovim_tinput_flush(input);
    if eof {
        loop_state::schedule_fast(|| os_exit(1));
    } else if consumed < data.len() {
        let ms = if input.0.timeout.get() {
            input.0.timeoutlen.get().max(0)
        } else {
            0
        };
        arm_timeout(input, u64::from(ms as u32));
    }
    consumed
}
