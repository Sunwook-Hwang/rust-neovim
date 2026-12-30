//! One line of the editor log, the name of the instance that writes it, and the lock around both.
use core::ffi::CStr;
use std::cell::RefCell;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

static MUTEX: Mutex<()> = Mutex::new(());
thread_local! {
    static HELD: RefCell<Option<(MutexGuard<'static, ()>, usize)>> = const { RefCell::new(None) };
}

/// The log is this thread's until this goes away; a thread may lock it again.
pub struct LogLock(());

impl LogLock {
    pub fn new() -> Self {
        HELD.with_borrow_mut(|held| match held {
            Some((_, depth)) => *depth += 1,
            None => *held = Some((MUTEX.lock().unwrap_or_else(|e| e.into_inner()), 1)),
        });
        Self(())
    }
}

impl Drop for LogLock {
    fn drop(&mut self) {
        HELD.with_borrow_mut(|held| match held {
            Some((_, 1)) | None => *held = None,
            Some((_, depth)) => *depth -= 1,
        });
    }
}

/// A record is being written. Writing one may log again, which would never end.
pub struct Writing(());

static IN_RECORD: AtomicBool = AtomicBool::new(false);

impl Writing {
    /// `None` when a record is being written already. The caller holds the lock.
    pub fn begin(_lock: &LogLock) -> Option<Self> {
        (!IN_RECORD.swap(true, Ordering::Relaxed)).then_some(Self(()))
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        IN_RECORD.store(false, Ordering::Relaxed);
    }
}

/// What is logged and by whom.
pub struct Record<'a> {
    pub level: i32,
    pub context: Option<&'a CStr>,
    pub function: Option<&'a CStr>,
    pub line: i32,
    pub newline: bool,
    pub text: &'a [u8],
}

impl Record<'_> {
    /// The line this record makes at `time` in the log of the instance `name`; `None` for a level that is
    /// never logged.
    pub fn format(&self, (time, millis): (&[u8], i32), name: &[u8]) -> Option<Vec<u8>> {
        let mut line = format_log_header(
            level_tag(self.level)?,
            time,
            millis,
            name,
            self.context.map(CStr::to_bytes),
            self.function.map(CStr::to_bytes),
            self.line,
        );
        line.extend_from_slice(self.text);
        if self.newline {
            line.push(b'\n');
        }
        Some(line)
    }
}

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

/// The name of this instance in the log. `identity` answers with the names of the parent instance and of the
/// server of this one, either of which may be empty; it is asked until there is a name.
pub fn instance_name(ui: bool, identity: impl FnOnce() -> (Vec<u8>, Vec<u8>)) -> Vec<u8> {
    let text = |name: &[u8; 32]| name.split(|&b| b == 0).next().unwrap_or_default().to_vec();
    let cached = *INSTANCE.lock().unwrap_or_else(|e| e.into_inner());
    if !ui && !matches!(cached[0], 0 | b'?') {
        return text(&cached);
    }
    let (parent, server) = identity();
    let pid = if parent.is_empty() && server.is_empty() {
        crate::environment_identity::reovim_os_get_pid()
    } else {
        0
    };
    let name = format_instance_name(ui, &parent, &server, pid);
    *INSTANCE.lock().unwrap_or_else(|e| e.into_inner()) = name;
    text(&name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn only_the_outer_unlock_releases_the_mutex() {
        let outer = LogLock::new();
        drop(LogLock::new());
        let (send, receive) = channel();
        std::thread::scope(|scope| {
            scope.spawn(move || send.send(MUTEX.try_lock().is_err()).unwrap());
            assert!(receive.recv().unwrap());
        });
        drop(outer);
        assert!(MUTEX.try_lock().is_ok());
    }

    #[test]
    fn a_record_ends_before_the_next_one_begins() {
        let lock = LogLock::new();
        let writing = Writing::begin(&lock);
        assert!(writing.is_some() && Writing::begin(&lock).is_none());
        drop(writing);
        assert!(Writing::begin(&lock).is_some());
    }

    #[test]
    fn a_record_is_one_line() {
        let mut record = Record {
            level: 3,
            context: None,
            function: Some(c"main"),
            line: 7,
            newline: true,
            text: b"a\xff",
        };
        let time = (&b"2026-12-06T09:00:00"[..], 7);
        assert_eq!(
            record.format(time, b"srv").as_deref(),
            Some(&b"WRN 2026-12-06T09:00:00.007 srv        main:7: a\xff\n"[..])
        );
        record.level = 0;
        assert_eq!(record.format(time, b"srv"), None);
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
