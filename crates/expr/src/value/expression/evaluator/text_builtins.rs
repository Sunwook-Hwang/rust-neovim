//! Scalar/string builtin conversion and ownership; SHA uses the adopted Rust codec.
use super::*;
use crate::codec::sha256;
use reovim_features::safe_facade::tv_string_or_empty as string;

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

pub(crate) unsafe fn reovim_f_setfperm(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        (*ret).data.number = 0;
        let mut namebuf = [0u8; 65];
        let name = crate::value::reovim_tv_get_string_buf_chk(args, namebuf.as_mut_ptr());
        if name.is_null() {
            return;
        }
        let mut modebuf = [0u8; 65];
        let mode = crate::value::reovim_tv_get_string_buf_chk(args.add(1), modebuf.as_mut_ptr());
        if mode.is_null() {
            return;
        }
        let mode_bytes = core::ffi::CStr::from_ptr(mode.cast()).to_bytes();
        let Some(bits) = parse_perm_bits(mode_bytes) else {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E475: Invalid argument: %s".as_ptr().cast(),
                mode,
            );
            return;
        };
        (*ret).data.number = i64::from(funcs_retired::native::os_setperm(name, bits) == 1);
    }
}

pub(crate) unsafe fn reovim_f_sha256(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let mut buffer = [0u8; 65];
        let (data, len) = if (*args).kind == BLOB {
            let blob = (*args).data.blob;
            if blob.is_null() {
                (c"".as_ptr().cast::<u8>(), 0)
            } else {
                (
                    (*blob).array.data.cast::<u8>().cast_const(),
                    (*blob).array.len as usize,
                )
            }
        } else {
            let data = string(args, buffer.as_mut_ptr());
            (data, garray::string_len(data))
        };
        let hash = sha256::reovim_sha256_bytes(data, len, ptr::null(), 0);
        let output = crate::allocation::xmalloc(65).cast::<u8>();
        ptr::copy_nonoverlapping(hash, output, 65);
        (*ret).data.string = output;
    }
}

pub(crate) unsafe fn reovim_f_shellescape(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let special = crate::value::expression::reovim_non_zero_arg(args.add(1));
        let mut buffer = [0u8; 65];
        (*ret).data.string = funcs_retired::native::vim_strsave_shellescape(
            string(args, buffer.as_mut_ptr()),
            special,
            special,
        );
        (*ret).kind = STRING;
    }
}

pub(crate) unsafe fn reovim_f_keytrans(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        (*ret).kind = STRING;
        if crate::value::expression::reovim_tv_check_for_string_arg(args, 0) == 0
            || (*args).data.string.is_null()
        {
            return;
        }
        let escaped = funcs_retired::native::vim_strsave_escape_ks((*args).data.string);
        (*ret).data.string = funcs_retired::native::str2special_save(escaped, true, true);
        crate::allocation::xfree(escaped.cast());
    }
}

pub(crate) unsafe fn reovim_f_gettext(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        if crate::value::expression::reovim_tv_check_for_nonempty_string_arg(args, 0) == 0 {
            return;
        }
        (*ret).kind = STRING;
        let text = crate::value::typval_retired::reovim_value_translate((*args).data.string);
        let size = garray::string_len(text) + 1;
        let output = crate::allocation::xmalloc(size).cast::<u8>();
        ptr::copy_nonoverlapping(text, output, size);
        (*ret).data.string = output;
    }
}

pub(crate) unsafe fn reovim_f_interrupt(_args: *mut Value, _ret: *mut Value) {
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
