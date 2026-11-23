//! Own the terminal read stream, libtermkey decoder, and its escape timeout.
use super::super::{Key, reovim_tui_key_bytes, reovim_tui_mouse_bytes};
use super::*;
use crate::event::{loop_state, multiqueue::Event, rstream as rs, rstream_host, runtime};
use core::sync::atomic::{AtomicI32, Ordering};

type Hook = unsafe extern "C" fn(*const u8, *const u8, Input) -> *const u8;
unsafe extern "C" {
    fn termkey_new_abstract(ti: Input, flags: i32) -> Input;
    fn termkey_hook_terminfo_getstr(tk: Input, hook: Option<Hook>, data: Input);
    fn termkey_start(tk: Input) -> i32;
    fn termkey_get_canonflags(tk: Input) -> i32;
    fn termkey_set_canonflags(tk: Input, flags: i32);
    fn termkey_destroy(tk: Input);
    fn termkey_getkey(tk: Input, key: *mut Key) -> i32;
    fn termkey_getkey_force(tk: Input, key: *mut Key) -> i32;
    fn termkey_interpret_mouse(
        tk: Input,
        key: *const Key,
        event: *mut i32,
        button: *mut i32,
        row: *mut i32,
        col: *mut i32,
    ) -> i32;
    fn os_exit(status: i32) -> !;
}

/// # Safety
/// `input`, `loop_`, and `ti` point to valid Neovim TUI structures per `tinput_init`.
#[unsafe(export_name = "tinput_init")]
pub unsafe extern "C" fn tinput_init(input: Input, loop_: Input, ti: Input) {
    unsafe {
        let h = &reovim_tinput_layout;
        let uv = runtime::native_host();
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
        let tk = termkey_new_abstract(ti, 8 | 256 | 512); // UTF8 | NOSTART | KEEPC0
        write(input, h.tk, tk);
        termkey_set_buffer_size(tk, h.initial_buffer_size);
        termkey_hook_terminfo_getstr(tk, read(input, h.hook), input);
        termkey_start(tk);
        termkey_set_canonflags(tk, termkey_get_canonflags(tk) | 2); // DELBS
        for offset in [h.timer, h.bg_timer] {
            let timer = input.byte_add(offset);
            (uv.timer_init)(loop_.byte_add(uv.loop_uv), timer);
            write(timer, uv.handle_data, input);
        }
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn tinput_destroy(input: Input) {
    unsafe {
        let h = &reovim_tinput_layout;
        let uv = runtime::native_host();
        (uv.close)(input.byte_add(h.timer), None);
        (uv.close)(input.byte_add(h.bg_timer), None);
        rs::reovim_event_rstream_rstream_may_close(
            input.byte_add(h.stream),
            rstream_host::native_host(),
        );
        termkey_destroy(read(input, h.tk));
        write(input, h.loop_, ptr::null_mut::<c_void>());
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn tinput_start(input: Input) {
    unsafe {
        rs::reovim_event_rstream_rstream_start(
            input.byte_add(reovim_tinput_layout.stream),
            Some(read_cb),
            input,
            rstream_host::native_host(),
        );
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn tinput_stop(input: Input) {
    unsafe {
        let h = &reovim_tinput_layout;
        let uv = runtime::native_host();
        rs::reovim_event_rstream_rstream_stop(
            input.byte_add(h.stream),
            rstream_host::native_host(),
        );
        (uv.timer_stop)(input.byte_add(h.timer));
        (uv.timer_stop)(input.byte_add(h.bg_timer));
    }
}

unsafe extern "C" fn done_event(_: *mut Input) {
    unsafe { os_exit(1) }
}

unsafe fn arm_timeout(input: Input, ms: u64) {
    unsafe {
        let uv = runtime::native_host();
        let timer = input.byte_add(reovim_tinput_layout.timer);
        (uv.timer_stop)(timer);
        (uv.timer_start)(timer, timer_cb, ms, 0);
    }
}

unsafe fn getkey(tk: Input, key: *mut Key, force: bool) -> i32 {
    unsafe {
        if force {
            termkey_getkey_force(tk, key)
        } else {
            termkey_getkey(tk, key)
        }
    }
}

pub(super) unsafe fn getkeys(input: Input, mut force: bool) {
    unsafe {
        let h = &reovim_tinput_layout;
        let tk = read(input, h.tk);
        let mut key = core::mem::MaybeUninit::<Key>::zeroed();
        let key = key.as_mut_ptr();
        loop {
            match getkey(tk, key, force) {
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
            if !matches!((*key).event, 1 | 2) {
                continue;
            }
            let mut buf = [0u8; 64];
            match (*key).kind {
                0..=2 => {
                    let modified = (*key).kind != 0 || (*key).modifiers & (1 | 2 | 4 | 8 | 32) != 0;
                    let len = reovim_tui_key_bytes(tk, key, modified, &mut buf);
                    reovim_tinput_enqueue(input, buf.as_ptr(), len);
                }
                3 => {
                    let (mut ev, mut button, mut row, mut col) = (0, 0, 0, 0);
                    termkey_interpret_mouse(tk, key, &mut ev, &mut button, &mut row, &mut col);
                    // libtermkey can omit the button on a drag or release.
                    static LAST_BUTTON: AtomicI32 = AtomicI32::new(0);
                    let mut last = LAST_BUTTON.load(Ordering::Relaxed);
                    let len = reovim_tui_mouse_bytes(
                        (*key).modifiers,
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
                5 => replies::reovim_tinput_modereport(input, key),
                6..=8 => replies::reovim_tinput_term_response(input, key),
                -1 => replies::reovim_tinput_unknown_csi(input, key),
                _ => {}
            }
        }
    }
}

unsafe extern "C" fn timer_cb(timer: Input) {
    unsafe {
        let input: Input = read(timer, runtime::native_host().handle_data);
        let stream = input.byte_add(reovim_tinput_layout.stream);
        let host = rstream_host::native_host();
        let size = rs::reovim_event_rstream_rstream_available(stream, host);
        if size != 0 {
            let used = reovim_tinput_raw(input, true, read(stream, host.read_pos), size);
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
                reovim_rpc_channel_host.main_loop,
                Event {
                    handler: Some(done_event),
                    argv: [ptr::null_mut(); 10],
                },
                runtime::native_host(),
            );
        } else if consumed < count {
            let h = &reovim_tinput_layout;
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
