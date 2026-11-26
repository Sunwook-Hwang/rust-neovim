//! `vim.lsp.log` (`log.lua`): leveled, append-only `lsp.log`.
//!
//! One divergence is structural: upstream's header names the Lua caller
//! (`debug.getinfo(2).short_src:currentline`); here it names the Rust caller
//! (`#[track_caller]`). Every other byte follows `log.lua`.

use std::cell::RefCell;
use std::fs::File;
use std::io::Write;
use std::rc::Rc;

use super::inspect::{inspect, inspect_str, lua_number};
use super::json::Json;
use super::state::{EditorPort, LogLevel};

const LEVEL_NAMES: [&str; 6] = ["TRACE", "DEBUG", "INFO", "WARN", "ERROR", "OFF"];

/// One argument of a log call, as `format_func` renders it.
pub(crate) enum Arg<'a> {
    Nil,
    Str(&'a str),
    Int(i64),
    Json(&'a Json),
}

impl<'a> From<&'a str> for Arg<'a> {
    fn from(s: &'a str) -> Self {
        Arg::Str(s)
    }
}

impl<'a> From<&'a String> for Arg<'a> {
    fn from(s: &'a String) -> Self {
        Arg::Str(s)
    }
}

impl<'a> From<&'a Json> for Arg<'a> {
    fn from(v: &'a Json) -> Self {
        Arg::Json(v)
    }
}

impl From<i64> for Arg<'_> {
    fn from(i: i64) -> Self {
        Arg::Int(i)
    }
}

impl<'a> From<Option<&'a Json>> for Arg<'a> {
    fn from(v: Option<&'a Json>) -> Self {
        v.map_or(Arg::Nil, Arg::Json)
    }
}

struct Log {
    level: LogLevel,
    filename: String,
    file: Option<File>,
    open_err: bool,
    editor: Option<Rc<dyn EditorPort>>,
}

thread_local! {
    static LOG: RefCell<Log> = const {
        RefCell::new(Log {
            level: LogLevel::Warn,
            filename: String::new(),
            file: None,
            open_err: false,
            editor: None,
        })
    };
}

/// Called by `state::install`: the notify seam and `stdpath('log')/lsp.log`
/// (already created, as `log.lua` does with `mkdir -p` at load).
pub(crate) fn install(editor: Rc<dyn EditorPort>, filename: String) {
    LOG.with_borrow_mut(|l| {
        l.editor = Some(editor);
        l.filename = filename;
        l.file = None;
        l.open_err = false;
    });
}

/// `log.get_filename()`.
pub(crate) fn get_filename() -> String {
    LOG.with_borrow(|l| l.filename.clone())
}

/// `log._set_filename(s)`.
pub(crate) fn set_filename(s: &str) {
    LOG.with_borrow_mut(|l| l.filename = s.to_string());
}

/// `log.get_level()`.
pub(crate) fn get_level() -> LogLevel {
    LOG.with_borrow(|l| l.level)
}

/// `log.set_level(level)` with a level name (any case).
pub(crate) fn set_level_name(level: &str) -> Result<(), String> {
    let upper = level.to_ascii_uppercase();
    let found = LEVEL_NAMES.iter().position(|n| *n == upper);
    let Some(index) = found else {
        return Err(format!("Invalid log level: {}", lua_q(level)));
    };
    LOG.with_borrow_mut(|l| l.level = level_from_index(index));
    Ok(())
}

/// `log.set_level(level)` with a number.
pub(crate) fn set_level_number(level: i64) -> Result<(), String> {
    let index = usize::try_from(level)
        .ok()
        .filter(|i| *i < LEVEL_NAMES.len())
        .ok_or_else(|| format!("Invalid log level: {level}"))?;
    LOG.with_borrow_mut(|l| l.level = level_from_index(index));
    Ok(())
}

fn level_from_index(i: usize) -> LogLevel {
    [
        LogLevel::Trace,
        LogLevel::Debug,
        LogLevel::Info,
        LogLevel::Warn,
        LogLevel::Error,
        LogLevel::Off,
    ][i]
}

/// Lua `%q`.
fn lua_q(s: &str) -> String {
    let mut out = String::from("\"");
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\\n"),
            b'\r' => out.push_str("\\r"),
            0 => out.push_str(if bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
                "\\000"
            } else {
                "\\0"
            }),
            _ => out.push(b as char),
        }
    }
    out.push('"');
    out
}

/// `log._from_lsp_level(message_type)`.
pub(crate) fn from_lsp_level(message_type: Option<i64>) -> LogLevel {
    match message_type {
        Some(1) => LogLevel::Error,
        Some(2) => LogLevel::Warn,
        Some(3 | 4) => LogLevel::Info,
        _ => LogLevel::Debug,
    }
}

/// Upstream calls `vim.notify` directly outside fast events. A log call made
/// while the client state is borrowed defers it too, so a re-entrant
/// `vim.notify` cannot observe a half-updated client.
fn notify(msg: String, level: Option<LogLevel>) {
    let Some(ed) = LOG.with_borrow(|l| l.editor.clone()) else {
        return;
    };
    if ed.in_fast_event() || super::state::is_busy() {
        let ed2 = ed.clone();
        ed.schedule(Box::new(move || ed2.notify(&msg, level)));
    } else {
        ed.notify(&msg, level);
    }
}

/// `open_logfile()`: opens once; a failure is reported once and sticks.
fn open_logfile() -> bool {
    let (opened, failed, filename) =
        LOG.with_borrow(|l| (l.file.is_some(), l.open_err, l.filename.clone()));
    if opened {
        return true;
    }
    if failed {
        return false;
    }
    let file = std::fs::OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(&filename);
    let mut file = match file {
        Ok(f) => f,
        Err(e) => {
            LOG.with_borrow_mut(|l| l.open_err = true);
            let reason = e.to_string();
            let reason = reason.split(" (os error").next().unwrap_or(&reason);
            notify(
                format!("Failed to open LSP client log file: {filename}: {reason}"),
                Some(LogLevel::Error),
            );
            return false;
        }
    };
    if let Ok(meta) = std::fs::metadata(&filename)
        && meta.len() as f64 > 1e9
    {
        notify(
            format!(
                "LSP client log is large ({} MB): {filename}",
                (meta.len() as f64 / (1000.0 * 1000.0)) as i64
            ),
            None,
        );
    }
    let _ = writeln!(
        file,
        "[START][{}] LSP logging initiated",
        os_date("%Y-%m-%d %H:%M:%S")
    );
    LOG.with_borrow_mut(|l| l.file = Some(file));
    true
}

/// `os.date(fmt)` in local time. The unit-test binary does not link the
/// editor's C time layer, so it uses a fixed stamp.
#[cfg(test)]
fn os_date(_fmt: &str) -> String {
    "2026-01-01 00:00:00".to_string()
}

/// `os.date(fmt)` in local time.
#[cfg(not(test))]
fn os_date(fmt: &str) -> String {
    let mut tm = [0u64; 16];
    let mut buf = [0u8; 64];
    let fmt = format!("{fmt}\0");
    // SAFETY: `tm` is larger than `struct tm` and suitably aligned; `strftime`
    // writes at most `buf.len()` bytes and reads the NUL-terminated `fmt`.
    let n = unsafe {
        if crate::os_time::entry_os_localtime(tm.as_mut_ptr().cast()).is_null() {
            return String::new();
        }
        crate::ffi::libc_ext::strftime(
            buf.as_mut_ptr(),
            buf.len(),
            fmt.as_ptr(),
            tm.as_ptr().cast(),
        )
    };
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

fn render(arg: &Arg<'_>) -> String {
    match arg {
        Arg::Nil => "nil".to_string(),
        Arg::Str(s) => inspect_str(s),
        Arg::Int(i) => lua_number(*i as f64),
        Arg::Json(v) => inspect(v, " ", ""),
    }
}

/// Opens the log (as any logger call does) and says whether `level` passes
/// the filter, so callers build costly arguments only when they are written.
pub(crate) fn enabled(level: LogLevel) -> bool {
    open_logfile() && level >= get_level()
}

/// The logger `create_logger(level)` returns, called with arguments.
#[track_caller]
pub(crate) fn log(level: LogLevel, args: &[Arg<'_>]) {
    let caller = std::panic::Location::caller();
    if args.is_empty() || !open_logfile() {
        return;
    }
    if level < get_level() {
        return;
    }
    let mut parts = vec![format!(
        "[{}][{}] {}:{}",
        LEVEL_NAMES[level as usize],
        os_date("%Y-%m-%d %H:%M:%S"),
        caller.file(),
        caller.line()
    )];
    parts.extend(args.iter().map(render));
    let message = parts.join("\t") + "\n";
    LOG.with_borrow_mut(|l| {
        if let Some(file) = &mut l.file {
            let _ = file.write_all(message.as_bytes());
            let _ = file.flush();
        }
    });
}

#[track_caller]
pub(crate) fn trace(args: &[Arg<'_>]) {
    log(LogLevel::Trace, args);
}

#[track_caller]
pub(crate) fn debug(args: &[Arg<'_>]) {
    log(LogLevel::Debug, args);
}

#[track_caller]
pub(crate) fn info(args: &[Arg<'_>]) {
    log(LogLevel::Info, args);
}

#[track_caller]
pub(crate) fn warn(args: &[Arg<'_>]) {
    log(LogLevel::Warn, args);
}

#[track_caller]
pub(crate) fn error(args: &[Arg<'_>]) {
    log(LogLevel::Error, args);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_start_line_then_filtered_entries() {
        let dir = std::env::temp_dir().join(format!("lsp-log-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lsp.log");
        let _ = std::fs::remove_file(&path);
        LOG.with_borrow_mut(|l| {
            l.filename = path.display().to_string();
            l.file = None;
            l.open_err = false;
            l.level = LogLevel::Warn;
        });
        debug(&["dropped".into()]);
        let v = Json::Object(vec![("code".into(), Json::Int(1))]);
        error(&["rpc".into(), "srv".into(), Arg::Nil, (&v).into()]);
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("[START]["), "{text}");
        assert!(lines[0].ends_with("] LSP logging initiated"));
        assert!(lines[1].starts_with("[ERROR]["));
        assert!(
            lines[1].ends_with("\t\"rpc\"\t\"srv\"\tnil\t{ code = 1 }"),
            "{}",
            lines[1]
        );
        assert_eq!(lines.len(), 2);
        assert_eq!(
            set_level_name("bogus"),
            Err("Invalid log level: \"bogus\"".to_string())
        );
        assert_eq!(set_level_number(9), Err("Invalid log level: 9".to_string()));
        set_level_name("debug").unwrap();
        assert_eq!(get_level(), LogLevel::Debug);
        LOG.with_borrow_mut(|l| l.level = LogLevel::Warn);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
