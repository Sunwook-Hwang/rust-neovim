//! Startup report timing, buffer ownership and cleanup remain on the editor thread.
use super::*;
use crate::ffi::libc_ext::fprintf;
use crate::profile_retired::{
    g_prev_time, g_start_time, os_hrtime, reovim_profile_stderr, reovim_text_gettext,
    set_g_prev_time, set_g_start_time,
};
use core::cell::RefCell;
use core::ffi::CStr;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write as _};

const STARTUP_HEADER: &[u8] = b"\ntimes in msec\n clock   self+sourced   self:  sourced script\n clock   elapsed:              other lines\n\n";
const STARTUP_BUF_CAPACITY: usize = 8192;

thread_local! {
    static STARTUP_LOG: RefCell<Option<BufWriter<File>>> = const { RefCell::new(None) };
}

#[inline]
fn time_fd_slot() -> *mut *mut c_void {
    crate::startup::globals_retired::time_fd
        .get()
        .cast::<*mut c_void>()
}

/// Updates the global `time_fd` active sentinel. External callers only check `.is_null()`.
fn set_time_fd_active(active: bool) {
    let value = if active {
        core::ptr::dangling_mut::<c_void>()
    } else {
        core::ptr::null_mut()
    };
    // SAFETY: `time_fd` is owned by the editor main thread; all external readers only check `.is_null()`.
    unsafe {
        *time_fd_slot() = value;
    }
}

fn open_startup_file(path: &[u8]) -> std::io::Result<File> {
    #[cfg(unix)]
    let path = {
        use std::os::unix::ffi::OsStrExt as _;
        std::path::Path::new(std::ffi::OsStr::from_bytes(path))
    };
    #[cfg(not(unix))]
    let owned = String::from_utf8_lossy(path);
    #[cfg(not(unix))]
    let path = std::path::Path::new(owned.as_ref());
    OpenOptions::new().create(true).append(true).open(path)
}

/// Pure Safe Rust formatter for one `--startuptime` report line.
fn format_startup_line(
    start_time: u64,
    prev_time: u64,
    now: u64,
    source_start: Option<u64>,
    message: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 + message.len());
    let total_ms = now.wrapping_sub(start_time) as f64 / 1.0e6;
    let _ = write!(out, "{total_ms:07.3}");
    if let Some(src_start) = source_start {
        let src_ms = now.wrapping_sub(src_start) as f64 / 1.0e6;
        let _ = write!(out, "  {src_ms:07.3}");
    }
    let delta_ms = now.wrapping_sub(prev_time) as f64 / 1.0e6;
    let _ = write!(out, "  {delta_ms:07.3}: ");
    out.extend_from_slice(message);
    out.push(b'\n');
    out
}

fn write_startup_message(message: &[u8], start: Option<u64>) {
    STARTUP_LOG.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(writer) = guard.as_mut() else {
            return;
        };
        let now = os_hrtime();
        let line = format_startup_line(g_start_time(), g_prev_time(), now, start, message);
        set_g_prev_time(now);
        let _ = writer.write_all(&line);
    });
}

fn init_startup_log(path: &[u8], process: &[u8]) -> bool {
    let Ok(file) = open_startup_file(path) else {
        return false;
    };
    let mut writer = BufWriter::with_capacity(STARTUP_BUF_CAPACITY, file);
    let _ = writer.write_all(b"--- Startup times for process: ");
    let _ = writer.write_all(process);
    let _ = writer.write_all(b" ---\n");
    STARTUP_LOG.with(|cell| {
        *cell.borrow_mut() = Some(writer);
    });
    true
}

/// `time_push()`: the time since the last message, and the time now.
pub fn push() -> (u64, u64) {
    let now = os_hrtime();
    let relative = now.wrapping_sub(g_prev_time());
    set_g_prev_time(now);
    (relative, now)
}

/// `time_msg()`: writes `message` when there is a report. `start` is when its source began.
pub fn show_message(message: &CStr, start: Option<u64>) {
    write_startup_message(message.to_bytes(), start);
}

/// # Safety
/// `message` is a valid NUL-terminated C string and `start` is null or readable.
pub(crate) fn startup_message_internal(message: *const u8, start: *const u64) {
    if STARTUP_LOG.with(|cell| cell.borrow().is_none()) {
        return;
    }
    // SAFETY: `message` is a valid NUL-terminated C string and `start` is null or readable.
    let (msg_bytes, src_start) = unsafe {
        (
            CStr::from_ptr(message.cast()).to_bytes(),
            start.as_ref().copied(),
        )
    };
    write_startup_message(msg_bytes, src_start);
}

/// # Safety
/// `message` must be a valid NUL-terminated C string and `start` null or readable.
pub unsafe fn reovim_startup_message(message: *const u8, start: *const u64) {
    startup_message_internal(message, start)
}

pub(crate) fn reovim_startup_start(message: *const u8) {
    let active = STARTUP_LOG.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(writer) = guard.as_mut() else {
            return false;
        };
        let now = os_hrtime();
        set_g_start_time(now);
        set_g_prev_time(now);
        let _ = writer.write_all(STARTUP_HEADER);
        true
    });
    if active {
        startup_message_internal(message, core::ptr::null());
    }
}

pub(crate) fn reovim_startup_init(path: *const u8, process: *const u8) {
    // SAFETY: `path` and `process` are valid NUL-terminated C strings on the editor thread.
    let ok = unsafe {
        let path_bytes = CStr::from_ptr(path.cast()).to_bytes();
        let process_bytes = CStr::from_ptr(process.cast()).to_bytes();
        if init_startup_log(path_bytes, process_bytes) {
            true
        } else {
            fprintf(
                reovim_profile_stderr(),
                reovim_text_gettext(reovim_base::errors::E_NOTOPEN.as_ptr().cast()),
                path,
            );
            false
        }
    };
    if ok {
        set_time_fd_active(true);
    }
}

/// Flushes and closes the `--startuptime` log installed by `reovim_startup_init`.
pub extern "C" fn reovim_startup_finish() {
    if STARTUP_LOG.with(|cell| cell.borrow().is_none()) {
        return;
    }
    write_startup_message(b"--- NVIM STARTED ---\n", None);
    STARTUP_LOG.with(|cell| {
        cell.borrow_mut().take();
    });
    set_time_fd_active(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_startup_line_matches_neovim_startuptime_columns() {
        let plain = format_startup_line(1_000_000, 1_500_000, 2_250_000, None, b"init");
        assert_eq!(plain, b"001.250  000.750: init\n");

        let sourced = format_startup_line(
            1_000_000,
            1_500_000,
            3_500_000,
            Some(1_250_000),
            b"sourcing init.lua",
        );
        assert_eq!(sourced, b"002.500  002.250  002.000: sourcing init.lua\n");
    }
}
