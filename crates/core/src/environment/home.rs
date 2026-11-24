//! Cached home directory discovery and abbreviation.
use super::{access::reovim_os_getenv, expand::reovim_env_homedir};
use crate::allocation::{xfree, xmalloc, xstrdup};
#[cfg(unix)]
use crate::filesystem::operations::{
    reovim_os_dirname as os_dirname, reovim_os_realpath as os_realpath,
};
use crate::paths::{is_pathsep, native_paths, path_tail};
#[cfg(windows)]
use crate::text::reovim_text_strlcat;
use crate::text::{length, reovim_text_skipwhite, reovim_text_strlcpy};
use core::{ffi::c_void, ptr};

const MAXPATHL: usize = 4096;
const IOSIZE: usize = 1025;
const LOGLVL_ERR: i32 = 4;

static mut HOMEDIR_BUF: [u8; MAXPATHL] = [0; MAXPATHL];

unsafe extern "C" {
    fn uv_os_homedir(buf: *mut u8, size: *mut usize) -> i32;
    fn uv_strerror(status: i32) -> *const u8;
    fn modify_fname(
        src: *const u8,
        tilde: bool,
        used: *mut usize,
        name: *mut *mut u8,
        buf: *mut *mut u8,
        len: *mut usize,
    ) -> i32;
}

unsafe fn os_uv_homedir() -> *mut u8 {
    unsafe {
        let uv_home = (&raw mut HOMEDIR_BUF).cast::<u8>();
        *uv_home = 0;
        let mut size = MAXPATHL;
        let status = uv_os_homedir(uv_home, &mut size);
        if status == 0 && size < MAXPATHL {
            return uv_home;
        }
        crate::logging::log_fmt(
            LOGLVL_ERR,
            ptr::null(),
            c"os_uv_homedir",
            line!(),
            true,
            format_args!(
                "uv_os_homedir() failed {}: {}",
                status,
                crate::logging::cstr_lossy(uv_strerror(status)),
            ),
        );
        *uv_home = 0;
        ptr::null_mut()
    }
}

#[cfg(windows)]
unsafe fn windows_home(mut home: *mut u8) -> *mut u8 {
    unsafe {
        let os = (&raw mut crate::startup::globals_retired::os_buf).cast::<u8>();
        if home.is_null() {
            let drive = reovim_os_getenv(c"HOMEDRIVE".as_ptr().cast());
            let path = reovim_os_getenv(c"HOMEPATH".as_ptr().cast());
            let suffix = if path.is_null() {
                c"\\".as_ptr().cast()
            } else {
                path
            };
            if !drive.is_null() && length(drive) + length(suffix) < MAXPATHL {
                reovim_text_strlcpy(os, drive, MAXPATHL);
                reovim_text_strlcat(os, suffix, MAXPATHL);
                if *os != 0 {
                    home = os;
                }
            }
            xfree(path.cast());
            xfree(drive.cast());
        }
        if home.is_null() {
            home = os_uv_homedir();
        }
        if !home.is_null() && *home == b'%' {
            let end = super::strchr(home.add(1), i32::from(b'%'));
            if !end.is_null() {
                reovim_text_strlcpy(os, home.add(1), end.offset_from_unsigned(home));
                home = ptr::null_mut();
                let expanded = reovim_os_getenv(os);
                if !expanded.is_null() {
                    if *expanded != 0 && length(expanded) + length(end) < MAXPATHL {
                        reovim_text_strlcpy(os, expanded, MAXPATHL);
                        reovim_text_strlcat(os, end.add(1), MAXPATHL);
                        home = os;
                    }
                    xfree(expanded.cast());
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

#[unsafe(export_name = "init_homedir")]
pub(super) unsafe extern "C" fn reovim_init_homedir() {
    unsafe {
        xfree(reovim_env_homedir.cast());
        reovim_env_homedir = ptr::null_mut();
        let env = reovim_os_getenv(c"HOME".as_ptr().cast());
        #[cfg(windows)]
        let home = windows_home(env);
        #[cfg(unix)]
        let home = {
            let io = (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>();
            let os = (&raw mut crate::startup::globals_retired::os_buf).cast::<u8>();
            let mut home = if env.is_null() { os_uv_homedir() } else { env };
            if !home.is_null() && !os_realpath(home, io, IOSIZE).is_null() {
                home = io;
            }
            if (home.is_null() || *home == 0) && os_dirname(os, MAXPATHL) == 1 {
                home = os;
            }
            home
        };
        if !home.is_null() {
            reovim_env_homedir = xstrdup(home);
        }
        xfree(env.cast());
    }
}

#[unsafe(export_name = "os_homedir")]
unsafe extern "C" fn reovim_os_homedir() -> *const u8 {
    unsafe {
        if reovim_env_homedir.is_null() {
            crate::message::emsg(
                c"os_homedir failed: homedir not initialized"
                    .as_ptr()
                    .cast(),
            );
        }
        reovim_env_homedir
    }
}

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
                if len != 0 && is_pathsep(i32::from(*modified.add(len - 1))) {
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
                if len == 0 || native_paths().fnamencmp(src, home, len) != 0 {
                    continue;
                }
                let end = *src.add(len);
                if end == 0 || is_pathsep(i32::from(end)) || (!one && matches!(end, b' ' | b',')) {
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
            xfree(modified.cast());
        }
        xfree(env.cast());
        written
    }
}

pub(crate) unsafe extern "C" fn reovim_home_replace_save(help: bool, src: *const u8) -> *mut u8 {
    unsafe {
        let size = 3 + if src.is_null() { 0 } else { length(src) };
        let dst = xmalloc(size).cast();
        reovim_home_replace(help, src, dst, size, true);
        dst
    }
}

unsafe fn buf_is_help(buf: *const c_void) -> bool {
    if buf.is_null() {
        return false;
    }
    unsafe {
        let off = crate::value::window::reovim_window_host.buffer_help;
        *buf.cast::<u8>().add(off).cast::<bool>()
    }
}

#[unsafe(export_name = "home_replace")]
pub unsafe extern "C" fn home_replace_c(
    buf: *const c_void,
    src: *const u8,
    dst: *mut u8,
    capacity: usize,
    one: bool,
) -> usize {
    unsafe { reovim_home_replace(buf_is_help(buf), src, dst, capacity, one) }
}

#[unsafe(export_name = "home_replace_save")]
pub unsafe extern "C" fn home_replace_save_c(buf: *const c_void, src: *const u8) -> *mut u8 {
    unsafe { reovim_home_replace_save(buf_is_help(buf), src) }
}

pub(crate) unsafe fn home_replace(
    help: bool,
    src: *const u8,
    dst: *mut u8,
    capacity: usize,
    one: bool,
) -> usize {
    unsafe { reovim_home_replace(help, src, dst, capacity, one) }
}

pub(crate) unsafe fn home_replace_save(help: bool, src: *const u8) -> *mut u8 {
    unsafe { reovim_home_replace_save(help, src) }
}

pub(crate) unsafe fn init_homedir() {
    unsafe { reovim_init_homedir() }
}
