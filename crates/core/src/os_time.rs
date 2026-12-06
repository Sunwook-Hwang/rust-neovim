//! Editor clocks, event-aware delays, and calendar conversions.
use crate::event::loop_state::reovim_event_loop_loop_poll_events;
use crate::runtime_rs::uv::os;
use crate::text::{reovim_text_strlcat, reovim_text_strlcpy};
#[cfg(unix)]
use core::ffi::CStr;
use core::{ffi::c_void, ptr};
use reovim_base::SyncCell;

const LOGLVL_ERR: i32 = 4;

#[cfg(unix)]
type TimeT = core::ffi::c_long;
#[cfg(windows)]
type TimeT = i64;

#[cfg(windows)]
const WIN_TM_SIZE: usize = 9 * size_of::<i32>();

pub(crate) unsafe fn reovim_text_gettext(message: *const u8) -> *const u8 {
    // SAFETY: Caller passes a valid NUL-terminated message string.
    unsafe { crate::text::strings_retired::reovim_text_gettext(message).cast_const() }
}

use crate::ffi::libc_ext::strftime;
#[cfg(windows)]
use crate::ffi::libc_ext::{_localtime64, _time64};
#[cfg(unix)]
use crate::ffi::libc_ext::{localtime_r, strptime, time, tzset};

fn clamp_delay_ms(ms: u64) -> i64 {
    ms.min(i32::MAX as u64) as i64
}

fn remaining_delay_ms(remaining: i64, before_ns: u64, now_ns: u64) -> i64 {
    remaining - (now_ns.wrapping_sub(before_ns) / 1_000_000) as i64
}

#[cfg(unix)]
fn tz_cache_matches(cached: &[u8], tz: &[u8]) -> bool {
    cached == &tz[..tz.len().min(63)]
}

unsafe fn calendar_seconds() -> i64 {
    #[cfg(unix)]
    {
        #[allow(clippy::unnecessary_cast)]
        // SAFETY: `time(NULL)` reads the system wall clock without pointer dereference.
        let raw = unsafe { time(ptr::null_mut()) } as i64;
        raw
    }
    #[cfg(windows)]
    // SAFETY: `_time64(NULL)` reads the system wall clock without pointer dereference.
    unsafe {
        _time64(ptr::null_mut())
    }
}

unsafe fn calendar_local(seconds: i64, output: *mut c_void) -> *mut c_void {
    #[cfg(unix)]
    {
        let raw = seconds as TimeT;
        // SAFETY: `raw` is a valid `time_t` value and caller provides writable `tm` storage `output`.
        unsafe { localtime_r(&raw, output) }
    }
    #[cfg(windows)]
    {
        let raw = seconds as TimeT;
        let _ = output;
        // SAFETY: `raw` is a valid `__time64_t` value.
        unsafe { _localtime64(&raw) }
    }
}

pub unsafe extern "C" fn reovim_os_hrtime() -> u64 {
    os::hrtime_ns()
}

pub unsafe extern "C" fn reovim_os_realtime() -> i64 {
    match os::realtime_ns() {
        Ok(now) => now,
        Err(error) => {
            let status = error.0;
            // SAFETY: The editor logger takes a static caller and a libuv error name.
            unsafe {
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"os_realtime",
                    line!(),
                    true,
                    format_args!(
                        "uv_clock_gettime failed: {status} {}",
                        crate::logging::cstr_lossy(error.name_ptr()),
                    ),
                );
            }
            0
        }
    }
}

pub unsafe extern "C" fn reovim_os_now() -> u64 {
    // SAFETY: Editor time queries run on the initialized main event loop.
    unsafe { os::now_ms() }
}

pub unsafe extern "C" fn reovim_os_delay(ms: u64, ignore_input: bool) {
    // SAFETY: Called on the main thread with initialized `main_loop` and input globals.
    unsafe {
        let event_loop = crate::startup::globals_retired::main_loop
            .get()
            .cast::<c_void>();
        let mut remaining = clamp_delay_ms(ms);
        let mut before = if remaining > 0 { reovim_os_hrtime() } else { 0 };
        loop {
            let interrupted = if ignore_input {
                *crate::startup::globals_retired::got_int
                    .get()
                    .cast_const()
                    .cast::<bool>()
            } else {
                crate::upcalls_l5_input::reovim_upcall_l5i_os_input_ready(ptr::null_mut())
            };
            if interrupted {
                break;
            }
            reovim_event_loop_loop_poll_events(event_loop, remaining);
            if remaining == 0 {
                break;
            }
            let now = reovim_os_hrtime();
            remaining = remaining_delay_ms(remaining, before, now);
            if remaining <= 0 {
                break;
            }
            before = now;
        }
    }
}

pub unsafe extern "C" fn reovim_os_sleep(ms: u64) {
    os::sleep_ms(ms.min(u64::from(u32::MAX)) as u32)
}

#[cfg(unix)]
static TZ_CACHE: SyncCell<[u8; 64]> = SyncCell::new([0; 64]);

unsafe extern "C" fn reovim_os_localtime_r(seconds: i64, result: *mut c_void) -> *mut c_void {
    // SAFETY: Called on the main thread with writable `tm` storage `result`.
    unsafe {
        #[cfg(unix)]
        {
            let mut tz = crate::environment::reovim_os_getenv_noalloc(c"TZ".as_ptr().cast());
            if tz.is_null() {
                tz = c"".as_ptr().cast_mut().cast();
            }
            let cache = TZ_CACHE.get().cast::<u8>();
            let old = CStr::from_ptr(cache.cast()).to_bytes();
            let new = CStr::from_ptr(tz.cast()).to_bytes();
            if !tz_cache_matches(old, new) {
                tzset();
                reovim_text_strlcpy(cache, tz, 64);
            }
        }
        let local = calendar_local(seconds, result);
        #[cfg(windows)]
        if !local.is_null() {
            ptr::copy_nonoverlapping(local.cast::<u8>(), result.cast(), WIN_TM_SIZE);
            return result;
        }
        local
    }
}

pub unsafe extern "C" fn reovim_os_localtime(result: *mut c_void) -> *mut c_void {
    // SAFETY: Caller provides writable `tm` storage `result`.
    unsafe { reovim_os_localtime_r(calendar_seconds(), result) }
}

unsafe extern "C" fn reovim_os_ctime_r(
    seconds: i64,
    out: *mut u8,
    capacity: usize,
    newline: bool,
    local: *mut c_void,
    format: *const u8,
    invalid: *const u8,
) -> *mut u8 {
    // SAFETY: Caller provides writable `out` of `capacity` bytes, `local` `tm` storage, and NUL-terminated format strings.
    unsafe {
        let clock = reovim_os_localtime_r(seconds, local);
        if capacity == 0 {
            return out;
        }
        if capacity == 1 {
            if newline {
                *out = 0;
            }
            return out;
        }
        if clock.is_null() || strftime(out, capacity - 1, format, clock) == 0 {
            reovim_text_strlcpy(out, invalid, capacity - 1);
        }
        if newline {
            reovim_text_strlcat(out, c"\n".as_ptr().cast(), capacity);
        }
        out
    }
}

pub unsafe extern "C" fn reovim_os_strptime(
    input: *const u8,
    fmt: *const u8,
    out: *mut c_void,
) -> *mut u8 {
    #[cfg(unix)]
    // SAFETY: Caller passes valid NUL-terminated `input`/`fmt` and writable `tm` storage `out`.
    unsafe {
        strptime(input, fmt, out)
    }
    #[cfg(not(unix))]
    {
        let _ = (input, fmt, out);
        ptr::null_mut()
    }
}

pub unsafe extern "C" fn reovim_os_time() -> u64 {
    // SAFETY: Reads the system wall clock in seconds.
    unsafe { calendar_seconds() as u64 }
}

pub use reovim_os_delay as entry_os_delay;
pub use reovim_os_hrtime as entry_os_hrtime;
pub use reovim_os_localtime as entry_os_localtime;
pub use reovim_os_now as entry_os_now;
pub use reovim_os_realtime as entry_os_realtime;
pub(crate) use reovim_os_realtime as os_realtime;
pub use reovim_os_sleep as entry_os_sleep;
pub use reovim_os_strptime as entry_os_strptime;
pub use reovim_os_time as entry_os_time;

/// # Safety
/// Retains Neovim's `os_localtime_r` C entry point contract.
pub unsafe extern "C" fn entry_os_localtime_r(
    clock: *const TimeT,
    result: *mut c_void,
) -> *mut c_void {
    #[allow(clippy::unnecessary_cast)]
    // SAFETY: Caller passes a valid `time_t` pointer and writable `tm` storage `result`.
    unsafe {
        reovim_os_localtime_r(*clock as i64, result)
    }
}

/// # Safety
/// Retains Neovim's `os_ctime_r` C entry point contract.
pub unsafe extern "C" fn entry_os_ctime_r(
    clock: *const TimeT,
    result: *mut u8,
    result_len: usize,
    add_newline: bool,
) -> *mut u8 {
    // SAFETY: Caller passes a valid `time_t` pointer and writable `result` of `result_len` bytes.
    unsafe {
        let mut local = [0u64; 16];
        #[allow(clippy::unnecessary_cast)]
        reovim_os_ctime_r(
            *clock as i64,
            result,
            result_len,
            add_newline,
            local.as_mut_ptr().cast(),
            reovim_text_gettext(c"%a %b %d %H:%M:%S %Y".as_ptr().cast()),
            reovim_text_gettext(c"(Invalid)".as_ptr().cast()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_clamping_and_elapsed_subtraction() {
        assert_eq!(clamp_delay_ms(0), 0);
        assert_eq!(clamp_delay_ms(250), 250);
        assert_eq!(clamp_delay_ms(u64::MAX), i32::MAX as i64);
        assert_eq!(remaining_delay_ms(100, 1_000_000, 35_000_000), 66);
        assert_eq!(remaining_delay_ms(10, 0, 25_000_000), -15);
    }

    #[cfg(unix)]
    #[test]
    fn tz_cache_matches_prefix_up_to_63_bytes() {
        assert!(tz_cache_matches(b"UTC", b"UTC"));
        assert!(!tz_cache_matches(b"UTC", b"Asia/Seoul"));
        let long = [b'A'; 80];
        assert!(tz_cache_matches(&long[..63], &long));
    }
}
