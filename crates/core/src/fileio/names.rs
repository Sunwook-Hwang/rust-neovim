//! Shortening live buffer names and constructing alternate names for backups.
use super::retired;
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrdup},
    options::field,
    paths::reovim_path_with_url,
    storage::memfile::{MemFile, reovim_mf_fullname},
    text::length,
    upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all,
    value::window::bt_nofilename,
};
use core::{
    ffi::{CStr, c_void},
    ptr, slice,
};

fn is_dev_fd_bytes(path: &[u8]) -> bool {
    path.strip_prefix(b"/dev/fd/").is_some_and(|fd| {
        !fd.is_empty() && fd.iter().all(u8::is_ascii_digit) && !matches!(fd, b"0" | b"1" | b"2")
    })
}

fn replace_backslashes(bytes: &mut [u8]) {
    for b in bytes {
        if *b == b'\\' {
            *b = b'/';
        }
    }
}

fn build_modname_bytes(
    base_path: &[u8],
    ext: &[u8],
    prepend_dot: bool,
    orig_name: Option<&[u8]>,
    is_sep: impl Fn(u8) -> bool,
) -> Vec<u8> {
    let base = base_path
        .iter()
        .rposition(|&b| is_sep(b))
        .map_or(0, |i| i + 1);
    let base_len = (base_path.len() - base).min(retired::BASENAMELEN);
    let end = base + base_len;
    let mut out = Vec::with_capacity(end + ext.len() + 2);
    out.extend_from_slice(&base_path[..end]);
    out.extend_from_slice(ext);
    if prepend_dot {
        let tail = out.iter().rposition(|&b| is_sep(b)).map_or(0, |i| i + 1);
        if out.get(tail) != Some(&b'.') {
            out.insert(tail, b'.');
        }
    }
    if orig_name == Some(out.as_slice()) {
        if let Some(pos) = out[base..end].iter().rposition(|&b| b != b'_') {
            out[base + pos] = b'_';
        } else if base < out.len() {
            out[base] = b'v';
        } else {
            out.push(b'v');
        }
    }
    out
}

pub(super) unsafe extern "C" fn reovim_fileio_is_dev_fd(name: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated path pointer.
    let bytes = unsafe { CStr::from_ptr(name.cast()).to_bytes() };
    is_dev_fd_bytes(bytes)
}

pub(crate) unsafe extern "C" fn reovim_fileio_forward_slash(name: *mut u8) {
    // SAFETY: Caller passes a valid mutable NUL-terminated path pointer.
    unsafe {
        if reovim_path_with_url(name) != 0 {
            return;
        }
        let len = length(name);
        replace_backslashes(slice::from_raw_parts_mut(name, len));
    }
}

pub(super) unsafe extern "C-unwind" fn shorten(buf: *mut c_void, dir: *mut u8, force: i32) {
    // SAFETY: Caller passes a valid `buf_T` pointer and NUL-terminated directory path `dir`.
    unsafe {
        let name = field::<*mut u8>(buf, crate::value::window::BUF_FNAME);
        let short = field::<*mut u8>(buf, crate::value::window::BUF_SFNAME);
        if (*name).is_null()
            || bt_nofilename(buf)
            || reovim_path_with_url(*name) != 0
            || (force == 0 && !(*short).is_null() && !crate::paths::native::is_absolute(*short))
        {
            return;
        }
        let full = *field::<*mut u8>(buf, crate::value::window::BUFFER_FULL_NAME);
        if *short != full {
            reovim_xfree((*short).cast());
            *short = ptr::null_mut();
        }
        let suffix = crate::paths::native::shorten(full, dir);
        if suffix.is_null() {
            *name = full;
        } else {
            *short = reovim_xstrdup(suffix);
            *name = *short;
        }
    }
}

pub(super) unsafe extern "C-unwind" fn shorten_all(force: i32, dir: *mut u8) {
    // SAFETY: Caller provides a `MAXPATHL`-byte scratch buffer `dir` on the main thread.
    unsafe {
        crate::paths::native::cwd(dir, retired::MAXPATHL);
        let mut buf = *crate::value::window::host::first_buffer();
        while !buf.is_null() {
            shorten(buf, dir, force);
            reovim_mf_fullname(*field::<*mut MemFile>(
                buf,
                crate::value::window::BUFFER_MEMFILE,
            ));
            buf = *field::<*mut c_void>(buf, crate::value::window::BUFFER_NEXT);
        }
        reovim_upcall_l6s_status_redraw_all();
        *crate::value::window::host::redraw_tabline() = true;
    }
}

pub(super) unsafe extern "C" fn modname(
    name: *const u8,
    extension: *const u8,
    mut prepend: bool,
) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `extension` and nullable `name` pointer.
    unsafe {
        let ext = CStr::from_ptr(extension.cast()).to_bytes();
        let mut cwd_buf;
        let (base_path, orig_name) = if name.is_null() || *name == 0 {
            cwd_buf = vec![0u8; retired::MAXPATHL + 2];
            if crate::paths::native::cwd(cwd_buf.as_mut_ptr(), retired::MAXPATHL) == 0
                || cwd_buf[0] == 0
            {
                return ptr::null_mut();
            }
            crate::paths::native::add_pathsep(cwd_buf.as_mut_ptr());
            prepend = false;
            let len = length(cwd_buf.as_ptr());
            (&cwd_buf[..len], None)
        } else {
            let bytes = CStr::from_ptr(name.cast()).to_bytes();
            (bytes, Some(bytes))
        };
        let result = build_modname_bytes(base_path, ext, prepend, orig_name, |b| {
            crate::paths::native::is_separator(b)
        });
        let buf = reovim_xmalloc(result.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(result.as_ptr(), buf, result.len());
        *buf.add(result.len()) = 0;
        buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_fd_detection() {
        assert!(is_dev_fd_bytes(b"/dev/fd/3"));
        assert!(is_dev_fd_bytes(b"/dev/fd/42"));
        assert!(!is_dev_fd_bytes(b"/dev/fd/0"));
        assert!(!is_dev_fd_bytes(b"/dev/fd/1"));
        assert!(!is_dev_fd_bytes(b"/dev/fd/2"));
        assert!(!is_dev_fd_bytes(b"/dev/fd/"));
        assert!(!is_dev_fd_bytes(b"/dev/fd/3a"));
        assert!(!is_dev_fd_bytes(b"/tmp/foo"));
    }

    #[test]
    fn backslash_replacement() {
        let mut s = *b"a\\b\\c";
        replace_backslashes(&mut s);
        assert_eq!(&s, b"a/b/c");
    }

    #[test]
    fn modname_appends_prepends_and_avoids_collision() {
        let is_sep = |b| b == b'/';
        assert_eq!(
            build_modname_bytes(
                b"/dir/file.txt",
                b".swp",
                true,
                Some(b"/dir/file.txt"),
                is_sep
            ),
            b"/dir/.file.txt.swp"
        );
        assert_eq!(
            build_modname_bytes(b"/dir/.file", b".swp", true, Some(b"/dir/.file"), is_sep),
            b"/dir/.file.swp"
        );
        // Empty extension collides with original -> last non-'_' becomes '_'
        assert_eq!(
            build_modname_bytes(b"/dir/abc", b"", false, Some(b"/dir/abc"), is_sep),
            b"/dir/ab_"
        );
        assert_eq!(
            build_modname_bytes(b"/dir/___", b"", false, Some(b"/dir/___"), is_sep),
            b"/dir/v__"
        );
    }
}
