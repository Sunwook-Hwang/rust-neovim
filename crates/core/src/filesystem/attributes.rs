//! File ACL placeholders and two-pass extended attribute copying.
use core::{ffi::c_void, ptr};

#[unsafe(no_mangle)]
pub(crate) extern "C" fn reovim_os_get_acl(_path: *const u8) -> *mut c_void {
    ptr::null_mut()
}

#[unsafe(no_mangle)]
pub(crate) extern "C" fn reovim_os_set_acl(_path: *const u8, _acl: *mut c_void) {}

#[unsafe(no_mangle)]
pub(crate) extern "C" fn reovim_os_free_acl(_acl: *mut c_void) {}

#[repr(C)]
struct Xattrs {
    list: unsafe extern "C" fn(*const u8, *mut u8, usize) -> isize,
    get: unsafe extern "C" fn(*const u8, *const u8, *mut u8, usize) -> isize,
    set: unsafe extern "C" fn(*const u8, *const u8, *const u8, usize, i32) -> i32,
    too_big: i32,
    unsupported: i32,
    denied: i32,
    forbidden: i32,
    range: i32,
    too_big_msg: *const u8,
    range_msg: *const u8,
    other_msg: *const u8,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_copy_xattr(
    from: *const u8,
    to: *const u8,
    errno: *mut i32,
    host: &Xattrs,
) -> *const u8 {
    unsafe {
        if from.is_null() {
            return ptr::null();
        }
        let capacity = (host.list)(from, ptr::null_mut(), 0);
        if capacity <= 0 {
            return ptr::null();
        }
        let mut keys = vec![0u8; capacity as usize];
        let listed = (host.list)(from, keys.as_mut_ptr(), keys.len());
        *errno = 0;
        keys.truncate(listed.max(0) as usize);
        let mut max_len = 0;
        let mut values = Vec::new();
        for copy in [false, true] {
            if copy {
                values.resize(max_len + 1, 0);
            }
            for key in keys.split_inclusive(|&b| b == 0) {
                let (data, available) = if copy {
                    (values.as_mut_ptr(), max_len)
                } else {
                    (ptr::null_mut(), 0)
                };
                let n = (host.get)(from, key.as_ptr(), data, available);
                let copied =
                    n >= 0 && copy && (host.set)(to, key.as_ptr(), data, n as usize, 0) == 0;
                if !copied {
                    let err = *errno;
                    if err == host.too_big {
                        return host.too_big_msg;
                    }
                    if err == host.range {
                        return host.range_msg;
                    }
                    if err != 0
                        && err != host.unsupported
                        && err != host.denied
                        && err != host.forbidden
                    {
                        return host.other_msg;
                    }
                }
                if !copy && n > 0 {
                    max_len = max_len.max(n as usize);
                }
            }
        }
        ptr::null()
    }
}
