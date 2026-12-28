//! Process identity, hostname, and application scheduling policy.
use crate::text::strlcpy_bytes;

#[cfg(target_vendor = "apple")]
use crate::libc_ext::{
    TASK_CATEGORY_POLICY, TASK_CATEGORY_POLICY_COUNT, task_policy_set, task_self_trap,
};

pub fn reovim_os_get_pid() -> i64 {
    i64::from(std::process::id())
}

pub fn os_hint_priority() {
    #[cfg(target_vendor = "apple")]
    {
        const TASK_DEFAULT_APPLICATION: i32 = 7;
        let policy = TASK_DEFAULT_APPLICATION;
        task_policy_set(
            task_self_trap(),
            TASK_CATEGORY_POLICY,
            &policy,
            TASK_CATEGORY_POLICY_COUNT,
        );
    }
}

#[cfg(windows)]
fn write_windows_hostname(dst: &mut [u8], wide: &mut [u16]) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetComputerNameW(buf: *mut u16, size: *mut u32) -> i32;
    }
    if dst.is_empty() {
        return;
    }
    let mut size = wide.len() as u32;
    // SAFETY: `wide` is a valid writable buffer of `size` UTF-16 code units; on nonzero return,
    // Win32 writes `size < wide.len()` UTF-16 code units plus a trailing NUL.
    let ok = unsafe { GetComputerNameW(wide.as_mut_ptr(), &mut size) };
    if ok == 0 {
        dst[0] = 0;
        let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        let msg = format!("GetComputerNameW failed: {err}");
        crate::upcalls::semsg(msg.as_bytes());
        return;
    }
    let len = (size as usize).min(wide.len());
    let utf8 = String::from_utf16_lossy(&wide[..len]);
    strlcpy_bytes(dst, utf8.as_bytes());
}

pub fn write_hostname(dst: &mut [u8]) {
    if dst.is_empty() {
        return;
    }
    #[cfg(unix)]
    {
        match crate::uv_native::os::hostname() {
            Ok(name) => {
                let _ = strlcpy_bytes(dst, name.as_bytes());
            }
            Err(_) => dst[0] = 0,
        }
    }
    #[cfg(windows)]
    {
        let mut wide = [0u16; 16];
        write_windows_hostname(dst, &mut wide);
    }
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
