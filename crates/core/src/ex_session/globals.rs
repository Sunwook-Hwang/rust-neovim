//! Session global-variable output on the existing Native dictionary and FILE.
use crate::options::OptionHost;
use crate::value::{Dict, DictItem, ValueHost, reovim_tv_get_string_buf_chk};
use core::{ffi::c_void, mem::offset_of, ptr};
#[repr(transparent)]
pub struct GlobalsHost(pub(crate) u8);
impl GlobalsHost {
    #[inline(always)]
    pub(crate) fn values(&self) -> *const ValueHost {
        &raw const super::retired::reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn options(&self) -> *const OptionHost {
        &raw const super::retired::reovim_option_host
    }
    #[inline(always)]
    pub(crate) fn removed(&self) -> *const u8 {
        &raw const super::retired::hash_removed
    }
    #[inline(always)]
    pub(crate) fn variables(&self) -> unsafe extern "C" fn() -> *const Dict {
        super::retired::get_globvar_dict
    }
}
unsafe extern "C" {
    fn fprintf(file: *mut c_void, format: *const u8, ...) -> i32;
}
/// # Safety
/// Native dictionary layout, tombstone and services are valid. The FILE writer
/// must obey the original dictionary traversal's mutation and lifetime contract.
pub unsafe extern "C-unwind" fn reovim_store_session_globals(
    file: *mut c_void,
    host: *const GlobalsHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let dictionary = (h.variables())();
        let table = ptr::addr_of!((*dictionary).table);
        let mut remaining = (*table).used;
        let mut slot = (*table).array;
        while remaining != 0 {
            let key = (*slot).key;
            if !key.is_null() && key != h.removed() {
                remaining -= 1;
                // Flexible key storage can be smaller than sizeof(DictItem).
                let item = key.sub(offset_of!(DictItem, key)).cast::<DictItem>();
                let value = ptr::addr_of!((*item).value);
                let kind = (*value).kind;
                if matches!(kind, 1 | 2)
                    && crate::value::expression::evaluator::parser::classify_variable(key) == 2
                {
                    let mut number = [0u8; 65];
                    let text = reovim_tv_get_string_buf_chk(h.values(), value, number.as_mut_ptr());
                    let escaped = crate::completion::escape_text(
                        &*h.options(),
                        text,
                        c"\\\"\n\r".as_ptr().cast(),
                    );
                    // Numeric conversion yields only decimal digits and an optional sign.
                    if kind == 2 {
                        let length = crate::garray::string_len(escaped);
                        let bytes = core::slice::from_raw_parts_mut(escaped, length);
                        for byte in bytes {
                            if *byte == b'\n' {
                                *byte = b'n';
                            } else if *byte == b'\r' {
                                *byte = b'r';
                            }
                        }
                    }
                    let opening = if (*value).kind == 2 { 34i32 } else { 32 };
                    let closing = if (*value).kind == 2 { 34i32 } else { 32 };
                    let failed = fprintf(
                        file,
                        c"let %s = %c%s%c".as_ptr().cast(),
                        key,
                        opening,
                        escaped,
                        closing,
                    ) < 0
                        || super::reovim_put_eol(file) == 0;
                    ((*h.values()).free)(escaped.cast());
                    if failed {
                        return 0;
                    }
                } else if kind == 6
                    && crate::value::expression::evaluator::parser::classify_variable(key) == 2
                {
                    let mut value = (*value).data.float;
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
