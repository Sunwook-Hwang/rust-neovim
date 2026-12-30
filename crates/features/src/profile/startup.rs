//! Startup report timing, buffer ownership and cleanup remain on the editor thread.
use super::*;
use crate::profile_retired::{
    g_prev_time, g_start_time, os_hrtime, set_g_prev_time, set_g_start_time,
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

pub(crate) fn reovim_startup_start(message: &CStr) {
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
        show_message(message, None);
    }
}

/// `time_init()`: opens the report at `path` for the process `process`.
pub(crate) fn reovim_startup_init(path: &CStr, process: &CStr) {
    if init_startup_log(path.to_bytes(), process.to_bytes()) {
        reovim_base::editor_globals::set_startup_is_timed(true);
    } else {
        // The messages have no translation yet: the locale is set later.
        let mut text = reovim_base::errors::E_NOTOPEN.to_bytes().to_vec();
        if let Some(at) = text.windows(2).position(|pair| pair == b"%s") {
            text.splice(at..at + 2, path.to_bytes().iter().copied());
        }
        let _ = std::io::stderr().write_all(&text);
    }
}

/// Flushes and closes the `--startuptime` log that `reovim_startup_init` opened.
pub extern "C" fn reovim_startup_finish() {
    if STARTUP_LOG.with(|cell| cell.borrow().is_none()) {
        return;
    }
    write_startup_message(b"--- NVIM STARTED ---\n", None);
    STARTUP_LOG.with(|cell| {
        cell.borrow_mut().take();
    });
    reovim_base::editor_globals::set_startup_is_timed(false);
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
