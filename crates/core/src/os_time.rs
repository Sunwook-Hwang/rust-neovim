//! Editor clocks, event-aware delays, and calendar conversions.
use crate::input::os::{OsHost, reovim_os_input_ready};
use crate::text::{reovim_text_strlcat, reovim_text_strlcpy};
#[cfg(unix)]
use core::ffi::CStr;
use core::{ffi::c_void, ptr};

#[repr(C)]
struct Timespec {
    seconds: i64,
    nanos: i32,
}

#[repr(C)]
struct Clocks {
    event_loop: *mut c_void,
    uv_loop: *mut c_void,
    interrupted: *const bool,
    realtime_id: i32,
    log_level: i32,
    tm_size: usize,
    seconds: unsafe extern "C" fn() -> i64,
    local: unsafe extern "C" fn(i64, *mut c_void) -> *mut c_void,
    parse: Option<unsafe extern "C" fn(*const u8, *const u8, *mut c_void) -> *mut u8>,
}

unsafe extern "C" {
    static reovim_clock_settings: Clocks;
    static reovim_os_input_host: OsHost;
    fn uv_hrtime() -> u64;
    fn uv_now(loop_state: *const c_void) -> u64;
    fn uv_sleep(ms: u32);
    fn uv_clock_gettime(id: i32, time: *mut Timespec) -> i32;
    fn uv_err_name(status: i32) -> *const u8;
    fn logmsg(
        level: i32,
        context: *const u8,
        func: *const u8,
        line: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
    fn loop_poll_events(event_loop: *mut c_void, remaining: i64) -> bool;
    fn strftime(out: *mut u8, capacity: usize, format: *const u8, time: *const c_void) -> usize;
    #[cfg(unix)]
    fn tzset();
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_hrtime() -> u64 {
    unsafe { uv_hrtime() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_realtime() -> i64 {
    unsafe {
        let h = &reovim_clock_settings;
        let mut now = Timespec {
            seconds: 0,
            nanos: 0,
        };
        let status = uv_clock_gettime(h.realtime_id, &mut now);
        if status != 0 {
            logmsg(
                h.log_level,
                ptr::null(),
                c"os_realtime".as_ptr().cast(),
                line!() as i32,
                true,
                c"uv_clock_gettime failed: %d %s".as_ptr().cast(),
                status,
                uv_err_name(status),
            );
            return 0;
        }
        now.seconds * 1_000_000_000 + i64::from(now.nanos)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_now() -> u64 {
    unsafe { uv_now(reovim_clock_settings.uv_loop) }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_delay(ms: u64, ignore_input: bool) {
    unsafe {
        let h = &reovim_clock_settings;
        let mut remaining = ms.min(i32::MAX as u64) as i64;
        let mut before = if remaining > 0 { reovim_os_hrtime() } else { 0 };
        loop {
            let interrupted = if ignore_input {
                *h.interrupted
            } else {
                reovim_os_input_ready(ptr::null_mut(), &raw const reovim_os_input_host)
            };
            if interrupted {
                break;
            }
            loop_poll_events(h.event_loop, remaining);
            if remaining == 0 {
                break;
            }
            let now = reovim_os_hrtime();
            remaining -= (now.wrapping_sub(before) / 1_000_000) as i64;
            if remaining <= 0 {
                break;
            }
            before = now;
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_sleep(ms: u64) {
    unsafe { uv_sleep(ms.min(u64::from(u32::MAX)) as u32) }
}

#[cfg(unix)]
static mut TZ_CACHE: [u8; 64] = [0; 64];

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_localtime_r(seconds: i64, result: *mut c_void) -> *mut c_void {
    unsafe {
        #[cfg(unix)]
        {
            let mut tz = crate::environment::reovim_os_getenv_noalloc(c"TZ".as_ptr().cast());
            if tz.is_null() {
                tz = c"".as_ptr().cast_mut().cast();
            }
            let cache = (&raw mut TZ_CACHE).cast::<u8>();
            let old = CStr::from_ptr(cache.cast()).to_bytes();
            let new = CStr::from_ptr(tz.cast()).to_bytes();
            if old != &new[..new.len().min(63)] {
                tzset();
                reovim_text_strlcpy(cache, tz, 64);
            }
        }
        let local = (reovim_clock_settings.local)(seconds, result);
        #[cfg(windows)]
        if !local.is_null() {
            ptr::copy_nonoverlapping(
                local.cast::<u8>(),
                result.cast(),
                reovim_clock_settings.tm_size,
            );
            return result;
        }
        local
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_localtime(result: *mut c_void) -> *mut c_void {
    unsafe { reovim_os_localtime_r((reovim_clock_settings.seconds)(), result) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_ctime_r(
    seconds: i64,
    out: *mut u8,
    capacity: usize,
    newline: bool,
    local: *mut c_void,
    format: *const u8,
    invalid: *const u8,
) -> *mut u8 {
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_ctime(
    out: *mut u8,
    capacity: usize,
    newline: bool,
    local: *mut c_void,
    format: *const u8,
    invalid: *const u8,
) -> *mut u8 {
    unsafe {
        reovim_os_ctime_r(
            (reovim_clock_settings.seconds)(),
            out,
            capacity,
            newline,
            local,
            format,
            invalid,
        )
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_strptime(
    input: *const u8,
    fmt: *const u8,
    out: *mut c_void,
) -> *mut u8 {
    unsafe {
        reovim_clock_settings
            .parse
            .map_or(ptr::null_mut(), |parse| parse(input, fmt, out))
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_time() -> u64 {
    unsafe { (reovim_clock_settings.seconds)() as u64 }
}
