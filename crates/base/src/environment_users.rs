//! Account lookup, enumeration and cached username completion.
use crate::allocation::xstrdup;
use core::{ffi::CStr, ptr};
use std::{ffi::CString, io::Write, sync::Mutex};

#[cfg(unix)]
type UvUid = u32;
#[cfg(windows)]
type UvUid = u8;

#[cfg(unix)]
#[repr(C)]
struct Passwd {
    pw_name: *mut u8,
    pw_passwd: *mut u8,
    pw_uid: u32,
    pw_gid: u32,
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly",
    ))]
    pw_change: isize,
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly",
    ))]
    pw_class: *mut u8,
    pw_gecos: *mut u8,
    pw_dir: *mut u8,
    pw_shell: *mut u8,
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly",
    ))]
    pw_expire: isize,
}

#[cfg(unix)]
use crate::libc_ext::{endpwent, getpwent, getpwnam, getpwuid, getuid, setpwent};

enum UserCache {
    Uninit,
    Loaded(Vec<CString>),
    Freed,
}

static USERS_CACHE: Mutex<UserCache> = Mutex::new(UserCache::Uninit);

fn write_cstr_truncated(src: &[u8], out: &mut [u8]) {
    if out.is_empty() {
        return;
    }
    let len = src.len().min(out.len() - 1);
    out[..len].copy_from_slice(&src[..len]);
    out[len] = 0;
}

fn collect_usernames() -> Vec<CString> {
    let mut collected = Vec::new();
    #[cfg(unix)]
    // SAFETY: `setpwent`/`getpwent`/`endpwent` and `getpwnam` are POSIX passwd queries on the
    // main thread; each non-null `pw_name` is copied into an owned `CString` before the next call.
    unsafe {
        setpwent();
        loop {
            let user = getpwent().cast::<Passwd>();
            if user.is_null() {
                break;
            }
            let name = (*user).pw_name;
            if !name.is_null() && *name != 0 {
                collected.push(CStr::from_ptr(name.cast()).to_owned());
            }
        }
        endpwent();
        let remote = crate::upcalls::reovim_upcall_l0_os_getenv_noalloc(c"USER".as_ptr().cast());
        if !remote.is_null() && *remote != 0 {
            let name = CStr::from_ptr(remote.cast());
            if !collected.iter().any(|local| local.as_c_str() == name) {
                let user = getpwnam(remote).cast::<Passwd>();
                if !user.is_null() {
                    let pw_name = (*user).pw_name;
                    if !pw_name.is_null() && *pw_name != 0 {
                        collected.push(CStr::from_ptr(pw_name.cast()).to_owned());
                    }
                }
            }
        }
    }
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn NetUserEnum(
                server: *const u16,
                level: u32,
                filter: u32,
                out: *mut *mut *const u16,
                preferred: u32,
                read: *mut u32,
                total: *mut u32,
                resume: *mut u32,
            ) -> u32;
            fn NetApiBufferFree(data: *mut core::ffi::c_void) -> u32;
        }
        // SAFETY: `NetUserEnum` allocates `info` with `count` UTF-16 entries freed by `NetApiBufferFree`.
        unsafe {
            let (mut count, mut total) = (0, 0);
            let mut info = ptr::null_mut();
            if NetUserEnum(
                ptr::null(),
                0,
                0,
                &mut info,
                u32::MAX,
                &mut count,
                &mut total,
                ptr::null_mut(),
            ) == 0
            {
                for i in 0..count as usize {
                    let mut name = ptr::null_mut();
                    let status =
                        crate::upcalls::reovim_upcall_l0_utf16_to_utf8(*info.add(i), -1, &mut name);
                    if status != 0 {
                        let msg = format!("utf16_to_utf8 failed: {status}");
                        crate::upcalls::semsg(msg);
                        break;
                    }
                    if !name.is_null() && *name != 0 {
                        collected.push(CStr::from_ptr(name.cast()).to_owned());
                    }
                    crate::allocation::xfree(name.cast());
                }
                NetApiBufferFree(info.cast());
            }
        }
    }
    collected
}

pub fn format_uname(uid: u32, out: &mut [u8]) -> i32 {
    if out.is_empty() {
        return 0;
    }
    #[cfg(unix)]
    {
        // SAFETY: `getpwuid` returns null or a static `Passwd`; copy `pw_name` immediately.
        let found = unsafe {
            let user = getpwuid(uid).cast::<Passwd>();
            if !user.is_null() {
                let name = (*user).pw_name;
                if !name.is_null() && *name != 0 {
                    write_cstr_truncated(CStr::from_ptr(name.cast()).to_bytes(), out);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };
        if found {
            return 1;
        }
    }
    let mut tmp = [0u8; 32];
    let mut cur = &mut tmp[..];
    let _ = write!(cur, "{}", uid as i32);
    let rem = cur.len();
    write_cstr_truncated(&tmp[..tmp.len() - rem], out);
    0
}

pub fn current_username(out: &mut [u8]) -> i32 {
    if out.is_empty() {
        return 0;
    }
    #[cfg(unix)]
    // SAFETY: `getuid` is always safe to call on Unix and takes no pointers.
    let uid = unsafe { getuid() };
    #[cfg(not(unix))]
    let uid = 0;

    format_uname(uid, out)
}

pub unsafe fn reovim_os_get_username(out: *mut u8, size: usize) -> i32 {
    if out.is_null() || size == 0 {
        return 0;
    }
    // SAFETY: Caller supplies writable `out[..size]`.
    let slice = unsafe { core::slice::from_raw_parts_mut(out, size) };
    current_username(slice)
}

pub unsafe fn reovim_os_get_userdir(name: *const u8) -> *mut u8 {
    // SAFETY: Caller supplies null or a valid NUL-terminated username; `getpwnam` returns static `Passwd`.
    unsafe {
        #[cfg(unix)]
        if !name.is_null() && *name != 0 {
            let user = getpwnam(name).cast::<Passwd>();
            if !user.is_null() {
                return xstrdup((*user).pw_dir);
            }
        }
        #[cfg(not(unix))]
        let _ = name;
        ptr::null_mut()
    }
}

fn reovim_init_users() {
    {
        let guard = USERS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if !matches!(*guard, UserCache::Uninit) {
            return;
        }
    }
    // Enumerate outside the lock so OS/upcall callbacks cannot re-enter under `USERS_CACHE`.
    let collected = collect_usernames();
    let mut guard = USERS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(*guard, UserCache::Uninit) {
        *guard = UserCache::Loaded(collected);
    }
}

#[allow(dead_code)]
fn reovim_free_users() {
    let old = {
        let mut guard = USERS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        core::mem::replace(&mut *guard, UserCache::Freed)
    };
    drop(old);
}

fn reovim_get_users(index: i32) -> *mut u8 {
    reovim_init_users();
    let Ok(idx) = usize::try_from(index) else {
        return ptr::null_mut();
    };
    let guard = USERS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*guard {
        UserCache::Loaded(entries) => entries
            .get(idx)
            .map_or(ptr::null_mut(), |s| s.as_ptr().cast::<u8>().cast_mut()),
        UserCache::Uninit | UserCache::Freed => ptr::null_mut(),
    }
}

fn match_user_prefix(prefix: &[u8]) -> i32 {
    reovim_init_users();
    let mut result = 0;
    let guard = USERS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let UserCache::Loaded(entries) = &*guard {
        for entry in entries {
            let bytes = entry.as_bytes();
            if bytes == prefix {
                return 2;
            }
            if bytes.starts_with(prefix) {
                result = 1;
            }
        }
    }
    result
}

pub use reovim_os_get_username as entry_os_get_username;

/// # Safety
/// Retains Neovim's `os_get_uname` C entry point contract.
#[allow(clippy::useless_conversion)]
pub unsafe fn entry_os_get_uname(uid: UvUid, s: *mut u8, len: usize) -> i32 {
    if s.is_null() || len == 0 {
        return 0;
    }
    // SAFETY: Caller upholds `os_get_uname` C contract for writable `s[..len]`.
    let out = unsafe { core::slice::from_raw_parts_mut(s, len) };
    format_uname(u32::from(uid), out)
}

/// Releases the cached OS user list.
#[allow(dead_code)]
pub fn entry_free_users() {
    reovim_free_users();
}

pub extern "C-unwind" fn entry_get_users(_xp: &crate::expand::Expand, idx: i32) -> *mut u8 {
    reovim_get_users(idx)
}

/// # Safety
/// Retains Neovim's `match_user` C entry point contract.
pub unsafe fn entry_match_user(name: *const u8) -> i32 {
    // SAFETY: Caller upholds `match_user` C contract for NUL-terminated `name`.
    let prefix = unsafe { CStr::from_ptr(name.cast()).to_bytes() };
    match_user_prefix(prefix)
}

#[cfg(test)]
mod tests {
    use super::{current_username, write_cstr_truncated};
    use core::ffi::CStr;

    #[test]
    fn current_username_handles_empty_single_byte_and_normal_buffers() {
        assert_eq!(current_username(&mut []), 0);

        let mut one = [0xAAu8];
        let rc_one = current_username(&mut one);
        assert!(matches!(rc_one, 0 | 1));
        assert_eq!(one, [0]);

        let mut buf = [0xAAu8; 64];
        let rc = current_username(&mut buf);
        assert!(matches!(rc, 0 | 1));
        let name = CStr::from_bytes_until_nul(&buf).expect("NUL-terminated username");
        assert!(!name.to_bytes().is_empty());
    }

    #[test]
    fn write_cstr_truncated_respects_capacity_and_nul_terminates() {
        write_cstr_truncated(b"alice", &mut []);

        let mut one = [0xFFu8];
        write_cstr_truncated(b"alice", &mut one);
        assert_eq!(one, [0]);

        let mut short = [0xFFu8; 4];
        write_cstr_truncated(b"alice", &mut short);
        assert_eq!(short, *b"ali\0");

        let mut exact = [0xFFu8; 6];
        write_cstr_truncated(b"alice", &mut exact);
        assert_eq!(exact, *b"alice\0");
    }
}
