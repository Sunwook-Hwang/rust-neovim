//! Own the terminal read stream, libtermkey decoder, and its escape timeout.
use super::super::{Key, reovim_tui_key_bytes, reovim_tui_mouse_bytes};
use super::*;
use crate::event::{loop_state, multiqueue::Event, rstream as rs, rstream_host, runtime};
use crate::runtime_rs::uv::legacy;
use crate::startup::main_retired::os_exit;
use core::sync::atomic::{AtomicI32, Ordering};

use super::super::termkey::{
    CANON_DELBS, FLAG_KEEPC0, FLAG_NOSTART, FLAG_UTF8, TermKey, terminfo::TerminfoHook,
};

/// # Safety
/// `input`, `loop_`, and `ti` point to valid Neovim TUI structures per `tinput_init`.
pub unsafe extern "C" fn tinput_init(input: Input, loop_: Input, ti: Input) {
    unsafe {
        let h = tinput_layout();
        let stdin_fd = 0;
        let timeout = *h.ttimeout_opt != 0;
        let timeoutlen = *h.ttm_opt;
        write(input, h.loop_, loop_);
        write(input, h.paste, 0i8);
        write(input, h.in_fd, stdin_fd);
        write(input, h.timeout, timeout);
        write(input, h.timeoutlen, timeoutlen);
        rs::reovim_event_rstream_rstream_init_fd(loop_, input.byte_add(h.stream), stdin_fd);
        let mut tk = Box::new(TermKey::new_abstract(
            ti,
            FLAG_UTF8 | FLAG_NOSTART | FLAG_KEEPC0,
        ));
        tk.set_buffer_size(h.initial_buffer_size);
        let hook: Option<TerminfoHook> = read(input, h.hook);
        tk.hook_terminfo_getstr(hook, input);
        tk.start();
        let canon = tk.get_canonflags();
        tk.set_canonflags(canon | CANON_DELBS);
        write(input, h.tk, Box::into_raw(tk));
        for offset in [h.timer, h.bg_timer] {
            let timer = input.byte_add(offset);
            legacy::init_timer(legacy::raw_loop(loop_), timer);
            legacy::set_handle_data(timer, input);
        }
    }
}

pub unsafe extern "C" fn tinput_destroy(input: Input) {
    unsafe {
        let h = tinput_layout();
        legacy::close_handle(input.byte_add(h.timer), None);
        legacy::close_handle(input.byte_add(h.bg_timer), None);
        rs::reovim_event_rstream_rstream_may_close(input.byte_add(h.stream));
        let tk: *mut TermKey = read(input, h.tk);
        if !tk.is_null() {
            drop(Box::from_raw(tk));
            write(input, h.tk, ptr::null_mut::<TermKey>());
        }
        write(input, h.loop_, ptr::null_mut::<c_void>());
    }
}

pub unsafe extern "C" fn tinput_start(input: Input) {
    unsafe {
        rs::reovim_event_rstream_rstream_start(
            input.byte_add(tinput_layout().stream),
            Some(read_cb),
            input,
        );
    }
}

pub unsafe extern "C" fn tinput_stop(input: Input) {
    unsafe {
        let h = tinput_layout();
        rs::reovim_event_rstream_rstream_stop(input.byte_add(h.stream));
        legacy::stop_timer(input.byte_add(h.timer));
        legacy::stop_timer(input.byte_add(h.bg_timer));
    }
}

unsafe extern "C" fn done_event(_: *mut Input) {
    unsafe { os_exit(1) }
}

fn arm_timeout(input: InputRef, ms: u64) {
    // SAFETY: `InputRef` carries a live `TermInput` with an initialized libuv `timer`.
    unsafe {
        let timer = input.as_ptr().byte_add(tinput_layout().timer);
        legacy::stop_timer(timer);
        legacy::start_timer(timer, legacy::tui_input_timeout, ms, 0);
    }
}

fn getkey(tk: &mut TermKey, key: &mut Key, force: bool) -> i32 {
    if force {
        tk.getkey_force(key)
    } else {
        tk.getkey(key)
    }
}

pub(super) fn getkeys(input: InputRef, mut force: bool) {
    let h = tinput_layout();
    let mut key = Key {
        kind: 0,
        code: 0,
        modifiers: 0,
        event: 0,
        utf8: [0; 7],
    };
    loop {
        match getkey(tk_mut(input), &mut key, force) {
            1 => {}
            3 => {
                // SAFETY: `InputRef` carries a live `TermInput` with `timeout` and `timeoutlen` fields.
                let (timeout, ms) = unsafe {
                    (
                        read::<bool>(input.as_ptr(), h.timeout),
                        read::<i64>(input.as_ptr(), h.timeoutlen),
                    )
                };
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
                let len = reovim_tui_key_bytes(tk_mut(input), &mut key, modified, &mut buf);
                reovim_tinput_enqueue(input, &buf[..len]);
            }
            3 => {
                let (ev, button, row, col) = tk_mut(input)
                    .interpret_mouse(&key)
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

/// # Safety
/// `timer` must point to a live libuv timer whose data pointer is a valid `TermInput *`.
pub(crate) unsafe fn handle_tui_input_timeout(timer: Input) {
    // SAFETY: Caller supplies a live libuv timer attached to a valid `TermInput`.
    unsafe {
        let input = InputRef::from_raw(legacy::handle_data(timer));
        let stream = input.as_ptr().byte_add(tinput_layout().stream);
        let size = rs::reovim_event_rstream_rstream_available(stream);
        if size != 0 {
            let data =
                slice::from_raw_parts(read::<*const u8>(stream, rstream_host::READ_POS), size);
            let used = reovim_tinput_raw(input, true, data);
            rs::reovim_event_rstream_rstream_consume(stream, used);
        }
        getkeys(input, true);
        reovim_tinput_flush(input);
    }
}

unsafe extern "C" fn read_cb(
    _: Input,
    buf: *const u8,
    count: usize,
    input: Input,
    eof: bool,
) -> usize {
    // SAFETY: libuv read callback provides `count` readable bytes at `buf` and a live `TermInput`.
    unsafe {
        let input_ref = InputRef::from_raw(input);
        let data = if count == 0 {
            &[][..]
        } else {
            slice::from_raw_parts(buf, count)
        };
        let consumed = reovim_tinput_raw(input_ref, false, data);
        reovim_tinput_flush(input_ref);
        if eof {
            loop_state::reovim_event_loop_loop_schedule_fast(
                crate::startup::globals_retired::main_loop.get().cast(),
                Event {
                    handler: Some(done_event),
                    argv: [ptr::null_mut(); 10],
                },
            );
        } else if consumed < count {
            let h = tinput_layout();
            let ms = if read::<bool>(input, h.timeout) {
                read::<i64>(input, h.timeoutlen).max(0)
            } else {
                0
            };
            arm_timeout(input_ref, u64::from(ms as u32));
        }
        consumed
    }
}
