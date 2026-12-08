//! Startup report timing, buffer ownership and cleanup remain on the editor thread.
use super::*;
use crate::ffi::libc_ext::{fclose, fopen, fprintf, setvbuf};
use crate::profile_retired::{
    IOFBF, g_prev_time, g_start_time, os_hrtime, reovim_profile_stderr, reovim_text_gettext,
    startuptime_buf, xfree, xmalloc,
};
use crate::runtime_rs::uv::error::UvError;
use core::ffi::CStr;
use std::io::Write as _;

const STARTUP_HEADER: &CStr = c"\ntimes in msec\n clock   self+sourced   self:  sourced script\n clock   elapsed:              other lines\n\n";

#[inline]
fn time_fd_slot() -> *mut *mut c_void {
    crate::startup::globals_retired::time_fd
        .get()
        .cast::<*mut c_void>()
}

/// Pure Safe Rust formatter for one `--startuptime` report line (NUL-terminated).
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
    out.push(0);
    out
}

/// # Safety
/// Relative/start outputs and Native global previous timer are live and writable.
pub unsafe extern "C" fn reovim_startup_push(relative: *mut u64, start: *mut u64) {
    // SAFETY: Caller passes writable `relative`/`start` pointers on the editor thread.
    unsafe {
        let now = os_hrtime();
        *relative = now.wrapping_sub(*g_prev_time.get());
        *start = now;
        *g_prev_time.get() = now;
    }
}

/// # Safety
/// Previous timer is the Native editor-thread startup counter.
pub unsafe extern "C" fn reovim_startup_pop(time: u64, previous: *mut u64) {
    // SAFETY: Caller passes a writable timer pointer on the editor thread.
    unsafe {
        *previous = (*previous).wrapping_sub(time);
    }
}

/// # Safety
/// Message and optional start timer are readable Native storage.
pub unsafe extern "C" fn reovim_startup_message(message: *const u8, start: *const u64) {
    // SAFETY: `message` is a valid NUL-terminated C string and `start` is null or readable.
    unsafe {
        let fd = *time_fd_slot();
        if fd.is_null() {
            return;
        }
        let now = os_hrtime();
        let src_start = if start.is_null() { None } else { Some(*start) };
        let msg_bytes = CStr::from_ptr(message.cast()).to_bytes();
        let line = format_startup_line(
            *g_start_time.get(),
            *g_prev_time.get(),
            now,
            src_start,
            msg_bytes,
        );
        *g_prev_time.get() = now;
        fprintf(fd, c"%s".as_ptr().cast(), line.as_ptr());
    }
}

/// # Safety
/// Native startup stream, timer pointers and message follow the report contract.
pub unsafe extern "C" fn reovim_startup_start(message: *const u8) {
    // SAFETY: `message` is a valid NUL-terminated C string and `time_fd` is editor-thread owned.
    unsafe {
        let fd = *time_fd_slot();
        if fd.is_null() {
            return;
        }
        let now = os_hrtime();
        *g_start_time.get() = now;
        *g_prev_time.get() = now;
        fprintf(fd, STARTUP_HEADER.as_ptr().cast());
        reovim_startup_message(message, core::ptr::null());
    }
}

/// # Safety
/// Path/process are borrowed C strings and the Native allocation services are valid.
pub unsafe extern "C" fn reovim_startup_init(path: *const u8, process: *const u8) {
    // SAFETY: `path` and `process` are valid NUL-terminated C strings on the editor thread.
    unsafe {
        let slot = time_fd_slot();
        *slot = fopen(path, c"a".as_ptr().cast());
        if (*slot).is_null() {
            fprintf(
                reovim_profile_stderr(),
                reovim_text_gettext(
                    (&raw const crate::startup::globals_retired::e_notopen).cast::<u8>(),
                ),
                path,
            );
            return;
        }
        *startuptime_buf.get() = xmalloc(8193).cast();
        let result = setvbuf(*slot, *startuptime_buf.get(), IOFBF, 8193);
        if result != 0 {
            xfree((*startuptime_buf.get()).cast());
            *startuptime_buf.get() = core::ptr::null_mut();
            fclose(*slot);
            *slot = core::ptr::null_mut();
            fprintf(
                reovim_profile_stderr(),
                c"time_init: setvbuf failed: %d %s".as_ptr().cast(),
                result,
                UvError(result).name_ptr(),
            );
            return;
        }
        fprintf(
            *slot,
            c"--- Startup times for process: %s ---\n".as_ptr().cast(),
            process,
        );
    }
}

/// # Safety
/// Stream and buffered allocation are the ones installed by Native startup_init.
pub unsafe extern "C" fn reovim_startup_finish() {
    // SAFETY: Closes and frees the stream/buffer installed by `reovim_startup_init`.
    unsafe {
        let slot = time_fd_slot();
        if (*slot).is_null() {
            return;
        }
        debug_assert!(!(*startuptime_buf.get()).is_null());
        reovim_startup_message(c"--- NVIM STARTED ---\n".as_ptr().cast(), core::ptr::null());
        fclose(*slot);
        *slot = core::ptr::null_mut();
        xfree((*startuptime_buf.get()).cast());
        *startuptime_buf.get() = core::ptr::null_mut();
    }
}

pub use reovim_startup_push as time_push;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_startup_line_matches_neovim_startuptime_columns() {
        let plain = format_startup_line(1_000_000, 1_500_000, 2_250_000, None, b"init");
        assert_eq!(plain, b"001.250  000.750: init\n\0");

        let sourced = format_startup_line(
            1_000_000,
            1_500_000,
            3_500_000,
            Some(1_250_000),
            b"sourcing init.lua",
        );
        assert_eq!(sourced, b"002.500  002.250  002.000: sourcing init.lua\n\0");
    }
}
