//! Retired `src/nvim/log.c` symbols, backed directly by `crate::logging`.

use super::{records, retired_prep, trace};
use core::ffi::{c_char, c_int, c_void};
use core::ptr;

const MAXPATHL: usize = 4096;
const IOSIZE: usize = 1025;
const K_XDG_STATE_HOME: i32 = 3;
const VV_SEND_SERVER: i32 = 28;
const LOGLVL_WRN: i32 = 3;
const OFF_G_STATS_LOG_SKIP: usize = 16;

static mut LOG_FILE_PATH: [c_char; MAXPATHL + 1] = [0; MAXPATHL + 1];

#[repr(C)]
struct UvTimeval64 {
    tv_sec: i64,
    tv_usec: i32,
}

use crate::ffi::libc_ext::fputs;
use crate::ffi::libuv::uv_strerror;
#[cfg(feature = "exitfree")]
use crate::foundations::memory_retired::exitfree::entered_free_all_mem;
use crate::os_time::entry_os_localtime as os_localtime;
use crate::paths::path_tail;
use crate::startup::globals_retired::{g_min_log_level, g_stats, ui_client_channel_id};
use crate::value::expression::evaluator::vars::retired::entry_get_vim_var_str as get_vim_var_str;

unsafe extern "C" {
    #[cfg_attr(target_os = "macos", link_name = "__stdoutp")]
    static stdout: *mut c_void;
    #[cfg_attr(target_os = "macos", link_name = "__stderrp")]
    static stderr: *mut c_void;

    fn strftime(out: *mut u8, max: usize, fmt: *const u8, tm: *const c_void) -> usize;
    fn strerror(errnum: c_int) -> *mut u8;
    fn uv_gettimeofday(tv: *mut UvTimeval64) -> c_int;
    fn uv_print_all_handles(loop_: *mut c_void, stream: *mut c_void);
    fn os_getenv_buf(name: *const u8, buf: *mut u8, bufsize: usize) -> *const u8;
    #[cfg(unix)]
    fn backtrace(array: *mut *mut c_void, size: c_int) -> c_int;
}

unsafe extern "C" fn reovim_log_payload_str(
    file: *mut c_void,
    record: *const records::Record,
) -> i32 {
    unsafe { fputs((*record).format, file) }
}

unsafe extern "C" fn reovim_log_recursive(name: *const u8, line: i32) {
    let mut buf = [0u8; 256];
    let n = retired_prep::format_recursive_log_error(&mut buf, name, line);
    unsafe {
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
        let mut t = UvTimeval64 {
            tv_sec: 0,
            tv_usec: 0,
        };
        *millis = if uv_gettimeofday(&mut t) == 0 {
            t.tv_usec / 1000
        } else {
            0
        };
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
        ui: unsafe { *((&raw const ui_client_channel_id).cast::<u64>()) != 0 },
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
        let n = retired_prep::format_log_dir_warning(&mut buf, dir.cast(), uv_strerror(error));
        let _ = log_text(
            LOGLVL_WRN,
            ptr::null(),
            c"reovim_warn_log_dir".as_ptr().cast(),
            139,
            true,
            buf[..=n].as_ptr(),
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
            (&raw const LOG_FILE_PATH).cast(),
            &output,
        );
    }
}

pub(super) unsafe fn log_text(
    level: i32,
    context: *const u8,
    function: *const u8,
    line: i32,
    eol: bool,
    text: *const u8,
) -> bool {
    let record = records::Record {
        level,
        context,
        function,
        line,
        newline: eol,
        format: text,
        args: ptr::null_mut(),
    };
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
        let cleanup = entered_free_all_mem;
        #[cfg(not(feature = "exitfree"))]
        let cleanup = false;
        let skipped = (&raw mut g_stats)
            .cast::<u8>()
            .add(OFF_G_STATS_LOG_SKIP)
            .cast::<i16>();
        records::reovim_logmsg(
            &record,
            &streams,
            skipped,
            *((&raw const g_min_log_level).cast::<i32>()),
            cleanup,
        )
    }
}

/// # Safety
/// Called once during editor startup.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn log_init() {
    unsafe {
        records::reovim_log_init(
            (&raw mut LOG_FILE_PATH).cast(),
            MAXPATHL + 1,
            K_XDG_STATE_HOME,
            reovim_warn_log_dir,
        );
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn log_lock() {
    records::reovim_log_lock();
}

#[unsafe(no_mangle)]
pub extern "C" fn log_unlock() {
    records::reovim_log_unlock();
}

/// # Safety
/// `loop_` points to a live `uv_loop_t`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn log_uv_handles(loop_: *mut c_void) {
    unsafe {
        super::reovim_log_uv_handles(
            loop_,
            stdout,
            stderr,
            log_lock,
            log_unlock,
            open_log_file,
            uv_print_all_handles,
        );
    }
}

/// # Safety
/// Returns an open `FILE *` or `stderr`.
pub unsafe extern "C" fn open_log_file() -> *mut c_void {
    unsafe {
        super::reovim_open_log_file(
            (&raw const LOG_FILE_PATH).cast(),
            stderr,
            reovim_log_open_failed,
        )
    }
}

#[cfg(unix)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn log_callstack(func_name: *const c_char, line_num: i32) {
    unsafe {
        trace::reovim_log_callstack(func_name, line_num, open_log_file, log_callstack_to_file);
    }
}
