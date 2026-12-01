//! Shortening live buffer names and constructing alternate names for backups.
use super::retired;
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrdup},
    options::field,
    paths::reovim_path_with_url,
    storage::memfile::{MemFile, reovim_mf_fullname},
    text::length,
    upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all,
    value::{mbyte::reovim_utf_head_off, window::bt_nofilename},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

pub(super) unsafe extern "C" fn reovim_fileio_is_dev_fd(name: *const u8) -> bool {
    unsafe {
        CStr::from_ptr(name.cast())
            .to_bytes()
            .strip_prefix(b"/dev/fd/")
            .is_some_and(|fd| {
                !fd.is_empty()
                    && fd.iter().all(u8::is_ascii_digit)
                    && !matches!(fd, b"0" | b"1" | b"2")
            })
    }
}
#[allow(dead_code)]
pub(crate) unsafe extern "C" fn reovim_fileio_forward_slash(mut name: *mut u8) {
    unsafe {
        if reovim_path_with_url(name) != 0 {
            return;
        }
        while *name != 0 {
            if *name == b'\\' {
                *name = b'/';
            }
            name = name.add(1);
        }
    }
}

pub(super) unsafe extern "C-unwind" fn shorten(buf: *mut c_void, dir: *mut u8, force: i32) {
    unsafe {
        let w = retired::windows();
        let paths = retired::paths();
        let alloc = retired::allocation();
        let name = field::<*mut u8>(buf, crate::value::window::BUF_FNAME);
        let short = field::<*mut u8>(buf, crate::value::window::BUF_SFNAME);
        if (*name).is_null()
            || bt_nofilename(w, buf)
            || reovim_path_with_url(*name) != 0
            || (force == 0 && !(*short).is_null() && !paths.is_absolute(*short))
        {
            return;
        }
        let full = *field::<*mut u8>(buf, crate::value::window::BUFFER_FULL_NAME);
        if *short != full {
            reovim_xfree((*short).cast(), alloc);
            *short = ptr::null_mut();
        }
        let suffix = paths.shorten(full, dir);
        if suffix.is_null() {
            *name = full;
        } else {
            *short = reovim_xstrdup(suffix, alloc);
            *name = *short;
        }
    }
}

pub(super) unsafe extern "C-unwind" fn shorten_all(force: i32, dir: *mut u8) {
    unsafe {
        let w = retired::windows();
        retired::paths().cwd(dir, retired::MAXPATHL);
        let mut buf = *w.first_buffer();
        while !buf.is_null() {
            shorten(buf, dir, force);
            reovim_mf_fullname(
                *field::<*mut MemFile>(buf, crate::value::window::BUFFER_MEMFILE),
                retired::memfile(),
            );
            buf = *field::<*mut c_void>(buf, crate::value::window::BUFFER_NEXT);
        }
        reovim_upcall_l6s_status_redraw_all();
        *w.redraw_tabline() = true;
    }
}

pub(super) unsafe extern "C" fn modname(
    name: *const u8,
    extension: *const u8,
    mut prepend: bool,
) -> *mut u8 {
    unsafe {
        let extlen = length(extension);
        let paths = retired::paths();
        let alloc = retired::allocation();
        let buf;
        if name.is_null() || *name == 0 {
            buf = reovim_xmalloc(retired::MAXPATHL + extlen + 3, alloc).cast::<u8>();
            if paths.cwd(buf, retired::MAXPATHL) == 0 || *buf == 0 {
                reovim_xfree(buf.cast(), alloc);
                return ptr::null_mut();
            }
            paths.add_pathsep(buf);
            prepend = false;
        } else {
            let n = length(name);
            buf = reovim_xmalloc(n + extlen + 3, alloc).cast::<u8>();
            ptr::copy_nonoverlapping(name, buf, n + 1);
        }
        let n = length(buf);
        let mut base = buf.add(n);
        while base > buf {
            if paths.is_separator(*base) {
                base = base.add(1);
                break;
            }
            base = base.sub(reovim_utf_head_off(buf, base.sub(1), retired::mbyte()) as usize + 1);
        }
        let base_len = (n - base.offset_from(buf) as usize).min(retired::BASENAMELEN);
        let end = base.add(base_len);
        ptr::copy_nonoverlapping(extension, end, extlen + 1);
        if prepend {
            let tail = paths.tail(buf);
            if *tail != b'.' {
                ptr::copy(tail, tail.add(1), length(tail) + 1);
                *tail = b'.';
            }
        }
        if !name.is_null() && CStr::from_ptr(name.cast()) == CStr::from_ptr(buf.cast()) {
            let mut p = end;
            while p > base {
                p = p.sub(1);
                if *p != b'_' {
                    *p = b'_';
                    return buf;
                }
            }
            if *base == 0 {
                *base.add(1) = 0;
            }
            *base = b'v';
        }
        buf
    }
}
