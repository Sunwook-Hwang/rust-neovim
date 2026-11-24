//! Environment snapshots, completion names, and delimited path lists.
pub(crate) mod access;
pub(crate) use access::reovim_os_setenv;
pub(crate) mod expand;
pub(crate) mod home;
pub(crate) use home::{reovim_home_replace, reovim_home_replace_save};
pub(crate) mod identity;
pub(crate) mod locale;
pub(crate) use locale::reovim_free_locales;
mod runtime;
pub(crate) mod stdpaths;
pub(crate) mod users;
#[cfg(windows)]
pub(crate) use access::reovim_restore_env_var;
pub(crate) use access::{reovim_env_init, reovim_os_env_exists, reovim_os_unsetenv};
pub(crate) use access::{reovim_os_getenv, reovim_os_getenv_noalloc};
pub(crate) use expand::reovim_expand_env;
pub(crate) use identity::reovim_os_get_pid;
pub(crate) use runtime::{reovim_vim_get_prefix_from_exepath, reovim_vim_getenv};
pub(crate) use stdpaths::{
    reovim_get_appname, reovim_get_xdg_home, reovim_stdpaths_get_xdg_var,
    reovim_stdpaths_user_state_subpath, store_display_name,
};
pub(crate) use users::reovim_os_get_username;

use crate::allocation::{xfree, xmemdupz};
use crate::text::{length, reovim_text_strlcpy};
use core::{
    ffi::{c_char, c_void},
    ptr,
};

unsafe extern "C" {
    static reovim_syntax_host: crate::syntax::SyntaxHost;
    fn strchr(s: *const u8, c: i32) -> *mut u8;
}

#[cfg(unix)]
mod native {
    use super::*;
    use crate::allocation::xstrdup;

    pub(super) unsafe fn entries() -> impl Iterator<Item = *const u8> {
        #[cfg(target_vendor = "apple")]
        unsafe extern "C" {
            fn _NSGetEnviron() -> *mut *mut *mut u8;
        }
        #[cfg(not(target_vendor = "apple"))]
        unsafe extern "C" {
            static mut environ: *mut *mut u8;
        }
        #[cfg(target_vendor = "apple")]
        let mut next = unsafe { *_NSGetEnviron() };
        #[cfg(not(target_vendor = "apple"))]
        let mut next = unsafe { environ };
        core::iter::from_fn(move || unsafe {
            let entry = *next;
            if entry.is_null() {
                None
            } else {
                next = next.add(1);
                Some(entry.cast_const())
            }
        })
    }

    pub(super) unsafe fn copy(entry: *const u8) -> *mut u8 {
        unsafe { xstrdup(entry) }
    }

    pub(super) unsafe fn name(entry: *const u8) -> *mut u8 {
        unsafe { copy_name(entry, 0) }
    }
}

#[cfg(windows)]
mod native {
    use super::*;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetEnvironmentStringsW() -> *mut u16;
        fn FreeEnvironmentStringsW(block: *mut u16) -> i32;
    }

    unsafe extern "C" {
        fn wcslen(s: *const u16) -> usize;
    }

    pub(super) struct Entries {
        block: *mut u16,
        next: *const u16,
    }

    impl Drop for Entries {
        fn drop(&mut self) {
            if !self.block.is_null() {
                unsafe { FreeEnvironmentStringsW(self.block) };
            }
        }
    }

    impl Iterator for Entries {
        type Item = *const u16;

        fn next(&mut self) -> Option<Self::Item> {
            unsafe {
                let entry = self.next;
                if entry.is_null() || *entry == 0 {
                    return None;
                }
                self.next = entry.add(wcslen(entry) + 1);
                Some(entry)
            }
        }
    }

    pub(super) unsafe fn entries() -> Entries {
        let block = unsafe { GetEnvironmentStringsW() };
        Entries { block, next: block }
    }

    pub(super) unsafe fn copy(entry: *const u16) -> *mut u8 {
        unsafe {
            let mut text = ptr::null_mut();
            let status = crate::value::mbyte::utf16_to_utf8(entry, -1, &mut text);
            if status != 0 {
                crate::message::semsg_bytes(format!("utf16_to_utf8 failed: {status}").as_bytes());
                return ptr::null_mut();
            }
            text
        }
    }

    pub(super) unsafe fn name(entry: *const u16) -> *mut u8 {
        unsafe {
            let text = copy(entry);
            if text.is_null() {
                return text;
            }
            // Drive-specific entries such as "=C:=..." have an initial '=' in the name.
            let result = copy_name(text, usize::from(*text == b'='));
            xfree(text.cast());
            result
        }
    }
}

unsafe fn copy_name(entry: *const u8, skip: usize) -> *mut u8 {
    unsafe {
        let end = strchr(entry.add(skip), i32::from(b'=')).cast_const();
        // Environment entries are NAME=VALUE. A bare '=' can still produce an empty name.
        if end.is_null() {
            return ptr::null_mut();
        }
        xmemdupz(entry.cast(), end.offset_from_unsigned(entry)).cast()
    }
}

#[unsafe(export_name = "os_get_fullenv_size")]
unsafe extern "C" fn reovim_os_get_fullenv_size() -> usize {
    unsafe { native::entries().count() }
}

#[unsafe(export_name = "os_copy_fullenv")]
unsafe extern "C" fn reovim_os_copy_fullenv(env: *mut *mut u8, size: usize) {
    unsafe {
        for (i, entry) in native::entries().take(size).enumerate() {
            let copy = native::copy(entry);
            if copy.is_null() {
                break;
            }
            env.add(i).write(copy);
        }
    }
}

#[unsafe(export_name = "os_free_fullenv")]
pub(crate) unsafe extern "C" fn reovim_os_free_fullenv(env: *mut *mut u8) {
    if env.is_null() {
        return;
    }
    unsafe {
        let mut slot = env;
        while !(*slot).is_null() {
            xfree((*slot).cast());
            slot.write(ptr::null_mut());
            slot = slot.add(1);
        }
        xfree(env.cast());
    }
}

#[unsafe(export_name = "os_getenvname_at_index")]
unsafe extern "C" fn reovim_os_getenvname_at_index(index: usize) -> *mut u8 {
    unsafe {
        let mut entries = native::entries();
        entries
            .nth(index)
            .map_or(ptr::null_mut(), |entry| native::name(entry))
    }
}

unsafe fn reovim_get_env_name(buf: *mut u8, size: usize, index: i32) -> *mut u8 {
    debug_assert!(index >= 0);
    unsafe {
        let name = reovim_os_getenvname_at_index(index as usize);
        if name.is_null() {
            return name;
        }
        reovim_text_strlcpy(buf, name, size);
        xfree(name.cast());
        buf
    }
}

#[unsafe(export_name = "get_env_name")]
pub unsafe extern "C" fn get_env_name(xp: *mut c_void, index: i32) -> *mut u8 {
    unsafe {
        let buf = xp.cast::<u8>().add(reovim_syntax_host.xp_buf);
        reovim_get_env_name(buf, reovim_syntax_host.xp_buf_len, index)
    }
}

#[unsafe(export_name = "vim_env_iter")]
unsafe extern "C" fn reovim_vim_env_iter(
    delim: c_char,
    value: *const u8,
    iter: *const u8,
    dir: *mut *const u8,
    len: *mut usize,
) -> *const u8 {
    unsafe {
        let start = if iter.is_null() { value } else { iter };
        dir.write(start);
        let end = strchr(start, i32::from(delim));
        if end.is_null() {
            len.write(length(start));
            return ptr::null();
        }
        len.write(end.offset_from_unsigned(start));
        end.add(1)
    }
}

#[unsafe(export_name = "vim_env_iter_rev")]
unsafe extern "C" fn reovim_vim_env_iter_rev(
    delim: c_char,
    value: *const u8,
    iter: *const u8,
    dir: *mut *const u8,
    len: *mut usize,
) -> *const u8 {
    unsafe {
        // The cookie just before value represents a leading empty field. Recover its
        // exclusive end with wrapping_add before taking an in-bounds difference.
        let size = if iter.is_null() {
            length(value)
        } else {
            iter.wrapping_add(1).offset_from_unsigned(value)
        };
        let bytes = core::slice::from_raw_parts(value, size);
        if let Some(i) = bytes.iter().rposition(|&byte| byte == delim as u8) {
            dir.write(value.add(i + 1));
            len.write(size - i - 1);
            value.add(i).wrapping_sub(1)
        } else {
            dir.write(value);
            len.write(size);
            ptr::null()
        }
    }
}
