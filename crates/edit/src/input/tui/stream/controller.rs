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
        rs::reovim_event_rstream_rstream_init_fd(
            loop_,
            input.byte_add(h.stream),
            stdin_fd,
            rstream_host::native_host(),
        );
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
        rs::reovim_event_rstream_rstream_may_close(
            input.byte_add(h.stream),
            rstream_host::native_host(),
        );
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
            rstream_host::native_host(),
        );
    }
}

pub unsafe extern "C" fn tinput_stop(input: Input) {
    unsafe {
        let h = tinput_layout();
        rs::reovim_event_rstream_rstream_stop(
            input.byte_add(h.stream),
            rstream_host::native_host(),
        );
        legacy::stop_timer(input.byte_add(h.timer));
        legacy::stop_timer(input.byte_add(h.bg_timer));
    }
}

unsafe extern "C" fn done_event(_: *mut Input) {
    unsafe { os_exit(1) }
}

unsafe fn arm_timeout(input: Input, ms: u64) {
    unsafe {
        let timer = input.byte_add(tinput_layout().timer);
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

pub(super) unsafe fn getkeys(input: Input, mut force: bool) {
    unsafe {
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
                    let ms: i64 = read(input, h.timeoutlen);
                    if read::<bool>(input, h.timeout) && ms >= 0 {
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
                    reovim_tinput_enqueue(input, buf.as_ptr(), len);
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
                        buf.as_mut_ptr(),
                    );
                    LAST_BUTTON.store(last, Ordering::Relaxed);
                    if len != 0 {
                        reovim_tinput_enqueue(input, buf.as_ptr(), len);
                    }
                }
                5 => replies::reovim_tinput_modereport(input, &key),
                6..=8 => replies::reovim_tinput_term_response(input, &key),
                -1 => replies::reovim_tinput_unknown_csi(input, &key),
                _ => {}
            }
        }
    }
}

pub(crate) unsafe fn handle_tui_input_timeout(timer: Input) {
    unsafe {
        let input: Input = legacy::handle_data(timer);
        let stream = input.byte_add(tinput_layout().stream);
        let host = rstream_host::native_host();
        let size = rs::reovim_event_rstream_rstream_available(stream, host);
        if size != 0 {
            let used = reovim_tinput_raw(input, true, read(stream, rstream_host::READ_POS), size);
            rs::reovim_event_rstream_rstream_consume(stream, used, host);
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
    unsafe {
        let consumed = reovim_tinput_raw(input, false, buf, count);
        reovim_tinput_flush(input);
        if eof {
            loop_state::reovim_event_loop_loop_schedule_fast(
                (&raw mut crate::startup::globals_retired::main_loop).cast(),
                Event {
                    handler: Some(done_event),
                    argv: [ptr::null_mut(); 10],
                },
                runtime::native_host(),
            );
        } else if consumed < count {
            let h = tinput_layout();
            let ms = if read::<bool>(input, h.timeout) {
                read::<i64>(input, h.timeoutlen).max(0)
            } else {
                0
            };
            arm_timeout(input, u64::from(ms as u32));
        }
        consumed
    }
}
