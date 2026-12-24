//! Resolve the directory part on the filesystem and preserve the filename part.
#[cfg(any(target_os = "macos", windows))]
use super::retired::entry_path_fix_case;
use super::retired::{MAXPATHL, os_dirname, os_realpath};
use super::{BACKSLASH, UNIX, WINDOWS, append_bytes, is_absolute_bytes, with_url_bytes};
use core::{ffi::CStr, ptr, slice};
use reovim_base::allocation::reovim_xstrdup;
use reovim_base::text::strlcpy_bytes;
use std::ffi::CString;

/// Writes the full name of the directory `directory`, the current one when that is empty, to `buf`. When
/// the current directory cannot be had, `buf` says why.
pub fn full_directory(directory: &CStr, buf: &mut [u8], flags: u32) -> bool {
    if buf.is_empty() {
        return false;
    }
    if directory.is_empty() {
        let Err(why) = os_dirname(buf) else {
            return true;
        };
        strlcpy_bytes(buf, why.to_bytes());
        return false;
    }
    if os_realpath(directory, buf) {
        return true;
    }
    let bytes = directory.to_bytes();
    if is_absolute_bytes(bytes, flags) {
        return false;
    }
    let mut cwd = vec![0u8; MAXPATHL];
    let Ok(cwd) = os_dirname(&mut cwd) else {
        return false;
    };
    let used = strlcpy_bytes(buf, cwd.to_bytes()).min(buf.len() - 1);
    append_bytes(buf, used, bytes, flags, separator_text(flags)) != 0
}

fn separator_text(flags: u32) -> &'static [u8] {
    if flags & BACKSLASH != 0 { b"\\" } else { b"/" }
}

// A final ".." belongs to the directory passed to realpath. Otherwise the
// suffix after the last separator (or the Windows drive letter) stays literal.
fn directory_prefix(name: &[u8], windows: bool) -> usize {
    let mut sep = name.iter().rposition(|&b| b == b'/');
    if windows && sep.is_none() {
        sep = name.iter().rposition(|&b| b == b'\\');
        if sep.is_none() && name.get(1) == Some(&b':') && name[0].is_ascii_alphabetic() {
            sep = Some(1);
        }
    }
    let after = sep.map_or(0, |i| i + 1);
    if &name[after..] == b".." {
        name.len()
    } else {
        after
    }
}

fn path_to_absolute(name: &CStr, buf: &mut [u8], force: bool, flags: u32) -> i32 {
    let bytes = name.to_bytes();
    let windows = flags & WINDOWS != 0;
    let implicit_drive = windows && matches!(bytes.first(), Some(b'/' | b'\\'));
    let mut suffix_off = 0usize;
    if force || !is_absolute_bytes(bytes, flags) || implicit_drive {
        suffix_off = directory_prefix(bytes, windows);
        let directory = CString::new(&bytes[..suffix_off]).expect("C strings hold no NUL");
        if !full_directory(&directory, buf, flags) {
            return 0;
        }
    }
    let used = CStr::from_bytes_until_nul(buf).map_or(0, CStr::count_bytes);
    append_bytes(
        buf,
        used,
        &bytes[suffix_off..],
        flags,
        separator_text(flags),
    )
}

/// Safe slice-based path resolution matching `reovim_path_full_name`.
pub fn full_name_into(name: &CStr, buf: &mut [u8], force: bool, flags: u32) -> i32 {
    let Some(first) = buf.first_mut() else {
        return 0;
    };
    *first = 0;
    let bytes = name.to_bytes();
    let mut ok = 0;
    if bytes.len() < buf.len() {
        if with_url_bytes(bytes) != 0 {
            strlcpy_bytes(buf, bytes);
            return 1;
        }
        ok = path_to_absolute(name, buf, force, flags);
    }
    if ok == 0 {
        strlcpy_bytes(buf, bytes);
    }
    ok
}

/// Resolves `name` to a NUL-terminated owned byte buffer (`Vec<u8>`), matching `reovim_path_save_full_name`.
pub fn save_full_name_bytes(name: &CStr, force: bool, flags: u32) -> Vec<u8> {
    let mut buf = [0u8; MAXPATHL];
    if full_name_into(name, &mut buf, force, flags) != 0 {
        let len = CStr::from_bytes_until_nul(&buf).map_or(0, |s| s.to_bytes().len());
        buf[..=len].to_vec()
    } else {
        name.to_bytes_with_nul().to_vec()
    }
}

pub unsafe extern "C" fn reovim_path_full_name(
    name: *const u8,
    buf: *mut u8,
    cap: usize,
    force: bool,
    flags: u32,
) -> i32 {
    // SAFETY: Caller provides nullable NUL-terminated `name` and writable `buf[..cap]`.
    unsafe {
        if cap == 0 {
            return 0;
        }
        *buf = 0;
        if name.is_null() {
            return 0;
        }
        let name_cstr = CStr::from_ptr(name.cast());
        full_name_into(name_cstr, slice::from_raw_parts_mut(buf, cap), force, flags)
    }
}

pub unsafe extern "C" fn reovim_path_save_full_name(
    name: *const u8,
    force: bool,
    flags: u32,
) -> *mut u8 {
    // SAFETY: Caller provides a nullable NUL-terminated `name`.
    unsafe {
        if name.is_null() {
            return ptr::null_mut();
        }
        // The name is kept for as long as a buffer or a script lives: it gets the room it needs, not
        // that of the longest path.
        let mut buf = [0u8; MAXPATHL];
        let found = full_name_into(CStr::from_ptr(name.cast()), &mut buf, force, flags) != 0;
        reovim_xstrdup(if found { buf.as_ptr() } else { name })
    }
}

pub unsafe extern "C" fn reovim_path_save_absolute(name: *const u8, flags: u32) -> *mut u8 {
    // SAFETY: Caller provides a valid NUL-terminated `name`.
    unsafe {
        let bytes = CStr::from_ptr(name.cast()).to_bytes();
        if is_absolute_bytes(bytes, flags) {
            reovim_xstrdup(name)
        } else {
            reovim_path_save_full_name(name, true, flags)
        }
    }
}

/// Returns whether a non-Unix path requires full-name normalization before case fixing.
fn needs_full_name_fix(bytes: &[u8], is_abs: bool, has_url: bool, flags: u32) -> bool {
    (!is_abs && !has_url)
        || (flags & WINDOWS != 0 && matches!(bytes.first(), Some(b'/' | b'\\')))
        || bytes.windows(2).any(|pair| {
            pair == b".." || pair == b"//" || (flags & BACKSLASH != 0 && pair == b"\\\\")
        })
}

pub unsafe extern "C" fn reovim_path_fix_name(name: *const u8, flags: u32) -> *mut u8 {
    // SAFETY: Caller provides a valid NUL-terminated `name`.
    unsafe {
        if flags & UNIX != 0 {
            return reovim_path_save_full_name(name, true, flags);
        }
        let bytes = CStr::from_ptr(name.cast()).to_bytes();
        if needs_full_name_fix(
            bytes,
            is_absolute_bytes(bytes, flags),
            with_url_bytes(bytes) != 0,
            flags,
        ) {
            return reovim_path_save_full_name(name, false, flags);
        }
        let owned = reovim_xstrdup(name);
        #[cfg(any(target_os = "macos", windows))]
        entry_path_fix_case(owned);
        owned
    }
}

#[cfg(test)]
mod tests {
    use super::directory_prefix;

    #[test]
    fn directory_prefix_preserves_windows_separator_priority() {
        for (path, expected) in [
            (r"C:leaf", "C:"),
            (r"C:..", "C:.."),
            (r"1:leaf", ""),
            (r"C:\dir\leaf", "C:\\dir\\"),
            (r"C:\dir/leaf\name", r"C:\dir/"),
            (r"C:/dir\..", "C:/"),
            (r"dir\..", r"dir\.."),
            ("..", ".."),
        ] {
            assert_eq!(&path[..directory_prefix(path.as_bytes(), true)], expected);
        }
        assert_eq!(directory_prefix(br"C:\dir\leaf", false), 0);
    }

    #[test]
    fn needs_full_name_fix_handles_relative_dotdot_and_url() {
        use super::{BACKSLASH, WINDOWS, needs_full_name_fix};
        assert!(needs_full_name_fix(b"rel/path", false, false, 0));
        assert!(!needs_full_name_fix(b"mailto:a@b", false, true, 0));
        assert!(needs_full_name_fix(b"http://x", false, true, 0));
        assert!(needs_full_name_fix(b"/a/../b", true, false, 0));
        assert!(needs_full_name_fix(b"/a//b", true, false, 0));
        assert!(needs_full_name_fix(br"a\\b", true, false, BACKSLASH));
        assert!(needs_full_name_fix(b"/root", true, false, WINDOWS));
        assert!(!needs_full_name_fix(b"/clean/path", true, false, 0));
    }
}
