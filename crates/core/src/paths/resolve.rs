//! Resolve the directory part on the filesystem and preserve the filename part.
use super::{BACKSLASH, UNIX, WINDOWS, absolute, reovim_path_append, with_url};
use crate::allocation::{
    AllocationHost, reovim_xfree, reovim_xmalloc, reovim_xmemdupz, reovim_xstrdup,
};
use crate::text::{length, reovim_text_strlcpy};
use core::{ptr, slice};

#[repr(C)]
pub(super) struct ResolveHost {
    pub(super) maxpath: usize,
    pub(super) pathsep: *const u8,
    pub(super) allocation: *const AllocationHost,
    pub(super) cwd: unsafe extern "C" fn(*mut u8, usize) -> i32,
    realpath: unsafe extern "C" fn(*const u8, *mut u8, usize) -> *mut u8,
    pub(super) adjust_slashes: Option<unsafe extern "C" fn(*mut u8)>,
    fix_case: Option<unsafe extern "C" fn(*mut u8)>,
}

// All buffers have cap writable bytes. OS callbacks and owned return values
// use the same current directory, platform separator and allocator as the editor.
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_path_full_directory(
    directory: *const u8,
    buf: *mut u8,
    cap: usize,
    flags: u32,
    host: &ResolveHost,
) -> i32 {
    unsafe {
        if cap == 0 {
            return 0;
        }
        if *directory == 0 {
            if cap >= host.maxpath {
                return (host.cwd)(buf, cap);
            }
            // On ENOBUFS os_dirname formats an error using libuv's updated
            // length. Keep its diagnostic within the caller's actual buffer.
            let scratch = reovim_xmalloc(host.maxpath, host.allocation).cast::<u8>();
            *scratch = 0;
            let ok = (host.cwd)(scratch, cap);
            reovim_text_strlcpy(buf, scratch, cap);
            reovim_xfree(scratch.cast(), host.allocation);
            return ok;
        }
        if !(host.realpath)(directory, buf, cap).is_null() {
            return 1;
        }
        if absolute(directory, flags) {
            return 0;
        }

        let cwd = reovim_xmalloc(host.maxpath, host.allocation).cast();
        let ok = (host.cwd)(cwd, host.maxpath);
        if ok != 0 {
            reovim_text_strlcpy(buf, cwd, cap);
        }
        reovim_xfree(cwd.cast(), host.allocation);
        if ok == 0 {
            return 0;
        }
        reovim_path_append(buf, directory, cap, flags, host.pathsep)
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

unsafe fn path_to_absolute(
    name: *const u8,
    bytes: &[u8],
    buf: *mut u8,
    cap: usize,
    force: bool,
    flags: u32,
    host: &ResolveHost,
) -> i32 {
    unsafe {
        let windows = flags & WINDOWS != 0;
        let implicit_drive = windows && matches!(bytes.first(), Some(b'/' | b'\\'));
        let mut suffix = name;
        if force || !absolute(name, flags) || implicit_drive {
            let prefix = directory_prefix(bytes, windows);
            let ok = if prefix == 0 {
                reovim_path_full_directory(c"".as_ptr().cast(), buf, cap, flags, host)
            } else {
                let directory = reovim_xmemdupz(name.cast(), prefix, host.allocation);
                let ok = reovim_path_full_directory(directory.cast(), buf, cap, flags, host);
                reovim_xfree(directory, host.allocation);
                ok
            };
            if ok == 0 {
                return 0;
            }
            suffix = name.add(prefix);
        }
        reovim_path_append(buf, suffix, cap, flags, host.pathsep)
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_path_full_name(
    name: *const u8,
    buf: *mut u8,
    cap: usize,
    force: bool,
    flags: u32,
    host: &ResolveHost,
) -> i32 {
    unsafe {
        if cap == 0 {
            return 0;
        }
        *buf = 0;
        if name.is_null() {
            return 0;
        }
        let bytes = slice::from_raw_parts(name, length(name));
        let mut ok = 0;
        if bytes.len() < cap {
            if with_url(name) != 0 {
                reovim_text_strlcpy(buf, name, cap);
                return 1;
            }
            ok = path_to_absolute(name, bytes, buf, cap, force, flags, host);
        }
        if ok == 0 {
            reovim_text_strlcpy(buf, name, cap);
        }
        if let Some(adjust) = host.adjust_slashes {
            adjust(buf);
        }
        ok
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_path_save_full_name(
    name: *const u8,
    force: bool,
    flags: u32,
    host: &ResolveHost,
) -> *mut u8 {
    unsafe {
        if name.is_null() {
            return ptr::null_mut();
        }
        let buf = reovim_xmalloc(host.maxpath, host.allocation).cast();
        if reovim_path_full_name(name, buf, host.maxpath, force, flags, host) != 0 {
            return buf;
        }
        reovim_xfree(buf.cast(), host.allocation);
        reovim_xstrdup(name, host.allocation)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_path_save_absolute(
    name: *const u8,
    flags: u32,
    host: &ResolveHost,
) -> *mut u8 {
    unsafe {
        if absolute(name, flags) {
            reovim_xstrdup(name, host.allocation)
        } else {
            reovim_path_save_full_name(name, true, flags, host)
        }
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_path_fix_name(
    name: *const u8,
    flags: u32,
    host: &ResolveHost,
) -> *mut u8 {
    unsafe {
        if flags & UNIX != 0 {
            return reovim_path_save_full_name(name, true, flags, host);
        }
        let bytes = slice::from_raw_parts(name, length(name));
        if (!absolute(name, flags) && with_url(name) == 0)
            || (flags & WINDOWS != 0 && matches!(bytes.first(), Some(b'/' | b'\\')))
            || bytes.windows(2).any(|pair| {
                pair == b".." || pair == b"//" || (flags & BACKSLASH != 0 && pair == b"\\\\")
            })
        {
            return reovim_path_save_full_name(name, false, flags, host);
        }
        let owned = reovim_xstrdup(name, host.allocation);
        if let Some(fix_case) = host.fix_case {
            fix_case(owned);
        }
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
}
