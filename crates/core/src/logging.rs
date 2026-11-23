//! Log path selection and native stream ownership.
use core::ffi::{CStr, c_char, c_int, c_void};
use core::ptr;
mod records;
mod trace;

unsafe extern "C" {
    fn fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    fn fclose(stream: *mut c_void) -> c_int;
    fn expand_env(input: *const c_char, dst: *mut c_char, len: c_int) -> usize;
    fn os_isdir(path: *const c_char) -> bool;
    fn os_setenv(name: *const c_char, value: *const c_char, overwrite: c_int) -> c_int;
    fn get_xdg_home(kind: c_int) -> *mut c_char;
    fn os_mkdir_recurse(
        path: *const c_char,
        mode: i32,
        failed: *mut *mut c_char,
        created: *mut *mut c_char,
    ) -> c_int;
    fn stdpaths_user_state_subpath(
        name: *const c_char,
        trailing: usize,
        escape: bool,
    ) -> *mut c_char;
    fn xstrlcpy(dst: *mut c_char, src: *const c_char, size: usize) -> usize;
    fn xfree(ptr: *mut c_void);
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
        expand_env(requested.as_ptr(), path, (capacity - 1) as c_int);
        let user_set = CStr::from_ptr(path) != requested;
        if user_set && *path != 0 && !os_isdir(path) && reovim_log_try_create(path) {
            return;
        }
        if user_set {
            os_setenv(c"__NVIM_LOG_FILE_WANT".as_ptr(), path, 1);
        }
        let home = get_xdg_home(state_home);
        let mut failed_dir = ptr::null_mut();
        let failure = if os_isdir(home) {
            0
        } else {
            os_mkdir_recurse(home, 0o700, &mut failed_dir, ptr::null_mut())
        };
        xfree(home.cast());
        let default = stdpaths_user_state_subpath(c"nvim.log".as_ptr(), 0, true);
        let len = xstrlcpy(path, default, capacity);
        xfree(default.cast());
        if len >= capacity || !reovim_log_try_create(path) {
            if !user_set {
                os_setenv(c"__NVIM_LOG_FILE_WANT".as_ptr(), path, 1);
            }
            xstrlcpy(path, c"nvim.log".as_ptr(), capacity);
        }
        // Upstream reopens even a successful default path before publishing it.
        if reovim_log_try_create(path) {
            os_setenv(c"NVIM_LOG_FILE".as_ptr(), path, 1);
            if failure != 0 {
                warn(failed_dir, failure);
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
