//! Resolve the directory part on the filesystem and preserve the filename part.
#[cfg(any(target_os = "macos", windows))]
use super::retired::entry_path_fix_case;
use super::retired::{MAXPATHL, PATHSEP_STR, os_dirname, os_realpath};
use super::{
    BACKSLASH, UNIX, WINDOWS, append_bytes, is_absolute_bytes, reovim_path_append, with_url_bytes,
};
use core::{ffi::CStr, ptr, slice};
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrdup};
use reovim_base::text::{reovim_text_strlcpy, strlcpy_bytes};

// All buffers have cap writable bytes. OS callbacks and owned return values
// use the same current directory, platform separator and allocator as the editor.
pub unsafe extern "C" fn reovim_path_full_directory(
    directory: *const u8,
    buf: *mut u8,
    cap: usize,
    flags: u32,
) -> i32 {
    // SAFETY: Caller provides a NUL-terminated `directory` and writable `buf[..cap]`.
    unsafe {
        if cap == 0 {
            return 0;
        }
        if *directory == 0 {
            if cap >= MAXPATHL {
                return os_dirname(buf, cap);
            }
            // On ENOBUFS os_dirname formats an error using libuv's updated
            // length. Keep its diagnostic within the caller's actual buffer.
            let mut scratch = vec![0u8; MAXPATHL];
            let ok = os_dirname(scratch.as_mut_ptr(), cap);
            reovim_text_strlcpy(buf, scratch.as_ptr(), cap);
            return ok;
        }
        if !os_realpath(directory, buf, cap).is_null() {
            return 1;
        }
        if is_absolute_bytes(CStr::from_ptr(directory.cast()).to_bytes(), flags) {
            return 0;
        }

        let mut cwd = vec![0u8; MAXPATHL];
        let ok = os_dirname(cwd.as_mut_ptr(), MAXPATHL);
        if ok != 0 {
            reovim_text_strlcpy(buf, cwd.as_ptr(), cap);
        }
        if ok == 0 {
            return 0;
        }
        reovim_path_append(buf, directory, cap, flags, PATHSEP_STR)
    }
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
    let cap = buf.len();
    // SAFETY: `name` is a valid NUL-terminated CStr and `buf` is a writable slice of `cap` bytes.
    unsafe {
        let windows = flags & WINDOWS != 0;
        let implicit_drive = windows && matches!(bytes.first(), Some(b'/' | b'\\'));
        let mut suffix_off = 0usize;
        if force || !is_absolute_bytes(bytes, flags) || implicit_drive {
            let prefix = directory_prefix(bytes, windows);
            let ok = if prefix == 0 {
                reovim_path_full_directory(c"".as_ptr().cast(), buf.as_mut_ptr(), cap, flags)
            } else {
                let mut directory = Vec::with_capacity(prefix + 1);
                directory.extend_from_slice(&bytes[..prefix]);
                directory.push(0);
                reovim_path_full_directory(directory.as_ptr(), buf.as_mut_ptr(), cap, flags)
            };
            if ok == 0 {
                return 0;
            }
            suffix_off = prefix;
        }
        let used = CStr::from_bytes_until_nul(buf).map_or(0, |s| s.to_bytes().len());
        let sep = if flags & BACKSLASH != 0 {
            b"\\".as_slice()
        } else {
            b"/".as_slice()
        };
        append_bytes(buf, used, &bytes[suffix_off..], flags, sep)
    }
}

/// Safe slice-based path resolution matching `reovim_path_full_name`.
pub(super) fn full_name_into(name: &CStr, buf: &mut [u8], force: bool, flags: u32) -> i32 {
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
pub(super) fn save_full_name_bytes(name: &CStr, force: bool, flags: u32) -> Vec<u8> {
    let mut buf = vec![0u8; MAXPATHL];
    if full_name_into(name, &mut buf, force, flags) != 0 {
        let len = CStr::from_bytes_until_nul(&buf).map_or(0, |s| s.to_bytes().len());
        buf.truncate(len + 1);
        buf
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
        let buf = reovim_xmalloc(MAXPATHL).cast();
        if reovim_path_full_name(name, buf, MAXPATHL, force, flags) != 0 {
            return buf;
        }
        reovim_xfree(buf.cast());
        reovim_xstrdup(name)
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
