//! Retired `eval/decode.c` (REOVIM_RUST_CORE): its six exported entry points, the
//! `reovim_decode_host` table and the two `static` error callbacks the table named now live
//! here. Every scalar host field is the value of the original C initializer and every
//! pointer names the same object or function (checked by
//! `tests/evalrpc_retired_decode_encode_verify.py`).
#![allow(non_upper_case_globals)]
pub(crate) use crate::allocation::xrealloc;
pub(crate) use crate::value::abi_types::eval_msgpack_type_lists;

// `static` C callbacks of the retired file, ported one to one. `_()` does not translate in
// this build (`ENABLE_LIBINTL=OFF`).
pub(crate) unsafe extern "C" fn reovim_json_sized_error(
    format: *const u8,
    length: i32,
    text: *const u8,
) {
    // SAFETY: `format` is a NUL-terminated format string and `text` is readable for `length` bytes.
    unsafe {
        crate::message::semsg_fmt(
            format,
            &[
                crate::message::FormatArg::Signed(i64::from(length)),
                crate::message::FormatArg::Str(text),
            ],
        );
    }
}
pub(crate) unsafe extern "C" fn reovim_json_conversion_error(
    floating: bool,
    length: i32,
    text: *const u8,
    consumed: usize,
    expected: usize,
) {
    // SAFETY: Format literals are NUL-terminated and `text` is readable for `length` bytes.
    unsafe {
        let fmt = if floating {
            c"E685: internal error: while converting number \"%.*s\" to float string2float consumed %zu bytes in place of %zu"
        } else {
            c"E685: internal error: while converting number \"%.*s\" to integer vim_str2nr consumed %i bytes in place of %zu"
        };
        crate::message::semsg_fmt(
            fmt.as_ptr().cast(),
            &[
                crate::message::FormatArg::Signed(i64::from(length)),
                crate::message::FormatArg::Str(text),
                if floating {
                    crate::message::FormatArg::Unsigned(consumed as u64)
                } else {
                    crate::message::FormatArg::Signed(i64::from(consumed as i32))
                },
                crate::message::FormatArg::Unsigned(expected as u64),
            ],
        );
    }
}

/// The two ported static callbacks, in this order, for the verify test.
#[repr(C)]
pub struct RetiredDecodeCallbacks {
    sized_error: unsafe extern "C" fn(*const u8, i32, *const u8),
    conversion_error: unsafe extern "C" fn(bool, i32, *const u8, usize, usize),
}
pub static reovim_decode_native_callbacks: RetiredDecodeCallbacks = RetiredDecodeCallbacks {
    sized_error: reovim_json_sized_error,
    conversion_error: reovim_json_conversion_error,
};
