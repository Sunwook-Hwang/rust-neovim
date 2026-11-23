//! Process identity, hostname, and application scheduling policy.
use crate::text::reovim_text_strlcpy;
use core::ffi::c_void;

#[unsafe(no_mangle)]
extern "C" fn reovim_os_get_pid() -> i64 {
    i64::from(std::process::id())
}

#[unsafe(no_mangle)]
extern "C" fn reovim_os_hint_priority(_flavor: i32, _role: i32) {
    #[cfg(target_vendor = "apple")]
    unsafe {
        unsafe extern "C" {
            static mach_task_self_: u32;
            fn task_policy_set(task: u32, flavor: i32, policy: *const i32, count: u32) -> i32;
        }
        task_policy_set(mach_task_self_, _flavor, &_role, 1);
    }
}

#[cfg(windows)]
unsafe fn windows_hostname(dst: *mut u8, capacity: usize, wide: *mut u16, wide_size: usize) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetComputerNameW(buf: *mut u16, size: *mut u32) -> i32;
        fn GetLastError() -> u32;
    }
    unsafe extern "C" {
        fn utf16_to_utf8(s: *const u16, len: i32, out: *mut *mut u8) -> i32;
        fn semsg(fmt: *const core::ffi::c_char, ...) -> bool;
    }
    unsafe {
        let mut size = wide_size as u32;
        if GetComputerNameW(wide, &mut size) == 0 {
            *dst = 0;
            let err = GetLastError();
            semsg(c"GetComputerNameW failed: %d".as_ptr(), err);
            return;
        }
        *wide.add(size as usize) = 0;
        let mut utf8 = core::ptr::null_mut();
        let status = utf16_to_utf8(wide, -1, &mut utf8);
        if status != 0 {
            semsg(c"utf16_to_utf8 failed: %d".as_ptr(), status);
            return;
        }
        reovim_text_strlcpy(dst, utf8, capacity);
        crate::allocation::reovim_xfree(utf8.cast(), &raw const super::reovim_allocation_host);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_get_hostname(
    dst: *mut u8,
    capacity: usize,
    scratch: *mut c_void,
    nodename: *const u8,
    uname: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    _wide_size: usize,
) {
    unsafe {
        if let Some(uname) = uname {
            if uname(scratch) < 0 {
                *dst = 0;
            } else {
                reovim_text_strlcpy(dst, nodename, capacity);
            }
            return;
        }
        #[cfg(windows)]
        windows_hostname(dst, capacity, scratch.cast(), _wide_size);
        #[cfg(not(windows))]
        {
            unsafe extern "C" {
                fn emsg(msg: *const u8) -> bool;
            }
            emsg(c"os_get_hostname failed: missing uname()".as_ptr().cast());
            *dst = 0;
        }
    }
}
