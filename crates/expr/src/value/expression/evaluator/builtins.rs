//! Builtin entrypoints call their migrated value algorithms directly.
use super::*;

pub fn reovim_f_copy(args: &mut [Value], ret: &mut Value) {
    safe_tv::deep_copy_into(&mut args[0], ret, false, false);
}

pub fn reovim_f_flatten(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    flatten_common(&frame.expression, args, ret, false);
}

pub fn reovim_f_flattennew(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    flatten_common(&frame.expression, args, ret, true);
}

pub fn reovim_f_funcref(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    common_function(&frame, args, ret, true);
}

pub fn reovim_f_function(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    common_function(&frame, args, ret, false);
}

pub fn reovim_f_max(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    max_min(&frame.expression, &args[0], ret, true);
}

pub fn reovim_f_min(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    max_min(&frame.expression, &args[0], ret, false);
}

pub fn reovim_f_json_encode(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args[0]` is a valid `Value` reference on the editor main thread.
    let encoded = unsafe { parser::reovim_encode_tv2json(&mut args[0], ptr::null_mut()) };
    ValueMut::from_value(ret).set_owned_string(encoded);
}

pub fn reovim_f_match(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    find_some_match(&frame, args, ret, 0);
}

pub fn reovim_f_matchend(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    find_some_match(&frame, args, ret, 1);
}

pub fn reovim_f_matchlist(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    find_some_match(&frame, args, ret, 2);
}

pub fn reovim_f_matchstr(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    find_some_match(&frame, args, ret, 3);
}

pub fn reovim_f_matchstrpos(args: &mut [Value], ret: &mut Value) {
    let frame = EvaluatorFrame::new();
    find_some_match(&frame, args, ret, 4);
}
