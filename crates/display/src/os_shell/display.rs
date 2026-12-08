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
use std::sync::Mutex;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThrottleDecision {
    PassThrough,
    Throttle,
    Pulse { first: bool, dots: [u8; 4] },
}

const fn format_pulse_dots(visit: usize) -> [u8; 4] {
    let mut pulse = *b"   \0";
    let tick = visit % 4;
    let mut i = 0;
    while i < tick {
        pulse[i] = b'.';
        i += 1;
    }
    pulse
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ThrottleState {
    started: u64,
    received: usize,
    visit: usize,
}

impl ThrottleState {
    const fn new() -> Self {
        Self {
            started: 0,
            received: 0,
            visit: 0,
        }
    }

    fn decide(&mut self, size: usize, now_ns: impl FnOnce() -> u64) -> ThrottleDecision {
        if size == 0 {
            let prev = self.visit != 0;
            self.started = 0;
            self.received = 0;
            self.visit = 0;
            return if prev {
                ThrottleDecision::Throttle
            } else {
                ThrottleDecision::PassThrough
            };
        }
        self.received = self.received.wrapping_add(size);
        if self.received < THRESHOLD
            || (self.started == 0 && self.received < size.wrapping_add(1000))
        {
            return ThrottleDecision::PassThrough;
        }
        if self.visit == 0 {
            self.started = now_ns();
        } else {
            let since = now_ns().wrapping_sub(self.started);
            if since < (self.visit as u64).wrapping_mul(100_000_000) {
                return ThrottleDecision::Throttle;
            }
            if since > 3_000_000_000 {
                self.received = 0;
                self.visit = 0;
                return ThrottleDecision::PassThrough;
            }
        }
        self.visit = self.visit.wrapping_add(1);
        ThrottleDecision::Pulse {
            first: self.visit == 1,
            dots: format_pulse_dots(self.visit),
        }
    }
}

struct RingTail<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> RingTail<N> {
    const fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }

    fn clear(&mut self) {
        self.len = 0;
    }

    fn push(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        if data.len() >= N {
            self.buf.copy_from_slice(&data[data.len() - N..]);
            self.len = N;
        } else {
            let keep = self.len.min(N - data.len());
            self.buf.copy_within(self.len - keep..self.len, 0);
            self.buf[keep..keep + data.len()].copy_from_slice(data);
            self.len = keep + data.len();
        }
    }

    fn as_slice(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

static THROTTLE: Mutex<ThrottleState> = Mutex::new(ThrottleState::new());
static SAVED_TAIL: Mutex<RingTail<CHUNK>> = Mutex::new(RingTail::new());

pub(super) unsafe extern "C" fn reovim_out_data_decide_throttle(size: usize) -> bool {
    let decision = THROTTLE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .decide(size, || {
            // SAFETY: `reovim_os_hrtime` reads monotonic OS time.
            unsafe { reovim_os_hrtime() }
        });
    match decision {
        ThrottleDecision::PassThrough => false,
        ThrottleDecision::Throttle => true,
        ThrottleDecision::Pulse { first, dots } => {
            // SAFETY: Main-thread message output and UI flush.
            unsafe {
                if first {
                    message::reovim_msg_puts(c"...\n".as_ptr().cast());
                }
                message::reovim_msg_putchar(13);
                message::reovim_msg_puts(dots.as_ptr());
                message::reovim_msg_putchar(13);
                crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
            }
            true
        }
    }
}
pub(super) unsafe extern "C" fn reovim_out_data_ring(data: *const u8, size: usize) {
    if data.is_null() {
        if size == 0 {
            SAVED_TAIL
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clear();
        } else {
            debug_assert_eq!(size, usize::MAX);
            let mut snapshot = {
                let mut guard = SAVED_TAIL
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                core::mem::replace(&mut *guard, RingTail::new())
            };
            // SAFETY: `snapshot` is an owned local buffer; `append_to_screen` reads `snapshot.buf[..snapshot.len]`.
            unsafe {
                reovim_out_data_append_to_screen(
                    snapshot.buf.as_ptr(),
                    &raw mut snapshot.len,
                    STDOUT_FILENO,
                    true,
                );
            }
            if snapshot.len > 0 {
                *SAVED_TAIL
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = snapshot;
            }
        }
    } else if size != 0 {
        // SAFETY: Caller passes readable `data[..size]`.
        let bytes = unsafe { core::slice::from_raw_parts(data, size) };
        SAVED_TAIL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(bytes);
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
fn complete_utf8_prefix_len(
    data: &[u8],
    eof: bool,
    cluster_len_at: impl Fn(&[u8]) -> usize,
) -> usize {
    let mut at = 0;
    while at < data.len() {
        let remaining = data.len() - at;
        let c = data[at];
        let len = if c == 0 {
            1
        } else {
            cluster_len_at(&data[at..]).max(1)
        };
        if !eof && len == 1 && usize::from(utf8len_tab_zero[c as usize]) > remaining {
            return at;
        }
        at += len;
    }
    data.len()
}

unsafe extern "C" fn reovim_out_data_append_to_screen(
    data: *const u8,
    count: *mut usize,
    fd: i32,
    eof: bool,
) {
    // SAFETY: Caller supplies `data` readable for `*count` bytes and writable `count`.
    unsafe {
        let input = core::slice::from_raw_parts(data, *count);
        *count = complete_utf8_prefix_len(input, eof, |tail| {
            // SAFETY: `tail` is within the caller-provided buffer of length `tail.len()`.
            utfc_ptr2len_len(tail.as_ptr(), tail.len() as i32) as usize
        });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_tail_keeps_most_recent_capacity_bytes() {
        let mut ring = RingTail::<5>::new();
        assert_eq!(ring.as_slice(), b"");

        ring.push(b"abc");
        assert_eq!(ring.as_slice(), b"abc");

        ring.push(b"de");
        assert_eq!(ring.as_slice(), b"abcde");

        ring.push(b"fg");
        assert_eq!(ring.as_slice(), b"cdefg");

        ring.push(b"1234567");
        assert_eq!(ring.as_slice(), b"34567");

        ring.push(b"");
        assert_eq!(ring.as_slice(), b"34567");

        ring.clear();
        assert_eq!(ring.as_slice(), b"");
    }

    #[test]
    fn throttle_state_handles_threshold_pulses_timeout_and_reset() {
        let mut state = ThrottleState::new();
        assert_eq!(state.decide(0, || 0), ThrottleDecision::PassThrough);

        // Below THRESHOLD -> PassThrough.
        assert_eq!(state.decide(5000, || 100), ThrottleDecision::PassThrough);
        // First pulse starts timer and emits first=true with 1 dot.
        assert_eq!(
            state.decide(6000, || 1_000_000_000),
            ThrottleDecision::Pulse {
                first: true,
                dots: *b".  \0"
            }
        );
        // Within 100ms -> Throttle without advancing visit.
        assert_eq!(
            state.decide(100, || 1_050_000_000),
            ThrottleDecision::Throttle
        );
        // After 100ms -> second pulse.
        assert_eq!(
            state.decide(100, || 1_150_000_000),
            ThrottleDecision::Pulse {
                first: false,
                dots: *b".. \0"
            }
        );
        // After > 3s -> resets and passes through.
        assert_eq!(
            state.decide(100, || 4_500_000_000),
            ThrottleDecision::PassThrough
        );

        // Flush/reset after active visit returns Throttle (prev=true) then PassThrough.
        assert_eq!(
            state.decide(THRESHOLD + 1500, || 5_000_000_000),
            ThrottleDecision::Pulse {
                first: true,
                dots: *b".  \0"
            }
        );
        assert_eq!(
            state.decide(0, || 5_000_000_000),
            ThrottleDecision::Throttle
        );
        assert_eq!(
            state.decide(0, || 5_000_000_000),
            ThrottleDecision::PassThrough
        );
    }

    #[test]
    fn complete_utf8_prefix_len_trims_incomplete_trailing_sequence_unless_eof() {
        // Two-byte UTF-8 char 'é' (0xC3 0xA9) truncated after 0xC3.
        let truncated = b"hi\xc3";
        let prefix = complete_utf8_prefix_len(truncated, false, |tail| {
            if tail[0] < 0x80 {
                1
            } else if tail.len() >= 2 && (tail[0] & 0xE0) == 0xC0 {
                2
            } else {
                1
            }
        });
        assert_eq!(prefix, 2);

        // On EOF, emit full slice even if incomplete.
        let at_eof = complete_utf8_prefix_len(truncated, true, |_| 1);
        assert_eq!(at_eof, 3);

        // Complete sequence + NUL byte stays intact.
        let full = b"hi\0\xc3\xa9";
        let full_len =
            complete_utf8_prefix_len(full, false, |tail| if tail[0] < 0x80 { 1 } else { 2 });
        assert_eq!(full_len, 5);
    }
}
