//! Insert-mode temporary characters and dollar markers retain grid-owner primitives.
use super::cursor;
use core::{ffi::c_void, ptr};
/// Every former `InsertUiHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&InsertUiHost` pointers.
/// `schar_from_ascii(' ')`.
pub(crate) const SPACE: u32 = 32;
/// `HLF_8`.
pub(crate) const HIGHLIGHT_INDEX: i32 = 1;
/// `offsetof(buf_T,b_ml.ml_mfp)`.
pub(crate) const BUFFER_FILE: usize = 16;
/// `offsetof(win_T,w_buffer)`.
pub(crate) const WINDOW_BUFFER: usize = 8;
/// `offsetof(win_T,w_p_list)`.
pub(crate) const LIST: usize = 948;
/// `offsetof(win_T,w_p_rl)`.
pub(crate) const RIGHTLEFT: usize = 1008;
/// `offsetof(win_T,w_virtcol)`.
pub(crate) const VIRTUAL_COLUMN: usize = 596;
/// `offsetof(win_T,w_view_width)`.
pub(crate) const WIDTH: usize = 504;
/// `offsetof(win_T,w_wcol)`.
pub(crate) const COLUMN: usize = 604;
/// `offsetof(win_T,w_wrow)`.
pub(crate) const ROW: usize = 600;
/// `offsetof(win_T,w_grid)`.
pub(crate) const GRID: usize = 10304;
/// `offsetof(win_T,w_grid_alloc.chars)`.
pub(crate) const ALLOCATED_CHARACTERS: usize = 10328;
#[inline]
pub(crate) fn grid_start(window: reovim_state::typed_refs::WindowRef, row: i32) {
    // SAFETY: `window` is a valid `WindowRef` and `GRID` is the `w_grid` field offset.
    unsafe {
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start(
            window.as_ptr().cast::<u8>().add(GRID).cast(),
            row,
        )
    }
}
pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_flush as grid_flush;
pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_getchar as grid_character;
pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_put_schar as grid_put;
pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts as grid_text;

use crate::input::edit::motion::window;
macro_rules! ui {
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        pub fn $name($($arg:$typ),*)->$ret{
            // SAFETY: Single-threaded editor runtime; current window, saved insert display state, and grid services are live.
            unsafe{$body}
        }
    };
}
ui!(reovim_edit_putchar, (character: i32, highlight: bool) -> (), _h, {
    if (*window().add(ALLOCATED_CHARACTERS).cast::<*mut u32>()).is_null()
        && (*crate::startup::globals_retired::default_grid
            .get()
            .cast_const()
            .cast::<crate::value::abi_types::ScreenGrid>())
        .chars
        .is_null()
    {
        return;
    }
    update_top(window().cast());
    validate_cursor(window().cast());
    let attr = if highlight {
        *(*crate::startup::globals_retired::hl_attr_active
            .get()
            .cast_const()
            .cast::<*const i32>())
        .add(HIGHLIGHT_INDEX as usize)
    } else {
        0
    };
    let row = *window().add(ROW).cast::<i32>();
    super::with_edit_state(|s| s.put_char = super::PutCharState::None);
    grid_start(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()), row);
    let col;
    let mut next_state = super::PutCharState::None;
    if *window().add(RIGHTLEFT).cast::<i32>() != 0 {
        col = *window().add(WIDTH).cast::<i32>() - 1 - *window().add(COLUMN).cast::<i32>();
        if grid_character(col, ptr::null_mut()) == 0 {
            grid_put(col - 1, SPACE, attr);
            *window().add(COLUMN).cast::<i32>() -= 1;
            next_state = super::PutCharState::RightLeftDoubleWidth;
        }
    } else {
        col = *window().add(COLUMN).cast::<i32>();
        if grid_character(col + 1, ptr::null_mut()) == 0 {
            next_state = super::PutCharState::DoubleWidth;
        }
    }
    if matches!(next_state, super::PutCharState::None) {
        let mut saved_attr = 0;
        let schar = grid_character(col, &raw mut saved_attr);
        next_state = super::PutCharState::SavedCell {
            row,
            col,
            schar,
            attr: saved_attr,
        };
    }
    super::with_edit_state(|s| s.put_char = next_state);
    let mut bytes = [0u8; 7];
    let len = crate::unicode::reovim_utf_char2bytes(character, bytes.as_mut_ptr());
    grid_text(col, bytes.as_ptr(), len, attr);
    grid_flush();
});
ui!(reovim_edit_unputchar, () -> (), _h, {
    match super::with_edit_state(|s| s.put_char) {
        super::PutCharState::None => {}
        super::PutCharState::RightLeftDoubleWidth => {
            *window().add(COLUMN).cast::<i32>() += 1;
            crate::input::edit::arrow::redraw_line(window().cast(), (*cursor()).line);
        }
        super::PutCharState::DoubleWidth => {
            crate::input::edit::arrow::redraw_line(window().cast(), (*cursor()).line);
        }
        super::PutCharState::SavedCell {
            row,
            col,
            schar,
            attr,
        } => {
            grid_start(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()), row);
            grid_put(col, schar, attr);
            grid_flush();
        }
    }
});
ui!(reovim_display_dollar,(column:i32)->(),h,{
let column=column.max(0);
 if !crate::input::edit::text::redrawing(){return;}let saved=(*cursor()).col;(*cursor()).col=column;
 let line=super::arrow::current_line();(*cursor()).col-=crate::value::mbyte::reovim_utf_head_off(line,line.add(column as usize));
 columns(window().cast(),0);if *window().add(COLUMN).cast::<i32>()<*window().add(WIDTH).cast::<i32>(){reovim_edit_putchar(36,false);reovim_base::editor_globals::set_dollar_vcol(*window().add(VIRTUAL_COLUMN).cast::<i32>());}(*cursor()).col=saved;
});
ui!(reovim_undisplay_dollar,()->(),_h,{
 if reovim_base::editor_globals::dollar_vcol()<0{return;}reovim_base::editor_globals::set_dollar_vcol(-1);crate::input::edit::arrow::redraw_line(window().cast(),(*cursor()).line);
});
ui!(reovim_get_nolist_virtcol,()->i32,_h,{
let buf= *window().add(WINDOW_BUFFER).cast::<*mut u8>();
 if buf.is_null()||(*buf.add(BUFFER_FILE).cast::<*mut c_void>()).is_null()||(*cursor()).line>*buf.add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>(){return 0;}
 if *window().add(LIST).cast::<i32>()!=0{let mut p= *crate::startup::globals_retired::p_cpo.get().cast_const().cast::<*const u8>();let mut found=false;while *p!=0{if *p==b'L'{found=true;break;}p=p.add(1);}
 if !found{return crate::input::edit::movement::start_column(cursor());}}
 validate_virtual(window().cast());*window().add(VIRTUAL_COLUMN).cast::<i32>()
});

pub(crate) use crate::cursor::viewport::reovim_validate_cursor as validate_cursor;
pub(crate) use crate::cursor::viewport::reovim_validate_virtcol as validate_virtual;
pub(crate) use crate::cursor::viewport::scroll::reovim_curs_columns as columns;
pub(crate) use crate::cursor::viewport::scroll::reovim_update_topline as update_top;
