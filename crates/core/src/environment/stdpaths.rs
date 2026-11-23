//! XDG directory lookup, application names, and editor-specific subpaths.
use super::{access, expand};
#[cfg(not(windows))]
use crate::allocation::xstrdup;
use crate::allocation::{xfree, xmemdupz, xrealloc};
use crate::text::{length, reovim_text_memsub, reovim_text_strlcpy};
use core::{ffi::CStr, ptr, slice};

const CONFIG: usize = 0;
const DATA: usize = 1;
const CACHE: usize = 2;
const STATE: usize = 3;
const RUNTIME: usize = 4;
const CONFIG_DIRS: usize = 5;
const DATA_DIRS: usize = 6;

const NAME_BUFF_SIZE: usize = 4096;
const IO_BUFF_SIZE: usize = 1025;

#[cfg(windows)]
const ENV_SEPSTR: &CStr = c";";
#[cfg(not(windows))]
const ENV_SEPSTR: &CStr = c":";

#[cfg(windows)]
const PATHSEP: u8 = b'\\';
#[cfg(not(windows))]
const PATHSEP: u8 = b'/';

const XDG_ENV_VARS: [&CStr; 7] = [
    c"XDG_CONFIG_HOME",
    c"XDG_DATA_HOME",
    c"XDG_CACHE_HOME",
    c"XDG_STATE_HOME",
    c"XDG_RUNTIME_DIR",
    c"XDG_CONFIG_DIRS",
    c"XDG_DATA_DIRS",
];

#[cfg(windows)]
const XDG_DEFAULTS_ENV_VARS: [Option<&CStr>; 7] = [
    Some(c"LOCALAPPDATA"),
    Some(c"LOCALAPPDATA"),
    Some(c"TEMP"),
    Some(c"LOCALAPPDATA"),
    None,
    None,
    None,
];

#[cfg(windows)]
const XDG_DEFAULTS: [Option<&CStr>; 7] = [
    Some(c"~\\AppData\\Local"),
    Some(c"~\\AppData\\Local"),
    Some(c"~\\AppData\\Local\\Temp"),
    Some(c"~\\AppData\\Local"),
    None,
    None,
    None,
];

#[cfg(not(windows))]
const XDG_DEFAULTS: [Option<&CStr>; 7] = [
    Some(c"~/.config"),
    Some(c"~/.local/share"),
    Some(c"~/.cache"),
    Some(c"~/.local/state"),
    None,
    Some(c"/etc/xdg/"),
    Some(c"/usr/local/share/:/usr/share/"),
];

unsafe extern "C" {
    static mut NameBuff: [u8; NAME_BUFF_SIZE];
    static mut IObuff: [u8; IO_BUFF_SIZE];
    fn path_is_absolute(name: *const u8) -> bool;
    fn path_fnamecmp(left: *const u8, right: *const u8) -> i32;
    fn vim_gettempdir() -> *mut u8;
    fn concat_fnames_realloc(base: *mut u8, tail: *const u8, sep: bool) -> *mut u8;
    #[cfg(windows)]
    fn slash_adjust(name: *mut u8);
}

pub(crate) unsafe fn store_display_name(name: &[u8]) {
    unsafe {
        if name.len() < IO_BUFF_SIZE {
            let io = (&raw mut IObuff).cast::<u8>();
            ptr::copy_nonoverlapping(name.as_ptr(), io, name.len());
            *io.add(name.len()) = 0;
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_get_appname(namelike: bool) -> *const u8 {
    unsafe {
        let name = (&raw mut NameBuff).cast::<u8>();
        if access::reovim_os_getenv_noalloc(c"NVIM_APPNAME".as_ptr().cast()).is_null() {
            reovim_text_strlcpy(name, c"nvim".as_ptr().cast(), NAME_BUFF_SIZE);
        }
        if namelike {
            for &sep in b"/\\" {
                reovim_text_memsub(name, sep as _, b'-' as _, NAME_BUFF_SIZE);
            }
        }
        name
    }
}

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
            xmemdupz(joined.as_ptr().cast(), joined.len()).cast()
        };
        xfree(list.cast());
        result
    }
}

pub(crate) unsafe extern "C" fn reovim_stdpaths_get_xdg_var(index: usize) -> *mut u8 {
    unsafe {
        let env = XDG_ENV_VARS[index].as_ptr().cast::<u8>();
        let mut value = access::reovim_os_getenv(env);
        if value.is_null() {
            #[cfg(windows)]
            if let Some(alt) = XDG_DEFAULTS_ENV_VARS[index] {
                value = access::reovim_os_getenv(alt.as_ptr().cast());
            }
            #[cfg(not(windows))]
            if access::reovim_os_env_exists(env, false) {
                value = xstrdup(c"".as_ptr().cast());
            }
        }
        if value.is_null() {
            if let Some(fallback) = XDG_DEFAULTS[index] {
                value =
                    expand::reovim_expand_env_save(fallback.as_ptr().cast(), NAME_BUFF_SIZE as i32);
            } else if index == RUNTIME {
                let mut temp = vim_gettempdir();
                if temp.is_null() {
                    temp = c"/tmp/".as_ptr().cast_mut().cast();
                }
                let len = length(temp).saturating_sub(1);
                value = xmemdupz(temp.cast(), len).cast();
            }
        }
        if matches!(index, CONFIG_DIRS | DATA_DIRS) && !value.is_null() {
            value = reovim_xdg_remove_duplicate(value, ENV_SEPSTR.as_ptr().cast());
        }
        value
    }
}

pub(crate) unsafe extern "C" fn reovim_get_xdg_home(index: usize) -> *mut u8 {
    unsafe {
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
        let buf = if total < IO_BUFF_SIZE {
            (&raw mut IObuff).cast::<u8>()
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

unsafe extern "C" fn reovim_stdpaths_user_cache_subpath(name: *const u8) -> *mut u8 {
    unsafe { user_subpath(CACHE, name) }
}

unsafe extern "C" fn reovim_stdpaths_user_conf_subpath(name: *const u8) -> *mut u8 {
    unsafe { user_subpath(CONFIG, name) }
}

unsafe extern "C" fn reovim_stdpaths_user_data_subpath(name: *const u8) -> *mut u8 {
    unsafe { user_subpath(DATA, name) }
}

pub(crate) unsafe extern "C" fn reovim_stdpaths_user_state_subpath(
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
        path = xrealloc(path.cast(), end + trailing + 1).cast();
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

/// # Safety
/// Retains Neovim's `get_appname` C entry point contract.
#[unsafe(export_name = "get_appname")]
pub unsafe extern "C" fn entry_get_appname(namelike: bool) -> *const u8 {
    unsafe { reovim_get_appname(namelike) }
}

/// # Safety
/// Retains Neovim's `appname_is_valid` C entry point contract.
#[unsafe(export_name = "appname_is_valid")]
pub unsafe extern "C" fn entry_appname_is_valid() -> bool {
    unsafe { reovim_appname_is_valid() }
}

/// # Safety
/// Retains Neovim's `stdpaths_get_xdg_var` C entry point contract.
#[unsafe(export_name = "stdpaths_get_xdg_var")]
pub unsafe extern "C" fn entry_stdpaths_get_xdg_var(idx: i32) -> *mut u8 {
    unsafe { reovim_stdpaths_get_xdg_var(idx as usize) }
}

/// # Safety
/// Retains Neovim's `get_xdg_home` C entry point contract.
#[unsafe(export_name = "get_xdg_home")]
pub unsafe extern "C" fn entry_get_xdg_home(idx: i32) -> *mut u8 {
    unsafe { reovim_get_xdg_home(idx as usize) }
}

/// # Safety
/// Retains Neovim's `stdpaths_user_cache_subpath` C entry point contract.
#[unsafe(export_name = "stdpaths_user_cache_subpath")]
pub unsafe extern "C" fn entry_stdpaths_user_cache_subpath(fname: *const u8) -> *mut u8 {
    unsafe { reovim_stdpaths_user_cache_subpath(fname) }
}

/// # Safety
/// Retains Neovim's `stdpaths_user_conf_subpath` C entry point contract.
#[unsafe(export_name = "stdpaths_user_conf_subpath")]
pub unsafe extern "C" fn entry_stdpaths_user_conf_subpath(fname: *const u8) -> *mut u8 {
    unsafe { reovim_stdpaths_user_conf_subpath(fname) }
}

/// # Safety
/// Retains Neovim's `stdpaths_user_data_subpath` C entry point contract.
#[unsafe(export_name = "stdpaths_user_data_subpath")]
pub unsafe extern "C" fn entry_stdpaths_user_data_subpath(fname: *const u8) -> *mut u8 {
    unsafe { reovim_stdpaths_user_data_subpath(fname) }
}

/// # Safety
/// Retains Neovim's `stdpaths_user_state_subpath` C entry point contract.
#[unsafe(export_name = "stdpaths_user_state_subpath")]
pub unsafe extern "C" fn entry_stdpaths_user_state_subpath(
    fname: *const u8,
    trailing_pathseps: usize,
    escape_commas: bool,
) -> *mut u8 {
    unsafe { reovim_stdpaths_user_state_subpath(fname, trailing_pathseps, escape_commas, PATHSEP) }
}
