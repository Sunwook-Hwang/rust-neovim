//! XDG directory lookup, application names, and editor-specific subpaths.
use super::{access, expand};
#[cfg(not(windows))]
use crate::allocation::xstrdup;
use crate::allocation::{xfree, xmemdupz, xrealloc};
use crate::filesystem::tempdir;
use crate::text::{length, reovim_text_memsub, reovim_text_strlcpy};
use core::{ffi::CStr, ptr};

const CONFIG: usize = 0;
const DATA: usize = 1;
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

#[cfg(windows)]
use crate::autocmd::retired::p_ssl;

fn appname_bytes_valid(bytes: &[u8], is_absolute: bool, windows: bool) -> bool {
    !is_absolute
        && !matches!(bytes, b"/" | b"\\" | b"." | b"..")
        && !bytes
            .windows(3)
            .any(|s| matches!(s, b"/.." | b"../") || (windows && matches!(s, b"\\.." | b"..\\")))
}

fn dedup_xdg_paths(
    list: &[u8],
    separators: &[u8],
    mut same_path: impl FnMut(&[u8], &[u8]) -> bool,
) -> Option<Vec<u8>> {
    let mut paths: Vec<&[u8]> = Vec::new();
    for path in list
        .split(|b| separators.contains(b))
        .filter(|p| !p.is_empty())
    {
        if !paths.iter().any(|existing| same_path(existing, path)) {
            paths.push(path);
        }
    }
    if paths.is_empty() {
        return None;
    }
    let mut joined = Vec::with_capacity(list.len());
    for path in paths {
        if !joined.is_empty() {
            joined.extend_from_slice(separators);
        }
        joined.extend_from_slice(path);
    }
    Some(joined)
}

fn format_state_subpath(
    base: &[u8],
    trailing: usize,
    escape_commas: bool,
    pathsep: u8,
) -> Option<Vec<u8>> {
    let commas = if escape_commas {
        base.iter().filter(|&&b| b == b',').count()
    } else {
        0
    };
    if commas == 0 && trailing == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(base.len() + commas + trailing);
    for &byte in base {
        if escape_commas && byte == b',' {
            out.push(b'\\');
        }
        out.push(byte);
    }
    out.resize(out.len() + trailing, pathsep);
    Some(out)
}

unsafe fn concat_fnames_realloc(first: *mut u8, second: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a heap-allocated NUL-terminated `first` and NUL-terminated `second`.
    unsafe {
        let (len1, len2) = (length(first), length(second));
        let dest: *mut u8 = xrealloc(first.cast(), len1 + len2 + 3).cast();
        let mut end = dest.add(len1);
        if len1 != 0 && !crate::paths::native::after_separator(dest, end) {
            *end = crate::paths::native::separator_byte();
            end = end.add(1);
        }
        ptr::copy(second, end, len2 + 1);
        dest
    }
}

#[cfg(windows)]
unsafe fn slash_adjust(path: *mut u8) {
    // SAFETY: Caller passes a writable NUL-terminated path buffer on the main thread.
    unsafe {
        let len = length(path);
        if crate::paths::reovim_path_with_url(path) != 0
            || (*path == b'`' && len > 2 && *path.add(len - 1) == b'`')
        {
            return;
        }
        let (normal, opposite) = if *p_ssl.get() != 0 {
            (b'/', b'\\')
        } else {
            (b'\\', b'/')
        };
        let mut p = path;
        while *p != 0 {
            if *p == opposite {
                *p = normal;
            }
            p = p.add(1);
        }
    }
}

pub unsafe fn store_display_name(name: &[u8]) {
    // SAFETY: Main-thread write into static `IObuff` bounded by `IO_BUFF_SIZE`.
    unsafe {
        if name.len() < IO_BUFF_SIZE {
            let io = crate::startup::globals_retired::IObuff.get().cast::<u8>();
            ptr::copy_nonoverlapping(name.as_ptr(), io, name.len());
            *io.add(name.len()) = 0;
        }
    }
}

pub unsafe extern "C" fn reovim_get_appname(namelike: bool) -> *const u8 {
    // SAFETY: Main-thread access to static `NameBuff` bounded by `NAME_BUFF_SIZE`.
    unsafe {
        let name = crate::startup::globals_retired::NameBuff.get().cast::<u8>();
        if access::reovim_os_getenv_noalloc(c"NVIM_APPNAME".as_ptr().cast()).is_null() {
            reovim_text_strlcpy(name, c"rvim".as_ptr().cast(), NAME_BUFF_SIZE);
        }
        if namelike {
            for &sep in b"/\\" {
                reovim_text_memsub(name, sep as _, b'-' as _, NAME_BUFF_SIZE);
            }
        }
        name
    }
}

pub(crate) unsafe extern "C" fn appname_is_valid() -> bool {
    // SAFETY: `reovim_get_appname` returns a NUL-terminated static buffer.
    unsafe {
        let name = reovim_get_appname(false);
        let bytes = CStr::from_ptr(name.cast()).to_bytes();
        appname_bytes_valid(
            bytes,
            crate::paths::native::is_absolute(name),
            cfg!(windows),
        )
    }
}

unsafe extern "C" fn reovim_xdg_remove_duplicate(list: *mut u8, sep: *const u8) -> *mut u8 {
    // SAFETY: Caller transfers ownership of heap-allocated NUL-terminated `list` and valid `sep`.
    unsafe {
        let separators = CStr::from_ptr(sep.cast()).to_bytes();
        let list_bytes = CStr::from_ptr(list.cast()).to_bytes();
        let result = dedup_xdg_paths(list_bytes, separators, |a, b| {
            let mut a_z = Vec::with_capacity(a.len() + 1);
            a_z.extend_from_slice(a);
            a_z.push(0);
            let mut b_z = Vec::with_capacity(b.len() + 1);
            b_z.extend_from_slice(b);
            b_z.push(0);
            crate::paths::native::fnamecmp(a_z.as_ptr(), b_z.as_ptr()) == 0
        })
        .map_or(ptr::null_mut(), |joined| {
            xmemdupz(joined.as_ptr().cast(), joined.len()).cast()
        });
        xfree(list.cast());
        result
    }
}

pub unsafe extern "C" fn reovim_stdpaths_get_xdg_var(index: usize) -> *mut u8 {
    // SAFETY: Caller passes a valid XDG index in `0..XDG_ENV_VARS.len()` on the main thread.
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
                let mut temp = tempdir::get();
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

pub unsafe extern "C" fn reovim_get_xdg_home(index: usize) -> *mut u8 {
    // SAFETY: Caller passes a valid XDG index on the main thread.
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
            crate::startup::globals_retired::IObuff.get().cast::<u8>()
        } else {
            spill.resize(total + 1, 0);
            spill.as_mut_ptr()
        };
        ptr::copy_nonoverlapping(app, buf, app_size);
        ptr::copy_nonoverlapping(suffix.as_ptr(), buf.add(app_size), suffix.len());
        *buf.add(total) = 0;
        let result = concat_fnames_realloc(dir, buf);
        #[cfg(windows)]
        slash_adjust(result);
        result
    }
}

unsafe fn user_subpath(index: usize, name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid XDG index and NUL-terminated `name`.
    unsafe { concat_fnames_realloc(reovim_get_xdg_home(index), name) }
}

pub unsafe extern "C" fn stdpaths_user_conf_subpath(name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name`.
    unsafe { user_subpath(CONFIG, name) }
}

pub unsafe extern "C" fn reovim_stdpaths_user_state_subpath(
    name: *const u8,
    trailing: usize,
    escape_commas: bool,
    pathsep: u8,
) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name`; `user_subpath` returns a heap string.
    unsafe {
        let path = user_subpath(STATE, name);
        let bytes = CStr::from_ptr(path.cast()).to_bytes();
        let Some(formatted) = format_state_subpath(bytes, trailing, escape_commas, pathsep) else {
            return path;
        };
        xfree(path.cast());
        xmemdupz(formatted.as_ptr().cast(), formatted.len()).cast()
    }
}

pub(crate) use reovim_get_appname as get_appname;
pub use reovim_get_appname as entry_get_appname;

/// # Safety
/// Retains Neovim's `stdpaths_get_xdg_var` C entry point contract.
pub unsafe extern "C" fn entry_stdpaths_get_xdg_var(idx: i32) -> *mut u8 {
    // SAFETY: Caller passes a valid XDG index enum value.
    unsafe { reovim_stdpaths_get_xdg_var(idx as usize) }
}

/// # Safety
/// Retains Neovim's `get_xdg_home` C entry point contract.
pub unsafe extern "C" fn entry_get_xdg_home(idx: i32) -> *mut u8 {
    // SAFETY: Caller passes a valid XDG index enum value.
    unsafe { reovim_get_xdg_home(idx as usize) }
}

/// # Safety
/// Retains Neovim's `stdpaths_user_state_subpath` C entry point contract.
pub unsafe extern "C" fn entry_stdpaths_user_state_subpath(
    fname: *const u8,
    trailing_pathseps: usize,
    escape_commas: bool,
) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `fname`.
    unsafe { reovim_stdpaths_user_state_subpath(fname, trailing_pathseps, escape_commas, PATHSEP) }
}

pub use entry_stdpaths_user_state_subpath as stdpaths_user_state_subpath;

#[cfg(test)]
mod tests {
    use super::{appname_bytes_valid, dedup_xdg_paths, format_state_subpath};

    #[test]
    fn appname_validation_rejects_absolute_and_parent_traversal() {
        assert!(appname_bytes_valid(b"rvim", false, false));
        assert!(appname_bytes_valid(b"sub/rvim", false, false));
        assert!(!appname_bytes_valid(b"/abs", true, false));
        assert!(!appname_bytes_valid(b".", false, false));
        assert!(!appname_bytes_valid(b"..", false, false));
        assert!(!appname_bytes_valid(b"a/../b", false, false));
        assert!(appname_bytes_valid(b"a\\..\\b", false, false));
        assert!(!appname_bytes_valid(b"a\\..\\b", false, true));
    }

    #[test]
    fn dedup_xdg_paths_preserves_order_and_drops_empty_and_duplicate_entries() {
        assert_eq!(dedup_xdg_paths(b"", b":", |a, b| a == b), None);
        assert_eq!(dedup_xdg_paths(b":::", b":", |a, b| a == b), None);
        assert_eq!(
            dedup_xdg_paths(b"/a::/b:/a:/c:/b", b":", |a, b| a == b),
            Some(b"/a:/b:/c".to_vec())
        );
        assert_eq!(
            dedup_xdg_paths(b"/A:/a:/b", b":", |a, b| a.eq_ignore_ascii_case(b)),
            Some(b"/A:/b".to_vec())
        );
    }

    #[test]
    fn format_state_subpath_escapes_commas_only_when_requested() {
        assert_eq!(format_state_subpath(b"/tmp/state", 0, false, b'/'), None);
        assert_eq!(format_state_subpath(b"/tmp/state", 0, true, b'/'), None);
        assert_eq!(
            format_state_subpath(b"/tmp/a,b", 2, false, b'/'),
            Some(b"/tmp/a,b//".to_vec())
        );
        assert_eq!(
            format_state_subpath(b"/tmp/a,b", 2, true, b'/'),
            Some(b"/tmp/a\\,b//".to_vec())
        );
    }
}
