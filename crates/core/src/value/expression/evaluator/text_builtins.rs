//! Scalar/string builtin conversion and ownership; SHA uses the adopted Rust codec.
use super::*;
use crate::codec::sha256;
unsafe fn values() -> &'static ValueHost {
    &crate::value::typval_retired::reovim_value_host
}
unsafe fn string(tv: *const Value, buf: *mut u8) -> *const u8 {
    unsafe {
        let p = crate::value::reovim_tv_get_string_buf_chk(values(), tv, buf);
        if p.is_null() { values().empty() } else { p }
    }
}
macro_rules! text_builtin {
    ($name:ident,$symbol:ident,$body:block) => {
        unsafe fn $name(args: *mut Value, ret: *mut Value) {
            ($body)(args, ret)
        }
        /// # Safety
        /// Values and host allocations follow the native builtin ownership contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $symbol(args: *mut Value, ret: *mut Value) {
            unsafe { $name(args, ret) }
        }
    };
}
text_builtin!(f_setfperm, reovim_f_setfperm, {
    |args: *mut Value, ret: *mut Value| unsafe {
        let v = values();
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
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E475: Invalid argument: %s".as_ptr().cast(),
                mode,
            );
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
        (*ret).data.number = i64::from(funcs_retired::native::os_setperm(name, bits) == 1);
    }
});
text_builtin!(f_sha256, reovim_f_sha256, {
    |args: *mut Value, ret: *mut Value| unsafe {
        let _v = values();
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
});
text_builtin!(f_shellescape, reovim_f_shellescape, {
    |args: *mut Value, ret: *mut Value| unsafe {
        let expr = vars::retired::reovim_evaluator_host.expression();
        let special = crate::value::expression::reovim_non_zero_arg(expr, args.add(1));
        let mut buffer = [0u8; 65];
        (*ret).data.string = funcs_retired::native::vim_strsave_shellescape(
            string(args, buffer.as_mut_ptr()),
            special,
            special,
        );
        (*ret).kind = STRING;
    }
});
text_builtin!(f_keytrans, reovim_f_keytrans, {
    |args: *mut Value, ret: *mut Value| unsafe {
        (*ret).kind = STRING;
        if crate::value::expression::reovim_tv_check_for_string_arg(
            vars::retired::reovim_evaluator_host.expression(),
            args,
            0,
        ) == 0
            || (*args).data.string.is_null()
        {
            return;
        }
        let escaped = funcs_retired::native::vim_strsave_escape_ks((*args).data.string);
        (*ret).data.string = funcs_retired::native::str2special_save(escaped, true, true);
        crate::allocation::xfree(escaped.cast());
    }
});

text_builtin!(f_gettext, reovim_f_gettext, {
    |args: *mut Value, ret: *mut Value| unsafe {
        if crate::value::expression::reovim_tv_check_for_nonempty_string_arg(
            vars::retired::reovim_evaluator_host.expression(),
            args,
            0,
        ) == 0
        {
            return;
        }
        let _v = values();
        (*ret).kind = STRING;
        let text = crate::value::typval_retired::reovim_value_translate((*args).data.string);
        let size = garray::string_len(text) + 1;
        let output = crate::allocation::xmalloc(size).cast::<u8>();
        ptr::copy_nonoverlapping(text, output, size);
        (*ret).data.string = output;
    }
});
text_builtin!(f_interrupt, reovim_f_interrupt, {
    |args: *mut Value, ret: *mut Value| unsafe {
        let _ = (args, ret);
        *values().got_int().cast_mut() = true;
    }
});

#[path = "text_builtins_funcs_retired.rs"]
pub(crate) mod text_builtins_funcs_retired;
