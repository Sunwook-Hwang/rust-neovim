//! Window-relative virtual columns use the existing Rust position converter.
use super::*;
#[repr(C)]
pub struct Host {
    evaluator: *const EvaluatorHost,
    position: *const position::PositionHost,
    window: *const *mut u8,
    buffer_number_offset: usize,
}
/// # Safety
/// Host offsets, window lookup and persistent position storage match Native layouts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viewport_virtcol(
    host: *const Host,
    args: *const Value,
    result: *mut Value,
) {
    unsafe {
        let h = &*host;
        let p = &*h.position;
        let v = (*(*h.evaluator).expression).value;
        let mut first: i32 = 0;
        let mut last: i32 = 0;
        let mut window = *h.window;
        'position: {
            if (*args.add(1)).kind != UNKNOWN && (*args.add(2)).kind != UNKNOWN {
                let mut tab = ptr::null_mut();
                window = funcs_retired::native::win_id2wp_tp(
                    crate::value::reovim_tv_get_number_chk(v, args.add(2), ptr::null_mut()) as i32,
                    &mut tab,
                );
                if window.is_null() || tab.is_null() {
                    break 'position;
                }
                funcs_retired::native::check_cursor(window);
            }
            let buffer = *window.add(p.offsets[0]).cast::<*mut u8>();
            let mut number = *buffer.add(h.buffer_number_offset).cast::<i32>();
            let pos =
                position::reovim_var2fpos(h.position, args, false, &mut number, false, window);
            if !pos.is_null()
                && (*pos).line <= *buffer.add(p.offsets[4]).cast::<i32>()
                && number == *buffer.add(h.buffer_number_offset).cast::<i32>()
            {
                if (*pos).column < 0 {
                    (*pos).column = 0;
                } else {
                    let len =
                        crate::storage::memline::native::ml_get_buf_len(buffer.cast(), (*pos).line);
                    if (*pos).column > len {
                        (*pos).column = len;
                    }
                }
                funcs_retired::native::getvvcol(
                    window,
                    pos.cast(),
                    &mut first,
                    ptr::null_mut(),
                    &mut last,
                );
                first = first.wrapping_add(1);
                last = last.wrapping_add(1);
            }
        }
        if (*args.add(1)).kind != UNKNOWN
            && crate::value::reovim_tv_get_number_chk(v, args.add(1), ptr::null_mut()) != 0
        {
            crate::value::reovim_tv_list_alloc_ret(v, result, 2);
            crate::value::reovim_tv_list_append_number(v, (*result).data.list, i64::from(first));
            crate::value::reovim_tv_list_append_number(v, (*result).data.list, i64::from(last));
        } else {
            (*result).data.number = i64::from(last);
        }
    }
}
/// # Safety
/// Native string conversion retains its shared buffer until highlight lookup returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viewport_highlight_id(
    _host: *const Host,
    args: *const Value,
    result: *mut Value,
) {
    unsafe {
        (*result).data.number = i64::from(funcs_retired::native::syn_name2id(
            funcs_retired::native::tv_get_string(args),
        ));
    }
}
/// # Safety
/// Native string conversion retains its shared buffer until highlight lookup returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viewport_highlight_exists(
    _host: *const Host,
    args: *const Value,
    result: *mut Value,
) {
    unsafe {
        (*result).data.number = i64::from(funcs_retired::native::highlight_exists(
            funcs_retired::native::tv_get_string(args),
        ));
    }
}

crate::foundations::layout!(
    reovim_final_layout_20,
    Host {
        evaluator,
        position,
        window,
        buffer_number_offset
    }
);

#[path = "viewport_builtins_funcs_retired.rs"]
pub(crate) mod viewport_builtins_funcs_retired;
