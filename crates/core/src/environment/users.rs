//! Account lookup, enumeration and cached username completion.
use crate::allocation::{xfree, xstrdup};
use crate::garray::{GArray, ga_append_via_ptr, ga_clear_strings, ga_init};
use crate::text::reovim_text_strlcpy;
use core::{
    ffi::{CStr, c_void},
    ptr,
};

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

unsafe extern "C" {
    fn snprintf(out: *mut u8, n: usize, fmt: *const u8, ...) -> i32;
    #[cfg(unix)]
    fn setpwent();
    #[cfg(unix)]
    fn getpwent() -> *mut Passwd;
    #[cfg(unix)]
    fn endpwent();
    #[cfg(unix)]
    fn getpwnam(name: *const u8) -> *mut Passwd;
    #[cfg(unix)]
    fn getpwuid(uid: u32) -> *mut Passwd;
    #[cfg(unix)]
    fn getuid() -> u32;
    #[cfg(windows)]
    fn utf16_to_utf8(name: *const u16, len: i32, result: *mut *mut u8) -> i32;
}

static mut USERS: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 1,
    data: ptr::null_mut(),
};
static mut INITIALIZED: bool = false;

unsafe extern "C" fn reovim_add_user(users: *mut GArray, name: *mut u8, copy: bool) {
    unsafe {
        let name = if copy && !name.is_null() {
            xstrdup(name)
        } else {
            name
        };
        if name.is_null() || *name == 0 {
            if copy {
                xfree(name.cast());
            }
            return;
        }
        let slot = ga_append_via_ptr(users, size_of::<*mut u8>());
        slot.cast::<*mut u8>().write(name);
    }
}

unsafe fn names(users: &GArray) -> &[*mut u8] {
    if users.len == 0 {
        return &[];
    }
    unsafe { core::slice::from_raw_parts(users.data.cast(), users.len as usize) }
}

#[cfg(windows)]
unsafe fn windows_names(users: *mut GArray) {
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
                let status = crate::value::mbyte::utf16_to_utf8(*info.add(i), -1, &mut name);
                if status != 0 {
                    crate::message::semsg_bytes(
                        format!("utf16_to_utf8 failed: {status}").as_bytes(),
                    );
                    break;
                }
                reovim_add_user(users, name, false);
            }
            NetApiBufferFree(info.cast());
        }
    }
}

unsafe extern "C" fn reovim_os_get_usernames(users: *mut GArray) -> i32 {
    unsafe {
        if users.is_null() {
            return 0;
        }
        ga_init(users, size_of::<*mut u8>() as i32, 20);
        #[cfg(unix)]
        {
            setpwent();
            loop {
                let user = getpwent();
                if user.is_null() {
                    break;
                }
                reovim_add_user(users, (*user).pw_name, true);
            }
            endpwent();
            let remote = super::access::reovim_os_getenv_noalloc(c"USER".as_ptr().cast());
            if !remote.is_null() && *remote != 0 {
                let name = CStr::from_ptr(remote.cast());
                if !names(&*users)
                    .iter()
                    .any(|&local| CStr::from_ptr(local.cast()) == name)
                {
                    let user = getpwnam(remote);
                    if !user.is_null() {
                        reovim_add_user(users, (*user).pw_name, true);
                    }
                }
            }
        }
        #[cfg(windows)]
        windows_names(users);
        1
    }
}

unsafe extern "C" fn reovim_os_get_uname(uid: u32, out: *mut u8, size: usize) -> i32 {
    unsafe {
        #[cfg(unix)]
        {
            let user = getpwuid(uid);
            if !user.is_null() {
                let name = (*user).pw_name;
                if !name.is_null() && *name != 0 {
                    reovim_text_strlcpy(out, name, size);
                    return 1;
                }
            }
        }
        snprintf(out, size, c"%d".as_ptr().cast(), uid as i32);
        0
    }
}

pub(crate) unsafe extern "C" fn reovim_os_get_username(out: *mut u8, size: usize) -> i32 {
    #[cfg(unix)]
    let uid = unsafe { getuid() };
    #[cfg(not(unix))]
    let uid = 0;
    unsafe { reovim_os_get_uname(uid, out, size) }
}

pub(super) unsafe extern "C" fn reovim_os_get_userdir(name: *const u8) -> *mut u8 {
    unsafe {
        #[cfg(unix)]
        if !name.is_null() && *name != 0 {
            let user = getpwnam(name);
            if !user.is_null() {
                return xstrdup((*user).pw_dir);
            }
        }
        #[cfg(not(unix))]
        let _ = name;
        ptr::null_mut()
    }
}

unsafe extern "C" fn reovim_init_users() {
    unsafe {
        if !INITIALIZED {
            INITIALIZED = true;
            reovim_os_get_usernames(&raw mut USERS);
        }
    }
}

unsafe extern "C" fn reovim_free_users() {
    unsafe { ga_clear_strings(&raw mut USERS) };
}

unsafe extern "C" fn reovim_get_users(index: i32) -> *mut u8 {
    unsafe {
        reovim_init_users();
        let users = &raw const USERS;
        names(&*users)
            .get(index as usize)
            .copied()
            .unwrap_or(ptr::null_mut())
    }
}

unsafe extern "C" fn reovim_match_user(name: *const u8) -> i32 {
    unsafe {
        reovim_init_users();
        let prefix = CStr::from_ptr(name.cast()).to_bytes();
        let mut result = 0;
        let users = &raw const USERS;
        for &entry in names(&*users) {
            let bytes = CStr::from_ptr(entry.cast()).to_bytes();
            if bytes == prefix {
                return 2;
            }
            if bytes.starts_with(prefix) {
                result = 1;
            }
        }
        result
    }
}

/// # Safety
/// Retains Neovim's `os_get_usernames` C entry point contract.
#[unsafe(export_name = "os_get_usernames")]
pub unsafe extern "C" fn entry_os_get_usernames(users: *mut GArray) -> i32 {
    unsafe { reovim_os_get_usernames(users) }
}

/// # Safety
/// Retains Neovim's `os_get_username` C entry point contract.
#[unsafe(export_name = "os_get_username")]
pub unsafe extern "C" fn entry_os_get_username(s: *mut u8, len: usize) -> i32 {
    unsafe { reovim_os_get_username(s, len) }
}

/// # Safety
/// Retains Neovim's `os_get_uname` C entry point contract.
#[unsafe(export_name = "os_get_uname")]
#[allow(clippy::useless_conversion)]
pub unsafe extern "C" fn entry_os_get_uname(uid: UvUid, s: *mut u8, len: usize) -> i32 {
    unsafe { reovim_os_get_uname(u32::from(uid), s, len) }
}

/// # Safety
/// Retains Neovim's `os_get_userdir` C entry point contract.
#[unsafe(export_name = "os_get_userdir")]
pub unsafe extern "C" fn entry_os_get_userdir(name: *const u8) -> *mut u8 {
    unsafe { reovim_os_get_userdir(name) }
}

/// # Safety
/// Retains Neovim's `free_users` C entry point contract.
#[unsafe(export_name = "free_users")]
pub unsafe extern "C" fn entry_free_users() {
    unsafe { reovim_free_users() }
}

/// # Safety
/// Retains Neovim's `get_users` C entry point contract.
#[unsafe(export_name = "get_users")]
pub unsafe extern "C" fn entry_get_users(_xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_users(idx) }
}

/// # Safety
/// Retains Neovim's `match_user` C entry point contract.
#[unsafe(export_name = "match_user")]
pub unsafe extern "C" fn entry_match_user(name: *const u8) -> i32 {
    unsafe { reovim_match_user(name) }
}
