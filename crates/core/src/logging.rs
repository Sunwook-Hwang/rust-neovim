//! Log path selection and native stream ownership.
use crate::{
    allocation::xfree,
    environment::{
        reovim_expand_env, reovim_get_xdg_home, reovim_os_setenv,
        reovim_stdpaths_user_state_subpath,
    },
    filesystem::{operations::reovim_os_mkdir_recurse, reovim_os_isdir},
    paths::native_paths,
    text::reovim_text_strlcpy,
};
use core::ffi::{CStr, c_char, c_int, c_void};
use core::ptr;
mod records;
mod retired_prep;
mod trace;

unsafe extern "C" {
    fn fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    fn fclose(stream: *mut c_void) -> c_int;
    // Irreducible C bridge until src/nvim/log.c exports a non-static host struct
    // (its stream/output callbacks are file-static and entered_free_all_mem is
    // gated on EXITFREE). Always invoked with the fixed format literal "%s".
    fn logmsg(
        level: i32,
        context: *const u8,
        function: *const u8,
        line: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
}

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

    fn as_nul_terminated(&mut self) -> *const u8 {
        if let Some(vec) = &mut self.overflow {
            if let Some(pos) = vec.iter().position(|&b| b == 0) {
                vec.truncate(pos);
            }
            vec.push(0);
            vec.as_ptr()
        } else {
            let end = self.buf[..self.len]
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(self.len);
            self.buf[end] = 0;
            self.buf.as_ptr()
        }
    }
}

impl core::fmt::Write for StackLogWriter {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.push_bytes(s.as_bytes());
        Ok(())
    }
}

pub(crate) unsafe fn cstr_lossy<'a>(ptr: *const u8) -> std::borrow::Cow<'a, str> {
    if ptr.is_null() {
        std::borrow::Cow::Borrowed("(null)")
    } else {
        unsafe { CStr::from_ptr(ptr.cast()).to_string_lossy() }
    }
}

pub(crate) unsafe fn log_cstr(
    level: i32,
    context: *const u8,
    function: &CStr,
    line: u32,
    eol: bool,
    text: &CStr,
) -> bool {
    unsafe {
        logmsg(
            level,
            context,
            function.as_ptr().cast(),
            line as i32,
            eol,
            c"%s".as_ptr().cast(),
            text.as_ptr(),
        )
    }
}

pub(crate) unsafe fn log_fmt(
    level: i32,
    context: *const u8,
    function: &CStr,
    line: u32,
    eol: bool,
    args: core::fmt::Arguments<'_>,
) -> bool {
    use core::fmt::Write as _;
    let mut writer = StackLogWriter::new();
    let _ = writer.write_fmt(args);
    let ptr = writer.as_nul_terminated();
    unsafe {
        logmsg(
            level,
            context,
            function.as_ptr().cast(),
            line as i32,
            eol,
            c"%s".as_ptr().cast(),
            ptr,
        )
    }
}

#[inline]
fn pathsep() -> u8 {
    native_paths().separator_byte()
}

/// # Safety
/// A non-null `path` points to a NUL-terminated path.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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
