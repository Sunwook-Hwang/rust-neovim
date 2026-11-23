//! Shortening live buffer names and constructing alternate names for backups.
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xmalloc, reovim_xstrdup},
    options::field,
    paths::{NativePathHost, reovim_path_with_url},
    screen::{ScreenHost, reovim_status_redraw_all},
    storage::memfile::{Host as MemfileHost, MemFile, reovim_mf_fullname},
    text::length,
    value::{
        mbyte::{MbyteHost, reovim_utf_head_off},
        window::{WindowHost, bt_nofilename},
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[repr(C)]
struct NameHost {
    paths: *const NativePathHost,
    windows: *const WindowHost,
    memory_files: *const MemfileHost,
    mbyte: *const MbyteHost,
    screen: *const ScreenHost,
    allocation: *const AllocationHost,
    maxpath: usize,
    basename_len: usize,
}

#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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

impl NameHost {
    #[unsafe(export_name = "reovim_fileio_shorten_name")]
    unsafe extern "C-unwind" fn shorten(&self, buf: *mut c_void, dir: *mut u8, force: i32) {
        unsafe {
            let w = &*self.windows;
            let paths = &*self.paths;
            let name = field::<*mut u8>(buf, w.buf_fname);
            let short = field::<*mut u8>(buf, w.buf_sfname);
            if (*name).is_null()
                || bt_nofilename(w, buf)
                || reovim_path_with_url(*name) != 0
                || (force == 0 && !(*short).is_null() && !paths.is_absolute(*short))
            {
                return;
            }
            let full = *field::<*mut u8>(buf, w.buffer_full_name);
            if *short != full {
                reovim_xfree((*short).cast(), self.allocation);
                *short = ptr::null_mut();
            }
            let suffix = paths.shorten(full, dir);
            if suffix.is_null() {
                *name = full;
            } else {
                *short = reovim_xstrdup(suffix, self.allocation);
                *name = *short;
            }
        }
    }

    #[unsafe(export_name = "reovim_fileio_shorten_buffers")]
    unsafe extern "C-unwind" fn shorten_all(&self, force: i32, dir: *mut u8) {
        unsafe {
            let w = &*self.windows;
            (*self.paths).cwd(dir, self.maxpath);
            let mut buf = *w.first_buffer;
            while !buf.is_null() {
                self.shorten(buf, dir, force);
                reovim_mf_fullname(
                    *field::<*mut MemFile>(buf, w.buffer_memfile),
                    self.memory_files,
                );
                buf = *field::<*mut c_void>(buf, w.buffer_next);
            }
            reovim_status_redraw_all(self.screen);
            *w.redraw_tabline = true;
        }
    }

    #[unsafe(export_name = "reovim_fileio_modname")]
    unsafe extern "C" fn modname(
        &self,
        name: *const u8,
        extension: *const u8,
        mut prepend: bool,
    ) -> *mut u8 {
        unsafe {
            let extlen = length(extension);
            let paths = &*self.paths;
            let buf;
            if name.is_null() || *name == 0 {
                buf = reovim_xmalloc(self.maxpath + extlen + 3, self.allocation).cast::<u8>();
                if paths.cwd(buf, self.maxpath) == 0 || *buf == 0 {
                    reovim_xfree(buf.cast(), self.allocation);
                    return ptr::null_mut();
                }
                paths.add_pathsep(buf);
                prepend = false;
            } else {
                let n = length(name);
                buf = reovim_xmalloc(n + extlen + 3, self.allocation).cast::<u8>();
                ptr::copy_nonoverlapping(name, buf, n + 1);
            }
            let n = length(buf);
            let mut base = buf.add(n);
            while base > buf {
                if paths.is_separator(*base) {
                    base = base.add(1);
                    break;
                }
                base = base.sub(reovim_utf_head_off(buf, base.sub(1), self.mbyte) as usize + 1);
            }
            let base_len = (n - base.offset_from(buf) as usize).min(self.basename_len);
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
}
