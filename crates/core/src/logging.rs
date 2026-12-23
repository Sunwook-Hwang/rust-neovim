//! Log path selection and native stream ownership.
use crate::{
    allocation::xfree,
    environment::{
        reovim_expand_env, reovim_get_xdg_home, reovim_os_setenv,
        reovim_stdpaths_user_state_subpath,
    },
    filesystem::{operations::reovim_os_mkdir_recurse, reovim_os_isdir},
    text::reovim_text_strlcpy,
};
use core::ffi::{CStr, c_char, c_int, c_void};
use core::ptr;
use reovim_base::logging_records as records;
pub mod retired;
mod retired_prep;
use reovim_base::logging_trace as trace;

use crate::ffi::libc_ext::{fclose, fopen};

struct StackLogWriter {
    buf: [u8; 1024],
    len: usize,
    overflow: Option<Vec<u8>>,
}

impl StackLogWriter {
    fn new() -> Self {
        Self {
            buf: [0; 1024],
            len: 0,
            overflow: None,
        }
    }

    fn push_bytes(&mut self, bytes: &[u8]) {
        if let Some(vec) = &mut self.overflow {
            vec.extend_from_slice(bytes);
            return;
        }
        if self.len + bytes.len() < self.buf.len() {
            self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
            self.len += bytes.len();
        } else {
            let mut vec = Vec::with_capacity(self.len + bytes.len() + 1);
            vec.extend_from_slice(&self.buf[..self.len]);
            vec.extend_from_slice(bytes);
            self.overflow = Some(vec);
        }
    }

    /// The text up to its first NUL, as C's `%s` would print it.
    fn as_cstr(&mut self) -> &CStr {
        let text = if let Some(vec) = &mut self.overflow {
            vec.push(0);
            vec.as_slice()
        } else {
            self.buf[self.len] = 0;
            &self.buf[..=self.len]
        };
        CStr::from_bytes_until_nul(text).unwrap_or_default()
    }
}

impl core::fmt::Write for StackLogWriter {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.push_bytes(s.as_bytes());
        Ok(())
    }
}

pub unsafe fn cstr_lossy<'a>(ptr: *const u8) -> std::borrow::Cow<'a, str> {
    if ptr.is_null() {
        std::borrow::Cow::Borrowed("(null)")
    } else {
        unsafe { CStr::from_ptr(ptr.cast()).to_string_lossy() }
    }
}

/// Write one line to the editor log; `function` and `line` say who logs.
pub fn log_line(
    level: i32,
    function: &CStr,
    line: u32,
    eol: bool,
    args: core::fmt::Arguments<'_>,
) -> bool {
    log_record(level, None, Some(function), line as i32, eol, args)
}

fn log_record(
    level: i32,
    context: Option<&CStr>,
    function: Option<&CStr>,
    line: i32,
    eol: bool,
    args: core::fmt::Arguments<'_>,
) -> bool {
    use core::fmt::Write as _;
    let mut writer = StackLogWriter::new();
    let _ = writer.write_fmt(args);
    retired::log_text(level, context, function, line, eol, writer.as_cstr())
}

/// # Safety
/// `context` is null or a NUL-terminated string that lives through the call.
pub unsafe fn log_cstr(
    level: i32,
    context: *const u8,
    function: &CStr,
    line: u32,
    eol: bool,
    text: &CStr,
) -> bool {
    // SAFETY: A non-null `context` is NUL-terminated per this function's contract.
    let context = (!context.is_null()).then(|| unsafe { CStr::from_ptr(context.cast()) });
    retired::log_text(level, context, Some(function), line as i32, eol, text)
}

/// # Safety
/// `context` is null or a NUL-terminated string that lives through the call.
pub unsafe fn log_fmt(
    level: i32,
    context: *const u8,
    function: &CStr,
    line: u32,
    eol: bool,
    args: core::fmt::Arguments<'_>,
) -> bool {
    // SAFETY: A non-null `context` is NUL-terminated per this function's contract.
    let context = (!context.is_null()).then(|| unsafe { CStr::from_ptr(context.cast()) });
    log_record(level, context, Some(function), line as i32, eol, args)
}

/// # Safety
/// `context` and `function` are null or NUL-terminated strings that live through the call.
pub unsafe fn log_fmt_raw(
    level: i32,
    context: *const u8,
    function: *const u8,
    line: i32,
    eol: bool,
    args: core::fmt::Arguments<'_>,
) -> bool {
    let borrow = |text: *const u8| {
        // SAFETY: Both strings are NUL-terminated when non-null per this function's contract.
        (!text.is_null()).then(|| unsafe { CStr::from_ptr(text.cast()) })
    };
    log_record(level, borrow(context), borrow(function), line, eol, args)
}

#[inline]
fn pathsep() -> u8 {
    crate::paths::native::separator_byte()
}

/// # Safety
/// A non-null `path` points to a NUL-terminated path.
pub unsafe extern "C" fn reovim_log_try_create(path: *const c_char) -> bool {
    if path.is_null() || unsafe { *path } == 0 {
        return false;
    }
    let stream = unsafe { fopen(path.cast(), c"a".as_ptr().cast()) };
    if stream.is_null() {
        return false;
    }
    unsafe { fclose(stream) };
    true
}

/// # Safety
/// `path` holds `capacity` writable bytes, and the warning callback accepts the
/// live failed-directory allocation and libuv error code for this call.
pub unsafe extern "C" fn reovim_log_path_init(
    path: *mut c_char,
    capacity: usize,
    state_home: c_int,
    warn: unsafe extern "C" fn(*const c_char, c_int),
) {
    let requested = c"$NVIM_LOG_FILE";
    unsafe {
        reovim_expand_env(
            requested.as_ptr().cast(),
            path.cast(),
            (capacity - 1) as i32,
        );
        let user_set = CStr::from_ptr(path) != requested;
        if user_set && *path != 0 && !reovim_os_isdir(path.cast()) && reovim_log_try_create(path) {
            return;
        }
        if user_set {
            reovim_os_setenv(c"__NVIM_LOG_FILE_WANT".as_ptr().cast(), path.cast(), 1);
        }
        let home = reovim_get_xdg_home(state_home as usize);
        let mut failed_dir: *mut u8 = ptr::null_mut();
        let failure = if reovim_os_isdir(home) {
            0
        } else {
            reovim_os_mkdir_recurse(home, 0o700, &mut failed_dir, ptr::null_mut(), pathsep())
        };
        xfree(home.cast());
        let default =
            reovim_stdpaths_user_state_subpath(c"nvim.log".as_ptr().cast(), 0, true, pathsep());
        let len = reovim_text_strlcpy(path.cast(), default, capacity);
        xfree(default.cast());
        if len >= capacity || !reovim_log_try_create(path) {
            if !user_set {
                reovim_os_setenv(c"__NVIM_LOG_FILE_WANT".as_ptr().cast(), path.cast(), 1);
            }
            reovim_text_strlcpy(path.cast(), c"nvim.log".as_ptr().cast(), capacity);
        }
        // Upstream reopens even a successful default path before publishing it.
        if reovim_log_try_create(path) {
            reovim_os_setenv(c"NVIM_LOG_FILE".as_ptr().cast(), path.cast(), 1);
            if failure != 0 {
                warn(failed_dir.cast(), failure);
            }
        } else {
            *path = 0;
        }
        xfree(failed_dir.cast());
    }
}

/// # Safety
/// The callback reports the native `errno` on the process's standard error stream.
pub unsafe extern "C" fn reovim_open_log_file(
    path: *const c_char,
    stderr: *mut c_void,
    failed: unsafe extern "C" fn(),
) -> *mut c_void {
    if unsafe { *path } != 0 {
        let stream = unsafe { fopen(path.cast(), c"a".as_ptr().cast()) };
        if !stream.is_null() {
            return stream;
        }
    }
    unsafe { failed() };
    stderr
}

/// # Safety
/// All streams and the libuv loop belong to this editor. The supplied operations
/// are Neovim's recursive log lock, stream opener and libuv's handle printer.
pub unsafe extern "C" fn reovim_log_uv_handles(
    event_loop: *mut c_void,
    stdout: *mut c_void,
    stderr: *mut c_void,
    lock: unsafe extern "C" fn(),
    unlock: unsafe extern "C" fn(),
    open: unsafe extern "C" fn() -> *mut c_void,
    print: unsafe extern "C" fn(*mut c_void, *mut c_void),
) {
    unsafe {
        lock();
        let stream = open();
        print(event_loop, stream);
        if stream != stdout && stream != stderr {
            fclose(stream);
        }
        unlock();
    }
}

#[cfg(test)]
mod tests {
    use super::StackLogWriter;

    fn logged(parts: &[&str]) -> Vec<u8> {
        let mut writer = StackLogWriter::new();
        for part in parts {
            writer.push_bytes(part.as_bytes());
        }
        writer.as_cstr().to_bytes().to_vec()
    }

    #[test]
    fn log_text_ends_at_its_first_nul_on_the_stack_and_on_the_heap() {
        assert_eq!(logged(&[]), b"");
        assert_eq!(logged(&["ab", "c\0d"]), b"abc");
        for len in [1022, 1023, 1024, 5000] {
            let long = "x".repeat(len);
            assert_eq!(logged(&[&long]).len(), len);
            assert_eq!(logged(&[&long, "\0tail"]).len(), len);
        }
    }
}
