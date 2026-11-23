//! Cached home directory discovery and abbreviation.
use super::{access::reovim_os_getenv, expand::reovim_env_homedir, reovim_allocation_host};
use crate::allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrdup};
#[cfg(unix)]
use crate::filesystem::operations::{
    reovim_os_dirname as os_dirname, reovim_os_realpath as os_realpath,
};
use crate::text::{length, reovim_text_skipwhite, reovim_text_strlcpy};
use core::ptr;

#[repr(C)]
struct Buffers {
    uv_home: *mut u8,
    path_size: usize,
    io: *mut u8,
    io_size: usize,
    os: *mut u8,
    os_size: usize,
    error_level: i32,
}
unsafe extern "C" {
    static reovim_env_home_buffers: Buffers;
    fn uv_os_homedir(buf: *mut u8, size: *mut usize) -> i32;
    fn uv_strerror(status: i32) -> *const u8;
    fn emsg(msg: *const u8) -> bool;
    fn modify_fname(
        src: *const u8,
        tilde: bool,
        used: *mut usize,
        name: *mut *mut u8,
        buf: *mut *mut u8,
        len: *mut usize,
    ) -> i32;
    fn path_tail(name: *const u8) -> *mut u8;
    fn path_fnamencmp(left: *const u8, right: *const u8, len: usize) -> i32;
    fn vim_ispathsep(c: i32) -> bool;
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_uv_homedir() -> *mut u8 {
    unsafe {
        let b = &reovim_env_home_buffers;
        *b.uv_home = 0;
        let mut size = b.path_size;
        let status = uv_os_homedir(b.uv_home, &mut size);
        if status == 0 && size < b.path_size {
            return b.uv_home;
        }
        super::access::logmsg(
            b.error_level,
            ptr::null(),
            c"os_uv_homedir".as_ptr().cast(),
            line!() as i32,
            true,
            c"uv_os_homedir() failed %d: %s".as_ptr().cast(),
            status,
            uv_strerror(status),
        );
        *b.uv_home = 0;
        ptr::null_mut()
    }
}

#[cfg(windows)]
unsafe fn windows_home(mut home: *mut u8, b: &Buffers) -> *mut u8 {
    unsafe extern "C" {
        fn vim_snprintf(dst: *mut u8, size: usize, fmt: *const u8, ...) -> i32;
    }
    unsafe {
        if home.is_null() {
            let drive = reovim_os_getenv(c"HOMEDRIVE".as_ptr().cast());
            let path = reovim_os_getenv(c"HOMEPATH".as_ptr().cast());
            let suffix = if path.is_null() {
                c"\\".as_ptr().cast()
            } else {
                path
            };
            if !drive.is_null() && length(drive) + length(suffix) < b.path_size {
                vim_snprintf(b.os, b.path_size, c"%s%s".as_ptr().cast(), drive, suffix);
                if *b.os != 0 {
                    home = b.os;
                }
            }
            reovim_xfree(path.cast(), &raw const reovim_allocation_host);
            reovim_xfree(drive.cast(), &raw const reovim_allocation_host);
        }
        if home.is_null() {
            home = reovim_os_uv_homedir();
        }
        if !home.is_null() && *home == b'%' {
            let end = super::strchr(home.add(1), i32::from(b'%'));
            if !end.is_null() {
                vim_snprintf(
                    b.os,
                    end.offset_from_unsigned(home),
                    c"%s".as_ptr().cast(),
                    home.add(1),
                );
                home = ptr::null_mut();
                let expanded = reovim_os_getenv(b.os);
                if !expanded.is_null() {
                    if *expanded != 0 && length(expanded) + length(end) < b.path_size {
                        vim_snprintf(
                            b.os,
                            b.path_size,
                            c"%s%s".as_ptr().cast(),
                            expanded,
                            end.add(1),
                        );
                        home = b.os;
                    }
                    reovim_xfree(expanded.cast(), &raw const reovim_allocation_host);
                }
            }
        }
        if home.is_null() || *home == 0 {
            c"C:/".as_ptr().cast_mut().cast()
        } else {
            home
        }
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_init_homedir() {
    unsafe {
        let b = &reovim_env_home_buffers;
        reovim_xfree(reovim_env_homedir.cast(), &raw const reovim_allocation_host);
        reovim_env_homedir = ptr::null_mut();
        let env = reovim_os_getenv(c"HOME".as_ptr().cast());
        #[cfg(windows)]
        let home = windows_home(env, b);
        #[cfg(unix)]
        let home = {
            let mut home = if env.is_null() {
                reovim_os_uv_homedir()
            } else {
                env
            };
            if !home.is_null() && !os_realpath(home, b.io, b.io_size).is_null() {
                home = b.io;
            }
            if (home.is_null() || *home == 0) && os_dirname(b.os, b.os_size) == 1 {
                home = b.os;
            }
            home
        };
        if !home.is_null() {
            reovim_env_homedir = reovim_xstrdup(home, &raw const reovim_allocation_host);
        }
        reovim_xfree(env.cast(), &raw const reovim_allocation_host);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_homedir() -> *const u8 {
    unsafe {
        if reovim_env_homedir.is_null() {
            emsg(
                c"os_homedir failed: homedir not initialized"
                    .as_ptr()
                    .cast(),
            );
        }
        reovim_env_homedir
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_free_homedir() {
    unsafe { reovim_xfree(reovim_env_homedir.cast(), &raw const reovim_allocation_host) };
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_home_replace(
    help: bool,
    mut src: *const u8,
    dst: *mut u8,
    capacity: usize,
    one: bool,
) -> usize {
    unsafe {
        if src.is_null() {
            *dst = 0;
            return 0;
        }
        if help {
            return reovim_text_strlcpy(dst, path_tail(src), capacity)
                .min(capacity.wrapping_sub(1));
        }
        let env = reovim_os_getenv(c"HOME".as_ptr().cast());
        #[cfg(windows)]
        let env = if env.is_null() {
            reovim_os_getenv(c"USERPROFILE".as_ptr().cast())
        } else {
            env
        };
        let mut modified = env;
        if !env.is_null() && *env == b'~' {
            let mut buf = ptr::null_mut();
            let mut used = 0;
            let mut len = length(env);
            modify_fname(
                c":p".as_ptr().cast(),
                false,
                &mut used,
                &mut modified,
                &mut buf,
                &mut len,
            );
            if !modified.is_null() {
                let len = length(modified);
                if len != 0 && vim_ispathsep(i32::from(*modified.add(len - 1))) {
                    *modified.add(len - 1) = 0;
                }
            }
        }
        let homes =
            [reovim_env_homedir, modified].map(|p| (p, if p.is_null() { 0 } else { length(p) }));
        if !one {
            src = reovim_text_skipwhite(src);
        }
        let mut written = 0;
        let limit = capacity.saturating_sub(1);
        while *src != 0 && written < limit {
            for (home, len) in homes {
                if len == 0 || path_fnamencmp(src, home, len) != 0 {
                    continue;
                }
                let end = *src.add(len);
                if end == 0 || vim_ispathsep(i32::from(end)) || (!one && matches!(end, b' ' | b','))
                {
                    src = src.add(len);
                    *dst.add(written) = b'~';
                    written += 1;
                    break;
                }
            }
            while *src != 0 && (one || !matches!(*src, b' ' | b',')) && written < limit {
                *dst.add(written) = *src;
                src = src.add(1);
                written += 1;
            }
            while matches!(*src, b' ' | b',') && written < limit {
                *dst.add(written) = *src;
                src = src.add(1);
                written += 1;
            }
        }
        *dst.add(written) = 0;
        if modified != env {
            reovim_xfree(modified.cast(), &raw const reovim_allocation_host);
        }
        reovim_xfree(env.cast(), &raw const reovim_allocation_host);
        written
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_home_replace_save(help: bool, src: *const u8) -> *mut u8 {
    unsafe {
        let size = 3 + if src.is_null() { 0 } else { length(src) };
        let dst = reovim_xmalloc(size, &raw const reovim_allocation_host).cast();
        reovim_home_replace(help, src, dst, size, true);
        dst
    }
}
