//! File ACL placeholders and two-pass extended attribute copying.
use core::{ffi::c_void, ptr};

pub fn reovim_os_get_acl(_path: *const u8) -> *mut c_void {
    ptr::null_mut()
}

pub fn reovim_os_set_acl(_path: *const u8, _acl: *mut c_void) {}

pub fn reovim_os_free_acl(_acl: *mut c_void) {}

#[cfg(target_os = "linux")]
use crate::libc_ext::{__errno_location, getxattr, listxattr, setxattr};

#[cfg(target_os = "linux")]
pub fn os_copy_xattr(from: &core::ffi::CStr, to: &core::ffi::CStr) {
    const E2BIG: i32 = 7;
    const ENOTSUP: i32 = 95;
    const EACCES: i32 = 13;
    const EPERM: i32 = 1;
    const ERANGE: i32 = 34;
    const E_XATTR_E2BIG: &core::ffi::CStr = c"E1535: Failed to copy xattrs: list too big";
    const E_XATTR_ERANGE: &core::ffi::CStr = c"E1536: Failed to copy xattrs: buffer too small";
    const E_XATTR_OTHER: &core::ffi::CStr = c"E1537: Failed to copy xattrs";

    let (from, to) = (from.as_ptr().cast::<u8>(), to.as_ptr().cast::<u8>());
    // SAFETY: `from` and `to` are NUL-terminated path strings for Linux xattr syscalls.
    unsafe {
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
        let mut error: Option<&core::ffi::CStr> = None;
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
                        error = Some(E_XATTR_E2BIG);
                        break 'outer;
                    }
                    if err == ERANGE {
                        error = Some(E_XATTR_ERANGE);
                        break 'outer;
                    }
                    if err != 0 && err != ENOTSUP && err != EACCES && err != EPERM {
                        error = Some(E_XATTR_OTHER);
                        break 'outer;
                    }
                }
                if !copy && n > 0 {
                    max_len = max_len.max(n as usize);
                }
            }
        }
        if let Some(error) = error {
            crate::upcalls::emsg(error.into());
        }
    }
}
