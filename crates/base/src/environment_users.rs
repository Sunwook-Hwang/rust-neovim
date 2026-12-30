//! Account lookup, enumeration and cached username completion.
use core::ffi::CStr;
#[cfg(windows)]
use core::ptr;
use std::{
    ffi::CString,
    io::Write,
    sync::{Arc, Mutex},
};

#[cfg(unix)]
use crate::{
    libc_ext::{endpwent, getpwent, getuid, setpwent},
    uv_native::os::{Account, account},
};

enum UserCache {
    Uninit,
    Loaded(Arc<[CString]>),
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

/// One text of an account; none also when there is no such account.
#[cfg(unix)]
fn text_of(
    which: Account<'_>,
    text: impl FnOnce(&crate::libc_ext::Passwd<'_>) -> Option<CString>,
) -> Option<CString> {
    account(which, text).ok().flatten()
}

/// The names of all accounts.
#[cfg(unix)]
struct PasswdIter;

#[cfg(unix)]
impl PasswdIter {
    fn new() -> Self {
        setpwent();
        Self
    }
}

#[cfg(unix)]
impl Iterator for PasswdIter {
    type Item = CString;

    fn next(&mut self) -> Option<Self::Item> {
        // SAFETY: C keeps the account until the next call, which only this iterator makes, on the main thread. The
        // name is copied before that.
        let name = unsafe { getpwent().as_ref() }?.name;
        Some(name.map(|name| name.text().to_owned()).unwrap_or_default())
    }
}

#[cfg(unix)]
impl Drop for PasswdIter {
    fn drop(&mut self) {
        endpwent();
    }
}

fn collect_usernames() -> Vec<CString> {
    let mut collected = Vec::new();
    #[cfg(unix)]
    {
        collected.extend(PasswdIter::new().filter(|name| !name.is_empty()));
        let remote = crate::upcalls::reovim_upcall_l0_getenv(c"USER");
        if let Some(name) = remote.and_then(|name| CString::new(name).ok())
            && !collected.contains(&name)
            && let Some(pw_name) = text_of(Account::Name(&name), |it| {
                it.name.map(|name| name.text().to_owned())
            })
            && !pw_name.is_empty()
        {
            collected.push(pw_name);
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
                    let wide_ptr = *info.add(i);
                    if !wide_ptr.is_null() {
                        let mut len = 0;
                        while *wide_ptr.add(len) != 0 {
                            len += 1;
                        }
                        if len > 0 {
                            let wide = core::slice::from_raw_parts(wide_ptr, len);
                            let utf8 = String::from_utf16_lossy(wide);
                            if let Ok(name) = CString::new(utf8) {
                                collected.push(name);
                            }
                        }
                    }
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
    if let Some(name) = text_of(Account::Number(uid), |it| {
        it.name.map(|name| name.text().to_owned())
    }) && !name.is_empty()
    {
        write_cstr_truncated(name.to_bytes(), out);
        return 1;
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
    let uid = getuid();
    #[cfg(not(unix))]
    let uid = 0;

    format_uname(uid, out)
}

/// The home directory of the user `name`; none when it is empty or not a user.
pub fn userdir(name: &CStr) -> Option<CString> {
    #[cfg(unix)]
    if !name.is_empty() {
        return text_of(Account::Name(name), |it| {
            it.dir.map(|dir| dir.text().to_owned())
        });
    }
    #[cfg(not(unix))]
    let _ = name;
    None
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
        *guard = UserCache::Loaded(collected.into());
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

/// The names of the users; none once they were released.
fn users() -> Option<Arc<[CString]>> {
    reovim_init_users();
    let guard = USERS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*guard {
        UserCache::Loaded(entries) => Some(entries.clone()),
        UserCache::Uninit | UserCache::Freed => None,
    }
}

fn match_user_prefix(prefix: &[u8]) -> i32 {
    reovim_init_users();
    let mut result = 0;
    let guard = USERS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let UserCache::Loaded(entries) = &*guard {
        for entry in entries.iter() {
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

/// Releases the cached OS user list.
#[allow(dead_code)]
pub fn entry_free_users() {
    reovim_free_users();
}

pub fn entry_get_users(
    _xp: &crate::expand::Expand,
    idx: i32,
    take: &mut crate::expand::TakeName<'_>,
) -> bool {
    let users = users().unwrap_or_default();
    let name = usize::try_from(idx).ok().and_then(|idx| users.get(idx));
    crate::expand::give(name.map(CString::as_c_str), take)
}

/// `match_user()`: 2 when `name` is a user, 1 when the name of a user begins with it.
pub fn match_user(name: &CStr) -> i32 {
    match_user_prefix(name.to_bytes())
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
