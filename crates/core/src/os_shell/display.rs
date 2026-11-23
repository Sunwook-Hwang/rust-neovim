//! Dispatch of external-command output to messages, including throttle pulses and its saved tail.
use crate::{
    allocation::{self, xfree, xmemdupz},
    decoration::ApiString,
    event::{
        multiqueue::{self, Event, Queue},
        proc_host, runtime, stream_host,
    },
    message::{self, Host},
    os_time::reovim_os_hrtime,
    ui,
};
use core::{ffi::c_void, ptr};

const STDOUT_FILENO: i32 = 1;
const STDERR_FILENO: i32 = 2;
const HLF_SE: i32 = 72;
const HLF_SO: i32 = 73;
const UI_MESSAGES: i32 = 4;

unsafe extern "C" {
    static reovim_message_core_host: Host;
    static utf8len_tab_zero: [u8; 256];
}

unsafe fn utfc_ptr2len_len(p: *const u8, size: i32) -> i32 {
    unsafe {
        if size < 1 || *p == 0 {
            return 0;
        }
        if *p < 0x80 && (size == 1 || *p.add(1) < 0x80) {
            return 1;
        }
        let h = &reovim_message_core_host;
        crate::grapheme::reovim_cluster_len(p, size, true, h.breaks, *h.arabic != 0 && *h.bidi == 0)
    }
}
const THRESHOLD: usize = 10 * 1024;
const CHUNK: usize = THRESHOLD / 2;
static mut STARTED: u64 = 0;
static mut RECEIVED: usize = 0;
static mut VISIT: usize = 0;
static mut SAVED: [u8; CHUNK] = [0; CHUNK];
static mut SAVED_LEN: usize = 0;

pub(super) unsafe extern "C" fn reovim_out_data_decide_throttle(size: usize) -> bool {
    unsafe {
        if size == 0 {
            let prev = VISIT != 0;
            STARTED = 0;
            RECEIVED = 0;
            VISIT = 0;
            return prev;
        }
        RECEIVED = RECEIVED.wrapping_add(size);
        if RECEIVED < THRESHOLD || (STARTED == 0 && RECEIVED < size.wrapping_add(1000)) {
            return false;
        }
        if VISIT == 0 {
            STARTED = reovim_os_hrtime();
        } else {
            let since = reovim_os_hrtime().wrapping_sub(STARTED);
            if since < (VISIT as u64).wrapping_mul(100_000_000) {
                return true;
            }
            if since > 3_000_000_000 {
                RECEIVED = 0;
                VISIT = 0;
                return false;
            }
        }
        VISIT = VISIT.wrapping_add(1);
        let mut pulse = *b"   \0";
        let tick = VISIT % 4;
        pulse[..tick].fill(b'.');
        let h = &reovim_message_core_host;
        if VISIT == 1 {
            message::reovim_msg_puts(c"...\n".as_ptr().cast(), h);
        }
        message::reovim_msg_putchar(13, h);
        message::reovim_msg_puts(pulse.as_ptr(), h);
        message::reovim_msg_putchar(13, h);
        ui::reovim_ui_flush(h.ui);
        true
    }
}
pub(super) unsafe extern "C" fn reovim_out_data_ring(data: *const u8, size: usize) {
    unsafe {
        let saved = (&raw mut SAVED).cast::<u8>();
        if data.is_null() {
            if size == 0 {
                SAVED_LEN = 0;
            } else {
                debug_assert_eq!(size, usize::MAX);
                reovim_out_data_append_to_screen(saved, &raw mut SAVED_LEN, STDOUT_FILENO, true);
            }
        } else if size >= CHUNK {
            ptr::copy_nonoverlapping(data.add(size - CHUNK), saved, CHUNK);
            SAVED_LEN = CHUNK;
        } else if size != 0 {
            let keep = SAVED_LEN.min(CHUNK - size);
            ptr::copy(saved.add(SAVED_LEN - keep), saved, keep);
            ptr::copy_nonoverlapping(data, saved.add(keep), size);
            SAVED_LEN = keep + size;
        }
    }
}
unsafe extern "C" fn reovim_out_data_event(argv: *mut *mut c_void) {
    unsafe {
        let h = &reovim_message_core_host;
        let text = *argv;
        let size = (*argv.add(1)).addr();
        let err = (*argv.add(2)).addr() as i32 == STDERR_FILENO;
        let kind = if err { c"shell_err" } else { c"shell_out" };
        message::reovim_msg_ext_set_kind(kind.as_ptr().cast(), h);
        message::reovim_msg_ext_set_append(true, h);
        let mut clear = true;
        message::reovim_msg_multiline(
            ApiString {
                data: text.cast(),
                size,
            },
            if err { HLF_SE } else { HLF_SO },
            false,
            false,
            &mut clear,
            h,
        );
        xfree(text);
        ui::reovim_ui_flush(h.ui);
    }
}
unsafe extern "C" fn reovim_out_data_append_to_screen(
    data: *const u8,
    count: *mut usize,
    fd: i32,
    eof: bool,
) {
    unsafe {
        let mut at = 0;
        while at < *count {
            let remaining = *count - at;
            let c = *data.add(at);
            let len = if c == 0 {
                1
            } else {
                utfc_ptr2len_len(data.add(at), remaining as i32) as usize
            };
            if !eof && len == 1 && usize::from(utf8len_tab_zero[c as usize]) > remaining {
                *count = at;
                break;
            }
            at += len;
        }
        let copy = xmemdupz(data.cast(), *count).cast();
        let mut args = [ptr::null_mut(); 10];
        args[0] = copy;
        args[1] = ptr::without_provenance_mut(*count);
        args[2] = ptr::without_provenance_mut(fd as usize);
        if ui::reovim_ui_has(UI_MESSAGES, reovim_message_core_host.ui) {
            let fast_events = *proc_host::native_host()
                .main_loop
                .byte_add(runtime::native_host().loop_fast_events)
                .cast::<*mut Queue>();
            multiqueue::reovim_multiqueue_put_event(
                fast_events,
                Event {
                    handler: Some(reovim_out_data_event),
                    argv: args,
                },
                allocation::host(),
            );
        } else {
            reovim_out_data_event(args.as_mut_ptr());
        }
    }
}
pub(super) unsafe extern "C" fn reovim_out_data_cb(
    stream: *mut c_void,
    data: *const u8,
    mut count: usize,
    eof: bool,
) -> usize {
    unsafe {
        if count > 0 {
            if reovim_out_data_decide_throttle(count) {
                reovim_out_data_ring(data, count);
            } else {
                let fd = stream
                    .byte_add(stream_host::native_host().fd)
                    .cast::<i32>()
                    .read();
                reovim_out_data_append_to_screen(data, &mut count, fd, eof);
            }
        }
        count
    }
}
