//! Scalar/string builtin conversion and ownership; SHA uses the adopted Rust codec.
use super::*;
use crate::codec::sha256;
use crate::value::ValueMut;
use crate::value::expression::safe_tv;
use core::ffi::CStr;
use reovim_features::safe_facade::TypvalRef;

/// Pure Safe Rust parser for `setfperm()` 9-character permission mask (e.g. `"rwxr-xr-x"` -> `0o755`).
#[inline]
pub(crate) fn parse_perm_bits(mode: &[u8]) -> Option<i32> {
    if mode.len() != 9 {
        return None;
    }
    let mut bits = 0i32;
    let mut mask = 1i32;
    for &b in mode.iter().rev() {
        if b != b'-' {
            bits |= mask;
        }
        mask <<= 1;
    }
    Some(bits)
}

pub(crate) fn reovim_f_setfperm(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, 0);
    let mut namebuf = [0u8; 65];
    let Some(name) = safe_tv::get_string_buf(&args[0], &mut namebuf) else {
        return;
    };
    let mut modebuf = [0u8; 65];
    let Some(mode) = safe_tv::get_string_buf(&args[1], &mut modebuf) else {
        return;
    };
    let Some(bits) = parse_perm_bits(mode.to_bytes()) else {
        safe_tv::emit_string_error(c"E475: Invalid argument: %s", mode);
        return;
    };
    // SAFETY: `name` is a valid NUL-terminated `CStr` on the editor main thread.
    let ok = unsafe { funcs_retired::native::os_setperm(name.as_ptr().cast(), bits) == 1 };
    safe_tv::set_number(ret, i64::from(ok));
}

pub(crate) fn reovim_f_sha256(args: &mut [Value], ret: &mut Value) {
    let mut buffer = [0u8; 65];
    let input = if args[0].kind == BLOB {
        safe_tv::blob_bytes(&args[0])
    } else {
        safe_tv::get_string_buf(&args[0], &mut buffer).map_or(&[][..], CStr::to_bytes)
    };
    // SAFETY: `input` is readable for `input.len()` bytes; `reovim_sha256_bytes` returns a 64-byte hex digest in thread-local storage.
    let hex = unsafe {
        let hash = sha256::reovim_sha256_bytes(input.as_ptr(), input.len(), ptr::null(), 0);
        core::slice::from_raw_parts(hash, 64)
    };
    safe_tv::set_string_bytes(ret, hex);
}

pub(crate) fn reovim_f_shellescape(args: &mut [Value], ret: &mut Value) {
    let special = args.get(1).is_some_and(safe_tv::is_non_zero);
    let mut buffer = [0u8; 65];
    let text = safe_tv::get_string_buf(&args[0], &mut buffer).unwrap_or(c"");
    // SAFETY: `text` is a valid NUL-terminated `CStr`; `vim_strsave_shellescape` returns an owned C string.
    let escaped = unsafe {
        funcs_retired::native::vim_strsave_shellescape(text.as_ptr().cast(), special, special)
    };
    ValueMut::from_value(ret).set_owned_string(escaped);
}

pub(crate) fn reovim_f_keytrans(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
    if !safe_tv::check_string_arg(args, 0) {
        return;
    }
    let Some(text) = TypvalRef::from_ref(&args[0]).as_str_ptr() else {
        return;
    };
    // SAFETY: `text` is a non-null NUL-terminated `STRING`; `vim_strsave_escape_ks` and `str2special_save` return owned C strings.
    let special = unsafe {
        let escaped = funcs_retired::native::vim_strsave_escape_ks(text.cast_mut());
        let out = funcs_retired::native::str2special_save(escaped, true, true);
        crate::allocation::xfree(escaped.cast());
        out
    };
    ValueMut::from_value(ret).set_owned_string(special);
}

pub(crate) fn reovim_f_gettext(args: &mut [Value], ret: &mut Value) {
    if !safe_tv::check_string_arg(args, 0) {
        return;
    }
    let arg0 = TypvalRef::from_ref(&args[0]);
    let Some(ptr) = arg0.as_str_ptr() else {
        safe_tv::emit_arg_error(c"E1175: Non-empty string required for argument %d", 1);
        return;
    };
    if arg0.as_nonnull_str_bytes().is_none_or(<[u8]>::is_empty) {
        safe_tv::emit_arg_error(c"E1175: Non-empty string required for argument %d", 1);
        return;
    }
    // SAFETY: `ptr` is a non-null NUL-terminated `STRING`; `reovim_value_translate` returns a valid NUL-terminated string.
    let translated = unsafe {
        CStr::from_ptr(crate::value::typval_retired::reovim_value_translate(ptr).cast()).to_bytes()
    };
    safe_tv::set_string_bytes(ret, translated);
}

pub(crate) fn reovim_f_interrupt(_ret: &mut Value) {
    // SAFETY: `got_int` is a main-thread editor global flag.
    unsafe {
        *crate::value::host::got_int().cast_mut() = true;
    }
}

#[path = "text_builtins_funcs_retired.rs"]
pub(crate) mod text_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::parse_perm_bits;

    #[test]
    fn parse_perm_bits_decodes_nine_char_unix_modes() {
        assert_eq!(parse_perm_bits(b"rwxr-xr-x"), Some(0o755));
        assert_eq!(parse_perm_bits(b"rw-r--r--"), Some(0o644));
        assert_eq!(parse_perm_bits(b"---------"), Some(0));
        assert_eq!(parse_perm_bits(b"rwx"), None);
        assert_eq!(parse_perm_bits(b"rwxrwxrwx!"), None);
    }
}
