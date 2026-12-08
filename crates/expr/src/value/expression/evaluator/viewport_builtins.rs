//! Window-relative virtual columns use the existing Rust position converter.
#[allow(unused_imports)]
use self::viewport_builtins_funcs_retired::*;
use super::*;
use reovim_state::typed_refs::{BufferRef, WindowRef, buf, win};
const WINDOW: *const *mut u8 = curwin.get().cast_const().cast();
/// Pure Safe Rust column clamp for `virtcol()` line bounds.
#[inline]
pub(crate) fn clamp_column(col: i32, line_len: i32) -> i32 {
    if col < 0 { 0 } else { col.min(line_len) }
}

pub(crate) fn reovim_viewport_virtcol(args: &mut [Value], result: &mut Value) {
    // SAFETY: `args` and `result` are valid references on the editor main thread.
    unsafe {
        let mut first: i32 = 0;
        let mut last: i32 = 0;
        let mut window = *WINDOW;
        'position: {
            if let Some(arg2) = args.get(2) {
                let mut tab = ptr::null_mut();
                window = funcs_retired::native::win_id2wp_tp(
                    crate::value::reovim_tv_get_number_chk(arg2, ptr::null_mut()) as i32,
                    &mut tab,
                );
                if window.is_null() || tab.is_null() {
                    break 'position;
                }
                funcs_retired::native::check_cursor(window.cast());
            }
            let buffer = WindowRef::from_raw_unchecked(window.cast()).read(win::BUFFER);
            let buf_ref = BufferRef::from_raw_unchecked(buffer);
            let mut number = buf_ref.read(buf::NUMBER);
            let pos = position::reovim_var2fpos(&args[0], false, &mut number, false, window);
            if !pos.is_null()
                && (*pos).line <= buf_ref.read(buf::LINES)
                && number == buf_ref.read(buf::NUMBER)
            {
                let len = if (*pos).column < 0 {
                    0
                } else {
                    crate::storage::memline::native::ml_get_buf_len(buffer.cast(), (*pos).line)
                };
                (*pos).column = clamp_column((*pos).column, len);
                funcs_retired::native::getvvcol(
                    window.cast(),
                    pos.cast(),
                    &mut first,
                    ptr::null_mut(),
                    &mut last,
                );
                first = first.wrapping_add(1);
                last = last.wrapping_add(1);
            }
        }
        if let Some(arg1) = args.get(1)
            && crate::value::reovim_tv_get_number_chk(arg1, ptr::null_mut()) != 0
        {
            crate::value::reovim_tv_list_alloc_ret(result, 2);
            crate::value::reovim_tv_list_append_number(result.data.list, i64::from(first));
            crate::value::reovim_tv_list_append_number(result.data.list, i64::from(last));
        } else {
            result.data.number = i64::from(last);
        }
    }
}

pub(crate) fn reovim_viewport_highlight_id(args: &mut [Value], result: &mut Value) {
    // SAFETY: `args[0]` is a valid `Value` on the editor main thread.
    unsafe {
        result.data.number = i64::from(funcs_retired::native::syn_name2id(
            funcs_retired::native::tv_get_string(&args[0]),
        ));
    }
}

pub(crate) fn reovim_viewport_highlight_exists(args: &mut [Value], result: &mut Value) {
    // SAFETY: `args[0]` is a valid `Value` on the editor main thread.
    unsafe {
        result.data.number = i64::from(funcs_retired::native::highlight_exists(
            funcs_retired::native::tv_get_string(&args[0]),
        ));
    }
}

#[path = "viewport_builtins_funcs_retired.rs"]
pub(crate) mod viewport_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::clamp_column;

    #[test]
    fn clamp_column_bounds_negative_and_overflow_indices() {
        assert_eq!(clamp_column(-5, 20), 0);
        assert_eq!(clamp_column(0, 20), 0);
        assert_eq!(clamp_column(7, 20), 7);
        assert_eq!(clamp_column(25, 20), 20);
    }
}
