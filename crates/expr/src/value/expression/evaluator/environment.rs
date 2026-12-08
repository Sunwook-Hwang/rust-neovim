//! Environment builtins preserve duplicate precedence and OS allocation ownership.
#[allow(unused_imports)]
use self::environment_funcs_retired::*;
use super::*;
use crate::allocation::xmemdupz;
use core::ffi::CStr;
use reovim_features::safe_facade::tv_string_or_empty as string;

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

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_f_environ(_args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller passes valid `ret`; `os_copy_fullenv` populates `size` NUL-terminated entries.
    unsafe {
        crate::value::reovim_tv_dict_alloc_ret(ret);
        let size = funcs_retired::native::os_get_fullenv_size();
        let env = crate::allocation::xmalloc(core::mem::size_of::<*mut u8>() * (size + 1))
            .cast::<*mut u8>();
        *env.add(size) = ptr::null_mut();
        funcs_retired::native::os_copy_fullenv(env, size);
        let mut key_buf = Vec::new();
        for i in (0..size).rev() {
            let text = *env.add(i);
            let entry = CStr::from_ptr(text.cast()).to_bytes();
            let Some((key_bytes, _val_bytes)) = split_env_entry_bytes(entry) else {
                continue;
            };
            let len = key_bytes.len();
            let value = text.add(len + 1);
            if MICROSOFT {
                let saved = *text.add(len);
                *text.add(len) = 0;
                let key = environment_funcs_retired::reovim_environment_uppercase(text);
                *text.add(len) = saved;
                if crate::value::reovim_tv_dict_find((*ret).data.dict, key, len as isize).is_null()
                {
                    crate::value::reovim_tv_dict_add_str_len((*ret).data.dict, key, len, value, -1);
                }
                crate::allocation::xfree(key.cast());
            } else {
                key_buf.clear();
                key_buf.extend_from_slice(key_bytes);
                key_buf.push(0);
                let key = key_buf.as_ptr();
                if crate::value::reovim_tv_dict_find((*ret).data.dict, key, len as isize).is_null()
                {
                    crate::value::reovim_tv_dict_add_str_len((*ret).data.dict, key, len, value, -1);
                }
            }
        }
        funcs_retired::native::os_free_fullenv(env);
    }
}

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_f_getenv(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the editor thread.
    unsafe {
        let mut buf = [0u8; 65];
        let p =
            crate::value::expression::evaluator::eval_host::getenv(string(args, buf.as_mut_ptr()));
        if p.is_null() {
            (*ret).kind = SPECIAL;
            (*ret).data.small = 0;
        } else {
            (*ret).data.string = p;
            (*ret).kind = STRING;
        }
    }
}

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_f_setenv(args: *mut Value, _ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` (2 slots) on the editor thread.
    unsafe {
        let mut namebuf = [0u8; 65];
        let mut valuebuf = [0u8; 65];
        let name = string(args, namebuf.as_mut_ptr());
        if crate::value::expression::evaluator::eval_host::secure() {
            return;
        }
        if (*args.add(1)).kind == SPECIAL && (*args.add(1)).data.small == 0 {
            funcs_retired::native::vim_unsetenv_ext(name);
        } else {
            funcs_retired::native::vim_setenv_ext(name, string(args.add(1), valuebuf.as_mut_ptr()));
        }
    }
}

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_xdg_var_list(kind: i32, ret: *mut Value) {
    // SAFETY: Caller supplies a valid writable `ret` on the editor thread.
    unsafe {
        let list = crate::value::reovim_tv_list_alloc(-2);
        (*ret).kind = LIST;
        (*ret).data.list = list;
        (*list).refs += 1;
        let dirs = environment_funcs_retired::reovim_environment_xdg(kind);
        if dirs.is_null() {
            return;
        }
        let mut cursor = ptr::null();
        let app = environment_funcs_retired::reovim_environment_app(false);
        loop {
            let mut len = 0;
            let mut dir = ptr::null();
            cursor =
                funcs_retired::native::vim_env_iter(SEPARATOR, dirs, cursor, &mut dir, &mut len);
            if !dir.is_null() && len > 0 {
                let entry = funcs_retired::native::concat_fnames_realloc(
                    xmemdupz(dir.cast(), len),
                    app,
                    true,
                );
                crate::value::reovim_tv_list_append_allocated_string(list, entry);
            }
            if cursor.is_null() {
                break;
            }
        }
        crate::allocation::xfree(dirs.cast());
    }
}

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_f_stdpath(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the editor thread.
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let mut buf = [0u8; 65];
        let key = crate::value::reovim_tv_get_string_buf_chk(args, buf.as_mut_ptr());
        if key.is_null() {
            return;
        }
        match StdpathTarget::from_bytes(CStr::from_ptr(key.cast()).to_bytes()) {
            Some(StdpathTarget::Home(kind)) => {
                (*ret).data.string = environment_funcs_retired::reovim_environment_home(kind);
            }
            Some(StdpathTarget::XdgSingle(kind)) => {
                (*ret).data.string = environment_funcs_retired::reovim_environment_xdg(kind);
            }
            Some(StdpathTarget::XdgList(kind)) => reovim_xdg_var_list(kind, ret),
            None => (crate::value::typval_retired::reovim_value_string_error)(
                c"E6100: \"%s\" is not a valid stdpath".as_ptr().cast(),
                key,
            ),
        }
    }
}

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_f_hostname(_args: *mut Value, ret: *mut Value) {
    // SAFETY: `buf` is a 256-byte writable stack buffer and `ret` is a valid writable `Value`.
    unsafe {
        let mut buf = [0u8; 256];
        funcs_retired::native::os_get_hostname(buf.as_mut_ptr(), 256);
        (*ret).kind = STRING;
        let len = CStr::from_ptr(buf.as_ptr().cast()).to_bytes().len();
        (*ret).data.string = xmemdupz(buf.as_ptr().cast(), len);
    }
}

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_f_getpid(_args: *mut Value, ret: *mut Value) {
    // SAFETY: `ret` is a valid writable `Value` on the editor thread.
    unsafe {
        (*ret).data.number = funcs_retired::native::os_get_pid();
    }
}

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_f_localtime(_args: *mut Value, ret: *mut Value) {
    // SAFETY: `ret` is a valid writable `Value` on the editor thread.
    unsafe {
        (*ret).data.number = environment_funcs_retired::reovim_environment_time();
    }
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

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_list2proftime(arg: *mut Value, time: *mut u64) -> i32 {
    // SAFETY: Caller supplies valid `arg` and writable `time` on the editor thread.
    unsafe {
        if (*arg).kind != LIST {
            return 0;
        }
        let list = (*arg).data.list;
        if list.is_null() || (*list).len != 2 {
            return 0;
        }
        let mut error = false;
        let high = crate::value::reovim_tv_list_find_nr(list, 0, &mut error) as i32;
        let low = crate::value::reovim_tv_list_find_nr(list, 1, &mut error) as i32;
        if error {
            return 0;
        }
        *time = proftime_from_words(high, low);
        1
    }
}

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_f_reltime(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe {
        let mut result = 0;
        if (*args).kind == UNKNOWN {
            result = funcs_retired::native::profile_start();
        } else if (*args.add(1)).kind == UNKNOWN {
            if reovim_list2proftime(args, &mut result) == 0 {
                return;
            }
            result = funcs_retired::native::profile_end(result);
        } else {
            let mut start = 0;
            if reovim_list2proftime(args, &mut start) == 0
                || reovim_list2proftime(args.add(1), &mut result) == 0
            {
                return;
            }
            result = result.wrapping_sub(start);
        }
        let (high, low) = proftime_to_words(result);
        crate::value::reovim_tv_list_alloc_ret(ret, 2);
        crate::value::reovim_tv_list_append_number((*ret).data.list, i64::from(high));
        crate::value::reovim_tv_list_append_number((*ret).data.list, i64::from(low));
    }
}

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_f_reltimestr(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let mut time = 0;
        if reovim_list2proftime(args, &mut time) == 1 {
            let text = funcs_retired::native::profile_msg(time);
            let len = CStr::from_ptr(text.cast()).to_bytes().len();
            (*ret).data.string = xmemdupz(text.cast(), len);
        }
    }
}

/// # Safety
/// Native values, OS environment services and allocations obey builtin contracts.
pub unsafe extern "C" fn reovim_f_reltimefloat(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe {
        (*ret).kind = FLOAT;
        (*ret).data.float = 0.0;
        let mut time = 0;
        if reovim_list2proftime(args, &mut time) == 1 {
            (*ret).data.float = proftime_to_seconds(time);
        }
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
}
