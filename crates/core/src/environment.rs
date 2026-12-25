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
    reovim_get_appname, reovim_get_xdg_home, reovim_stdpaths_get_xdg_var, store_display_name,
};
pub(crate) use users::reovim_os_get_username;

use crate::allocation::{xfree, xmemdupz};
use core::{
    ffi::{CStr, c_char},
    ptr,
};

fn os_str_bytes(s: &std::ffi::OsStr) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        s.as_bytes().to_vec()
    }
    #[cfg(not(unix))]
    {
        s.to_string_lossy().into_owned().into_bytes()
    }
}

fn format_env_entry(key: &[u8], val: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(key.len() + 1 + val.len());
    out.extend_from_slice(key);
    out.push(b'=');
    out.extend_from_slice(val);
    out
}

fn split_delim_entry(value: &[u8], delim: u8) -> (&[u8], Option<&[u8]>) {
    if let Some(pos) = value.iter().position(|&b| b == delim) {
        (&value[..pos], Some(&value[pos + 1..]))
    } else {
        (value, None)
    }
}

pub extern "C" fn reovim_os_get_fullenv_size() -> usize {
    std::env::vars_os().count()
}

pub unsafe extern "C" fn reovim_os_copy_fullenv(env: *mut *mut u8, size: usize) {
    // SAFETY: Caller provides a writable array `env` of at least `size` pointer slots.
    unsafe {
        for (i, (key, val)) in std::env::vars_os().take(size).enumerate() {
            let entry = format_env_entry(&os_str_bytes(&key), &os_str_bytes(&val));
            env.add(i)
                .write(xmemdupz(entry.as_ptr().cast(), entry.len()).cast());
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

fn write_env_name(buf: &mut [u8], index: i32) -> bool {
    let Ok(idx) = usize::try_from(index) else {
        return false;
    };
    let Some((key, _)) = std::env::vars_os().nth(idx) else {
        return false;
    };
    let bytes = os_str_bytes(&key);
    if !buf.is_empty() {
        let copy_len = bytes.len().min(buf.len() - 1);
        buf[..copy_len].copy_from_slice(&bytes[..copy_len]);
        buf[copy_len] = 0;
    }
    true
}

pub extern "C-unwind" fn get_env_name(xp: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    let mut buf = [0u8; 256];
    if !write_env_name(&mut buf, index) {
        return ptr::null_mut();
    }
    xp.buffer.set(buf);
    xp.buffer.as_ptr().cast()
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
    fn format_env_entry_joins_key_and_value_with_equals() {
        assert_eq!(format_env_entry(b"HOME", b"/Users/dev"), b"HOME=/Users/dev");
        assert_eq!(format_env_entry(b"EMPTY", b""), b"EMPTY=");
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

    #[test]
    fn write_env_name_rejects_negative_and_out_of_range_indices() {
        let mut buf = [0xAAu8; 16];
        assert!(!write_env_name(&mut buf, -1));
        assert!(!write_env_name(&mut buf, i32::MAX));
        assert_eq!(buf, [0xAAu8; 16]);
    }
}
