//! Editor clocks, event-aware delays, and calendar conversions.
use crate::event::loop_state::reovim_event_loop_loop_poll_events;
use crate::runtime_rs::uv::os;
#[cfg(unix)]
use core::cell::RefCell;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::text::{strlcat_bytes, strlcpy_bytes};

const LOGLVL_ERR: i32 = 4;

#[cfg(unix)]
type TimeT = core::ffi::c_long;
#[cfg(windows)]
type TimeT = i64;

#[cfg(windows)]
const WIN_TM_SIZE: usize = 9 * size_of::<i32>();

fn gettext_cstr(message: &CStr) -> *const u8 {
    crate::text::strings_retired::reovim_text_gettext(message.as_ptr().cast()).cast_const()
}

#[cfg(windows)]
use crate::ffi::libc_ext::_localtime64;
use crate::ffi::libc_ext::strftime;
#[cfg(unix)]
use crate::ffi::libc_ext::{localtime_r, strptime, tzset};

fn clamp_delay_ms(ms: u64) -> i64 {
    ms.min(i32::MAX as u64) as i64
}

fn remaining_delay_ms(remaining: i64, before_ns: u64, now_ns: u64) -> i64 {
    remaining - (now_ns.wrapping_sub(before_ns) / 1_000_000) as i64
}

#[cfg(unix)]
fn update_tz_cache(cached: &mut Vec<u8>, tz: &[u8]) -> bool {
    if cached.as_slice() == tz {
        return false;
    }
    cached.clear();
    cached.extend_from_slice(tz);
    true
}

fn calendar_seconds() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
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

pub extern "C" fn reovim_os_hrtime() -> u64 {
    os::hrtime_ns()
}

pub extern "C" fn reovim_os_realtime() -> i64 {
    match os::realtime_ns() {
        Ok(now) => now,
        Err(error) => {
            let status = error.0;
            crate::logging::log_line(
                LOGLVL_ERR,
                c"os_realtime",
                line!(),
                true,
                format_args!("uv_clock_gettime failed: {status} {}", error.name(),),
            );
            0
        }
    }
}

pub use os::now_ms as reovim_os_now;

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
                reovim_base::editor_globals::got_int()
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

pub extern "C" fn reovim_os_sleep(ms: u64) {
    os::sleep_ms(ms.min(u64::from(u32::MAX)) as u32)
}

#[cfg(unix)]
thread_local! {
    static TZ_CACHE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn reovim_os_localtime_r(seconds: i64, result: *mut c_void) -> *mut c_void {
    #[cfg(unix)]
    {
        let tz = crate::environment::access::getenv_bytes(c"TZ").unwrap_or_default();
        let changed = TZ_CACHE.with(|cell| update_tz_cache(&mut cell.borrow_mut(), &tz));
        if changed {
            // SAFETY: Main-thread timezone refresh after `TZ` environment variable changed.
            unsafe { tzset() };
        }
    }
    // SAFETY: Called on the main thread with writable `tm` storage `result`.
    unsafe {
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

fn finish_ctime_buf(out: &mut [u8], formatted: bool, newline: bool, invalid: &[u8]) {
    let cap = out.len();
    if cap <= 1 {
        if cap == 1 && newline {
            out[0] = 0;
        }
        return;
    }
    if !formatted {
        strlcpy_bytes(&mut out[..cap - 1], invalid);
    }
    if newline {
        strlcat_bytes(out, b"\n");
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

pub extern "C" fn reovim_os_time() -> u64 {
    calendar_seconds() as u64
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

/// Formats `clock` (seconds since Unix epoch) as a local-time C string into `out`
/// (appending `\n` when `add_newline` is true) and returns the formatted prefix before NUL.
pub(crate) fn format_ctime_into(clock: i64, out: &mut [u8], add_newline: bool) -> &[u8] {
    if out.is_empty() {
        return &[];
    }
    let mut local = [0u64; 16];
    // SAFETY: `local` is 128-byte aligned stack storage for `struct tm`; `out` is a writable slice
    // and `strftime` writes at most `out.len() - 1` bytes plus a NUL terminator.
    let (formatted, invalid) = unsafe {
        let local_tm = reovim_os_localtime_r(clock, local.as_mut_ptr().cast());
        let formatted = out.len() > 1
            && !local_tm.is_null()
            && strftime(
                out.as_mut_ptr(),
                out.len() - 1,
                gettext_cstr(c"%a %b %d %H:%M:%S %Y"),
                local_tm,
            ) != 0;
        let invalid = CStr::from_ptr(gettext_cstr(c"(Invalid)").cast()).to_bytes();
        (formatted, invalid)
    };
    finish_ctime_buf(out, formatted, add_newline, invalid);
    CStr::from_bytes_until_nul(out).map_or(&[], CStr::to_bytes)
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
    let (seconds, out) = unsafe {
        #[allow(clippy::unnecessary_cast)]
        let seconds = *clock as i64;
        if result_len == 0 {
            return result;
        }
        (seconds, core::slice::from_raw_parts_mut(result, result_len))
    };
    let _ = format_ctime_into(seconds, out, add_newline);
    result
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
    fn tz_cache_tracks_changes_without_truncation() {
        let mut cache = Vec::new();
        assert!(!update_tz_cache(&mut cache, b""));
        assert!(update_tz_cache(&mut cache, b"UTC"));
        assert!(!update_tz_cache(&mut cache, b"UTC"));
        let long = [b'A'; 80];
        assert!(update_tz_cache(&mut cache, &long));
        assert!(!update_tz_cache(&mut cache, &long));
        assert_eq!(cache.len(), 80);
    }

    #[test]
    fn ctime_buf_handles_small_caps_and_newline() {
        let mut one = *b"x";
        finish_ctime_buf(&mut one, false, false, b"(Invalid)");
        assert_eq!(one, [b'x']);
        finish_ctime_buf(&mut one, false, true, b"(Invalid)");
        assert_eq!(one, [0]);
        let mut small = [0u8; 6];
        finish_ctime_buf(&mut small, false, true, b"(Invalid)");
        assert_eq!(&small, b"(Inv\n\0");
    }
}
