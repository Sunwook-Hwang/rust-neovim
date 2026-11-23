//! Account lookup, enumeration and cached username completion.
use super::reovim_allocation_host;
use crate::allocation::{reovim_xfree, reovim_xstrdup};
use crate::garray::{
    ArrayHost, GArray, reovim_ga_append_via_ptr, reovim_ga_clear_strings, reovim_ga_init,
};
use crate::text::reovim_text_strlcpy;
use core::{ffi::CStr, ptr};

#[repr(C)]
struct Accounts {
    begin: unsafe extern "C" fn(),
    next: unsafe extern "C" fn() -> *const u8,
    end: unsafe extern "C" fn(),
    by_name: unsafe extern "C" fn(*const u8) -> *const u8,
    by_uid: unsafe extern "C" fn(u32) -> *const u8,
    name_offset: usize,
    dir_offset: usize,
}

unsafe extern "C" {
    static reovim_pwd_accounts: *const Accounts;
    static reovim_array_host: ArrayHost;
    fn snprintf(out: *mut u8, n: usize, fmt: *const u8, ...) -> i32;
}

static mut USERS: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 1,
    data: ptr::null_mut(),
};
static mut INITIALIZED: bool = false;

unsafe fn field(record: *const u8, offset: usize) -> *mut u8 {
    unsafe { record.add(offset).cast::<*mut u8>().read() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_add_user(users: *mut GArray, name: *mut u8, copy: bool) {
    unsafe {
        let name = if copy && !name.is_null() {
            reovim_xstrdup(name, &raw const reovim_allocation_host)
        } else {
            name
        };
        if name.is_null() || *name == 0 {
            if copy {
                reovim_xfree(name.cast(), &raw const reovim_allocation_host);
            }
            return;
        }
        let slot =
            reovim_ga_append_via_ptr(&raw const reovim_array_host, users, size_of::<*mut u8>());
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
        fn NetApiBufferFree(data: *mut core::ffi::c_void) -> u32;
    }
    unsafe extern "C" {
        fn utf16_to_utf8(name: *const u16, len: i32, result: *mut *mut u8) -> i32;
        fn semsg(fmt: *const core::ffi::c_char, ...) -> bool;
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
                let status = utf16_to_utf8(*info.add(i), -1, &mut name);
                if status != 0 {
                    semsg(c"utf16_to_utf8 failed: %d".as_ptr(), status);
                    break;
                }
                reovim_add_user(users, name, false);
            }
            NetApiBufferFree(info.cast());
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_get_usernames(users: *mut GArray) -> i32 {
    unsafe {
        if users.is_null() {
            return 0;
        }
        reovim_ga_init(
            &raw const reovim_array_host,
            users,
            size_of::<*mut u8>() as i32,
            20,
        );
        if let Some(db) = reovim_pwd_accounts.as_ref() {
            (db.begin)();
            loop {
                let user = (db.next)();
                if user.is_null() {
                    break;
                }
                reovim_add_user(users, field(user, db.name_offset), true);
            }
            (db.end)();
            let remote = super::access::reovim_os_getenv_noalloc(c"USER".as_ptr().cast());
            if !remote.is_null() && *remote != 0 {
                let name = CStr::from_ptr(remote.cast());
                if !names(&*users)
                    .iter()
                    .any(|&local| CStr::from_ptr(local.cast()) == name)
                {
                    let user = (db.by_name)(remote);
                    if !user.is_null() {
                        reovim_add_user(users, field(user, db.name_offset), true);
                    }
                }
            }
        } else {
            #[cfg(windows)]
            windows_names(users);
        }
        1
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_get_uname(uid: u32, out: *mut u8, size: usize) -> i32 {
    unsafe {
        if let Some(db) = reovim_pwd_accounts.as_ref() {
            let user = (db.by_uid)(uid);
            if !user.is_null() {
                let name = field(user, db.name_offset);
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

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_get_username(out: *mut u8, size: usize) -> i32 {
    #[cfg(unix)]
    unsafe extern "C" {
        fn getuid() -> u32;
    }
    #[cfg(unix)]
    let uid = unsafe { getuid() };
    #[cfg(not(unix))]
    let uid = 0;
    unsafe { reovim_os_get_uname(uid, out, size) }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_os_get_userdir(name: *const u8) -> *mut u8 {
    unsafe {
        if let Some(db) = reovim_pwd_accounts.as_ref()
            && !name.is_null()
            && *name != 0
        {
            let user = (db.by_name)(name);
            if !user.is_null() {
                return reovim_xstrdup(
                    field(user, db.dir_offset),
                    &raw const reovim_allocation_host,
                );
            }
        }
        ptr::null_mut()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_init_users() {
    unsafe {
        if !INITIALIZED {
            INITIALIZED = true;
            reovim_os_get_usernames(&raw mut USERS);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_free_users() {
    unsafe { reovim_ga_clear_strings(&raw const reovim_array_host, &raw mut USERS) };
}

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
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
