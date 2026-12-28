//! Dialog and library builtin argument control leaves platform calls at the host boundary.
use super::*;

pub fn reovim_f_confirm(args: &mut [Value], ret: &mut Value) {
    let mut msgbuf = [0u8; 65];
    let mut buttonbuf = [0u8; 65];
    let mut typebuf = [0u8; 65];
    let mut default = 1;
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
            if let Some(arg3) = args.get(3)
                && safe_tv::get_string_buf(arg3, &mut typebuf).is_none()
            {
                // The type picks an icon in a GUI; the message grid has none.
                error = true;
            }
        }
    }
    if btn_cstr.is_none_or(|b| b.to_bytes().is_empty()) {
        btn_cstr = Some(c"&Ok");
    }
    if !error {
        let choice = services_funcs_retired::service_dialog(msg_cstr, btn_cstr, default);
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
    let library = args[0].as_text();
    let function = args[1].as_text();
    let string = (args[2].kind == crate::value::STRING)
        .then(|| args[2].as_text())
        .flatten();
    let input = libcall_int_arg(&args[2]);
    let want_string = matches!(output_kind, LibcallOutput::String);
    let Some(result) =
        funcs_retired::native::os_libcall(library, function, string, input, want_string)
    else {
        safe_tv::emit_string_error(
            c"E364: Library call failed for \"%s()\"",
            &safe_tv::get_string(&args[1]),
        );
        return;
    };
    match result {
        crate::os_libcall::LibcallValue::Number(number) => ret_mut.set_number(i64::from(number)),
        crate::os_libcall::LibcallValue::String(out_str) => {
            ret_mut.set_owned_string(reovim_base::heap_text::HeapText::raw_or_null(out_str));
        }
    }
}

pub fn reovim_f_libcall(args: &mut [Value], ret: &mut Value) {
    libcall_common(args, ret, LibcallOutput::String);
}

pub fn reovim_f_libcallnr(args: &mut [Value], ret: &mut Value) {
    libcall_common(args, ret, LibcallOutput::Number);
}

#[path = "services_funcs_retired.rs"]
pub(crate) mod services_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{Value, libcall_int_arg};
    use crate::value::ScalarSnapshot;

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
