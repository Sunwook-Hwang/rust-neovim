//! Environment builtins preserve duplicate precedence and OS allocation ownership.
#[allow(unused_imports)]
use self::environment_funcs_retired::*;
use super::*;
use crate::value::expression::safe_tv;
use core::ffi::CStr;
use reovim_features::safe_facade::{ListRef, TypvalRef};
use std::collections::HashSet;

const MICROSOFT: bool = cfg!(windows);
const SEPARATOR: i8 = if cfg!(windows) {
    b';' as i8
} else {
    b':' as i8
};

/// Semantic mapping of `stdpath(what)` keys to XDG directory kind indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StdpathTarget {
    Home(i32),
    XdgSingle(i32),
    XdgList(i32),
}

impl StdpathTarget {
    fn from_bytes(key: &[u8]) -> Option<Self> {
        match key {
            b"config" => Some(Self::Home(0)),
            b"data" => Some(Self::Home(1)),
            b"cache" => Some(Self::Home(2)),
            b"state" | b"log" => Some(Self::Home(3)),
            b"run" => Some(Self::XdgSingle(4)),
            b"config_dirs" => Some(Self::XdgList(5)),
            b"data_dirs" => Some(Self::XdgList(6)),
            _ => None,
        }
    }
}

/// Pure Safe Rust split of a `KEY=VALUE` environment string into `(key, value)` slices.
/// Preserves leading `=` on Windows drive-current-directory entries (e.g. `=C:=C:\`).
pub fn split_env_entry_bytes(entry: &[u8]) -> Option<(&[u8], &[u8])> {
    let search_start = usize::from(entry.first() == Some(&b'='));
    let rel = entry.get(search_start..)?.iter().position(|&b| b == b'=')?;
    let eq = search_start + rel;
    if eq == 0 {
        return None;
    }
    Some((&entry[..eq], &entry[eq + 1..]))
}

fn os_str_bytes(s: &std::ffi::OsStr) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        s.as_bytes().to_vec()
    }
    #[cfg(not(unix))]
    {
        s.to_string_lossy().into_owned().into_bytes()
    }
}

/// Pure Safe Rust UTF-8 uppercase conversion used for Windows environment keys.
fn uppercase_utf8_bytes(source: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(source.len());
    let mut rest = source;
    while !rest.is_empty() {
        let (step, c) = reovim_base::utf8::decode_with_length_slice(rest);
        let mapped = reovim_base::utf8proc::toupper(c);
        let mut buf = [0u8; 7];
        out.extend_from_slice(safe_tv::encode_utf_char(mapped, &mut buf));
        rest = &rest[step..];
    }
    out
}

pub(crate) fn reovim_f_environ(ret: &mut Value) {
    let entries: Vec<(Vec<u8>, Vec<u8>)> = std::env::vars_os()
        .map(|(k, v)| (os_str_bytes(&k), os_str_bytes(&v)))
        .collect();
    let mut ret_val = crate::value::ValueMut::from_value(ret);
    let Some(mut dict) = ret_val.alloc_dict() else {
        return;
    };
    let mut seen = HashSet::with_capacity(entries.len());
    for (key_bytes, val_bytes) in entries.into_iter().rev() {
        if key_bytes.is_empty() {
            continue;
        }
        let key = if MICROSOFT {
            uppercase_utf8_bytes(&key_bytes)
        } else {
            key_bytes
        };
        if key.contains(&0) || seen.contains(&key) {
            continue;
        }
        safe_tv::dict_add_bytes(&mut dict, &key, &val_bytes);
        seen.insert(key);
    }
}

pub(crate) fn reovim_f_getenv(args: &mut [Value], ret: &mut Value) {
    let mut buf = [0u8; 65];
    let key = TypvalRef::from_ref(&args[0]).to_cstr_or_empty(&mut buf);
    // SAFETY: `key` is a valid NUL-terminated C string pointer on the editor main thread.
    let p = unsafe { crate::value::expression::evaluator::eval_host::getenv(key) };
    if p.is_null() {
        ret.kind = SPECIAL;
        ret.data.small = 0;
    } else {
        crate::value::ValueMut::from_value(ret).set_owned_string(p);
    }
}

pub(crate) fn reovim_f_setenv(args: &mut [Value], _ret: &mut Value) {
    let mut namebuf = [0u8; 65];
    let mut valuebuf = [0u8; 65];
    let name = TypvalRef::from_ref(&args[0]).to_cstr_or_empty(&mut namebuf);
    if crate::value::expression::safe_tv::is_secure() {
        return;
    }
    let unset = args[1].kind == SPECIAL && safe_tv::is_empty(&args[1]);
    let value = if unset {
        ptr::null()
    } else {
        TypvalRef::from_ref(&args[1]).to_cstr_or_empty(&mut valuebuf)
    };
    // SAFETY: `name` and (when `!unset`) `value` are valid NUL-terminated C strings.
    unsafe {
        if unset {
            funcs_retired::native::vim_unsetenv_ext(name);
        } else {
            funcs_retired::native::vim_setenv_ext(name, value);
        }
    }
}

/// Pure Safe Rust path concatenation for `xdg_var_list` entries.
fn join_xdg_entry(dir: &[u8], app: &[u8], path_sep: u8) -> Vec<u8> {
    let mut entry = Vec::with_capacity(dir.len() + 1 + app.len());
    entry.extend_from_slice(dir);
    if !reovim_base::paths::ends_with_separator(dir, reovim_base::paths::HOST_PATH_FLAGS) {
        entry.push(path_sep);
    }
    entry.extend_from_slice(app);
    entry
}

fn xdg_var_list(kind: i32, ret: &mut Value) {
    let mut ret_val = crate::value::ValueMut::from_value(ret);
    let Some(mut list) = ret_val.alloc_list(-2) else {
        return;
    };
    // SAFETY: `reovim_environment_xdg` returns null or an `xfree`-owned C string, and
    // `reovim_environment_app` returns a live NUL-terminated C string on the editor main thread.
    let Some((dirs_bytes, app_bytes)) = (unsafe {
        let dirs = environment_funcs_retired::reovim_environment_xdg(kind);
        if dirs.is_null() {
            None
        } else {
            let dirs_vec = CStr::from_ptr(dirs.cast()).to_bytes().to_vec();
            crate::allocation::xfree(dirs.cast());
            let app = environment_funcs_retired::reovim_environment_app(false);
            let app_vec = CStr::from_ptr(app.cast()).to_bytes().to_vec();
            Some((dirs_vec, app_vec))
        }
    }) else {
        return;
    };
    let sep = SEPARATOR as u8;
    let path_sep = if MICROSOFT { b'\\' } else { b'/' };
    for dir in dirs_bytes.split(|&b| b == sep).filter(|d| !d.is_empty()) {
        list.append_bytes(&join_xdg_entry(dir, &app_bytes, path_sep));
    }
}

pub(crate) fn reovim_f_stdpath(args: &mut [Value], ret: &mut Value) {
    crate::value::ValueMut::from_value(ret).set_empty_string();
    let mut buf = [0u8; 65];
    let Some(key) = safe_tv::get_string_buf(&args[0], &mut buf) else {
        return;
    };
    match StdpathTarget::from_bytes(key.to_bytes()) {
        Some(StdpathTarget::XdgList(kind)) => xdg_var_list(kind, ret),
        None => safe_tv::emit_string_error(c"E6100: \"%s\" is not a valid stdpath", key),
        Some(target) => {
            // SAFETY: `kind` is a valid XDG/home directory index on the editor main thread.
            let path = unsafe {
                match target {
                    StdpathTarget::Home(kind) => {
                        environment_funcs_retired::reovim_environment_home(kind)
                    }
                    StdpathTarget::XdgSingle(kind) => {
                        environment_funcs_retired::reovim_environment_xdg(kind)
                    }
                    StdpathTarget::XdgList(_) => unreachable!(),
                }
            };
            crate::value::ValueMut::from_value(ret).set_owned_string(path);
        }
    }
}

pub(crate) fn reovim_f_hostname(ret: &mut Value) {
    let mut buf = [0u8; 256];
    reovim_base::environment_identity::write_hostname(&mut buf);
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    safe_tv::set_string_bytes(ret, &buf[..len]);
}

pub(crate) fn reovim_f_getpid(ret: &mut Value) {
    ret.data.number = funcs_retired::native::os_get_pid();
}

pub(crate) fn reovim_f_localtime(ret: &mut Value) {
    ret.data.number = environment_funcs_retired::environment_time();
}

/// Pure Safe Rust conversion between Vimscript's `[high, low]` reltime pair and `u64` nanoseconds.
#[inline]
pub fn proftime_from_words(high: i32, low: i32) -> u64 {
    let mut bytes = [0u8; 8];
    bytes[..4].copy_from_slice(&low.to_ne_bytes());
    bytes[4..].copy_from_slice(&high.to_ne_bytes());
    u64::from_ne_bytes(bytes)
}

/// Pure Safe Rust inverse of [`proftime_from_words`]: returns `(high, low)`.
#[inline]
pub fn proftime_to_words(time: u64) -> (i32, i32) {
    let bytes = time.to_ne_bytes();
    let low = i32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let high = i32::from_ne_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    (high, low)
}

/// Pure Safe Rust conversion from `proftime_T` nanoseconds to floating-point seconds.
#[inline]
pub fn proftime_to_seconds(time: u64) -> f64 {
    (time as i64) as f64 / 1_000_000_000.0
}

fn list_to_proftime(arg: &Value) -> Option<u64> {
    let list = ListRef::from_ref(safe_tv::list_ref(arg)?);
    if list.len() != 2 {
        return None;
    }
    let mut items = list.iter();
    let high = items.next()?.get_number_checked();
    let low = items.next()?.get_number_checked();
    Some(proftime_from_words(high? as i32, low? as i32))
}

pub(crate) fn reovim_f_reltime(args: &mut [Value], ret: &mut Value) {
    let result = match args {
        [] => funcs_retired::native::profile_start(),
        [start] => {
            let Some(start) = list_to_proftime(start) else {
                return;
            };
            funcs_retired::native::profile_end(start)
        }
        [start, end, ..] => {
            let (Some(start), Some(end)) = (list_to_proftime(start), list_to_proftime(end)) else {
                return;
            };
            end.wrapping_sub(start)
        }
    };
    let (high, low) = proftime_to_words(result);
    let mut out = safe_tv::ListOut::alloc_ret(ret, 2);
    out.push_number(i64::from(high));
    out.push_number(i64::from(low));
}

pub(crate) fn reovim_f_reltimestr(args: &mut [Value], ret: &mut Value) {
    ret.kind = STRING;
    ret.data.string = ptr::null_mut();
    if let Some(time) = list_to_proftime(&args[0]) {
        let signed = if time <= i64::MAX as u64 {
            time as i64
        } else {
            -((u64::MAX - time) as i64)
        };
        let seconds = signed as f64 / 1_000_000_000.0;
        let mut formatted = format!("{seconds:10.6}");
        if formatted.len() > 49 {
            formatted.truncate(49);
        }
        safe_tv::set_string_bytes(ret, formatted.as_bytes());
    }
}

pub(crate) fn reovim_f_reltimefloat(args: &mut [Value], ret: &mut Value) {
    ret.kind = FLOAT;
    ret.data.float = 0.0;
    if let Some(time) = list_to_proftime(&args[0]) {
        ret.data.float = proftime_to_seconds(time);
    }
}

#[path = "environment_funcs_retired.rs"]
pub(crate) mod environment_funcs_retired;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_env_entry_handles_plain_and_windows_drive_keys() {
        assert_eq!(
            split_env_entry_bytes(b"HOME=/Users/dev"),
            Some((b"HOME".as_slice(), b"/Users/dev".as_slice()))
        );
        assert_eq!(
            split_env_entry_bytes(b"EMPTY="),
            Some((b"EMPTY".as_slice(), b"".as_slice()))
        );
        assert_eq!(
            split_env_entry_bytes(b"=C:=C:\\work"),
            Some((b"=C:".as_slice(), b"C:\\work".as_slice()))
        );
        assert_eq!(split_env_entry_bytes(b"NOEQUALS"), None);
        assert_eq!(split_env_entry_bytes(b"="), None);
    }

    #[test]
    fn stdpath_target_maps_all_known_keys() {
        assert_eq!(
            StdpathTarget::from_bytes(b"config"),
            Some(StdpathTarget::Home(0))
        );
        assert_eq!(
            StdpathTarget::from_bytes(b"data"),
            Some(StdpathTarget::Home(1))
        );
        assert_eq!(
            StdpathTarget::from_bytes(b"cache"),
            Some(StdpathTarget::Home(2))
        );
        assert_eq!(
            StdpathTarget::from_bytes(b"state"),
            Some(StdpathTarget::Home(3))
        );
        assert_eq!(
            StdpathTarget::from_bytes(b"log"),
            Some(StdpathTarget::Home(3))
        );
        assert_eq!(
            StdpathTarget::from_bytes(b"run"),
            Some(StdpathTarget::XdgSingle(4))
        );
        assert_eq!(
            StdpathTarget::from_bytes(b"config_dirs"),
            Some(StdpathTarget::XdgList(5))
        );
        assert_eq!(
            StdpathTarget::from_bytes(b"data_dirs"),
            Some(StdpathTarget::XdgList(6))
        );
        assert_eq!(StdpathTarget::from_bytes(b"invalid"), None);
    }

    #[test]
    fn uppercase_utf8_bytes_and_join_xdg_entry_are_pure_safe() {
        assert_eq!(uppercase_utf8_bytes(b"path_Var1"), b"PATH_VAR1");
        assert_eq!(uppercase_utf8_bytes("äöü".as_bytes()), "ÄÖÜ".as_bytes());
        assert_eq!(join_xdg_entry(b"/etc/xdg", b"rvim", b'/'), b"/etc/xdg/rvim");
        assert_eq!(
            join_xdg_entry(b"/etc/xdg/", b"rvim", b'/'),
            b"/etc/xdg/rvim"
        );
    }
}
