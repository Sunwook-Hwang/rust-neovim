//! Insert movements share Rust undo boundaries while retaining window motion services.
use super::{Position, arrow, buffer, cursor};
use core::ffi::c_void;
/// Every former `MovementHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&MovementHost` pointers.
/// `UPD_VALID`.
pub(crate) const REDRAW_VALID: i32 = 10;
/// `K_RIGHT`.
pub(crate) const RIGHT_KEY: i32 = -29291;
/// `K_LEFT`.
pub(crate) const LEFT_KEY: i32 = -27755;
/// `K_C_END`.
pub(crate) const CONTROL_END: i32 = -22781;
/// `K_C_HOME`.
pub(crate) const CONTROL_HOME: i32 = -22525;
/// `MAXCOL`.
pub(crate) const MAX_COLUMN: i32 = 2147483647;
/// `offsetof(win_T,w_topfill)`.
pub(crate) const TOP_FILL_OFFSET: usize = 372;
/// `offsetof(win_T,w_topline)`.
pub(crate) const TOP_LINE_OFFSET: usize = 364;
/// `offsetof(win_T,w_set_curswant)`.
pub(crate) const SET_WANT_OFFSET: usize = 152;
/// `offsetof(win_T,w_curswant)`.
pub(crate) const WANT_OFFSET: usize = 148;
/// `offsetof(tabpage_T,tp_next)`.
pub(crate) const NEXT_TAB_OFFSET: usize = 8;
/// `kOptBoFlagCursor`.
pub(crate) const BEEP_FLAGS: u32 = 4;
/// `kOptFdoFlagHor`.
pub(crate) const HORIZONTAL_FOLD: u32 = 4;
#[inline]
pub(crate) unsafe fn back_word(count: i32, bigword: bool, stop: bool) -> i32 {
    unsafe { crate::value::textobject_retired::bck_word(count, bigword, stop) }
}
#[inline]
pub(crate) unsafe fn forward_word(count: i32, bigword: bool, eol: bool) -> i32 {
    unsafe { crate::value::textobject_retired::fwd_word(count, bigword, eol) }
}
#[inline]
pub(crate) unsafe fn tab(count: i32) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { crate::value::window::reovim_goto_tabpage(count) }
}

#[inline]
pub(crate) unsafe fn redraw(window: *mut c_void, kind: i32) {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(window, kind) }
}
#[inline]
pub(crate) unsafe fn beep(flags: u32) {
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(flags) }
}

unsafe fn window() -> *mut u8 {
    unsafe { *crate::input::buffer::buffer_hf::current_window() as *mut u8 }
}
unsafe fn wraps(byte: u8) -> bool {
    unsafe {
        let mut p = *crate::startup::globals_retired::p_ww
            .get()
            .cast_const()
            .cast::<*const u8>();
        while *p != 0 {
            if *p == byte {
                return true;
            }
            p = p.add(1);
        }
        false
    }
}
unsafe fn prepare() {
    unsafe {
        if *crate::startup::globals_retired::fdo_flags
            .get()
            .cast_const()
            .cast::<u32>()
            & HORIZONTAL_FOLD
            != 0
            && *crate::startup::globals_retired::KeyTyped
                .get()
                .cast_const()
                .cast::<bool>()
        {
            crate::input::edit::arrow::open_fold();
        }
        super::ui::reovim_undisplay_dollar();
    }
}
macro_rules! movement {
 ($name:ident,($($arg:ident:$typ:ty),*),$h:ident,$body:block)=>{
 /// # Safety
 /// Native insert state and motion services follow the original window movement contract.
 pub unsafe fn $name($($arg:$typ),*){unsafe{$body}}
 };
}
movement!(reovim_ins_left, (), _h, {
    let end_change = *crate::input::edit::retired::dont_sync_undo
        .get()
        .cast::<i32>()
        == 0;
    prepare();
    let mut saved = *cursor();
    if super::motion::reovim_oneleft() == 1 {
        arrow::reovim_start_arrow_with_change(&mut saved, end_change);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(LEFT_KEY);
        }
        if *crate::input::edit::retired::revins_scol
            .get()
            .cast_const()
            .cast::<i32>()
            != -1
            && (*cursor()).col
                >= *crate::input::edit::retired::revins_scol
                    .get()
                    .cast_const()
                    .cast::<i32>()
        {
            *crate::input::edit::retired::revins_legal
                .get()
                .cast::<i32>() += 1;
        }
        *crate::input::edit::retired::revins_chars
            .get()
            .cast::<i32>() += 1;
    } else if wraps(b'[') && (*cursor()).line > 1 {
        arrow::reovim_start_arrow(&mut saved);
        (*cursor()).line -= 1;
        crate::input::edit::lifecycle::advance(window().cast(), MAX_COLUMN);
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
    } else {
        beep(BEEP_FLAGS);
    }
    *crate::input::edit::retired::dont_sync_undo
        .get()
        .cast::<i32>() = 0;
});
movement!(reovim_ins_home,(character:i32),_h,{
prepare();let mut saved= *cursor();
 if character==CONTROL_HOME{(*cursor()).line=1;}(*cursor()).col=0;(*cursor()).extra=0;*window().add(WANT_OFFSET).cast::<i32>()=0;arrow::reovim_start_arrow(&mut saved);
});
movement!(reovim_ins_end,(character:i32),_h,{
prepare();let mut saved= *cursor();
 if character==CONTROL_END{(*cursor()).line= *buffer().add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>();}crate::input::edit::lifecycle::advance(window().cast(),MAX_COLUMN);*window().add(WANT_OFFSET).cast::<i32>()=MAX_COLUMN;arrow::reovim_start_arrow(&mut saved);
});
movement!(reovim_ins_s_left, (), _h, {
    let end_change = *crate::input::edit::retired::dont_sync_undo
        .get()
        .cast::<i32>()
        == 0;
    prepare();
    if (*cursor()).line > 1 || (*cursor()).col > 0 {
        arrow::reovim_start_arrow_with_change(cursor(), end_change);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(
                crate::input::edit::lifecycle::SELECTION_KEYS[6],
            );
        }
        back_word(1, false, false);
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
    } else {
        beep(BEEP_FLAGS);
    }
    *crate::input::edit::retired::dont_sync_undo
        .get()
        .cast::<i32>() = 0;
});
movement!(reovim_ins_right, (), _h, {
    let end_change = *crate::input::edit::retired::dont_sync_undo
        .get()
        .cast::<i32>()
        == 0;
    prepare();
    if crate::input::edit::lifecycle::cursor_character() != 0
        || super::lifecycle::virtual_active(window().cast())
    {
        arrow::reovim_start_arrow_with_change(cursor(), end_change);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(RIGHT_KEY);
        }
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
        if super::lifecycle::virtual_active(window().cast()) {
            super::motion::reovim_oneright();
        } else {
            (*cursor()).col += crate::grapheme::reovim_utfc_ptr2len(
                super::lifecycle::cursor_text(),
                crate::value::mbyte::retired::utf_composinglike,
            );
        }
        *crate::input::edit::retired::revins_legal
            .get()
            .cast::<i32>() += 1;
        if *crate::input::edit::retired::revins_chars
            .get()
            .cast::<i32>()
            != 0
        {
            *crate::input::edit::retired::revins_chars
                .get()
                .cast::<i32>() -= 1;
        }
    } else if wraps(b']')
        && (*cursor()).line
            < *buffer()
                .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                .cast::<i32>()
    {
        arrow::reovim_start_arrow(cursor());
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
        (*cursor()).line += 1;
        (*cursor()).col = 0;
    } else {
        beep(BEEP_FLAGS);
    }
    *crate::input::edit::retired::dont_sync_undo
        .get()
        .cast::<i32>() = 0;
});
movement!(reovim_ins_s_right, (), _h, {
    let end_change = *crate::input::edit::retired::dont_sync_undo
        .get()
        .cast::<i32>()
        == 0;
    prepare();
    if (*cursor()).line
        < *buffer()
            .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
            .cast::<i32>()
        || crate::input::edit::lifecycle::cursor_character() != 0
    {
        arrow::reovim_start_arrow_with_change(cursor(), end_change);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(
                crate::input::edit::lifecycle::SELECTION_KEYS[7],
            );
        }
        forward_word(1, false, false);
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
    } else {
        beep(BEEP_FLAGS);
    }
    *crate::input::edit::retired::dont_sync_undo
        .get()
        .cast::<i32>() = 0;
});
unsafe fn vertical(start_column: bool, up: bool) {
    unsafe {
        let top = *window().add(TOP_LINE_OFFSET).cast::<i32>();
        let fill = *window().add(TOP_FILL_OFFSET).cast::<i32>();
        super::ui::reovim_undisplay_dollar();
        let mut saved = *cursor();
        if (if up {
            super::motion::reovim_cursor_up
        } else {
            super::motion::reovim_cursor_down
        })(1, true)
            == 1
        {
            if start_column {
                crate::input::edit::lifecycle::advance(
                    window().cast(),
                    crate::input::edit::movement::start_column(
                        crate::startup::globals_retired::Insstart
                            .get()
                            .cast::<crate::value::mbyte::Position>(),
                    ),
                );
            }
            if top != *window().add(TOP_LINE_OFFSET).cast::<i32>()
                || fill != *window().add(TOP_FILL_OFFSET).cast::<i32>()
            {
                redraw(window().cast(), REDRAW_VALID);
            }
            arrow::reovim_start_arrow(&mut saved);
            *crate::input::edit::edit_hf::cindent() = true;
        } else {
            beep(BEEP_FLAGS);
        }
    }
}
movement!(reovim_ins_up,(start_column:bool), _h, {vertical(start_column,true);});
movement!(reovim_ins_down,(start_column:bool), _h, {vertical(start_column,false);});
unsafe fn page(up: bool) {
    unsafe {
        super::ui::reovim_undisplay_dollar();
        if *crate::input::buffer::buffer_hf::modifiers() & 4 != 0 {
            if !(*(*crate::startup::globals_retired::first_tabpage
                .get()
                .cast_const()
                .cast::<*mut core::ffi::c_void>())
            .cast::<u8>()
            .add(NEXT_TAB_OFFSET)
            .cast::<*mut c_void>())
            .is_null()
            {
                arrow::reovim_start_arrow(cursor());
                tab(if up { -1 } else { 0 });
            }
            return;
        }
        let mut saved = *cursor();
        if scroll_page(if up { -1 } else { 1 }, 1, false) == 1 {
            arrow::reovim_start_arrow(&mut saved);
            *crate::input::edit::edit_hf::cindent() = true;
        } else {
            beep(BEEP_FLAGS);
        }
    }
}
movement!(reovim_ins_pageup, (), _h, {
    page(true);
});
movement!(reovim_ins_pagedown, (), _h, {
    page(false);
});

#[inline]
pub(crate) unsafe fn start_column(a0: *mut Position) -> i32 {
    unsafe { crate::cursor::plines::reovim_getvcol_nolist(a0) }
}
#[inline]
pub(crate) unsafe fn scroll_page(a0: i32, a1: i32, a2: bool) -> i32 {
    unsafe {
        let mut op = core::mem::MaybeUninit::<crate::input::buffer::OperatorArguments>::zeroed();
        let mut cmd = core::mem::MaybeUninit::<crate::cursor::mouse::control::Command>::zeroed();
        (*cmd.as_mut_ptr()).operator = op.as_mut_ptr();
        crate::cursor::viewport::scroll::reovim_pagescroll(
            a0,
            a1,
            a2,
            op.as_mut_ptr().cast(),
            cmd.as_mut_ptr().cast(),
        )
    }
}
