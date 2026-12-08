//! Session global-variable output on the existing Native dictionary and FILE.
use crate::ffi::libc_ext::fprintf;
use crate::value::{
    DictItem, FLOAT, NUMBER, STRING, ScalarSnapshot, ValueRef, reovim_tv_get_string_buf_chk,
};
use core::{ffi::c_void, mem::offset_of, ptr};

fn normalize_escaped_string_newlines(bytes: &mut [u8]) {
    for byte in bytes {
        match *byte {
            b'\n' => *byte = b'n',
            b'\r' => *byte = b'r',
            _ => {}
        }
    }
}
/// # Safety
/// Native dictionary layout, tombstone and services are valid. The FILE writer
/// must obey the original dictionary traversal's mutation and lifetime contract.
pub unsafe extern "C-unwind" fn reovim_store_session_globals(file: *mut c_void) -> i32 {
    // SAFETY: Caller guarantees global dictionary and FILE stream are live and valid.
    unsafe {
        let removed = &raw const super::retired::hash_removed;
        let dictionary = super::retired::get_globvar_dict()
            .cast_const()
            .cast::<crate::value::Dict>();
        let table = ptr::addr_of!((*dictionary).table);
        let mut remaining = (*table).used;
        let mut slot = (*table).array;
        while remaining != 0 {
            let key = (*slot).key;
            if !key.is_null() && key != removed {
                remaining -= 1;
                // Flexible key storage can be smaller than sizeof(DictItem).
                let item = key.sub(offset_of!(DictItem, key)).cast::<DictItem>();
                let value = ptr::addr_of!((*item).value);
                let kind = (*value).kind;
                if matches!(kind, NUMBER | STRING)
                    && crate::value::expression::evaluator::parser::classify_variable(key) == 2
                {
                    let mut number = [0u8; 65];
                    let text = reovim_tv_get_string_buf_chk(value, number.as_mut_ptr());
                    let escaped = crate::completion::escape_text(text, c"\\\"\n\r".as_ptr().cast());
                    // Numeric conversion yields only decimal digits and an optional sign.
                    if kind == STRING {
                        let length = crate::garray::string_len(escaped);
                        normalize_escaped_string_newlines(core::slice::from_raw_parts_mut(
                            escaped, length,
                        ));
                    }
                    let quote = if kind == STRING { 34i32 } else { 32 };
                    let failed = fprintf(
                        file,
                        c"let %s = %c%s%c".as_ptr().cast(),
                        key,
                        quote,
                        escaped,
                        quote,
                    ) < 0
                        || super::reovim_put_eol(file) == 0;
                    crate::allocation::xfree(escaped.cast());
                    if failed {
                        return 0;
                    }
                } else if let Some(ScalarSnapshot::Float(mut value)) =
                    ValueRef::from_value(&*value).scalar_snapshot()
                    && kind == FLOAT
                    && crate::value::expression::evaluator::parser::classify_variable(key) == 2
                {
                    let mut sign = 32i32;
                    if value < 0.0 {
                        value = -value;
                        sign = 45;
                    }
                    if fprintf(file, c"let %s = %c%f".as_ptr().cast(), key, sign, value) < 0
                        || super::reovim_put_eol(file) == 0
                    {
                        return 0;
                    }
                }
            }
            slot = slot.add(1);
        }
        1
    }
}
