//! XDG directory lookup, application names, and editor-specific subpaths.
use super::{access, expand};
use crate::allocation::{xfree, xmemdupz};
use crate::filesystem::tempdir;
use crate::text::{reovim_text_memsub, reovim_text_strlcpy};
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
const ENV_SEPSTR: &[u8] = b";";
#[cfg(not(windows))]
const ENV_SEPSTR: &[u8] = b":";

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

/// Pure Safe Rust path concatenation matching `concat_fnames_realloc`.
fn concat_path_bytes(
    mut first: Vec<u8>,
    second: &[u8],
    sep: u8,
    is_sep: impl Fn(u8) -> bool,
) -> Vec<u8> {
    let need_sep = !first.is_empty() && !first.last().copied().is_some_and(is_sep);
    first.reserve(usize::from(need_sep) + second.len());
    if need_sep {
        first.push(sep);
    }
    first.extend_from_slice(second);
    first
}

#[cfg(windows)]
fn adjust_slashes_bytes(path: &mut [u8], use_forward: bool) {
    if path.starts_with(b"`") && path.len() > 2 && path.ends_with(b"`") {
        return;
    }
    let (normal, opposite) = if use_forward {
        (b'/', b'\\')
    } else {
        (b'\\', b'/')
    };
    for b in path.iter_mut() {
        if *b == opposite {
            *b = normal;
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

fn stdpaths_get_xdg_var_bytes(index: usize) -> Option<Vec<u8>> {
    // SAFETY: Caller passes a valid XDG index in `0..XDG_ENV_VARS.len()` on the main thread.
    unsafe {
        let env_cstr = XDG_ENV_VARS[index];
        let env = env_cstr.as_ptr().cast::<u8>();
        let mut value = access::getenv_bytes(env_cstr);
        if value.is_none() {
            #[cfg(windows)]
            if let Some(alt) = XDG_DEFAULTS_ENV_VARS[index] {
                value = access::getenv_bytes(alt);
            }
            #[cfg(not(windows))]
            if access::reovim_os_env_exists(env, false) {
                value = Some(Vec::new());
            }
        }
        if value.is_none() {
            if let Some(fallback) = XDG_DEFAULTS[index] {
                let expanded =
                    expand::reovim_expand_env_save(fallback.as_ptr().cast(), NAME_BUFF_SIZE as i32);
                if !expanded.is_null() {
                    let bytes = CStr::from_ptr(expanded.cast()).to_bytes().to_vec();
                    xfree(expanded.cast());
                    value = Some(bytes);
                }
            } else if index == RUNTIME {
                let mut temp = tempdir::get();
                if temp.is_null() {
                    temp = c"/tmp/".as_ptr().cast_mut().cast();
                }
                let bytes = CStr::from_ptr(temp.cast()).to_bytes();
                let len = bytes.len().saturating_sub(1);
                value = Some(bytes[..len].to_vec());
            }
        }
        if matches!(index, CONFIG_DIRS | DATA_DIRS)
            && let Some(list) = value
        {
            return dedup_xdg_paths(&list, ENV_SEPSTR, |a, b| {
                let mut a_z = Vec::with_capacity(a.len() + 1);
                a_z.extend_from_slice(a);
                a_z.push(0);
                let mut b_z = Vec::with_capacity(b.len() + 1);
                b_z.extend_from_slice(b);
                b_z.push(0);
                crate::paths::native::fnamecmp(a_z.as_ptr(), b_z.as_ptr()) == 0
            });
        }
        value
    }
}

pub unsafe extern "C" fn reovim_stdpaths_get_xdg_var(index: usize) -> *mut u8 {
    // SAFETY: Caller passes a valid XDG index in `0..XDG_ENV_VARS.len()` on the main thread.
    unsafe {
        stdpaths_get_xdg_var_bytes(index).map_or(ptr::null_mut(), |bytes| {
            xmemdupz(bytes.as_ptr().cast(), bytes.len()).cast()
        })
    }
}

fn get_xdg_home_bytes(index: usize) -> Option<Vec<u8>> {
    // SAFETY: Caller passes a valid XDG index on the main thread.
    unsafe {
        let dir = stdpaths_get_xdg_var_bytes(index)?;
        let app_bytes = CStr::from_ptr(reovim_get_appname(false).cast()).to_bytes();
        let suffix = if cfg!(windows) && matches!(index, DATA | STATE) {
            &b"-data"[..]
        } else {
            &[]
        };
        let mut app = Vec::with_capacity(app_bytes.len() + suffix.len());
        app.extend_from_slice(app_bytes);
        app.extend_from_slice(suffix);
        #[allow(unused_mut)]
        let mut result = concat_path_bytes(
            dir,
            &app,
            crate::paths::native::separator_byte(),
            crate::paths::native::is_separator,
        );
        #[cfg(windows)]
        {
            let mut z = result.clone();
            z.push(0);
            if crate::paths::reovim_path_with_url(z.as_ptr()) == 0 {
                adjust_slashes_bytes(&mut result, *p_ssl.get() != 0);
            }
        }
        Some(result)
    }
}

pub unsafe extern "C" fn reovim_get_xdg_home(index: usize) -> *mut u8 {
    // SAFETY: Caller passes a valid XDG index on the main thread.
    unsafe {
        get_xdg_home_bytes(index).map_or(ptr::null_mut(), |bytes| {
            xmemdupz(bytes.as_ptr().cast(), bytes.len()).cast()
        })
    }
}

fn user_subpath_bytes(index: usize, name_bytes: &[u8]) -> Vec<u8> {
    let base = get_xdg_home_bytes(index).unwrap_or_default();
    concat_path_bytes(
        base,
        name_bytes,
        crate::paths::native::separator_byte(),
        crate::paths::native::is_separator,
    )
}

pub unsafe extern "C" fn stdpaths_user_conf_subpath(name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name`.
    let bytes = user_subpath_bytes(CONFIG, unsafe { CStr::from_ptr(name.cast()).to_bytes() });
    // SAFETY: `bytes` is a valid Rust slice; `xmemdupz` allocates a NUL-terminated copy.
    unsafe { xmemdupz(bytes.as_ptr().cast(), bytes.len()).cast() }
}

pub unsafe extern "C" fn reovim_stdpaths_user_state_subpath(
    name: *const u8,
    trailing: usize,
    escape_commas: bool,
    pathsep: u8,
) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated `name`.
    let path = user_subpath_bytes(STATE, unsafe { CStr::from_ptr(name.cast()).to_bytes() });
    let final_bytes = format_state_subpath(&path, trailing, escape_commas, pathsep).unwrap_or(path);
    // SAFETY: `final_bytes` is a valid Rust slice; `xmemdupz` allocates a NUL-terminated copy.
    unsafe { xmemdupz(final_bytes.as_ptr().cast(), final_bytes.len()).cast() }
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
    use super::{appname_bytes_valid, concat_path_bytes, dedup_xdg_paths, format_state_subpath};

    #[test]
    fn concat_path_bytes_inserts_separator_when_needed() {
        assert_eq!(
            concat_path_bytes(b"/home/u/.config".to_vec(), b"rvim", b'/', |b| b == b'/'),
            b"/home/u/.config/rvim"
        );
        assert_eq!(
            concat_path_bytes(b"/home/u/.config/".to_vec(), b"rvim", b'/', |b| b == b'/'),
            b"/home/u/.config/rvim"
        );
        assert_eq!(
            concat_path_bytes(Vec::new(), b"rvim", b'/', |b| b == b'/'),
            b"rvim"
        );
    }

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
