//! Retired `src/nvim/log.c` symbols, backed directly by `crate::logging`.

use super::{records, retired_prep, trace};
use core::ffi::{CStr, c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::AtomicI16;
use reovim_base::SyncCell;

const MAXPATHL: usize = 4096;
#[allow(dead_code)]
const IOSIZE: usize = 1025;
const K_XDG_STATE_HOME: i32 = 3;
const VV_SEND_SERVER: i32 = 28;
const LOGLVL_WRN: i32 = 3;
const OFF_G_STATS_LOG_SKIP: usize = 16;

static LOG_FILE_PATH: SyncCell<[c_char; MAXPATHL + 1]> = SyncCell::new([0; MAXPATHL + 1]);

use crate::ffi::libc_ext::fputs;
use crate::os_time::entry_os_localtime as os_localtime;
use crate::paths::path_tail;
use crate::runtime_rs::uv::{error::UvError, legacy, os};
use crate::startup::globals_retired::g_stats;
#[cfg(feature = "exitfree")]
use crate::startup::shutdown::exitfree::entered_free_all_mem;
use crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str as get_vim_var_str;

use crate::environment::access::reovim_os_getenv_buf as os_getenv_buf;
#[cfg(unix)]
use crate::ffi::libc_ext::backtrace;
use crate::ffi::libc_ext::{stderr, stdout, strerror, strftime};

unsafe extern "C" fn reovim_log_payload_str(
    file: *mut c_void,
    record: *const records::Record,
) -> i32 {
    unsafe { fputs((*record).format, file) }
}

unsafe extern "C" fn reovim_log_recursive(name: *const u8, line: i32) {
    let mut buf = [0u8; 256];
    unsafe {
        let who = if name.is_null() {
            std::borrow::Cow::Borrowed("(null)")
        } else {
            core::ffi::CStr::from_ptr(name.cast()).to_string_lossy()
        };
        let n = retired_prep::format_recursive_log_error(&mut buf, &who, line);
        crate::message::msg_schedule_semsg_bytes(&buf[..n]);
    }
}

unsafe extern "C" fn reovim_log_timestamp(out: *mut u8, size: usize, millis: *mut i32) -> bool {
    let mut local_time = [0u64; 16];
    unsafe {
        if os_localtime(local_time.as_mut_ptr().cast()).is_null() {
            return false;
        }
        if strftime(
            out,
            size,
            c"%Y-%m-%dT%H:%M:%S".as_ptr().cast(),
            local_time.as_ptr().cast(),
        ) == 0
        {
            return false;
        }
        *millis = os::wall_clock_millis().unwrap_or(0);
        true
    }
}

unsafe extern "C" fn reovim_log_identity(
    buf: *mut u8,
    size: usize,
    parent: *mut *const u8,
    server: *mut *const u8,
) {
    unsafe {
        *parent = path_tail(os_getenv_buf(c"NVIM".as_ptr().cast(), buf, size));
        *server = path_tail(get_vim_var_str(VV_SEND_SERVER));
    }
}

unsafe fn log_output(scratch: *mut u8, size: usize) -> records::Output {
    records::Output {
        ui: reovim_base::editor_globals::ui_client_channel_id() != 0,
        scratch,
        capacity: size,
        time: reovim_log_timestamp,
        identity: reovim_log_identity,
    }
}

unsafe extern "C" fn reovim_log_emit_str(
    file: *mut c_void,
    record: *const records::Record,
) -> bool {
    let mut scratch = [0u8; MAXPATHL];
    unsafe {
        let output = log_output(scratch.as_mut_ptr(), scratch.len());
        records::reovim_log_write_record(file, &*record, &output, reovim_log_payload_str)
    }
}

unsafe extern "C" fn reovim_warn_log_dir(dir: *const c_char, error: c_int) {
    let mut buf = [0u8; 512];
    unsafe {
        let dir_s = super::cstr_lossy(dir.cast());
        let err_s = UvError(error).message();
        let n = retired_prep::format_log_dir_warning(&mut buf, &dir_s, &err_s);
        let _ = log_text(
            LOGLVL_WRN,
            None,
            Some(c"reovim_warn_log_dir"),
            139,
            true,
            CStr::from_bytes_until_nul(&buf[..=n]).unwrap_or_default(),
        );
    }
}

unsafe extern "C" fn reovim_log_open_failed() {
    let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    let mut scratch = [0u8; MAXPATHL];
    unsafe {
        let cause = strerror(err);
        let output = log_output(scratch.as_mut_ptr(), scratch.len());
        records::reovim_log_notice(
            stderr,
            c"open_log_file".as_ptr().cast(),
            147,
            cause,
            LOG_FILE_PATH.get().cast_const().cast(),
            &output,
        );
    }
}

pub(super) fn log_text(
    level: i32,
    context: Option<&CStr>,
    function: Option<&CStr>,
    line: i32,
    eol: bool,
    text: &CStr,
) -> bool {
    let or_null = |s: Option<&CStr>| s.map_or(ptr::null(), |s| s.as_ptr().cast());
    let record = records::Record {
        level,
        context: or_null(context),
        function: or_null(function),
        line,
        newline: eol,
        format: text.as_ptr().cast(),
        args: ptr::null_mut(),
    };
    // SAFETY: The record's strings are borrowed for this call, the streams are the process's own
    // stdio, and the skip counter is an aligned `i16` inside `g_stats` that only the logger writes.
    unsafe {
        let streams = records::Streams {
            out: stdout,
            err: stderr,
            open: open_log_file,
            emit: reovim_log_emit_str,
            payload: reovim_log_payload_str,
            recursive: reovim_log_recursive,
        };
        #[cfg(feature = "exitfree")]
        let cleanup = entered_free_all_mem.load(core::sync::atomic::Ordering::Acquire);
        #[cfg(not(feature = "exitfree"))]
        let cleanup = false;
        let skipped = AtomicI16::from_ptr(
            g_stats
                .get()
                .cast::<u8>()
                .add(OFF_G_STATS_LOG_SKIP)
                .cast::<i16>(),
        );
        records::reovim_logmsg(
            &record,
            &streams,
            skipped,
            reovim_base::editor_globals::g_min_log_level(),
            cleanup,
        )
    }
}

/// # Safety
/// Called once during editor startup.
pub unsafe extern "C" fn log_init() {
    unsafe {
        records::reovim_log_init(
            LOG_FILE_PATH.get().cast(),
            MAXPATHL + 1,
            K_XDG_STATE_HOME,
            reovim_warn_log_dir,
        );
    }
}

pub extern "C" fn log_lock() {
    records::reovim_log_lock();
}

pub extern "C" fn log_unlock() {
    records::reovim_log_unlock();
}

/// # Safety
/// `loop_` points to a live `uv_loop_t`.
pub unsafe extern "C" fn log_uv_handles(loop_: *mut c_void) {
    unsafe {
        super::reovim_log_uv_handles(
            loop_,
            stdout,
            stderr,
            log_lock,
            log_unlock,
            open_log_file,
            legacy::print_all_handles,
        );
    }
}

/// # Safety
/// Returns an open `FILE *` or `stderr`.
pub unsafe extern "C" fn open_log_file() -> *mut c_void {
    unsafe {
        super::reovim_open_log_file(
            LOG_FILE_PATH.get().cast_const().cast(),
            stderr,
            reovim_log_open_failed,
        )
    }
}

#[cfg(unix)]
#[allow(dead_code)]
unsafe extern "C" fn reovim_log_trace_header(
    file: *mut c_void,
    function: *const c_char,
    line: i32,
) {
    let mut scratch = [0u8; MAXPATHL];
    unsafe {
        let output = log_output(scratch.as_mut_ptr(), scratch.len());
        records::reovim_log_notice(
            file,
            function.cast(),
            line,
            ptr::null(),
            ptr::null(),
            &output,
        );
    }
}

/// # Safety
/// `log_file` is a valid `FILE *` and `func_name` is a NUL-terminated string.
#[cfg(unix)]
#[allow(dead_code)]
pub unsafe extern "C" fn log_callstack_to_file(
    log_file: *mut c_void,
    func_name: *const c_char,
    line_num: i32,
) {
    let mut exe = [0 as c_char; MAXPATHL];
    unsafe {
        let host = trace::Trace {
            out: stdout,
            err: stderr,
            capture: backtrace,
            header: reovim_log_trace_header,
            chunk_size: IOSIZE - 2,
        };
        trace::reovim_log_callstack_to_file(
            log_file,
            func_name,
            line_num,
            exe.as_mut_ptr(),
            exe.len(),
            &host,
        );
    }
}

/// # Safety
/// `func_name` is a NUL-terminated string.
#[cfg(unix)]
#[allow(dead_code)]
pub unsafe extern "C" fn log_callstack(func_name: *const c_char, line_num: i32) {
    unsafe {
        trace::reovim_log_callstack(func_name, line_num, open_log_file, log_callstack_to_file);
    }
}
