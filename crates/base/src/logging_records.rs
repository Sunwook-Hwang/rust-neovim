//! Recursive logger entry, prefix formatting and lifetime of the output stream.
use core::ffi::{CStr, c_char, c_void};
use core::ptr;
use std::cell::RefCell;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI16, Ordering};
use std::sync::{Mutex, MutexGuard};

use crate::libc_ext::{fclose, fflush, fprintf, fwrite};

static INITIALIZED: AtomicBool = AtomicBool::new(false);
static MUTEX: Mutex<()> = Mutex::new(());
thread_local! {
    static HELD: RefCell<Option<(MutexGuard<'static, ()>, usize)>> = const { RefCell::new(None) };
}
static IN_RECORD: AtomicBool = AtomicBool::new(false);
static REPORTED_RECURSION: AtomicBool = AtomicBool::new(false);

pub fn reovim_log_lock() {
    HELD.with_borrow_mut(|held| match held {
        Some((_, depth)) => *depth += 1,
        None => *held = Some((MUTEX.lock().unwrap_or_else(|e| e.into_inner()), 1)),
    });
}

pub fn reovim_log_unlock() {
    HELD.with_borrow_mut(|held| match held {
        Some((_, 1)) => *held = None,
        Some((_, depth)) => *depth -= 1,
        None => std::process::abort(),
    });
}

/// # Safety
/// The path buffer and warning sink belong to this editor's startup invocation.
pub unsafe fn reovim_log_init(
    path: *mut c_char,
    size: usize,
    state: i32,
    warn: unsafe extern "C" fn(*const c_char, i32),
) {
    // SAFETY: caller supplies the startup log path buffer and warning callback.
    unsafe { crate::upcalls::reovim_upcall_l0_log_path_init(path, size, state, warn) };
    INITIALIZED.store(true, Ordering::Release);
}

#[repr(C)]
pub struct Record {
    pub level: i32,
    pub context: *const u8,
    pub function: *const u8,
    pub line: i32,
    pub newline: bool,
    pub format: *const u8,
    pub args: *mut c_void,
}
#[repr(C)]
pub struct Streams {
    pub out: *mut c_void,
    pub err: *mut c_void,
    pub open: unsafe extern "C" fn() -> *mut c_void,
    pub emit: unsafe extern "C" fn(*mut c_void, *const Record) -> bool,
    pub payload: unsafe extern "C" fn(*mut c_void, *const Record) -> i32,
    pub recursive: unsafe extern "C" fn(*const u8, i32),
}

/// # Safety
/// The record's strings and native va_list live until this call returns, and the
/// stream operations accept the record and the streams they are given.
pub unsafe fn reovim_logmsg(
    record: &Record,
    streams: &Streams,
    skipped: &AtomicI16,
    min_level: i32,
    in_cleanup: bool,
) -> bool {
    // SAFETY: `record`, `streams`, and `skipped` follow the active editor's logging ABI contract.
    unsafe {
        if !INITIALIZED.load(Ordering::Acquire) {
            skipped.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        if record.level < min_level {
            return false;
        }
        if in_cleanup {
            fprintf(
                streams.err,
                c"FATAL: error in free_all_mem\n %s %s %d: ".as_ptr().cast(),
                record.context,
                record.function,
                record.line,
            );
            (streams.payload)(streams.err, record);
            if record.newline {
                fwrite(b"\n".as_ptr().cast(), 1, 1, streams.err);
            }
            std::process::abort();
        }
        reovim_log_lock();
        if IN_RECORD.swap(true, Ordering::Relaxed) {
            if !REPORTED_RECURSION.swap(true, Ordering::Relaxed) {
                let name = if record.function.is_null() {
                    record.context
                } else {
                    record.function
                };
                (streams.recursive)(name, record.line);
            }
            skipped.fetch_add(1, Ordering::Relaxed);
            reovim_log_unlock();
            return false;
        }
        let stream = (streams.open)();
        let ok = (streams.emit)(stream, record);
        if stream != streams.out && stream != streams.err {
            fclose(stream);
        }
        IN_RECORD.store(false, Ordering::Relaxed);
        reovim_log_unlock();
        ok
    }
}

type Identity = unsafe extern "C" fn(*mut u8, usize, *mut *const u8, *mut *const u8);
static INSTANCE: Mutex<[u8; 32]> = Mutex::new([0; 32]);

fn write_fixed_cstr(dst: &mut [u8; 32], parts: &[&[u8]]) {
    *dst = [0; 32];
    let mut pos = 0usize;
    let limit = dst.len() - 1;
    for part in parts {
        let take = part.len().min(limit - pos);
        dst[pos..pos + take].copy_from_slice(&part[..take]);
        pos += take;
    }
}

fn format_instance_name(ui: bool, parent: &[u8], server: &[u8], pid: i64) -> [u8; 32] {
    let mut out = [0u8; 32];
    if !parent.is_empty() {
        let prefix: &[u8] = if ui { b"ui/c/" } else { b"c/" };
        write_fixed_cstr(&mut out, &[prefix, parent]);
    } else if !server.is_empty() {
        let prefix: &[u8] = if ui { b"ui/" } else { b"" };
        write_fixed_cstr(&mut out, &[prefix, server]);
    } else {
        let prefix = if ui { "ui" } else { "?" };
        let formatted = format!("{prefix}.{pid:<5}");
        write_fixed_cstr(&mut out, &[formatted.as_bytes()]);
    }
    out
}

fn level_tag(level: i32) -> Option<&'static [u8]> {
    match level {
        1 => Some(b"DBG"),
        2 => Some(b"INF"),
        3 => Some(b"WRN"),
        4 => Some(b"ERR"),
        _ => None,
    }
}

fn format_log_header(
    level: &[u8],
    timestamp: &[u8],
    millis: i32,
    name: &[u8],
    context: Option<&[u8]>,
    function: Option<&[u8]>,
    line: i32,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(96);
    out.extend_from_slice(level);
    out.push(b' ');
    out.extend_from_slice(timestamp);
    let _ = write!(out, ".{millis:03} ");
    out.extend_from_slice(name);
    if name.len() < 10 {
        out.extend(core::iter::repeat_n(b' ', 10 - name.len()));
    }
    out.push(b' ');
    match function {
        Some(func) if line != -1 => {
            if let Some(ctx) = context {
                out.extend_from_slice(ctx);
            }
            out.extend_from_slice(func);
            let _ = write!(out, ":{line}: ");
        }
        _ => {
            out.extend_from_slice(context.unwrap_or(b"?:"));
        }
    }
    out
}

fn instance_name(ui: bool, scratch: &mut [u8], identity: Identity) -> [u8; 32] {
    let cached = *INSTANCE.lock().unwrap_or_else(|e| e.into_inner());
    if !ui && !matches!(cached[0], 0 | b'?') {
        return cached;
    }
    let mut parent = ptr::null();
    let mut server = ptr::null();
    // SAFETY: `identity` populates `parent` and `server` with valid NUL-terminated C strings using `scratch`.
    let (parent_bytes, server_bytes) = unsafe {
        identity(
            scratch.as_mut_ptr(),
            scratch.len(),
            &mut parent,
            &mut server,
        );
        (
            CStr::from_ptr(parent.cast()).to_bytes(),
            CStr::from_ptr(server.cast()).to_bytes(),
        )
    };
    let pid = if parent_bytes.is_empty() && server_bytes.is_empty() {
        crate::environment_identity::reovim_os_get_pid()
    } else {
        0
    };
    let name = format_instance_name(ui, parent_bytes, server_bytes, pid);
    *INSTANCE.lock().unwrap_or_else(|e| e.into_inner()) = name;
    name
}

#[repr(C)]
pub struct Output {
    pub ui: bool,
    pub scratch: *mut u8,
    pub capacity: usize,
    pub time: unsafe extern "C" fn(*mut u8, usize, *mut i32) -> bool,
    pub identity: Identity,
}

/// # Safety
/// The native va_list belongs to the caller until the record has been flushed.
pub unsafe fn reovim_log_write_record(
    stream: *mut c_void,
    record: &Record,
    output: &Output,
    payload: unsafe extern "C" fn(*mut c_void, *const Record) -> i32,
) -> bool {
    // SAFETY: `stream`, `record`, `output`, and `payload` satisfy the active logging ABI contract.
    unsafe { write_record(stream, record, output, || payload(stream, record)) }
}

/// # Safety
/// A null `cause` requests the trace header. Otherwise `cause` and `path`
/// point to live native strings describing the error opening the log.
pub unsafe fn reovim_log_notice(
    stream: *mut c_void,
    function: *const u8,
    line: i32,
    cause: *const u8,
    path: *const u8,
    output: &Output,
) {
    let trace = cause.is_null();
    let format = if trace {
        c"trace:"
    } else {
        c"failed to open $NVIM_LOG_FILE (%s): %s"
    };
    let record = Record {
        level: if trace { 1 } else { 4 },
        context: ptr::null(),
        function,
        line,
        newline: true,
        format: format.as_ptr().cast(),
        args: ptr::null_mut(),
    };
    // SAFETY: `stream`, `function`, `cause`, `path`, and `output` are valid for the duration of `write_record`.
    unsafe {
        write_record(stream, &record, output, || {
            fprintf(stream, record.format, cause, path)
        });
    }
}

unsafe fn write_record(
    stream: *mut c_void,
    record: &Record,
    output: &Output,
    payload: impl FnOnce() -> i32,
) -> bool {
    let Some(level) = level_tag(record.level) else {
        return false;
    };
    // SAFETY: `stream`, `record` C strings, and `output` callbacks are valid for this log write.
    unsafe {
        let mut timestamp = [0_u8; 20];
        let mut millis = 0;
        if !(output.time)(timestamp.as_mut_ptr(), timestamp.len(), &mut millis) {
            return false;
        }
        let scratch = if output.scratch.is_null() || output.capacity == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(output.scratch, output.capacity)
        };
        let name = instance_name(output.ui, scratch, output.identity);
        let ts_len = timestamp
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(timestamp.len());
        let name_len = name.iter().position(|&b| b == 0).unwrap_or(name.len());
        let context =
            (!record.context.is_null()).then(|| CStr::from_ptr(record.context.cast()).to_bytes());
        let function =
            (!record.function.is_null()).then(|| CStr::from_ptr(record.function.cast()).to_bytes());
        let header = format_log_header(
            level,
            &timestamp[..ts_len],
            millis,
            &name[..name_len],
            context,
            function,
            record.line,
        );
        if fwrite(header.as_ptr().cast(), 1, header.len(), stream) < header.len() || payload() < 0 {
            return false;
        }
        if record.newline {
            fwrite(b"\n".as_ptr().cast(), 1, 1, stream);
        }
        fflush(stream) != -1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn only_the_outer_unlock_releases_the_mutex() {
        reovim_log_lock();
        reovim_log_lock();
        reovim_log_unlock();
        let (send, receive) = channel();
        std::thread::scope(|scope| {
            scope.spawn(move || send.send(MUTEX.try_lock().is_err()).unwrap());
            assert!(receive.recv().unwrap());
        });
        reovim_log_unlock();
        assert!(MUTEX.try_lock().is_ok());
    }

    #[test]
    fn logging_has_no_retired_extern_trampolines() {
        let records_src = include_str!("logging_records.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(
            !records_src.contains("fn os_get_pid("),
            "logging_records.rs must not declare extern trampoline os_get_pid"
        );
        let trace_src = include_str!("logging_trace.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(
            !trace_src.contains("fn os_exepath("),
            "logging_trace.rs must not declare extern trampoline os_exepath"
        );
    }

    #[test]
    fn direct_strlcpy_matches_expected_behavior() {
        let mut buf = [0u8; 5];
        let len = crate::text::strlcpy_bytes(&mut buf, b"nvim.log");
        assert_eq!(len, 8);
        assert_eq!(&buf, b"nvim\0");
    }

    #[test]
    fn instance_name_and_log_header_formatting() {
        fn cstr_bytes(buf: &[u8; 32]) -> &[u8] {
            &buf[..buf.iter().position(|&b| b == 0).unwrap()]
        }
        assert_eq!(
            cstr_bytes(&format_instance_name(false, b"nvim.1", b"", 42)),
            b"c/nvim.1"
        );
        assert_eq!(
            cstr_bytes(&format_instance_name(true, b"nvim.1", b"", 42)),
            b"ui/c/nvim.1"
        );
        assert_eq!(
            cstr_bytes(&format_instance_name(false, b"", b"srv", 42)),
            b"srv"
        );
        assert_eq!(
            cstr_bytes(&format_instance_name(false, b"", b"", 42)),
            b"?.42   "
        );
        assert_eq!(
            format_log_header(
                b"INF",
                b"2026-12-06T09:00:00",
                7,
                b"srv",
                Some(b"ctx:"),
                Some(b"main"),
                12,
            ),
            b"INF 2026-12-06T09:00:00.007 srv        ctx:main:12: "
        );
        assert_eq!(
            format_log_header(b"ERR", b"2026-12-06T09:00:00", 123, b"srv", None, None, -1),
            b"ERR 2026-12-06T09:00:00.123 srv        ?:"
        );
    }
}
