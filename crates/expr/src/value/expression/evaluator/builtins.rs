//! Builtin entrypoints call their migrated value algorithms directly.
use super::*;

pub(crate) fn reovim_f_copy(args: &mut [Value], ret: &mut Value) {
    safe_tv::deep_copy_into(&mut args[0], ret, false, false);
}

pub(crate) fn reovim_f_flatten(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    flatten_common(&frame.expression, args, ret, false);
}

pub(crate) fn reovim_f_flattennew(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    flatten_common(&frame.expression, args, ret, true);
}

pub(crate) fn reovim_f_funcref(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    common_function(&frame, args, ret, true);
}

pub(crate) fn reovim_f_function(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    common_function(&frame, args, ret, false);
}

pub(crate) fn reovim_f_max(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    max_min(&frame.expression, &args[0], ret, true);
}

pub(crate) fn reovim_f_min(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    max_min(&frame.expression, &args[0], ret, false);
}

pub(crate) fn reovim_f_json_encode(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args[0]` is a valid `Value` reference on the editor main thread.
    let encoded = unsafe { parser::reovim_encode_tv2json(&mut args[0], ptr::null_mut()) };
    ValueMut::from_value(ret).set_owned_string(encoded);
}

pub(crate) fn reovim_f_match(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    find_some_match(&frame, args, ret, 0);
}

pub(crate) fn reovim_f_matchend(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    find_some_match(&frame, args, ret, 1);
}

pub(crate) fn reovim_f_matchlist(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    find_some_match(&frame, args, ret, 2);
}

pub(crate) fn reovim_f_matchstr(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    find_some_match(&frame, args, ret, 3);
}

pub(crate) fn reovim_f_matchstrpos(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    find_some_match(&frame, args, ret, 4);
}

pub(crate) fn reovim_f_id(args: &mut [Value], ret: &mut Value) {
    let format = c"%p".as_ptr().cast();
    let mut buf = Vec::new();
    // SAFETY: `args[0]` is a valid `Value` on the editor main thread; `buf` is sized to `len + 1`.
    let written = unsafe {
        let len = crate::format::output::vsnprintf_values(
            ptr::null_mut(),
            0,
            format,
            &mut args[0],
            crate::format::output::UnusedArgs::Ignore,
        );
        let buf_len = usize::try_from(len).unwrap_or(0);
        buf.resize(buf_len + 1, 0);
        crate::format::output::vsnprintf_values(
            buf.as_mut_ptr(),
            buf.len(),
            format,
            &mut args[0],
            crate::format::output::UnusedArgs::Ignore,
        );
        buf_len
    };
    ValueMut::from_value(ret).set_bytes(&buf[..written]);
}
