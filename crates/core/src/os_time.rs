//! Editor clocks, event-aware delays, and calendar conversions.
use crate::event::loop_state::poll_main_loop;
use crate::runtime_rs::uv::os;
use core::ffi::CStr;
#[cfg(unix)]
use core::{cell::RefCell, ffi::c_void};
use reovim_base::text::{strlcat_bytes, strlcpy_bytes};

const LOGLVL_ERR: i32 = 4;

#[cfg(unix)]
type TimeT = core::ffi::c_long;
#[cfg(windows)]
type TimeT = i64;

#[cfg(windows)]
use crate::ffi::libc_ext::_localtime64;
use crate::ffi::libc_ext::strftime;
#[cfg(unix)]
use crate::ffi::libc_ext::{localtime_r, mktime, strptime, tzset};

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

pub extern "C" fn reovim_os_delay(ms: u64, ignore_input: bool) {
    let mut remaining = clamp_delay_ms(ms);
    let mut before = if remaining > 0 { reovim_os_hrtime() } else { 0 };
    loop {
        let interrupted = if ignore_input {
            reovim_base::editor_globals::got_int()
        } else {
            crate::upcalls_l5_input::reovim_upcall_l5i_os_input_ready(None)
        };
        if interrupted {
            break;
        }
        poll_main_loop(remaining);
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

pub extern "C" fn reovim_os_sleep(ms: u64) {
    os::sleep_ms(ms.min(u64::from(u32::MAX)) as u32)
}

#[cfg(unix)]
thread_local! {
    static TZ_CACHE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Room for a `struct tm`, whose first fields are nine `int` everywhere: at most 56 bytes of 64.
#[repr(C, align(8))]
struct Tm([i32; 16]);

/// The place of `tm_isdst`.
#[cfg(unix)]
const IS_DST: usize = 8;

/// A moment on the calendar of the local time zone.
pub struct LocalTime(Tm);

impl LocalTime {
    /// None when the year does not fit.
    #[cfg(unix)]
    pub fn of(seconds: i64) -> Option<Self> {
        let tz = crate::environment::access::getenv_bytes(c"TZ").unwrap_or_default();
        let changed = TZ_CACHE.with(|cell| update_tz_cache(&mut cell.borrow_mut(), &tz));
        if changed {
            // SAFETY: only this thread changes the environment that is read here.
            unsafe { tzset() };
        }
        let raw = seconds as TimeT;
        let mut time = Tm([0; 16]);
        // SAFETY: the clock is read and the record written before the return, and `Tm` has room for it.
        let found = unsafe { localtime_r(&raw, (&raw mut time).cast()) };
        (!found.is_null()).then_some(Self(time))
    }

    #[cfg(windows)]
    pub fn of(seconds: i64) -> Option<Self> {
        let raw = seconds as TimeT;
        // SAFETY: the answer is null or the record of this thread, nine `int`, which is copied here.
        let fields = unsafe { _localtime64(&raw).cast::<[i32; 9]>().as_ref() }?;
        let mut time = Tm([0; 16]);
        time.0[..9].copy_from_slice(fields);
        Some(Self(time))
    }

    pub fn now() -> Option<Self> {
        Self::of(calendar_seconds())
    }

    /// Writes the time as `format` says, with a NUL behind it, and answers its length: 0 when it does not fit.
    pub fn format_into(&self, format: &CStr, out: &mut [u8]) -> usize {
        // SAFETY: the format is a C string, the record is one of `localtime`, and at most the size of `out`
        // is written.
        unsafe {
            strftime(
                out.as_mut_ptr(),
                out.len(),
                format.as_ptr().cast(),
                (&raw const self.0).cast(),
            )
        }
    }
}

/// The seconds since 1970 of the local time that `text` gives in `format`. None when it does not match or
/// has no such number.
#[cfg(unix)]
pub fn parse_local(text: &CStr, format: &CStr) -> Option<i64> {
    let mut time = Tm([0; 16]);
    time.0[IS_DST] = -1;
    let record: *mut c_void = (&raw mut time).cast();
    // SAFETY: both texts are C strings, and `record` has room for a `struct tm`, whose fields all are set.
    let seconds = unsafe {
        if strptime(text.as_ptr().cast(), format.as_ptr().cast(), record).is_null() {
            return None;
        }
        mktime(record)
    };
    (seconds != -1).then_some(seconds)
}

/// Windows cannot read a time.
#[cfg(windows)]
pub fn parse_local(_text: &CStr, _format: &CStr) -> Option<i64> {
    None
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

pub extern "C" fn reovim_os_time() -> u64 {
    calendar_seconds() as u64
}

pub use reovim_os_delay as entry_os_delay;
pub use reovim_os_hrtime as entry_os_hrtime;
pub use reovim_os_now as entry_os_now;
pub use reovim_os_realtime as entry_os_realtime;
pub(crate) use reovim_os_realtime as os_realtime;
pub use reovim_os_sleep as entry_os_sleep;
pub use reovim_os_time as entry_os_time;

/// Formats `clock` (seconds since Unix epoch) as a local-time C string into `out`
/// (appending `\n` when `add_newline` is true) and returns the formatted prefix before NUL.
pub(crate) fn format_ctime_into(clock: i64, out: &mut [u8], add_newline: bool) -> &[u8] {
    if out.is_empty() {
        return &[];
    }
    let room = out.len() - 1;
    let formatted = LocalTime::of(clock)
        .is_some_and(|time| time.format_into(c"%a %b %d %H:%M:%S %Y", &mut out[..room]) != 0);
    finish_ctime_buf(out, formatted, add_newline, b"(Invalid)");
    CStr::from_bytes_until_nul(out).map_or(&[], CStr::to_bytes)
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

    #[cfg(unix)]
    #[test]
    fn a_time_is_formatted_and_read_back() {
        let time = LocalTime::of(1_700_000_000).expect("a year that fits");
        let mut text = [0u8; 32];
        let len = time.format_into(c"%Y-%m-%d %H:%M:%S", &mut text);
        assert_eq!(len, 19);
        let text = CStr::from_bytes_until_nul(&text).unwrap();
        assert_eq!(parse_local(text, c"%Y-%m-%d %H:%M:%S"), Some(1_700_000_000));
        assert_eq!(parse_local(c"no date", c"%Y"), None);
        assert_eq!(time.format_into(c"%Y", &mut [0u8; 4]), 0);
        assert_eq!(time.format_into(c"%Y", &mut []), 0);
        assert!(LocalTime::of(i64::MAX).is_none());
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
