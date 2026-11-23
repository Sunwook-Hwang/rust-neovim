//! Dispatch of external-command output to messages, including throttle pulses and its saved tail.
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xmemdupz},
    decoration::ApiString,
    event::multiqueue::{self, Event, Queue},
    message::{self, Host},
    os_time::reovim_os_hrtime,
    ui,
};
use core::{ffi::c_void, ptr};

#[repr(C)]
struct Display {
    out_fd: i32,
    err_fd: i32,
    out_hl: i32,
    err_hl: i32,
    messages: i32,
    stream_fd: usize,
    events: *const *mut Queue,
}
unsafe extern "C" {
    static reovim_shell_display: Display;
    static reovim_allocation_host: AllocationHost;
    static reovim_message_core_host: Host;
    static utf8len_tab_zero: [u8; 256];
    fn utfc_ptr2len_len(s: *const u8, size: i32) -> i32;
}
const THRESHOLD: usize = 10 * 1024;
const CHUNK: usize = THRESHOLD / 2;
static mut STARTED: u64 = 0;
static mut RECEIVED: usize = 0;
static mut VISIT: usize = 0;
static mut SAVED: [u8; CHUNK] = [0; CHUNK];
static mut SAVED_LEN: usize = 0;

#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_out_data_ring(data: *const u8, size: usize) {
    unsafe {
        let saved = (&raw mut SAVED).cast::<u8>();
        if data.is_null() {
            if size == 0 {
                SAVED_LEN = 0;
            } else {
                debug_assert_eq!(size, usize::MAX);
                reovim_out_data_append_to_screen(
                    saved,
                    &raw mut SAVED_LEN,
                    reovim_shell_display.out_fd,
                    true,
                );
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_out_data_event(argv: *mut *mut c_void) {
    unsafe {
        let h = &reovim_message_core_host;
        let d = &reovim_shell_display;
        let text = *argv;
        let size = (*argv.add(1)).addr();
        let err = (*argv.add(2)).addr() as i32 == d.err_fd;
        let kind = if err { c"shell_err" } else { c"shell_out" };
        message::reovim_msg_ext_set_kind(kind.as_ptr().cast(), h);
        message::reovim_msg_ext_set_append(true, h);
        let mut clear = true;
        message::reovim_msg_multiline(
            ApiString {
                data: text.cast(),
                size,
            },
            if err { d.err_hl } else { d.out_hl },
            false,
            false,
            &mut clear,
            h,
        );
        reovim_xfree(text, &raw const reovim_allocation_host);
        ui::reovim_ui_flush(h.ui);
    }
}
#[unsafe(no_mangle)]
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
        let allocation = &raw const reovim_allocation_host;
        let copy = reovim_xmemdupz(data.cast(), *count, allocation);
        let mut args = [ptr::null_mut(); 10];
        args[0] = copy;
        args[1] = ptr::without_provenance_mut(*count);
        args[2] = ptr::without_provenance_mut(fd as usize);
        let d = &reovim_shell_display;
        if ui::reovim_ui_has(d.messages, reovim_message_core_host.ui) {
            multiqueue::reovim_multiqueue_put_event(
                *d.events,
                Event {
                    handler: Some(reovim_out_data_event),
                    argv: args,
                },
                allocation,
            );
        } else {
            reovim_out_data_event(args.as_mut_ptr());
        }
    }
}
#[unsafe(no_mangle)]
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
                    .byte_add(reovim_shell_display.stream_fd)
                    .cast::<i32>()
                    .read();
                reovim_out_data_append_to_screen(data, &mut count, fd, eof);
            }
        }
        count
    }
}
