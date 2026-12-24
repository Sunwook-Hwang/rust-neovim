//! The file the editor logs to: finding one at startup, and writing records to it.
use core::ffi::{CStr, c_void};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicI16, Ordering};
use std::ffi::CString;
use std::fs::File;
use std::io::{self, Write};
use std::sync::OnceLock;

use crate::environment::access::{getenv_bytes, os_setenv};
use crate::environment::{expand, stdpaths};
use crate::ffi::libc_ext::{fclose, fopen, stderr, strftime};
use crate::filesystem::{operations, os_isdir};
use crate::os_time::entry_os_localtime as os_localtime;
use crate::paths::native::path_tail_slice;
use crate::runtime_rs::uv::{error::UvError, legacy, os};
use crate::startup::globals_retired::g_stats;
use reovim_base::logging_records::{LogLock, Record, Writing, instance_name};

const K_XDG_STATE_HOME: usize = 3;
const LOGLVL_WRN: i32 = 3;
const LOGLVL_ERR: i32 = 4;
const OFF_G_STATS_LOG_SKIP: usize = 16;

/// The log of this editor: unset until startup has looked for one, `None` when no file can be written.
static LOG_FILE: OnceLock<Option<CString>> = OnceLock::new();

fn append_to(path: &CStr) -> io::Result<File> {
    let path = crate::fileio::retired::bytes_to_path(path.to_bytes())
        .ok_or(io::ErrorKind::InvalidFilename)?;
    File::options().append(true).create(true).open(path)
}

fn can_append_to(path: &CStr) -> bool {
    !path.is_empty() && append_to(path).is_ok()
}

/// Finds the log and says so in `$NVIM_LOG_FILE`: the file named there, `nvim.log` in the state directory, or
/// `nvim.log` in the current directory. `$__NVIM_LOG_FILE_WANT` is the file that could not be used.
fn find_log_file() -> Option<CString> {
    let variable = c"$NVIM_LOG_FILE";
    let requested = CString::new(expand::expand_env_owned(variable)).unwrap_or_default();
    let is_set = requested.as_c_str() != variable;
    if is_set {
        if !os_isdir(&requested) && can_append_to(&requested) {
            return Some(requested);
        }
        os_setenv(c"__NVIM_LOG_FILE_WANT", &requested, true);
    }
    let home = stdpaths::get_xdg_home_bytes(K_XDG_STATE_HOME).unwrap_or_default();
    let made = operations::mkdir_recurse(&CString::new(home).unwrap_or_default(), 0o700);
    let default = stdpaths::user_state_subpath(c"nvim.log", 0, true);
    let mut path = CString::new(default).unwrap_or_default();
    if !can_append_to(&path) {
        if !is_set {
            os_setenv(c"__NVIM_LOG_FILE_WANT", &path, true);
        }
        path = c"nvim.log".to_owned();
    }
    // Upstream reopens even a successful default path before publishing it.
    if !can_append_to(&path) {
        return None;
    }
    os_setenv(c"NVIM_LOG_FILE", &path, true);
    if let Err(error) = made {
        super::log_line(
            LOGLVL_WRN,
            c"log_path_init",
            line!(),
            true,
            format_args!(
                "Failed to create directory {} for writing logs: {}",
                error.failed.to_string_lossy(),
                UvError(error.status).message()
            ),
        );
    }
    Some(path)
}

/// Finds the log file. Until then records are only counted.
pub fn log_init() {
    let path = find_log_file();
    let _ = LOG_FILE.set(path);
}

/// The log opened for one record, or `None`, for the standard error, after saying there why.
fn open_log() -> Option<File> {
    let path = LOG_FILE.get().and_then(Option::as_deref);
    let error = match path.map(append_to) {
        Some(Ok(file)) => return Some(file),
        Some(Err(error)) => error,
        None => io::Error::last_os_error(),
    };
    let cause = error.to_string();
    let cause = cause.split(" (os error").next().unwrap_or_default();
    let mut text = format!("failed to open $NVIM_LOG_FILE ({cause}): ").into_bytes();
    text.extend_from_slice(path.unwrap_or_default().to_bytes());
    write_record(
        None,
        &Record {
            level: LOGLVL_ERR,
            context: None,
            function: Some(c"open_log_file"),
            line: line!() as i32,
            newline: true,
            text: &text,
        },
    );
    None
}

/// The local time to the second, and the milliseconds after it.
fn timestamp() -> Option<(Vec<u8>, i32)> {
    let mut local_time = [0u64; 16];
    let mut text = [0u8; 20];
    // SAFETY: `local_time` has room for a `struct tm`, and `strftime` writes at most the size of `text`.
    let len = unsafe {
        if os_localtime(local_time.as_mut_ptr().cast()).is_null() {
            return None;
        }
        strftime(
            text.as_mut_ptr(),
            text.len(),
            c"%Y-%m-%dT%H:%M:%S".as_ptr().cast(),
            local_time.as_ptr().cast(),
        )
    };
    (len != 0).then(|| (text[..len].to_vec(), os::wall_clock_millis().unwrap_or(0)))
}

/// The names of the parent instance and of the server of this one, without their directories.
fn identity() -> (Vec<u8>, Vec<u8>) {
    let parent = getenv_bytes(c"NVIM").unwrap_or_default();
    // SAFETY: `v:servername` is a NUL-terminated string that lives until it is set again.
    let server = unsafe {
        CStr::from_ptr(crate::event::libuv_proc::retired::reovim_server_primary().cast())
    };
    (
        path_tail_slice(&parent).to_vec(),
        path_tail_slice(server.to_bytes()).to_vec(),
    )
}

fn write_record(file: Option<File>, record: &Record<'_>) -> bool {
    let Some((time, millis)) = timestamp() else {
        return false;
    };
    let is_ui = reovim_base::editor_globals::ui_client_channel_id() != 0;
    let Some(line) = record.format((&time, millis), &instance_name(is_ui, identity)) else {
        return false;
    };
    match file {
        Some(mut file) => file.write_all(&line).is_ok(),
        None => io::stderr().lock().write_all(&line).is_ok(),
    }
}

/// How many records were not written, as `nvim__stats()` shows it.
fn skipped() -> &'static AtomicI16 {
    // SAFETY: The aligned `i16` at this offset of the static `g_stats` is written by the logger only.
    unsafe {
        AtomicI16::from_ptr(
            g_stats
                .get()
                .cast::<u8>()
                .add(OFF_G_STATS_LOG_SKIP)
                .cast::<i16>(),
        )
    }
}

/// Nothing of the editor is left to write a record with.
#[cfg(feature = "exitfree")]
fn abort_in_cleanup(record: &Record<'_>) -> ! {
    let or_null = |name: Option<&CStr>| name.unwrap_or(c"(null)").to_string_lossy().into_owned();
    let mut line = format!(
        "FATAL: error in free_all_mem\n {} {} {}: ",
        or_null(record.context),
        or_null(record.function),
        record.line
    )
    .into_bytes();
    line.extend_from_slice(record.text);
    if record.newline {
        line.push(b'\n');
    }
    let _ = io::stderr().lock().write_all(&line);
    std::process::abort()
}

pub(super) fn log(record: &Record<'_>) -> bool {
    static REPORTED_RECURSION: AtomicBool = AtomicBool::new(false);
    if LOG_FILE.get().is_none() {
        skipped().fetch_add(1, Ordering::Relaxed);
        return false;
    }
    if record.level < reovim_base::editor_globals::g_min_log_level() {
        return false;
    }
    #[cfg(feature = "exitfree")]
    if crate::startup::shutdown::exitfree::entered_free_all_mem.load(Ordering::Acquire) {
        abort_in_cleanup(record);
    }
    let lock = LogLock::new();
    let Some(_writing) = Writing::begin(&lock) else {
        if !REPORTED_RECURSION.swap(true, Ordering::Relaxed) {
            let who = record.function.or(record.context).unwrap_or(c"(null)");
            let who = who.to_string_lossy();
            let text = format!("E5430: {who}:{}: recursive log!", record.line);
            crate::message::msg_schedule_semsg_bytes(text.as_bytes());
        }
        skipped().fetch_add(1, Ordering::Relaxed);
        return false;
    };
    write_record(open_log(), record)
}

/// Writes the handles that are left in an event loop to the log.
///
/// # Safety
/// `event_loop` points to a live `uv_loop_t`.
pub unsafe fn log_uv_handles(event_loop: *mut c_void) {
    let _lock = LogLock::new();
    let path = open_log().and(LOG_FILE.get().and_then(Option::as_deref));
    // SAFETY: libuv prints the live loop to a stream that is open until the end of this block.
    unsafe {
        let file = path.map_or(ptr::null_mut(), |path| {
            fopen(path.as_ptr().cast(), c"a".as_ptr().cast())
        });
        legacy::print_all_handles(event_loop, if file.is_null() { stderr } else { file });
        if !file.is_null() {
            fclose(file);
        }
    }
}
