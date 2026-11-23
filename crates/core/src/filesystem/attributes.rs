//! File ACL placeholders and two-pass extended attribute copying.
use core::{ffi::c_void, ptr};

#[unsafe(export_name = "os_get_acl")]
pub(crate) extern "C" fn reovim_os_get_acl(_path: *const u8) -> *mut c_void {
    ptr::null_mut()
}

#[unsafe(export_name = "os_set_acl")]
pub(crate) extern "C" fn reovim_os_set_acl(_path: *const u8, _acl: *mut c_void) {}

#[unsafe(export_name = "os_free_acl")]
pub(crate) extern "C" fn reovim_os_free_acl(_acl: *mut c_void) {}

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn listxattr(path: *const u8, list: *mut u8, size: usize) -> isize;
    fn getxattr(path: *const u8, name: *const u8, value: *mut u8, size: usize) -> isize;
    fn setxattr(path: *const u8, name: *const u8, value: *const u8, size: usize, flags: i32)
    -> i32;
    fn __errno_location() -> *mut i32;
}

#[cfg(target_os = "linux")]
#[unsafe(export_name = "os_copy_xattr")]
pub unsafe extern "C" fn os_copy_xattr(from: *const u8, to: *const u8) {
    const E2BIG: i32 = 7;
    const ENOTSUP: i32 = 95;
    const EACCES: i32 = 13;
    const EPERM: i32 = 1;
    const ERANGE: i32 = 34;
    const E_XATTR_E2BIG: &[u8] = b"E1535: Failed to copy xattrs: list too big\0";
    const E_XATTR_ERANGE: &[u8] = b"E1536: Failed to copy xattrs: buffer too small\0";
    const E_XATTR_OTHER: &[u8] = b"E1537: Failed to copy xattrs\0";

    unsafe {
        if from.is_null() {
            return;
        }
        let capacity = listxattr(from, ptr::null_mut(), 0);
        if capacity <= 0 {
            return;
        }
        let mut keys = vec![0u8; capacity as usize];
        let listed = listxattr(from, keys.as_mut_ptr(), keys.len());
        let errno = __errno_location();
        *errno = 0;
        keys.truncate(listed.max(0) as usize);
        let mut max_len = 0;
        let mut values = Vec::new();
        let mut error: *const u8 = ptr::null();
        'outer: for copy in [false, true] {
            if copy {
                values.resize(max_len + 1, 0);
            }
            for key in keys.split_inclusive(|&b| b == 0) {
                let (data, available) = if copy {
                    (values.as_mut_ptr(), max_len)
                } else {
                    (ptr::null_mut(), 0)
                };
                let n = getxattr(from, key.as_ptr(), data, available);
                let copied = n >= 0 && copy && setxattr(to, key.as_ptr(), data, n as usize, 0) == 0;
                if !copied {
                    let err = *errno;
                    if err == E2BIG {
                        error = E_XATTR_E2BIG.as_ptr();
                        break 'outer;
                    }
                    if err == ERANGE {
                        error = E_XATTR_ERANGE.as_ptr();
                        break 'outer;
                    }
                    if err != 0 && err != ENOTSUP && err != EACCES && err != EPERM {
                        error = E_XATTR_OTHER.as_ptr();
                        break 'outer;
                    }
                }
                if !copy && n > 0 {
                    max_len = max_len.max(n as usize);
                }
            }
        }
        if !error.is_null() {
            crate::message::emsg(error);
        }
    }
}
