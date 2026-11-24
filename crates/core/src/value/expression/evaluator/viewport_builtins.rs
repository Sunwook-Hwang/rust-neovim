//! Window-relative virtual columns use the existing Rust position converter.
use super::*;
#[repr(C)]
pub struct Host {
    evaluator: *const EvaluatorHost,
    position: *const position::PositionHost,
    window: *const *mut u8,
    buffer_number_offset: usize,
    find_window: unsafe extern "C" fn(i32, *mut *mut u8) -> *mut u8,
    check_cursor: unsafe extern "C" fn(*mut u8),
    columns: unsafe extern "C" fn(*mut u8, *mut Position, *mut i32, *mut i32, *mut i32),
    highlight_id: unsafe extern "C" fn(*const u8) -> i32,
    highlight_exists: unsafe extern "C" fn(*const u8) -> i32,
    string: unsafe extern "C" fn(*const Value) -> *const u8,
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
                window = (h.find_window)(
                    crate::value::reovim_tv_get_number_chk(v, args.add(2), ptr::null_mut()) as i32,
                    &mut tab,
                );
                if window.is_null() || tab.is_null() {
                    break 'position;
                }
                (h.check_cursor)(window);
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
                (h.columns)(window, pos, &mut first, ptr::null_mut(), &mut last);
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
    host: *const Host,
    args: *const Value,
    result: *mut Value,
) {
    unsafe {
        let h = &*host;
        (*result).data.number = i64::from((h.highlight_id)((h.string)(args)));
    }
}
/// # Safety
/// Native string conversion retains its shared buffer until highlight lookup returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_viewport_highlight_exists(
    host: *const Host,
    args: *const Value,
    result: *mut Value,
) {
    unsafe {
        let h = &*host;
        (*result).data.number = i64::from((h.highlight_exists)((h.string)(args)));
    }
}

crate::foundations::layout!(
    reovim_final_layout_20,
    Host {
        evaluator,
        position,
        window,
        buffer_number_offset,
        find_window,
        check_cursor,
        columns,
        highlight_id,
        highlight_exists,
        string
    }
);

#[path = "viewport_builtins_funcs_retired.rs"]
pub(crate) mod viewport_builtins_funcs_retired;
