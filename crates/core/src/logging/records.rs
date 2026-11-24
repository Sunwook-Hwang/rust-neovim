//! Recursive logger entry, prefix formatting and lifetime of the output stream.
use super::*;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

static INITIALIZED: AtomicBool = AtomicBool::new(false);
static MUTEX: Mutex<()> = Mutex::new(());
thread_local! {
    static HELD: RefCell<Option<(MutexGuard<'static, ()>, usize)>> = const { RefCell::new(None) };
}
static IN_RECORD: AtomicBool = AtomicBool::new(false);
static REPORTED_RECURSION: AtomicBool = AtomicBool::new(false);

#[unsafe(no_mangle)]
pub extern "C" fn reovim_log_lock() {
    HELD.with_borrow_mut(|held| match held {
        Some((_, depth)) => *depth += 1,
        None => *held = Some((MUTEX.lock().unwrap_or_else(|e| e.into_inner()), 1)),
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn reovim_log_unlock() {
    HELD.with_borrow_mut(|held| match held {
        Some((_, 1)) => *held = None,
        Some((_, depth)) => *depth -= 1,
        None => std::process::abort(),
    });
}

/// # Safety
/// The path buffer and warning sink belong to this editor's startup invocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_log_init(
    path: *mut c_char,
    size: usize,
    state: i32,
    warn: unsafe extern "C" fn(*const c_char, i32),
) {
    unsafe { super::reovim_log_path_init(path, size, state, warn) };
    INITIALIZED.store(true, Ordering::Release);
}

unsafe extern "C" {
    fn fprintf(file: *mut c_void, fmt: *const u8, ...) -> i32;
    fn fputc(c: i32, file: *mut c_void) -> i32;
    fn fflush(file: *mut c_void) -> i32;
    fn snprintf(dst: *mut u8, size: usize, fmt: *const u8, ...) -> i32;
}

#[repr(C)]
pub struct Record {
    pub(super) level: i32,
    pub(super) context: *const u8,
    pub(super) function: *const u8,
    pub(super) line: i32,
    pub(super) newline: bool,
    pub(super) format: *const u8,
    pub(super) args: *mut c_void,
}
#[repr(C)]
pub struct Streams {
    pub(super) out: *mut c_void,
    pub(super) err: *mut c_void,
    pub(super) open: unsafe extern "C" fn() -> *mut c_void,
    pub(super) emit: unsafe extern "C" fn(*mut c_void, *const Record) -> bool,
    pub(super) payload: unsafe extern "C" fn(*mut c_void, *const Record) -> i32,
    pub(super) recursive: unsafe extern "C" fn(*const u8, i32),
}

/// # Safety
/// The native va_list in the record lives until this call returns. The skip
/// counter and stream operations use the same editor state as the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_logmsg(
    record: &Record,
    streams: &Streams,
    skipped: *mut i16,
    min_level: i32,
    in_cleanup: bool,
) -> bool {
    unsafe {
        if !INITIALIZED.load(Ordering::Acquire) {
            *skipped = (*skipped).wrapping_add(1);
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
                fputc(10, streams.err);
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
            *skipped = (*skipped).wrapping_add(1);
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

unsafe fn instance_name(
    ui: bool,
    scratch: *mut u8,
    capacity: usize,
    identity: Identity,
) -> [u8; 32] {
    let mut name = *INSTANCE.lock().unwrap_or_else(|e| e.into_inner());
    if !ui && !matches!(name[0], 0 | b'?') {
        return name;
    }
    let mut parent = ptr::null();
    let mut server = ptr::null();
    unsafe {
        identity(scratch, capacity, &mut parent, &mut server);
        let dst = name.as_mut_ptr();
        if *parent != 0 {
            let fmt = if ui { c"ui/c/%s" } else { c"c/%s" };
            snprintf(dst, name.len(), fmt.as_ptr().cast(), parent);
        } else if *server != 0 {
            let fmt = if ui { c"ui/%s" } else { c"%s" };
            snprintf(dst, name.len(), fmt.as_ptr().cast(), server);
        } else {
            let prefix = if ui { c"ui" } else { c"?" };
            snprintf(
                dst,
                name.len(),
                c"%s.%-5lld".as_ptr().cast(),
                prefix.as_ptr(),
                crate::environment::reovim_os_get_pid(),
            );
        }
    }
    *INSTANCE.lock().unwrap_or_else(|e| e.into_inner()) = name;
    name
}

#[repr(C)]
pub struct Output {
    pub(super) ui: bool,
    pub(super) scratch: *mut u8,
    pub(super) capacity: usize,
    pub(super) time: unsafe extern "C" fn(*mut u8, usize, *mut i32) -> bool,
    pub(super) identity: Identity,
}

/// # Safety
/// The native va_list belongs to the caller until the record has been flushed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_log_write_record(
    stream: *mut c_void,
    record: &Record,
    output: &Output,
    payload: unsafe extern "C" fn(*mut c_void, *const Record) -> i32,
) -> bool {
    unsafe { write_record(stream, record, output, || payload(stream, record)) }
}

/// # Safety
/// A null `cause` requests the trace header. Otherwise `cause` and `path`
/// point to live native strings describing the error opening the log.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_log_notice(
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
    let level = match record.level {
        1 => c"DBG",
        2 => c"INF",
        3 => c"WRN",
        4 => c"ERR",
        _ => return false,
    };
    unsafe {
        let mut timestamp = [0_u8; 20];
        let mut millis = 0;
        if !(output.time)(timestamp.as_mut_ptr(), timestamp.len(), &mut millis) {
            return false;
        }
        let name = instance_name(output.ui, output.scratch, output.capacity, output.identity);
        let rv = if record.line == -1 || record.function.is_null() {
            let context = if record.context.is_null() {
                c"?:".as_ptr().cast()
            } else {
                record.context
            };
            fprintf(
                stream,
                c"%s %s.%03d %-10s %s".as_ptr().cast(),
                level.as_ptr(),
                timestamp.as_ptr(),
                millis,
                name.as_ptr(),
                context,
            )
        } else {
            let context = if record.context.is_null() {
                c"".as_ptr().cast()
            } else {
                record.context
            };
            fprintf(
                stream,
                c"%s %s.%03d %-10s %s%s:%d: ".as_ptr().cast(),
                level.as_ptr(),
                timestamp.as_ptr(),
                millis,
                name.as_ptr(),
                context,
                record.function,
                record.line,
            )
        };
        if rv < 0 || payload() < 0 {
            return false;
        }
        if record.newline {
            fputc(10, stream);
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
        let root_src = include_str!("../logging.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        for sym in [
            "fn expand_env(",
            "fn os_isdir(",
            "fn os_setenv(",
            "fn get_xdg_home(",
            "fn os_mkdir_recurse(",
            "fn stdpaths_user_state_subpath(",
            "fn xstrlcpy(",
        ] {
            assert!(
                !root_src.contains(sym),
                "logging.rs must not declare extern trampoline {sym}"
            );
        }
        let records_src = include_str!("records.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(
            !records_src.contains("fn os_get_pid("),
            "logging/records.rs must not declare extern trampoline os_get_pid"
        );
        let trace_src = include_str!("trace.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(
            !trace_src.contains("fn os_exepath("),
            "logging/trace.rs must not declare extern trampoline os_exepath"
        );
    }

    #[test]
    fn direct_pid_and_strlcpy_match_expected_behavior() {
        assert_eq!(
            crate::environment::reovim_os_get_pid(),
            i64::from(std::process::id())
        );
        let mut buf = [0u8; 5];
        let len = unsafe {
            crate::text::reovim_text_strlcpy(buf.as_mut_ptr(), c"nvim.log".as_ptr().cast(), 5)
        };
        assert_eq!(len, 8);
        assert_eq!(&buf, b"nvim\0");
    }
}
