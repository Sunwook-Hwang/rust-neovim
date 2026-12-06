//! Environment snapshots, completion names, and delimited path lists.
pub mod access;
pub use access::reovim_os_setenv;
pub mod expand;
pub mod home;
pub use home::{reovim_home_replace, reovim_home_replace_save};
pub use reovim_base::environment_identity as identity;
pub mod locale;
pub mod runtime;
pub mod stdpaths;
#[cfg(windows)]
pub use access::reovim_restore_env_var;
pub use access::{reovim_env_init, reovim_os_unsetenv};
pub use access::{reovim_os_env_exists, reovim_os_getenv, reovim_os_getenv_noalloc};
pub use expand::reovim_expand_env;
pub use identity::reovim_os_get_pid;
pub use reovim_base::environment_users as users;
pub use runtime::{reovim_vim_get_prefix_from_exepath, reovim_vim_getenv};
pub use stdpaths::{
    reovim_get_appname, reovim_get_xdg_home, reovim_stdpaths_get_xdg_var,
    reovim_stdpaths_user_state_subpath, store_display_name,
};
pub(crate) use users::reovim_os_get_username;

use crate::allocation::{xfree, xmemdupz};
use crate::text::reovim_text_strlcpy;
use core::{
    ffi::{CStr, c_char, c_void},
    ptr,
};

#[cfg(unix)]
mod native {
    use super::*;
    use crate::allocation::xstrdup;

    pub(super) unsafe fn entries() -> impl Iterator<Item = *const u8> {
        #[cfg(target_vendor = "apple")]
        // SAFETY: `_NSGetEnviron` returns a non-null pointer to the process `environ` vector.
        let mut next = unsafe { *crate::ffi::libc_ext::_NSGetEnviron() };
        #[cfg(not(target_vendor = "apple"))]
        // SAFETY: `environ` is the process-global NULL-terminated environment vector.
        let mut next = unsafe { crate::ffi::libc_ext::environ.cast::<*mut u8>() };
        core::iter::from_fn(move || {
            // SAFETY: `next` walks the NULL-terminated process `environ` array.
            unsafe {
                let entry = *next;
                if entry.is_null() {
                    None
                } else {
                    next = next.add(1);
                    Some(entry.cast_const())
                }
            }
        })
    }

    pub(super) unsafe fn copy(entry: *const u8) -> *mut u8 {
        // SAFETY: `entry` is a valid NUL-terminated string from `environ`.
        unsafe { xstrdup(entry) }
    }

    pub(super) unsafe fn name(entry: *const u8) -> *mut u8 {
        // SAFETY: `entry` is a valid NUL-terminated `NAME=VALUE` string from `environ`.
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

    use crate::ffi::libc_ext::wcslen;

    pub(super) struct Entries {
        block: *mut u16,
        next: *const u16,
    }

    impl Drop for Entries {
        fn drop(&mut self) {
            if !self.block.is_null() {
                // SAFETY: `self.block` was returned by `GetEnvironmentStringsW` and is owned by `self`.
                unsafe { FreeEnvironmentStringsW(self.block) };
            }
        }
    }

    impl Iterator for Entries {
        type Item = *const u16;

        fn next(&mut self) -> Option<Self::Item> {
            // SAFETY: `self.next` walks the double-NUL-terminated UTF-16 block from `GetEnvironmentStringsW`.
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
        // SAFETY: `GetEnvironmentStringsW` returns a newly allocated environment block or null.
        let block = unsafe { GetEnvironmentStringsW() };
        Entries { block, next: block }
    }

    pub(super) unsafe fn copy(entry: *const u16) -> *mut u8 {
        // SAFETY: `entry` is a valid NUL-terminated UTF-16 string from `GetEnvironmentStringsW`.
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
        // SAFETY: `entry` is a valid NUL-terminated UTF-16 environment entry.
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

fn env_entry_name(entry: &[u8], skip: usize) -> Option<&[u8]> {
    let tail = entry.get(skip..)?;
    let eq_offset = tail.iter().position(|&b| b == b'=')?;
    Some(&entry[..skip + eq_offset])
}

fn split_delim_entry(value: &[u8], delim: u8) -> (&[u8], Option<&[u8]>) {
    if let Some(pos) = value.iter().position(|&b| b == delim) {
        (&value[..pos], Some(&value[pos + 1..]))
    } else {
        (value, None)
    }
}

unsafe fn copy_name(entry: *const u8, skip: usize) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated environment entry (`NAME=VALUE`).
    unsafe {
        let bytes = CStr::from_ptr(entry.cast()).to_bytes();
        match env_entry_name(bytes, skip) {
            Some(name) => xmemdupz(name.as_ptr().cast(), name.len()).cast(),
            None => ptr::null_mut(),
        }
    }
}

pub unsafe extern "C" fn reovim_os_get_fullenv_size() -> usize {
    // SAFETY: Iterates the process environment on the main thread without mutating it.
    unsafe { native::entries().count() }
}

pub unsafe extern "C" fn reovim_os_copy_fullenv(env: *mut *mut u8, size: usize) {
    // SAFETY: Caller provides a writable array `env` of at least `size` pointer slots.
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

pub unsafe extern "C" fn reovim_os_free_fullenv(env: *mut *mut u8) {
    if env.is_null() {
        return;
    }
    // SAFETY: `env` is a NULL-terminated heap array of `xstrdup`-allocated strings.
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

unsafe fn reovim_get_env_name(buf: *mut u8, size: usize, index: i32) -> *mut u8 {
    let Ok(idx) = usize::try_from(index) else {
        return ptr::null_mut();
    };
    // SAFETY: `buf` is writable for `size` bytes; `native::entries()` yields valid env entries.
    unsafe {
        let Some(entry) = native::entries().nth(idx) else {
            return ptr::null_mut();
        };
        let name = native::name(entry);
        if name.is_null() {
            return name;
        }
        reovim_text_strlcpy(buf, name, size);
        xfree(name.cast());
        buf
    }
}

pub unsafe extern "C" fn get_env_name(xp: *mut c_void, index: i32) -> *mut u8 {
    // SAFETY: `xp` points to a valid `expand_T` whose scratch buffer is at offset 120 (256 bytes).
    unsafe {
        let buf = xp.cast::<u8>().add(120);
        reovim_get_env_name(buf, 256, index)
    }
}

pub unsafe extern "C" fn reovim_vim_env_iter(
    delim: c_char,
    value: *const u8,
    iter: *const u8,
    dir: *mut *const u8,
    len: *mut usize,
) -> *const u8 {
    // SAFETY: `value` (and non-null `iter`) are valid NUL-terminated C strings; `dir` and `len` are valid out-pointers.
    unsafe {
        let start = if iter.is_null() { value } else { iter };
        dir.write(start);
        let bytes = CStr::from_ptr(start.cast()).to_bytes();
        let (segment, rest) = split_delim_entry(bytes, delim as u8);
        len.write(segment.len());
        match rest {
            Some(next) => next.as_ptr(),
            None => ptr::null(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_entry_name_splits_at_equals() {
        assert_eq!(env_entry_name(b"HOME=/Users/dev", 0), Some(&b"HOME"[..]));
        assert_eq!(env_entry_name(b"=C:=C:\\foo", 1), Some(&b"=C:"[..]));
        assert_eq!(env_entry_name(b"=empty", 0), Some(&b""[..]));
        assert_eq!(env_entry_name(b"NOEQUALS", 0), None);
        assert_eq!(env_entry_name(b"A", 5), None);
    }

    #[test]
    fn split_delim_entry_walks_colon_list() {
        let (seg, rest) = split_delim_entry(b"/a:/b:/c", b':');
        assert_eq!(seg, b"/a");
        let rest = rest.unwrap();
        let (seg, rest) = split_delim_entry(rest, b':');
        assert_eq!(seg, b"/b");
        let rest = rest.unwrap();
        let (seg, rest) = split_delim_entry(rest, b':');
        assert_eq!(seg, b"/c");
        assert_eq!(rest, None);
    }
}
