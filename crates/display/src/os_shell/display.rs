//! Dispatch of external-command output to messages, including throttle pulses and its saved tail.
use crate::{
    allocation::{self, xfree, xmemdupz},
    decoration::ApiString,
    event::{
        multiqueue::{self, Event, Queue},
        proc_host, runtime, stream_host,
    },
    message,
    os_time::reovim_os_hrtime,
    value::mbyte::retired::utf8len_tab_zero,
};
use core::{ffi::c_void, ptr};
use reovim_base::SyncCell;

const STDOUT_FILENO: i32 = 1;
const STDERR_FILENO: i32 = 2;
const HLF_SE: i32 = 72;
const HLF_SO: i32 = 73;
const UI_MESSAGES: i32 = 4;

unsafe fn utfc_ptr2len_len(p: *const u8, size: i32) -> i32 {
    unsafe {
        if size < 1 || *p == 0 {
            return 0;
        }
        if *p < 0x80 && (size == 1 || *p.add(1) < 0x80) {
            return 1;
        }
        crate::grapheme::reovim_cluster_len(
            p,
            size,
            true,
            crate::message::host::breaks(),
            *crate::message::host::arabic() != 0 && *crate::message::host::bidi() == 0,
        )
    }
}
const THRESHOLD: usize = 10 * 1024;
const CHUNK: usize = THRESHOLD / 2;
static STARTED: SyncCell<u64> = SyncCell::new(0);
static RECEIVED: SyncCell<usize> = SyncCell::new(0);
static VISIT: SyncCell<usize> = SyncCell::new(0);
static SAVED: SyncCell<[u8; CHUNK]> = SyncCell::new([0; CHUNK]);
static SAVED_LEN: SyncCell<usize> = SyncCell::new(0);

pub(super) unsafe extern "C" fn reovim_out_data_decide_throttle(size: usize) -> bool {
    unsafe {
        if size == 0 {
            let prev = *VISIT.get() != 0;
            *STARTED.get() = 0;
            *RECEIVED.get() = 0;
            *VISIT.get() = 0;
            return prev;
        }
        *RECEIVED.get() = (*RECEIVED.get()).wrapping_add(size);
        if *RECEIVED.get() < THRESHOLD
            || (*STARTED.get() == 0 && *RECEIVED.get() < size.wrapping_add(1000))
        {
            return false;
        }
        if *VISIT.get() == 0 {
            *STARTED.get() = reovim_os_hrtime();
        } else {
            let since = reovim_os_hrtime().wrapping_sub(*STARTED.get());
            if since < (*VISIT.get() as u64).wrapping_mul(100_000_000) {
                return true;
            }
            if since > 3_000_000_000 {
                *RECEIVED.get() = 0;
                *VISIT.get() = 0;
                return false;
            }
        }
        *VISIT.get() = (*VISIT.get()).wrapping_add(1);
        let mut pulse = *b"   \0";
        let tick = *VISIT.get() % 4;
        pulse[..tick].fill(b'.');
        if *VISIT.get() == 1 {
            message::reovim_msg_puts(c"...\n".as_ptr().cast());
        }
        message::reovim_msg_putchar(13);
        message::reovim_msg_puts(pulse.as_ptr());
        message::reovim_msg_putchar(13);
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        true
    }
}
pub(super) unsafe extern "C" fn reovim_out_data_ring(data: *const u8, size: usize) {
    unsafe {
        let saved = SAVED.get().cast::<u8>();
        if data.is_null() {
            if size == 0 {
                *SAVED_LEN.get() = 0;
            } else {
                debug_assert_eq!(size, usize::MAX);
                reovim_out_data_append_to_screen(saved, SAVED_LEN.get(), STDOUT_FILENO, true);
            }
        } else if size >= CHUNK {
            ptr::copy_nonoverlapping(data.add(size - CHUNK), saved, CHUNK);
            *SAVED_LEN.get() = CHUNK;
        } else if size != 0 {
            let keep = (*SAVED_LEN.get()).min(CHUNK - size);
            ptr::copy(saved.add(*SAVED_LEN.get() - keep), saved, keep);
            ptr::copy_nonoverlapping(data, saved.add(keep), size);
            *SAVED_LEN.get() = keep + size;
        }
    }
}
unsafe extern "C" fn reovim_out_data_event(argv: *mut *mut c_void) {
    unsafe {
        let text = *argv;
        let size = (*argv.add(1)).addr();
        let err = (*argv.add(2)).addr() as i32 == STDERR_FILENO;
        let kind = if err { c"shell_err" } else { c"shell_out" };
        message::reovim_msg_ext_set_kind(kind.as_ptr().cast());
        message::reovim_msg_ext_set_append(true);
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
        );
        xfree(text);
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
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
        if crate::upcalls_l6_ui::reovim_upcall_l6u_has(UI_MESSAGES) {
            let fast_events = *proc_host::proc_hf::main_loop()
                .byte_add(runtime::LOOP_FAST_EVENTS)
                .cast::<*mut Queue>();
            multiqueue::reovim_multiqueue_put_event(
                fast_events,
                Event {
                    handler: Some(reovim_out_data_event),
                    argv: args,
                },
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
                let fd = stream.byte_add(stream_host::FD).cast::<i32>().read();
                reovim_out_data_append_to_screen(data, &mut count, fd, eof);
            }
        }
        count
    }
}
