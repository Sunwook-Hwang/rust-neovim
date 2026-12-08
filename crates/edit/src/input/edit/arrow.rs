//! Insert arrow boundaries retain undo/redo ordering and re-read Native state after services.
use super::*;
use crate::input::buffer as input_buffer;
/// Every former `ArrowHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&ArrowHost` pointers.
/// `offsetof(buf_T,b_ml.ml_line_count)`.
pub(crate) const LINE_COUNT_OFFSET: usize = 8;
pub(crate) use crate::fold::reovim_fold_open_cursor as open_fold;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_winline as redraw_line;

pub(crate) fn current_line() -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `curwin->w_cursor.lnum` is valid for `ml_get`.
    unsafe { crate::storage::memline::reovim_ml_get((*cursor()).line) }
}
macro_rules! controller {
    (safe $name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        pub fn $name($($arg:$typ),*)->$ret{
            // SAFETY: Single-threaded editor runtime; insert/undo globals and current buffer/window are live.
            unsafe{$body}
        }
    };
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        /// # Safety
        /// Insert/undo globals and current buffer/window services obey the Native controller contract.
        pub unsafe fn $name($($arg:$typ),*)->$ret{
            // SAFETY: Caller upholds the enclosing unsafe fn and Native insert controller contract.
            unsafe{$body}
        }
    };
}
controller!(safe reovim_check_spell_redraw,()->(),_h,{
 if *crate::startup::globals_retired::spell_redraw_lnum.get().cast::<i32>()!=0{let line= *crate::startup::globals_retired::spell_redraw_lnum.get().cast::<i32>();*crate::startup::globals_retired::spell_redraw_lnum.get().cast::<i32>()=0;redraw_line(*crate::input::buffer::buffer_hf::current_window(),line);}
});
controller!(reovim_start_arrow_common,(end:*mut Position,end_change:bool)->(),h,{
 if !reovim_base::editor_globals::arrow_used()&&end_change{input_buffer::reovim_AppendToRedobuff(c"\x1b".as_ptr().cast());super::lifecycle::reovim_stop_insert(end,0,0);reovim_base::editor_globals::set_arrow_used(true);}
 reovim_check_spell_redraw();
});
controller!(reovim_start_arrow,(end:*mut Position)->(),h,{reovim_start_arrow_common(end,true);});
controller!(reovim_start_arrow_with_change,(end:*mut Position,end_change:bool)->(),h,{
 reovim_start_arrow_common(end,end_change);if !end_change{input_buffer::reovim_AppendCharToRedobuff(7);input_buffer::reovim_AppendCharToRedobuff(85);}
});
controller!(safe reovim_stop_arrow, () -> i32, h, {
    if reovim_base::editor_globals::arrow_used() {
        *(crate::startup::globals_retired::Insstart.get().cast::<crate::value::mbyte::Position>()) =
            *cursor();
        let need_undo = super::with_edit_state(|s| s.ins_need_undo);
        if (*(crate::startup::globals_retired::Insstart.get().cast::<crate::value::mbyte::Position>())).col
            > (*crate::startup::globals_retired::Insstart_orig.get().cast_const().cast::<crate::value::mbyte::Position>()).col
            && !need_undo
        {
            super::with_edit_state(|s| s.update_insstart_orig = false);
        }
        let width = crate::input::edit::retired::reovim_insert_line_width(current_line());
        super::with_edit_state(|s| s.insstart_textlen = width);
        if crate::storage::undo::reovim_undo_save_cursor() == 1 {
            reovim_base::editor_globals::set_arrow_used(false);
            super::with_edit_state(|s| s.ins_need_undo = false);
        }
        reovim_base::editor_globals::set_ai_col(0);
        if *crate::input::state::state_hf::mode() & 0x200 != 0 {
            reovim_base::editor_globals::set_orig_line_count(
                *buffer().add(LINE_COUNT_OFFSET).cast::<i32>(),
            );
            reovim_base::editor_globals::set_vr_lines_changed(1);
        }
        input_buffer::reovim_ResetRedobuff();
        input_buffer::reovim_AppendToRedobuff(c"1i".as_ptr().cast());
        super::with_edit_state(|s| s.new_insert_skip = 2);
    } else if super::with_edit_state(|s| s.ins_need_undo)
        && crate::storage::undo::reovim_undo_save_cursor() == 1
    {
        super::with_edit_state(|s| s.ins_need_undo = false);
    }
    open_fold();
    i32::from(!(reovim_base::editor_globals::arrow_used() || super::with_edit_state(|s| s.ins_need_undo)))
});
controller!(safe reovim_echeck_abbr,(character:i32)->bool,h,{
 if *crate::startup::globals_retired::p_paste.get().cast_const().cast::<i32>()!=0||reovim_base::editor_globals::no_abbr()||reovim_base::editor_globals::arrow_used(){return false;}
let position=cursor();super::super::mapping::reovim_check_abbr(character,current_line(),(*position).col,if (*position).line==(*(crate::startup::globals_retired::Insstart.get().cast::<crate::value::mbyte::Position>())).line{(*(crate::startup::globals_retired::Insstart.get().cast::<crate::value::mbyte::Position>())).col}else{0})
});
