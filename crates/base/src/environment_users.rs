//! Account lookup, enumeration and cached username completion.
use crate::allocation::xstrdup;
use crate::garray::{GArray, ga_append_via_ptr, ga_init};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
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
            fn NetApiBufferFree(data: *mut c_void) -> u32;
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
                        crate::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len());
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

fn format_uname(uid: u32, out: &mut [u8]) -> i32 {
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

pub unsafe extern "C" fn reovim_os_get_username(out: *mut u8, size: usize) -> i32 {
    if out.is_null() || size == 0 {
        return 0;
    }
    #[cfg(unix)]
    // SAFETY: `getuid` is always safe to call on Unix; caller supplies writable `out[..size]`.
    let (uid, slice) = unsafe { (getuid(), core::slice::from_raw_parts_mut(out, size)) };
    #[cfg(not(unix))]
    // SAFETY: Caller supplies writable `out[..size]`.
    let (uid, slice) = (0, unsafe { core::slice::from_raw_parts_mut(out, size) });

    format_uname(uid, slice)
}

pub unsafe extern "C" fn reovim_os_get_userdir(name: *const u8) -> *mut u8 {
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

/// # Safety
/// Retains Neovim's `os_get_usernames` C entry point contract.
#[allow(dead_code)]
pub unsafe extern "C" fn entry_os_get_usernames(users: *mut GArray) -> i32 {
    if users.is_null() {
        return 0;
    }
    let collected = collect_usernames();
    // SAFETY: Caller supplies a valid writable `GArray` to initialize and populate with `xstrdup` entries.
    unsafe {
        ga_init(users, size_of::<*mut u8>() as i32, 20);
        for entry in collected {
            let dup = xstrdup(entry.as_ptr().cast());
            let slot = ga_append_via_ptr(users, size_of::<*mut u8>());
            slot.cast::<*mut u8>().write(dup);
        }
    }
    1
}

/// # Safety
/// Retains Neovim's `os_get_username` C entry point contract.
pub unsafe extern "C" fn entry_os_get_username(s: *mut u8, len: usize) -> i32 {
    // SAFETY: Caller upholds `os_get_username` C contract for writable `s[..len]`.
    unsafe { reovim_os_get_username(s, len) }
}

/// # Safety
/// Retains Neovim's `os_get_uname` C entry point contract.
#[allow(clippy::useless_conversion)]
pub unsafe extern "C" fn entry_os_get_uname(uid: UvUid, s: *mut u8, len: usize) -> i32 {
    if s.is_null() || len == 0 {
        return 0;
    }
    // SAFETY: Caller upholds `os_get_uname` C contract for writable `s[..len]`.
    let out = unsafe { core::slice::from_raw_parts_mut(s, len) };
    format_uname(u32::from(uid), out)
}

/// # Safety
/// Retains Neovim's `os_get_userdir` C entry point contract.
#[allow(dead_code)]
pub unsafe extern "C" fn entry_os_get_userdir(name: *const u8) -> *mut u8 {
    // SAFETY: Caller upholds `os_get_userdir` C contract.
    unsafe { reovim_os_get_userdir(name) }
}

/// # Safety
/// Retains Neovim's `free_users` C entry point contract.
#[allow(dead_code)]
pub unsafe extern "C" fn entry_free_users() {
    reovim_free_users();
}

/// # Safety
/// Retains Neovim's `get_users` C entry point contract.
pub unsafe extern "C" fn entry_get_users(_xp: *mut c_void, idx: i32) -> *mut u8 {
    reovim_get_users(idx)
}

/// # Safety
/// Retains Neovim's `match_user` C entry point contract.
pub unsafe extern "C" fn entry_match_user(name: *const u8) -> i32 {
    // SAFETY: Caller upholds `match_user` C contract for NUL-terminated `name`.
    let prefix = unsafe { CStr::from_ptr(name.cast()).to_bytes() };
    match_user_prefix(prefix)
}
