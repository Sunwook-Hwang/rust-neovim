//! Dialog and library builtin argument control leaves platform calls at the host boundary.
use super::*;

const DIALOG_GENERIC: i32 = 0;
const DIALOG_ERROR: i32 = 1;
const DIALOG_WARNING: i32 = 2;
const DIALOG_INFO: i32 = 3;
const DIALOG_QUESTION: i32 = 4;

/// Pure Safe Rust parser for `confirm()` dialog type prefix byte (`E`, `Q`, `I`, `W`, `G`).
#[inline]
pub(crate) const fn parse_dialog_kind(first_byte: u8, fallback: i32) -> i32 {
    match first_byte.to_ascii_uppercase() {
        b'E' => DIALOG_ERROR,
        b'Q' => DIALOG_QUESTION,
        b'I' => DIALOG_INFO,
        b'W' => DIALOG_WARNING,
        b'G' => DIALOG_GENERIC,
        _ => fallback,
    }
}

pub(crate) unsafe fn reovim_f_confirm(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value on the main thread.
    unsafe {
        let mut msgbuf = [0u8; 65];
        let mut buttonbuf = [0u8; 65];
        let mut typebuf = [0u8; 65];
        let mut buttons = ptr::null();
        let mut default = 1;
        let mut kind = DIALOG_GENERIC;
        let mut error = false;
        let message = crate::value::reovim_tv_get_string_buf_chk(args, msgbuf.as_mut_ptr());
        if message.is_null() {
            error = true;
        }
        if (*args.add(1)).kind != UNKNOWN {
            buttons =
                crate::value::reovim_tv_get_string_buf_chk(args.add(1), buttonbuf.as_mut_ptr());
            if buttons.is_null() {
                error = true;
            }
            if (*args.add(2)).kind != UNKNOWN {
                default = crate::value::reovim_tv_get_number_chk(args.add(2), &mut error) as i32;
                if (*args.add(3)).kind != UNKNOWN {
                    let type_string = crate::value::reovim_tv_get_string_buf_chk(
                        args.add(3),
                        typebuf.as_mut_ptr(),
                    );
                    if type_string.is_null() {
                        error = true;
                    } else {
                        kind = parse_dialog_kind(*type_string, kind);
                    }
                }
            }
        }
        if buttons.is_null() || *buttons == 0 {
            buttons = crate::value::typval_retired::reovim_value_translate(c"&Ok".as_ptr().cast());
        }
        if !error {
            let msg_cstr = (!message.is_null()).then(|| core::ffi::CStr::from_ptr(message.cast()));
            let btn_cstr = (!buttons.is_null()).then(|| core::ffi::CStr::from_ptr(buttons.cast()));
            (*ret).data.number = i64::from(services_funcs_retired::service_dialog(
                kind, msg_cstr, btn_cstr, default,
            ));
        }
    }
}

fn libcall_common(args: &[Value; 3], ret: &mut Value, output_kind: i32) {
    ret.kind = output_kind;
    if output_kind != NUMBER {
        ret.data.string = ptr::null_mut();
    }
    // SAFETY: `args` and `ret` are valid Values on the editor main thread.
    unsafe {
        if crate::value::expression::evaluator::eval_host::secure() {
            return;
        }
        if args[0].kind != STRING || args[1].kind != STRING {
            return;
        }
        let library = args[0].data.string;
        let function = args[1].data.string;
        let string = if args[2].kind == STRING {
            args[2].data.string
        } else {
            ptr::null_mut()
        };
        let input = args[2].data.number as i32;
        let output = if output_kind == STRING {
            ptr::addr_of_mut!(ret.data.string)
        } else {
            ptr::null_mut()
        };
        let mut number = 0;
        if !funcs_retired::native::os_libcall(library, function, string, input, output, &mut number)
        {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E364: Library call failed for \"%s()\"".as_ptr().cast(),
                function,
            );
            return;
        }
        if output_kind == NUMBER {
            ret.data.number = i64::from(number);
        }
    }
}

pub(crate) unsafe fn reovim_f_libcall(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid 3-slot `args` array and mutable `ret` Value.
    unsafe { libcall_common(&*args.cast::<[Value; 3]>(), &mut *ret, STRING) }
}

pub(crate) unsafe fn reovim_f_libcallnr(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid 3-slot `args` array and mutable `ret` Value.
    unsafe { libcall_common(&*args.cast::<[Value; 3]>(), &mut *ret, NUMBER) }
}

#[path = "services_funcs_retired.rs"]
pub(crate) mod services_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{
        DIALOG_ERROR, DIALOG_GENERIC, DIALOG_INFO, DIALOG_QUESTION, DIALOG_WARNING,
        parse_dialog_kind,
    };

    #[test]
    fn parse_dialog_kind_handles_case_and_fallback() {
        assert_eq!(parse_dialog_kind(b'e', DIALOG_GENERIC), DIALOG_ERROR);
        assert_eq!(parse_dialog_kind(b'Q', DIALOG_GENERIC), DIALOG_QUESTION);
        assert_eq!(parse_dialog_kind(b'i', DIALOG_GENERIC), DIALOG_INFO);
        assert_eq!(parse_dialog_kind(b'W', DIALOG_GENERIC), DIALOG_WARNING);
        assert_eq!(parse_dialog_kind(b'g', DIALOG_ERROR), DIALOG_GENERIC);
        assert_eq!(parse_dialog_kind(b'x', DIALOG_INFO), DIALOG_INFO);
    }
}
