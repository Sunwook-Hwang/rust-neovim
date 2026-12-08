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

pub(crate) fn reovim_f_confirm(args: &mut [Value], ret: &mut Value) {
    let mut msgbuf = [0u8; 65];
    let mut buttonbuf = [0u8; 65];
    let mut typebuf = [0u8; 65];
    let mut default = 1;
    let mut kind = DIALOG_GENERIC;
    let mut error = false;

    let msg_cstr = safe_tv::get_string_buf(&args[0], &mut msgbuf);
    if msg_cstr.is_none() {
        error = true;
    }
    let mut btn_cstr = None;
    if let Some(arg1) = args.get(1) {
        btn_cstr = safe_tv::get_string_buf(arg1, &mut buttonbuf);
        if btn_cstr.is_none() {
            error = true;
        }
        if let Some(arg2) = args.get(2) {
            let (val, err) = safe_tv::get_number_checked(arg2);
            default = val as i32;
            if err {
                error = true;
            }
            if let Some(arg3) = args.get(3) {
                if let Some(type_str) = safe_tv::get_string_buf(arg3, &mut typebuf) {
                    kind =
                        parse_dialog_kind(type_str.to_bytes().first().copied().unwrap_or(0), kind);
                } else {
                    error = true;
                }
            }
        }
    }
    if btn_cstr.is_none_or(|b| b.to_bytes().is_empty()) {
        btn_cstr = Some(c"&Ok");
    }
    if !error {
        let choice = services_funcs_retired::service_dialog(kind, msg_cstr, btn_cstr, default);
        ValueMut::from_value(ret).set_number(i64::from(choice));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LibcallOutput {
    String,
    Number,
}

#[inline]
fn libcall_int_arg(arg: &Value) -> i32 {
    match arg.scalar_snapshot() {
        Some(crate::value::ScalarSnapshot::Number(n)) => n as i32,
        Some(crate::value::ScalarSnapshot::Bool(b)) => b,
        _ => 0,
    }
}

fn libcall_common(args: &[Value], ret: &mut Value, output_kind: LibcallOutput) {
    let mut ret_mut = ValueMut::from_value(ret);
    match output_kind {
        LibcallOutput::Number => ret_mut.set_number(0),
        LibcallOutput::String => ret_mut.set_empty_string(),
    }
    if safe_tv::is_secure() {
        return;
    }
    let arg0 = TypvalRef::from_ref(&args[0]);
    let arg1 = TypvalRef::from_ref(&args[1]);
    if arg0.kind() != reovim_features::safe_facade::TypvalKind::String
        || arg1.kind() != reovim_features::safe_facade::TypvalKind::String
    {
        return;
    }
    let library = arg0.as_str_ptr().unwrap_or(ptr::null());
    let function = arg1.as_str_ptr().unwrap_or(ptr::null());
    let string = TypvalRef::from_ref(&args[2])
        .as_str_ptr()
        .unwrap_or(ptr::null());
    let input = libcall_int_arg(&args[2]);
    let mut out_str: *mut u8 = ptr::null_mut();
    let output = match output_kind {
        LibcallOutput::String => &raw mut out_str,
        LibcallOutput::Number => ptr::null_mut(),
    };
    let mut number = 0;
    // SAFETY: `library`, `function`, and `string` are null or NUL-terminated C string pointers
    // borrowed from `args`, and `output` is either null or points to `out_str`.
    let ok = unsafe {
        funcs_retired::native::os_libcall(library, function, string, input, output, &mut number)
    };
    if !ok {
        safe_tv::emit_string_error(
            c"E364: Library call failed for \"%s()\"",
            safe_tv::get_string(&args[1]),
        );
        return;
    }
    match output_kind {
        LibcallOutput::Number => ret_mut.set_number(i64::from(number)),
        LibcallOutput::String => ret_mut.set_owned_string(out_str),
    }
}

pub(crate) fn reovim_f_libcall(args: &mut [Value], ret: &mut Value) {
    libcall_common(args, ret, LibcallOutput::String);
}

pub(crate) fn reovim_f_libcallnr(args: &mut [Value], ret: &mut Value) {
    libcall_common(args, ret, LibcallOutput::Number);
}

#[path = "services_funcs_retired.rs"]
pub(crate) mod services_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{
        DIALOG_ERROR, DIALOG_GENERIC, DIALOG_INFO, DIALOG_QUESTION, DIALOG_WARNING, Value,
        libcall_int_arg, parse_dialog_kind,
    };
    use crate::value::ScalarSnapshot;

    #[test]
    fn parse_dialog_kind_handles_case_and_fallback() {
        assert_eq!(parse_dialog_kind(b'e', DIALOG_GENERIC), DIALOG_ERROR);
        assert_eq!(parse_dialog_kind(b'Q', DIALOG_GENERIC), DIALOG_QUESTION);
        assert_eq!(parse_dialog_kind(b'i', DIALOG_GENERIC), DIALOG_INFO);
        assert_eq!(parse_dialog_kind(b'W', DIALOG_GENERIC), DIALOG_WARNING);
        assert_eq!(parse_dialog_kind(b'g', DIALOG_ERROR), DIALOG_GENERIC);
        assert_eq!(parse_dialog_kind(b'x', DIALOG_INFO), DIALOG_INFO);
    }

    #[test]
    fn libcall_int_arg_extracts_number_and_bool_scalars() {
        let num = Value::from_scalar(ScalarSnapshot::Number(42), 0);
        let bool_true = Value::from_scalar(ScalarSnapshot::Bool(1), 0);
        let flt = Value::from_scalar(ScalarSnapshot::Float(3.5), 0);
        assert_eq!(libcall_int_arg(&num), 42);
        assert_eq!(libcall_int_arg(&bool_true), 1);
        assert_eq!(libcall_int_arg(&flt), 0);
    }
}
