//! Process identity, hostname, and application scheduling policy.
#[cfg(windows)]
use crate::text::reovim_text_strlcpy;

#[cfg(unix)]
use crate::libc_ext::gethostname;
#[cfg(target_vendor = "apple")]
use crate::libc_ext::{task_policy_set, task_self_trap};

pub fn reovim_os_get_pid() -> i64 {
    i64::from(std::process::id())
}

pub fn os_hint_priority() {
    #[cfg(target_vendor = "apple")]
    unsafe {
        const TASK_CATEGORY_POLICY: i32 = 1;
        const TASK_DEFAULT_APPLICATION: i32 = 7;
        let policy = TASK_DEFAULT_APPLICATION;
        task_policy_set(task_self_trap(), TASK_CATEGORY_POLICY, &policy, 1);
    }
}

#[cfg(windows)]
fn write_windows_hostname(dst: &mut [u8], wide: &mut [u16]) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetComputerNameW(buf: *mut u16, size: *mut u32) -> i32;
        fn GetLastError() -> u32;
    }
    if dst.is_empty() {
        return;
    }
    let mut size = wide.len() as u32;
    // SAFETY: `wide` is writable for `wide.len()` UTF-16 code units.
    if unsafe { GetComputerNameW(wide.as_mut_ptr(), &mut size) } == 0 {
        dst[0] = 0;
        // SAFETY: `GetLastError` reads the calling thread's last-error code.
        let err = unsafe { GetLastError() };
        let msg = format!("GetComputerNameW failed: {}", err as i32);
        // SAFETY: `msg` is a valid UTF-8 byte slice.
        unsafe { crate::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len()) };
        return;
    }
    wide[size as usize] = 0;
    let mut utf8 = core::ptr::null_mut();
    // SAFETY: `wide` is NUL-terminated UTF-16 and `utf8` is a valid out-pointer.
    let status =
        unsafe { crate::upcalls::reovim_upcall_l0_utf16_to_utf8(wide.as_ptr(), -1, &mut utf8) };
    if status != 0 {
        let msg = format!("utf16_to_utf8 failed: {status}");
        // SAFETY: `msg` is a valid UTF-8 byte slice.
        unsafe { crate::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len()) };
        return;
    }
    // SAFETY: `dst` is writable for `dst.len()` bytes and `utf8` is a NUL-terminated C string.
    unsafe { reovim_text_strlcpy(dst.as_mut_ptr(), utf8, dst.len()) };
    // SAFETY: `utf8` was allocated by `utf16_to_utf8` via the editor allocator.
    unsafe { crate::allocation::xfree(utf8.cast()) };
}

pub fn write_hostname(dst: &mut [u8]) {
    if dst.is_empty() {
        return;
    }
    #[cfg(unix)]
    {
        let cap = dst.len();
        // SAFETY: `dst` is writable for `cap` bytes.
        if unsafe { gethostname(dst.as_mut_ptr().cast(), cap) } < 0 {
            dst[0] = 0;
        } else {
            dst[cap - 1] = 0;
        }
    }
    #[cfg(windows)]
    {
        let mut wide = [0u16; 16];
        write_windows_hostname(dst, &mut wide);
    }
}

/// # Safety
/// When `capacity > 0`, `dst` must be writable for `capacity` bytes.
pub unsafe fn os_get_hostname(dst: *mut u8, capacity: usize) {
    if capacity == 0 || dst.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `dst` is writable for `capacity` bytes.
    let buf = unsafe { core::slice::from_raw_parts_mut(dst, capacity) };
    write_hostname(buf);
}

pub fn os_get_pid() -> i64 {
    reovim_os_get_pid()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_hostname_handles_empty_single_byte_and_normal_buffers() {
        let mut empty = [];
        write_hostname(&mut empty);

        let mut single = *b"x";
        write_hostname(&mut single);
        assert_eq!(single[0], 0);

        let mut buf = [b'x'; 256];
        write_hostname(&mut buf);
        assert!(buf.contains(&0));
    }
}
