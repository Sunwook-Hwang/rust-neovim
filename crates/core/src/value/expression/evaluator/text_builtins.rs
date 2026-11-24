//! Scalar/string builtin conversion and ownership; SHA uses the adopted Rust codec.
use super::*;
use crate::codec::sha256;
#[repr(C)]
pub struct TextBuiltinHost {
    evaluator: *const EvaluatorHost,
    sha: *const c_void,
    permissions: unsafe extern "C" fn(*const u8, i32) -> i32,
    shell_escape: unsafe extern "C" fn(*const u8, bool, bool) -> *mut u8,
    escape_keys: unsafe extern "C" fn(*mut u8) -> *mut u8,
    special: unsafe extern "C" fn(*const u8, bool, bool) -> *mut u8,
}
unsafe fn values(h: &TextBuiltinHost) -> &ValueHost {
    unsafe { &*(*(*h.evaluator).expression).value }
}
unsafe fn string(h: &TextBuiltinHost, tv: *const Value, buf: *mut u8) -> *const u8 {
    unsafe {
        let p = crate::value::reovim_tv_get_string_buf_chk(values(h), tv, buf);
        if p.is_null() { values(h).empty } else { p }
    }
}
macro_rules! text_builtin {
    ($name:ident,$symbol:ident,$body:block) => {
        unsafe fn $name(h: &TextBuiltinHost, args: *mut Value, ret: *mut Value) {
            ($body)(h, args, ret)
        }
        /// # Safety
        /// Values and host allocations follow the native builtin ownership contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $symbol(
            host: *const TextBuiltinHost,
            args: *mut Value,
            ret: *mut Value,
        ) {
            unsafe { $name(&*host, args, ret) }
        }
    };
}
text_builtin!(f_setfperm, reovim_f_setfperm, {
    |h: &TextBuiltinHost, args: *mut Value, ret: *mut Value| unsafe {
        let v = values(h);
        (*ret).data.number = 0;
        let mut namebuf = [0u8; 65];
        let name = crate::value::reovim_tv_get_string_buf_chk(v, args, namebuf.as_mut_ptr());
        if name.is_null() {
            return;
        }
        let mut modebuf = [0u8; 65];
        let mode = crate::value::reovim_tv_get_string_buf_chk(v, args.add(1), modebuf.as_mut_ptr());
        if mode.is_null() {
            return;
        }
        if garray::string_len(mode) != 9 {
            (v.string_error)(c"E475: Invalid argument: %s".as_ptr().cast(), mode);
            return;
        }
        let mut bits = 0;
        let mut mask = 1;
        for i in (0..9).rev() {
            if *mode.add(i) != b'-' {
                bits |= mask;
            }
            mask <<= 1;
        }
        (*ret).data.number = i64::from((h.permissions)(name, bits) == 1);
    }
});
text_builtin!(f_sha256, reovim_f_sha256, {
    |h: &TextBuiltinHost, args: *mut Value, ret: *mut Value| unsafe {
        let v = values(h);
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
            let data = string(h, args, buffer.as_mut_ptr());
            (data, garray::string_len(data))
        };
        let hash = sha256::reovim_sha256_bytes(data, len, ptr::null(), 0);
        let output = (v.malloc)(65).cast::<u8>();
        ptr::copy_nonoverlapping(hash, output, 65);
        (*ret).data.string = output;
    }
});
text_builtin!(f_shellescape, reovim_f_shellescape, {
    |h: &TextBuiltinHost, args: *mut Value, ret: *mut Value| unsafe {
        let expr = (*h.evaluator).expression;
        let special = crate::value::expression::reovim_non_zero_arg(expr, args.add(1));
        let mut buffer = [0u8; 65];
        (*ret).data.string =
            (h.shell_escape)(string(h, args, buffer.as_mut_ptr()), special, special);
        (*ret).kind = STRING;
    }
});
text_builtin!(f_keytrans, reovim_f_keytrans, {
    |h: &TextBuiltinHost, args: *mut Value, ret: *mut Value| unsafe {
        (*ret).kind = STRING;
        if crate::value::expression::reovim_tv_check_for_string_arg(
            (*h.evaluator).expression,
            args,
            0,
        ) == 0
            || (*args).data.string.is_null()
        {
            return;
        }
        let escaped = (h.escape_keys)((*args).data.string);
        (*ret).data.string = (h.special)(escaped, true, true);
        (values(h).free)(escaped.cast());
    }
});
crate::foundations::layout!(
    reovim_text_builtin_layout,
    TextBuiltinHost {
        evaluator,
        sha,
        permissions,
        shell_escape,
        escape_keys,
        special
    }
);

text_builtin!(f_gettext, reovim_f_gettext, {
    |h: &TextBuiltinHost, args: *mut Value, ret: *mut Value| unsafe {
        if crate::value::expression::reovim_tv_check_for_nonempty_string_arg(
            (*h.evaluator).expression,
            args,
            0,
        ) == 0
        {
            return;
        }
        let v = values(h);
        (*ret).kind = STRING;
        let text = (v.translate_text)((*args).data.string);
        let size = garray::string_len(text) + 1;
        let output = (v.malloc)(size).cast::<u8>();
        ptr::copy_nonoverlapping(text, output, size);
        (*ret).data.string = output;
    }
});
text_builtin!(f_interrupt, reovim_f_interrupt, {
    |h: &TextBuiltinHost, args: *mut Value, ret: *mut Value| unsafe {
        let _ = (args, ret);
        *values(h).got_int.cast_mut() = true;
    }
});

#[path = "text_builtins_funcs_retired.rs"]
pub(crate) mod text_builtins_funcs_retired;
