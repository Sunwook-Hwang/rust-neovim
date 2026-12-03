//! Buffered file input for Vimscript `:source`.

use crate::ffi::libc_ext::fgets;
use core::ffi::c_void;

const EINTR: i32 = 4;

/// Reads from the open stdio stream, without snapshotting unread parts of the file.
pub(super) unsafe extern "C" fn script_read_line(
    stream: *mut c_void,
    buf: *mut u8,
    capacity: i32,
) -> i32 {
    // SAFETY: the source cookie holds a live FILE* and the line reader supplies
    // a writable buffer with positive capacity. errno is thread-local.
    unsafe {
        #[cfg(any(target_vendor = "apple", target_os = "freebsd"))]
        let errno = crate::ffi::libc_ext::__error();
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let errno = crate::ffi::libc_ext::__errno_location();
        #[cfg(windows)]
        let errno = crate::ffi::libc_ext::_errno();
        loop {
            *errno = 0;
            if !fgets(buf, capacity, stream).is_null() {
                return 1;
            }
            if *errno != EINTR {
                return 0;
            }
        }
    }
}
