//! Window-relative virtual columns use the existing Rust position converter.
#[allow(unused_imports)]
use self::viewport_builtins_funcs_retired::*;
use super::*;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow};

/// Pure Safe Rust column clamp for `virtcol()` line bounds.
#[inline]
pub(crate) fn clamp_column(col: i32, line_len: i32) -> i32 {
    if col < 0 { 0 } else { col.min(line_len) }
}

/// Pure Safe Rust window lookup by window handle ID across all tabpages.
fn find_window_by_id<'a>(id: i32) -> Option<LiveWindow<'a>> {
    let current_tab = crate::value::window::host::curtab_live();
    core::iter::successors(crate::value::window::host::firsttab_live(), |tab| tab.next())
        .flat_map(|tab| {
            let first = if current_tab == Some(tab) {
                crate::value::window::host::firstwin_live()
            } else {
                tab.first_win()
            };
            core::iter::successors(first, |win| win.next())
        })
        .find(|win| win.handle() == id)
}

#[inline]
fn resolve_virtcol_bounds(
    pos_arg: &Value,
    window: LiveWindow<'_>,
    buf_ref: LiveBuffer<'_>,
    check_win_cursor: bool,
) -> (i32, i32) {
    let mut first: i32 = 0;
    let mut last: i32 = 0;
    let mut number = buf_ref.number();
    let buf_line_count = buf_ref.line_count();
    let buf_number = buf_ref.number();

    // SAFETY: `window` and `buf_ref` are live editor handles on the main thread;
    // `reovim_var2fpos` returns null or a valid `Position` pointer, and `getvvcol`
    // writes into stack locals `first` and `last`.
    let computed = unsafe {
        if check_win_cursor {
            funcs_retired::native::check_cursor(window.as_ptr().cast());
        }
        let pos = position::reovim_var2fpos(
            pos_arg,
            false,
            &mut number,
            false,
            window.as_ptr().cast(),
        );
        if let Some(mut pos_val) = pos.as_ref().copied()
            && pos_val.line <= buf_line_count
            && number == buf_number
        {
            let len = if pos_val.column < 0 {
                0
            } else {
                crate::storage::memline::native::ml_get_buf_len(buf_ref.as_ptr(), pos_val.line)
            };
            pos_val.column = clamp_column(pos_val.column, len);
            funcs_retired::native::getvvcol(
                window.as_ptr().cast(),
                ptr::from_mut(&mut pos_val).cast(),
                &mut first,
                ptr::null_mut(),
                &mut last,
            );
            true
        } else {
            false
        }
    };

    if computed {
        (first.wrapping_add(1), last.wrapping_add(1))
    } else {
        (0, 0)
    }
}

pub(crate) fn reovim_viewport_virtcol(args: &mut [Value], result: &mut Value) {
    let win_id = args.get(2).map(|arg2| safe_tv::get_number(arg2) as i32);
    let return_list = args
        .get(1)
        .is_some_and(|arg1| safe_tv::get_number(arg1) != 0);

    let window = match win_id {
        Some(id) => find_window_by_id(id),
        None => crate::value::window::host::curwin_live(),
    };
    let (first, last) = window
        .and_then(|win| win.buffer().map(|buf_ref| (win, buf_ref)))
        .map_or((0, 0), |(win, buf_ref)| {
            resolve_virtcol_bounds(&args[0], win, buf_ref, win_id.is_some())
        });

    if return_list {
        let mut list = safe_tv::ListOut::alloc_ret(result, 2);
        list.push_number(i64::from(first));
        list.push_number(i64::from(last));
    } else {
        ValueMut::from_value(result).set_number(i64::from(last));
    }
}

fn lookup_highlight_id(arg: &Value) -> i32 {
    let name = safe_tv::get_string(arg);
    // SAFETY: `name` is a valid NUL-terminated CStr on the editor main thread.
    unsafe { funcs_retired::native::syn_name2id(name.as_ptr().cast()) }
}

pub(crate) fn reovim_viewport_highlight_id(args: &mut [Value], result: &mut Value) {
    ValueMut::from_value(result).set_number(i64::from(lookup_highlight_id(&args[0])));
}

pub(crate) fn reovim_viewport_highlight_exists(args: &mut [Value], result: &mut Value) {
    ValueMut::from_value(result).set_number(i64::from(lookup_highlight_id(&args[0]) > 0));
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
