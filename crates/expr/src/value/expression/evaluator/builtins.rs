//! Builtin entrypoints call their migrated value algorithms directly.
use super::*;

pub(crate) unsafe fn reovim_f_copy(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        parser::var_item_copy(&frame, ptr::null(), args, ret, false, 0);
    }
}

pub(crate) unsafe fn reovim_f_flatten(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        flatten_common(&frame.expression, args, ret, false);
    }
}

pub(crate) unsafe fn reovim_f_flattennew(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        flatten_common(&frame.expression, args, ret, true);
    }
}

pub(crate) unsafe fn reovim_f_funcref(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        common_function(&frame, args, ret, true);
    }
}

pub(crate) unsafe fn reovim_f_function(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        common_function(&frame, args, ret, false);
    }
}

pub(crate) unsafe fn reovim_f_max(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        max_min(&frame.expression, args, ret, true);
    }
}

pub(crate) unsafe fn reovim_f_min(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        max_min(&frame.expression, args, ret, false);
    }
}

pub(crate) unsafe fn reovim_f_json_encode(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = parser::reovim_encode_tv2json(args, ptr::null_mut());
    }
}

pub(crate) unsafe fn reovim_f_match(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        find_some_match(&frame, args, ret, 0);
    }
}

pub(crate) unsafe fn reovim_f_matchend(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        find_some_match(&frame, args, ret, 1);
    }
}

pub(crate) unsafe fn reovim_f_matchlist(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        find_some_match(&frame, args, ret, 2);
    }
}

pub(crate) unsafe fn reovim_f_matchstr(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        find_some_match(&frame, args, ret, 3);
    }
}

pub(crate) unsafe fn reovim_f_matchstrpos(args: *mut Value, ret: *mut Value) {
    let frame = EvaluatorFrame::new();
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        find_some_match(&frame, args, ret, 4);
    }
}

pub(crate) unsafe fn reovim_f_id(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let format = c"%p".as_ptr().cast();
        let len = crate::format::output::reovim_vsnprintf_typval(
            ptr::null_mut(),
            0,
            format,
            ptr::null_mut(),
            args,
        );
        (*ret).kind = STRING;
        (*ret).data.string = crate::allocation::xmalloc(len as usize + 1).cast();
        crate::format::output::reovim_vsnprintf_typval(
            (*ret).data.string,
            len as usize + 1,
            format,
            ptr::null_mut(),
            args,
        );
    }
}
