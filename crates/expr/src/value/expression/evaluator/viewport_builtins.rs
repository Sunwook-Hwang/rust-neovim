//! Window-relative virtual columns use the existing Rust position converter.
#[allow(unused_imports)]
use self::viewport_builtins_funcs_retired::*;
use super::*;
use reovim_state::typed_refs::LiveWindow;

/// Pure Safe Rust column clamp for `virtcol()` line bounds.
#[inline]
pub(crate) fn clamp_column(col: i32, line_len: i32) -> i32 {
    if col < 0 { 0 } else { col.min(line_len) }
}

pub(crate) fn reovim_viewport_virtcol(args: &mut [Value], result: &mut Value) {
    let mut first: i32 = 0;
    let mut last: i32 = 0;
    let win_id = args.get(2).map(|arg2| safe_tv::get_number(arg2) as i32);
    let return_list = args
        .get(1)
        .is_some_and(|arg1| safe_tv::get_number(arg1) != 0);

    // SAFETY: `win_id2wp_tp`, `check_cursor`, `reovim_var2fpos`, `ml_get_buf_len`, and `getvvcol`
    // operate on live main-thread `win_T` / `buf_T` / `Position` values.
    unsafe {
        let window = match win_id {
            Some(id) => {
                let mut tab = ptr::null_mut();
                let wp = funcs_retired::native::win_id2wp_tp(id, &mut tab);
                if wp.is_null() || tab.is_null() {
                    None
                } else {
                    funcs_retired::native::check_cursor(wp.cast());
                    LiveWindow::from_raw(wp.cast())
                }
            }
            None => crate::value::window::host::curwin_live(),
        };
        if let Some(window) = window
            && let Some(buf_ref) = window.buffer()
        {
            let mut number = buf_ref.number();
            let pos = position::reovim_var2fpos(
                &args[0],
                false,
                &mut number,
                false,
                window.as_ptr().cast(),
            );
            if !pos.is_null() && (*pos).line <= buf_ref.line_count() && number == buf_ref.number() {
                let len = if (*pos).column < 0 {
                    0
                } else {
                    crate::storage::memline::native::ml_get_buf_len(buf_ref.as_ptr(), (*pos).line)
                };
                (*pos).column = clamp_column((*pos).column, len);
                funcs_retired::native::getvvcol(
                    window.as_ptr().cast(),
                    pos.cast(),
                    &mut first,
                    ptr::null_mut(),
                    &mut last,
                );
                first = first.wrapping_add(1);
                last = last.wrapping_add(1);
            }
        }
    }

    if return_list {
        let mut list = safe_tv::ListOut::alloc_ret(result, 2);
        list.push_number(i64::from(first));
        list.push_number(i64::from(last));
    } else {
        ValueMut::from_value(result).set_number(i64::from(last));
    }
}

pub(crate) fn reovim_viewport_highlight_id(args: &mut [Value], result: &mut Value) {
    let name = safe_tv::get_string(&args[0]);
    // SAFETY: `name` is a valid NUL-terminated CStr on the editor main thread.
    let id = unsafe { funcs_retired::native::syn_name2id(name.as_ptr().cast()) };
    ValueMut::from_value(result).set_number(i64::from(id));
}

pub(crate) fn reovim_viewport_highlight_exists(args: &mut [Value], result: &mut Value) {
    let name = safe_tv::get_string(&args[0]);
    // SAFETY: `name` is a valid NUL-terminated CStr on the editor main thread.
    let exists = unsafe { funcs_retired::native::highlight_exists(name.as_ptr().cast()) };
    ValueMut::from_value(result).set_number(i64::from(exists));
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
