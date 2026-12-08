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
pub(crate) use crate::value::textobject_retired::bck_word as back_word;
pub(crate) use crate::value::textobject_retired::fwd_word as forward_word;
pub(crate) use crate::value::window::reovim_goto_tabpage as tab;

pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later as redraw;
pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep as beep;

use crate::input::edit::motion::window;
fn wraps(byte: u8) -> bool {
    // SAFETY: Single-threaded editor runtime; `p_ww` is a live NUL-terminated option string.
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
fn prepare() {
    // SAFETY: Single-threaded editor runtime; `fdo_flags`, `KeyTyped`, and current window are live.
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
        pub fn $name($($arg:$typ),*){
            // SAFETY: Single-threaded editor runtime; insert state and motion services are live.
            unsafe{$body}
        }
    };
}
movement!(reovim_ins_left, (), _h, {
    let end_change = super::with_edit_state(|s| s.undo_sync.should_sync_undo());
    prepare();
    let mut saved = *cursor();
    if super::motion::reovim_oneleft() == 1 {
        arrow::reovim_start_arrow_with_change(&mut saved, end_change);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(LEFT_KEY);
        }
        let col = (*cursor()).col;
        super::with_edit_state(|s| {
            if s.revins.scol != -1 && col >= s.revins.scol {
                s.revins.legal += 1;
            }
            s.revins.chars += 1;
        });
    } else if wraps(b'[') && (*cursor()).line > 1 {
        arrow::reovim_start_arrow(&mut saved);
        (*cursor()).line -= 1;
        crate::input::edit::lifecycle::advance(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()),
            MAX_COLUMN,
        );
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
    } else {
        beep(BEEP_FLAGS);
    }
    super::with_edit_state(|s| s.undo_sync.reset());
});
movement!(reovim_ins_home,(character:i32),_h,{
prepare();let mut saved= *cursor();
 if character==CONTROL_HOME{(*cursor()).line=1;}(*cursor()).col=0;(*cursor()).extra=0;*window().add(WANT_OFFSET).cast::<i32>()=0;arrow::reovim_start_arrow(&mut saved);
});
movement!(reovim_ins_end,(character:i32),_h,{
prepare();let mut saved= *cursor();
 if character==CONTROL_END{(*cursor()).line= *buffer().add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>();}crate::input::edit::lifecycle::advance(reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()),MAX_COLUMN);*window().add(WANT_OFFSET).cast::<i32>()=MAX_COLUMN;arrow::reovim_start_arrow(&mut saved);
});
movement!(reovim_ins_s_left, (), _h, {
    let end_change = super::with_edit_state(|s| s.undo_sync.should_sync_undo());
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
    super::with_edit_state(|s| s.undo_sync.reset());
});
movement!(reovim_ins_right, (), _h, {
    let end_change = super::with_edit_state(|s| s.undo_sync.should_sync_undo());
    prepare();
    if crate::input::edit::lifecycle::cursor_character() != 0
        || super::lifecycle::virtual_active(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()),
        )
    {
        arrow::reovim_start_arrow_with_change(cursor(), end_change);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(RIGHT_KEY);
        }
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
        if super::lifecycle::virtual_active(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()),
        ) {
            super::motion::reovim_oneright();
        } else {
            (*cursor()).col += crate::grapheme::reovim_utfc_ptr2len(
                super::lifecycle::cursor_text(),
                crate::value::mbyte::retired::utf_composinglike,
            );
        }
        super::with_edit_state(|s| {
            s.revins.legal += 1;
            if s.revins.chars != 0 {
                s.revins.chars -= 1;
            }
        });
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
    super::with_edit_state(|s| s.undo_sync.reset());
});
movement!(reovim_ins_s_right, (), _h, {
    let end_change = super::with_edit_state(|s| s.undo_sync.should_sync_undo());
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
    super::with_edit_state(|s| s.undo_sync.reset());
});
fn vertical(start_column: bool, up: bool) {
    // SAFETY: Single-threaded editor runtime; current window, cursor, and `Insstart` are live.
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
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(window().cast()),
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
            super::with_edit_state(|s| s.can_cindent = true);
        } else {
            beep(BEEP_FLAGS);
        }
    }
}
pub fn reovim_ins_up(start_column: bool) {
    vertical(start_column, true);
}
pub fn reovim_ins_down(start_column: bool) {
    vertical(start_column, false);
}
fn page(up: bool) {
    // SAFETY: Single-threaded editor runtime; `first_tabpage`, cursor, and scroll services are live.
    unsafe {
        super::ui::reovim_undisplay_dollar();
        if reovim_base::editor_globals::mod_mask() & 4 != 0 {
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
            super::with_edit_state(|s| s.can_cindent = true);
        } else {
            beep(BEEP_FLAGS);
        }
    }
}
pub fn reovim_ins_pageup() {
    page(true);
}
pub fn reovim_ins_pagedown() {
    page(false);
}

pub(crate) use crate::cursor::plines::reovim_getvcol_nolist as start_column;
#[inline]
pub(crate) fn scroll_page(a0: i32, a1: i32, a2: bool) -> i32 {
    let mut op = crate::cursor::mouse::control::empty_operator_arguments();
    let mut cmd = crate::cursor::mouse::control::Command::empty();
    cmd.operator = &raw mut op;
    // SAFETY: `op` and `cmd` are validly initialized stack values for `reovim_pagescroll`.
    unsafe {
        crate::cursor::viewport::scroll::reovim_pagescroll(
            a0,
            a1,
            a2,
            (&raw mut op).cast(),
            (&raw mut cmd).cast(),
        )
    }
}
