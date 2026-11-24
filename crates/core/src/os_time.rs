//! Editor clocks, event-aware delays, and calendar conversions.
use crate::event::{loop_state::reovim_event_loop_loop_poll_events, runtime};
use crate::input::os::reovim_os_input_ready;
use crate::text::{reovim_text_strlcat, reovim_text_strlcpy};
#[cfg(unix)]
use core::ffi::CStr;
use core::{ffi::c_void, ptr};

const UV_CLOCK_REALTIME: i32 = 1;
const LOGLVL_ERR: i32 = 4;

#[cfg(unix)]
type TimeT = core::ffi::c_long;
#[cfg(windows)]
type TimeT = i64;

#[cfg(windows)]
const WIN_TM_SIZE: usize = 9 * size_of::<i32>();

#[repr(C)]
struct Timespec {
    seconds: i64,
    nanos: i32,
}

use crate::ffi::libuv::uv_err_name;
use crate::ffi::libuv::uv_sleep;

pub(crate) unsafe fn reovim_text_gettext(message: *const u8) -> *const u8 {
    unsafe { crate::text::strings_retired::reovim_text_gettext(message).cast_const() }
}

unsafe extern "C" {
    fn uv_hrtime() -> u64;
    fn uv_now(loop_state: *const c_void) -> u64;
    fn uv_clock_gettime(id: i32, time: *mut Timespec) -> i32;
    fn strftime(out: *mut u8, capacity: usize, format: *const u8, time: *const c_void) -> usize;
    #[cfg(unix)]
    fn tzset();
    #[cfg(unix)]
    fn time(t: *mut TimeT) -> TimeT;
    #[cfg(unix)]
    fn localtime_r(clock: *const TimeT, result: *mut c_void) -> *mut c_void;
    #[cfg(unix)]
    fn strptime(input: *const u8, fmt: *const u8, out: *mut c_void) -> *mut u8;
    #[cfg(windows)]
    fn _time64(t: *mut TimeT) -> TimeT;
    #[cfg(windows)]
    fn _localtime64(clock: *const TimeT) -> *mut c_void;
}

unsafe fn calendar_seconds() -> i64 {
    #[cfg(unix)]
    {
        #[allow(clippy::unnecessary_cast)]
        let raw = unsafe { time(ptr::null_mut()) } as i64;
        raw
    }
    #[cfg(windows)]
    unsafe {
        _time64(ptr::null_mut())
    }
}

unsafe fn calendar_local(seconds: i64, output: *mut c_void) -> *mut c_void {
    #[cfg(unix)]
    {
        let raw = seconds as TimeT;
        unsafe { localtime_r(&raw, output) }
    }
    #[cfg(windows)]
    {
        let raw = seconds as TimeT;
        let _ = output;
        unsafe { _localtime64(&raw) }
    }
}

pub(crate) unsafe extern "C" fn reovim_os_hrtime() -> u64 {
    unsafe { uv_hrtime() }
}

unsafe extern "C" fn reovim_os_realtime() -> i64 {
    unsafe {
        let mut now = Timespec {
            seconds: 0,
            nanos: 0,
        };
        let status = uv_clock_gettime(UV_CLOCK_REALTIME, &mut now);
        if status != 0 {
            crate::logging::log_fmt(
                LOGLVL_ERR,
                ptr::null(),
                c"os_realtime",
                line!(),
                true,
                format_args!(
                    "uv_clock_gettime failed: {status} {}",
                    crate::logging::cstr_lossy(uv_err_name(status)),
                ),
            );
            return 0;
        }
        now.seconds * 1_000_000_000 + i64::from(now.nanos)
    }
}

unsafe extern "C" fn reovim_os_now() -> u64 {
    unsafe {
        let uv_loop = (&raw mut crate::startup::globals_retired::main_loop)
            .cast::<c_void>()
            .byte_add(runtime::native_host().loop_uv);
        uv_now(uv_loop)
    }
}

pub(crate) unsafe extern "C" fn reovim_os_delay(ms: u64, ignore_input: bool) {
    unsafe {
        let event_loop = (&raw mut crate::startup::globals_retired::main_loop).cast::<c_void>();
        let mut remaining = ms.min(i32::MAX as u64) as i64;
        let mut before = if remaining > 0 { reovim_os_hrtime() } else { 0 };
        loop {
            let interrupted = if ignore_input {
                *(&raw const crate::startup::globals_retired::got_int).cast::<bool>()
            } else {
                reovim_os_input_ready(
                    ptr::null_mut(),
                    &raw const crate::input::os::retired::reovim_os_input_host,
                )
            };
            if interrupted {
                break;
            }
            reovim_event_loop_loop_poll_events(event_loop, remaining, runtime::native_host());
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

pub(crate) unsafe extern "C" fn reovim_os_sleep(ms: u64) {
    unsafe { uv_sleep(ms.min(u64::from(u32::MAX)) as u32) }
}

#[cfg(unix)]
static mut TZ_CACHE: [u8; 64] = [0; 64];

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
        let local = calendar_local(seconds, result);
        #[cfg(windows)]
        if !local.is_null() {
            ptr::copy_nonoverlapping(local.cast::<u8>(), result.cast(), WIN_TM_SIZE);
            return result;
        }
        local
    }
}

unsafe extern "C" fn reovim_os_localtime(result: *mut c_void) -> *mut c_void {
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
            calendar_seconds(),
            out,
            capacity,
            newline,
            local,
            format,
            invalid,
        )
    }
}

unsafe extern "C" fn reovim_os_strptime(
    input: *const u8,
    fmt: *const u8,
    out: *mut c_void,
) -> *mut u8 {
    #[cfg(unix)]
    unsafe {
        strptime(input, fmt, out)
    }
    #[cfg(not(unix))]
    {
        let _ = (input, fmt, out);
        ptr::null_mut()
    }
}

pub(crate) unsafe extern "C" fn reovim_os_time() -> u64 {
    unsafe { calendar_seconds() as u64 }
}

/// # Safety
/// Retains Neovim's `os_hrtime` C entry point contract.
#[unsafe(export_name = "os_hrtime")]
pub unsafe extern "C" fn entry_os_hrtime() -> u64 {
    unsafe { reovim_os_hrtime() }
}

/// # Safety
/// Retains Neovim's `os_realtime` C entry point contract.
#[unsafe(export_name = "os_realtime")]
pub unsafe extern "C" fn entry_os_realtime() -> i64 {
    unsafe { reovim_os_realtime() }
}

/// # Safety
/// Retains Neovim's `os_now` C entry point contract.
#[unsafe(export_name = "os_now")]
pub unsafe extern "C" fn entry_os_now() -> u64 {
    unsafe { reovim_os_now() }
}

/// # Safety
/// Retains Neovim's `os_delay` C entry point contract.
#[unsafe(export_name = "os_delay")]
pub unsafe extern "C" fn entry_os_delay(ms: u64, ignoreinput: bool) {
    unsafe { reovim_os_delay(ms, ignoreinput) }
}

/// # Safety
/// Retains Neovim's `os_sleep` C entry point contract.
#[unsafe(export_name = "os_sleep")]
pub unsafe extern "C" fn entry_os_sleep(ms: u64) {
    unsafe { reovim_os_sleep(ms) }
}

/// # Safety
/// Retains Neovim's `os_localtime_r` C entry point contract.
#[unsafe(export_name = "os_localtime_r")]
pub unsafe extern "C" fn entry_os_localtime_r(
    clock: *const TimeT,
    result: *mut c_void,
) -> *mut c_void {
    #[allow(clippy::unnecessary_cast)]
    unsafe {
        reovim_os_localtime_r(*clock as i64, result)
    }
}

/// # Safety
/// Retains Neovim's `os_localtime` C entry point contract.
#[unsafe(export_name = "os_localtime")]
pub unsafe extern "C" fn entry_os_localtime(result: *mut c_void) -> *mut c_void {
    unsafe { reovim_os_localtime(result) }
}

/// # Safety
/// Retains Neovim's `os_ctime_r` C entry point contract.
#[unsafe(export_name = "os_ctime_r")]
pub unsafe extern "C" fn entry_os_ctime_r(
    clock: *const TimeT,
    result: *mut u8,
    result_len: usize,
    add_newline: bool,
) -> *mut u8 {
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

/// # Safety
/// Retains Neovim's `os_ctime` C entry point contract.
#[unsafe(export_name = "os_ctime")]
pub unsafe extern "C" fn entry_os_ctime(
    result: *mut u8,
    result_len: usize,
    add_newline: bool,
) -> *mut u8 {
    unsafe {
        let mut local = [0u64; 16];
        reovim_os_ctime(
            result,
            result_len,
            add_newline,
            local.as_mut_ptr().cast(),
            reovim_text_gettext(c"%a %b %d %H:%M:%S %Y".as_ptr().cast()),
            reovim_text_gettext(c"(Invalid)".as_ptr().cast()),
        )
    }
}

/// # Safety
/// Retains Neovim's `os_strptime` C entry point contract.
#[unsafe(export_name = "os_strptime")]
pub unsafe extern "C" fn entry_os_strptime(
    str_: *const u8,
    format: *const u8,
    tm: *mut c_void,
) -> *mut u8 {
    unsafe { reovim_os_strptime(str_, format, tm) }
}

/// # Safety
/// Retains Neovim's `os_time` C entry point contract.
#[unsafe(export_name = "os_time")]
pub unsafe extern "C" fn entry_os_time() -> u64 {
    unsafe { reovim_os_time() }
}

pub(crate) unsafe fn os_realtime() -> i64 {
    unsafe { reovim_os_realtime() }
}
