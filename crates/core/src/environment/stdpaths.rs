//! XDG directory lookup, application names, and editor-specific subpaths.
use super::{access, expand, reovim_allocation_host};
#[cfg(not(windows))]
use crate::allocation::reovim_xstrdup;
use crate::allocation::{reovim_xfree, reovim_xmemdupz, reovim_xrealloc};
use crate::text::{length, reovim_text_memsub, reovim_text_strlcpy};
use core::{ffi::CStr, ptr, slice};

const CONFIG: usize = 0;
const DATA: usize = 1;
const CACHE: usize = 2;
const STATE: usize = 3;
const RUNTIME: usize = 4;
const CONFIG_DIRS: usize = 5;
const DATA_DIRS: usize = 6;

#[repr(C)]
struct Settings {
    names: *const *const u8,
    fallbacks: *const *const u8,
    default_vars: *const *const u8,
    separators: *const u8,
    name: *mut u8,
    name_size: usize,
    io: *mut u8,
    io_size: usize,
}

unsafe extern "C" {
    static reovim_stdpath_settings: Settings;
    fn path_is_absolute(name: *const u8) -> bool;
    fn path_fnamecmp(left: *const u8, right: *const u8) -> i32;
    fn vim_gettempdir() -> *mut u8;
    fn concat_fnames_realloc(base: *mut u8, tail: *const u8, sep: bool) -> *mut u8;
    #[cfg(windows)]
    fn slash_adjust(name: *mut u8);
}

pub(crate) unsafe fn store_display_name(name: &[u8]) {
    unsafe {
        let h = &reovim_stdpath_settings;
        if name.len() < h.io_size {
            ptr::copy_nonoverlapping(name.as_ptr(), h.io, name.len());
            *h.io.add(name.len()) = 0;
        }
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_get_appname(namelike: bool) -> *const u8 {
    unsafe {
        let h = &reovim_stdpath_settings;
        if access::reovim_os_getenv_noalloc(c"NVIM_APPNAME".as_ptr().cast()).is_null() {
            reovim_text_strlcpy(h.name, c"nvim".as_ptr().cast(), h.name_size);
        }
        if namelike {
            for &sep in b"/\\" {
                reovim_text_memsub(h.name, sep as _, b'-' as _, h.name_size);
            }
        }
        h.name
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_appname_is_valid() -> bool {
    unsafe {
        let name = reovim_get_appname(false);
        let bytes = CStr::from_ptr(name.cast()).to_bytes();
        !path_is_absolute(name)
            && !matches!(bytes, b"/" | b"\\" | b"." | b"..")
            && !bytes.windows(3).any(|s| {
                matches!(s, b"/.." | b"../") || cfg!(windows) && matches!(s, b"\\.." | b"..\\")
            })
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_xdg_remove_duplicate(list: *mut u8, sep: *const u8) -> *mut u8 {
    unsafe {
        let separators = CStr::from_ptr(sep.cast()).to_bytes();
        let bytes = slice::from_raw_parts_mut(list, length(list) + 1);
        for byte in bytes.iter_mut() {
            if separators.contains(byte) {
                *byte = 0;
            }
        }
        let mut paths: Vec<&[u8]> = Vec::new();
        for path in bytes.split_inclusive(|&b| b == 0).filter(|p| p.len() > 1) {
            if !paths
                .iter()
                .any(|p| path_fnamecmp(p.as_ptr(), path.as_ptr()) == 0)
            {
                paths.push(path);
            }
        }
        let result = if paths.is_empty() {
            ptr::null_mut()
        } else {
            let mut joined = Vec::with_capacity(bytes.len());
            for path in paths {
                if !joined.is_empty() {
                    joined.extend_from_slice(separators);
                }
                joined.extend_from_slice(&path[..path.len() - 1]);
            }
            reovim_xmemdupz(
                joined.as_ptr().cast(),
                joined.len(),
                &raw const reovim_allocation_host,
            )
            .cast()
        };
        reovim_xfree(list.cast(), &raw const reovim_allocation_host);
        result
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_stdpaths_get_xdg_var(index: usize) -> *mut u8 {
    unsafe {
        let h = &reovim_stdpath_settings;
        let env = *h.names.add(index);
        let mut value = access::reovim_os_getenv(env);
        if value.is_null() {
            #[cfg(windows)]
            {
                let alt = *h.default_vars.add(index);
                if !alt.is_null() {
                    value = access::reovim_os_getenv(alt);
                }
            }
            #[cfg(not(windows))]
            if access::reovim_os_env_exists(env, false) {
                value = reovim_xstrdup(c"".as_ptr().cast(), &raw const reovim_allocation_host);
            }
        }
        if value.is_null() {
            let fallback = *h.fallbacks.add(index);
            if !fallback.is_null() {
                value = expand::reovim_expand_env_save(fallback, h.name_size as i32);
            } else if index == RUNTIME {
                let mut temp = vim_gettempdir();
                if temp.is_null() {
                    temp = c"/tmp/".as_ptr().cast_mut().cast();
                }
                let len = length(temp).saturating_sub(1);
                value = reovim_xmemdupz(temp.cast(), len, &raw const reovim_allocation_host).cast();
            }
        }
        if matches!(index, CONFIG_DIRS | DATA_DIRS) && !value.is_null() {
            value = reovim_xdg_remove_duplicate(value, h.separators);
        }
        value
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_get_xdg_home(index: usize) -> *mut u8 {
    unsafe {
        let h = &reovim_stdpath_settings;
        let dir = reovim_stdpaths_get_xdg_var(index);
        let app = reovim_get_appname(false);
        if dir.is_null() {
            return dir;
        }
        let app_size = length(app);
        let suffix = if cfg!(windows) && matches!(index, DATA | STATE) {
            &b"-data"[..]
        } else {
            &[]
        };
        let total = app_size + suffix.len();
        let mut spill = Vec::new();
        let buf = if total < h.io_size {
            h.io
        } else {
            spill.resize(total + 1, 0);
            spill.as_mut_ptr()
        };
        ptr::copy_nonoverlapping(app, buf, app_size);
        ptr::copy_nonoverlapping(suffix.as_ptr(), buf.add(app_size), suffix.len());
        *buf.add(total) = 0;
        let result = concat_fnames_realloc(dir, buf, true);
        #[cfg(windows)]
        slash_adjust(result);
        result
    }
}

unsafe fn user_subpath(index: usize, name: *const u8) -> *mut u8 {
    unsafe { concat_fnames_realloc(reovim_get_xdg_home(index), name, true) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_stdpaths_user_cache_subpath(name: *const u8) -> *mut u8 {
    unsafe { user_subpath(CACHE, name) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_stdpaths_user_conf_subpath(name: *const u8) -> *mut u8 {
    unsafe { user_subpath(CONFIG, name) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_stdpaths_user_data_subpath(name: *const u8) -> *mut u8 {
    unsafe { user_subpath(DATA, name) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_stdpaths_user_state_subpath(
    name: *const u8,
    trailing: usize,
    escape_commas: bool,
    pathsep: u8,
) -> *mut u8 {
    unsafe {
        let mut path = user_subpath(STATE, name);
        let bytes = CStr::from_ptr(path.cast()).to_bytes();
        let len = bytes.len();
        let commas = if escape_commas {
            bytes.iter().filter(|&&b| b == b',').count()
        } else {
            0
        };
        if commas == 0 && trailing == 0 {
            return path;
        }
        let end = len + commas;
        path = reovim_xrealloc(
            path.cast(),
            end + trailing + 1,
            &raw const reovim_allocation_host,
        )
        .cast();
        let mut index = 0;
        while index < end {
            if *path.add(index) == b',' {
                ptr::copy(path.add(index), path.add(index + 1), end - index);
                *path.add(index) = b'\\';
                index += 1;
            }
            index += 1;
        }
        ptr::write_bytes(path.add(end), pathsep, trailing);
        *path.add(end + trailing) = 0;
        path
    }
}
