//! Process identity, hostname, and application scheduling policy.
#[cfg(windows)]
use crate::text::reovim_text_strlcpy;

#[cfg(unix)]
unsafe extern "C" {
    #[cfg(target_vendor = "apple")]
    static mach_task_self_: u32;
    #[cfg(target_vendor = "apple")]
    fn task_policy_set(task: u32, flavor: i32, policy: *const i32, count: u32) -> i32;
    fn gethostname(name: *mut core::ffi::c_char, len: usize) -> i32;
}

#[unsafe(export_name = "os_get_pid")]
pub(crate) extern "C" fn reovim_os_get_pid() -> i64 {
    i64::from(std::process::id())
}

#[unsafe(export_name = "os_hint_priority")]
pub extern "C" fn os_hint_priority() {
    #[cfg(target_vendor = "apple")]
    unsafe {
        const TASK_CATEGORY_POLICY: i32 = 1;
        const TASK_DEFAULT_APPLICATION: i32 = 7;
        let policy = TASK_DEFAULT_APPLICATION;
        task_policy_set(mach_task_self_, TASK_CATEGORY_POLICY, &policy, 1);
    }
}

#[cfg(windows)]
unsafe fn windows_hostname(dst: *mut u8, capacity: usize, wide: *mut u16, wide_size: usize) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetComputerNameW(buf: *mut u16, size: *mut u32) -> i32;
        fn GetLastError() -> u32;
    }
    unsafe {
        let mut size = wide_size as u32;
        if GetComputerNameW(wide, &mut size) == 0 {
            *dst = 0;
            let err = GetLastError();
            crate::message::semsg_bytes(
                format!("GetComputerNameW failed: {}", err as i32).as_bytes(),
            );
            return;
        }
        *wide.add(size as usize) = 0;
        let mut utf8 = core::ptr::null_mut();
        let status = crate::value::mbyte::utf16_to_utf8(wide, -1, &mut utf8);
        if status != 0 {
            crate::message::semsg_bytes(format!("utf16_to_utf8 failed: {status}").as_bytes());
            return;
        }
        reovim_text_strlcpy(dst, utf8, capacity);
        crate::allocation::xfree(utf8.cast());
    }
}

#[unsafe(export_name = "os_get_hostname")]
pub unsafe extern "C" fn os_get_hostname(dst: *mut u8, capacity: usize) {
    unsafe {
        #[cfg(unix)]
        {
            if capacity == 0 {
                return;
            }
            if gethostname(dst.cast(), capacity) < 0 {
                *dst = 0;
            } else {
                *dst.add(capacity - 1) = 0;
            }
        }
        #[cfg(windows)]
        {
            let mut wide = [0u16; 16];
            windows_hostname(dst, capacity, wide.as_mut_ptr(), wide.len());
        }
    }
}

pub(crate) fn os_get_pid() -> i64 {
    reovim_os_get_pid()
}
