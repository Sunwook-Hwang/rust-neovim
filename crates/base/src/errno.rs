//! The `errno` of the current thread.

/// The number that the last failed call of the C library left.
#[cfg(not(windows))]
pub fn current_errno() -> i32 {
    std::io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or_default()
}

/// The number that the last failed call of the C library left. It is not the last error of Windows.
#[cfg(windows)]
pub fn current_errno() -> i32 {
    let mut error = 0;
    crate::libc_ext::_get_errno(&mut error);
    error
}
