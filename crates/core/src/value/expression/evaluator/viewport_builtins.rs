//! Window-relative virtual columns use the existing Rust position converter.
#[allow(unused_imports)]
use self::viewport_builtins_funcs_retired::*;
use super::*;
const POSITION: *const position::PositionHost = &raw const reovim_position_host;
const WINDOW: *const *mut u8 = (&raw const curwin).cast();
const BUFFER_NUMBER_OFFSET: usize = 0;
/// # Safety
/// Host offsets, window lookup and persistent position storage match Native layouts.
pub unsafe extern "C" fn reovim_viewport_virtcol(args: *const Value, result: *mut Value) {
    unsafe {
        let v = (&raw const crate::value::typval_retired::reovim_value_host);
        let mut first: i32 = 0;
        let mut last: i32 = 0;
        let mut window = *WINDOW;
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
            let buffer = *window.add(position::OFFSETS[0]).cast::<*mut u8>();
            let mut number = *buffer.add(BUFFER_NUMBER_OFFSET).cast::<i32>();
            let pos = position::reovim_var2fpos(POSITION, args, false, &mut number, false, window);
            if !pos.is_null()
                && (*pos).line <= *buffer.add(position::OFFSETS[4]).cast::<i32>()
                && number == *buffer.add(BUFFER_NUMBER_OFFSET).cast::<i32>()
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
pub unsafe extern "C" fn reovim_viewport_highlight_id(args: *const Value, result: *mut Value) {
    unsafe {
        (*result).data.number = i64::from(funcs_retired::native::syn_name2id(
            funcs_retired::native::tv_get_string(args),
        ));
    }
}
/// # Safety
/// Native string conversion retains its shared buffer until highlight lookup returns.
pub unsafe extern "C" fn reovim_viewport_highlight_exists(args: *const Value, result: *mut Value) {
    unsafe {
        (*result).data.number = i64::from(funcs_retired::native::highlight_exists(
            funcs_retired::native::tv_get_string(args),
        ));
    }
}

#[path = "viewport_builtins_funcs_retired.rs"]
pub(crate) mod viewport_builtins_funcs_retired;
