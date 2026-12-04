//! Insert movements share Rust undo boundaries while retaining window motion services.
use super::{Position, arrow, buffer, cursor};
use core::ffi::c_void;
/// Every former `MovementHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&MovementHost` pointers.
pub type MovementHost = u8;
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
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::value::window::reovim_goto_tabpage(
            count,
            (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                .cast::<crate::value::window::WindowHost>(),
        )
    }
}

#[inline]
pub(crate) unsafe fn redraw(window: *mut c_void, kind: i32) {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(window, kind)
    }
}
#[inline]
pub(crate) unsafe fn beep(flags: u32) {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(flags)
    }
}

unsafe fn window() -> *mut u8 {
    unsafe { *crate::input::buffer::buffer_hf::current_window() as *mut u8 }
}
unsafe fn wraps(byte: u8) -> bool {
    unsafe {
        let mut p = *(&raw const crate::startup::globals_retired::p_ww).cast::<*const u8>();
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
        if *(&raw const crate::startup::globals_retired::fdo_flags).cast::<u32>() & HORIZONTAL_FOLD
            != 0
            && *(&raw const crate::startup::globals_retired::KeyTyped).cast::<bool>()
        {
            crate::input::edit::arrow::open_fold();
        }
        super::ui::reovim_undisplay_dollar(
            (&raw const crate::input::edit::retired::reovim_insert_ui_host),
        );
    }
}
macro_rules! movement {
 ($name:ident,($($arg:ident:$typ:ty),*),$h:ident,$body:block)=>{
 /// # Safety
 /// Native insert state and motion services follow the original window movement contract.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const MovementHost){unsafe{let $h=&*host;$body}}
 };
}
movement!(reovim_ins_left, (), _h, {
    let a = &crate::input::edit::retired::reovim_insert_arrow_host;
    let e = &crate::input::edit::retired::reovim_edit_host;
    let end_change = *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() == 0;
    prepare();
    let mut saved = *cursor(e);
    if super::motion::reovim_oneleft(
        (&raw const crate::input::edit::retired::reovim_insert_motion_host),
    ) == 1
    {
        arrow::reovim_start_arrow_with_change(&mut saved, end_change, a);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(
                LEFT_KEY,
                crate::input::edit::edit_hf::buffers(),
            );
        }
        if *(&raw const crate::input::edit::retired::revins_scol).cast::<i32>() != -1
            && (*cursor(e)).col
                >= *(&raw const crate::input::edit::retired::revins_scol).cast::<i32>()
        {
            *(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>() += 1;
        }
        *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() += 1;
    } else if wraps(b'[') && (*cursor(e)).line > 1 {
        arrow::reovim_start_arrow(&mut saved, a);
        (*cursor(e)).line -= 1;
        crate::input::edit::lifecycle::advance(window().cast(), MAX_COLUMN);
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
    } else {
        beep(BEEP_FLAGS);
    }
    *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() = 0;
});
movement!(reovim_ins_home,(character:i32),_h,{
 let a=&crate::input::edit::retired::reovim_insert_arrow_host;let e=&crate::input::edit::retired::reovim_edit_host;prepare();let mut saved= *cursor(e);
 if character==CONTROL_HOME{(*cursor(e)).line=1;}(*cursor(e)).col=0;(*cursor(e)).extra=0;*window().add(WANT_OFFSET).cast::<i32>()=0;arrow::reovim_start_arrow(&mut saved,a);
});
movement!(reovim_ins_end,(character:i32),_h,{
 let a=&crate::input::edit::retired::reovim_insert_arrow_host;let e=&crate::input::edit::retired::reovim_edit_host;prepare();let mut saved= *cursor(e);
 if character==CONTROL_END{(*cursor(e)).line= *buffer(e).add(crate::input::edit::arrow::LINE_COUNT_OFFSET).cast::<i32>();}crate::input::edit::lifecycle::advance(window().cast(),MAX_COLUMN);*window().add(WANT_OFFSET).cast::<i32>()=MAX_COLUMN;arrow::reovim_start_arrow(&mut saved,a);
});
movement!(reovim_ins_s_left, (), _h, {
    let a = &crate::input::edit::retired::reovim_insert_arrow_host;
    let e = &crate::input::edit::retired::reovim_edit_host;
    let end_change = *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() == 0;
    prepare();
    if (*cursor(e)).line > 1 || (*cursor(e)).col > 0 {
        arrow::reovim_start_arrow_with_change(cursor(e), end_change, a);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(
                crate::input::edit::lifecycle::SELECTION_KEYS[6],
                crate::input::edit::edit_hf::buffers(),
            );
        }
        back_word(1, false, false);
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
    } else {
        beep(BEEP_FLAGS);
    }
    *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() = 0;
});
movement!(reovim_ins_right, (), _h, {
    let a = &crate::input::edit::retired::reovim_insert_arrow_host;
    let e = &crate::input::edit::retired::reovim_edit_host;
    let end_change = *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() == 0;
    prepare();
    if crate::input::edit::lifecycle::cursor_character() != 0
        || super::lifecycle::virtual_active(window().cast())
    {
        arrow::reovim_start_arrow_with_change(cursor(e), end_change, a);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(
                RIGHT_KEY,
                crate::input::edit::edit_hf::buffers(),
            );
        }
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
        if super::lifecycle::virtual_active(window().cast()) {
            super::motion::reovim_oneright(
                (&raw const crate::input::edit::retired::reovim_insert_motion_host),
            );
        } else {
            (*cursor(e)).col += crate::grapheme::reovim_utfc_ptr2len(
                super::lifecycle::cursor_text(),
                crate::value::mbyte::retired::utf_composinglike,
            );
        }
        *(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>() += 1;
        if *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() != 0 {
            *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() -= 1;
        }
    } else if wraps(b']')
        && (*cursor(e)).line
            < *buffer(e)
                .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                .cast::<i32>()
    {
        arrow::reovim_start_arrow(cursor(e), a);
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
        (*cursor(e)).line += 1;
        (*cursor(e)).col = 0;
    } else {
        beep(BEEP_FLAGS);
    }
    *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() = 0;
});
movement!(reovim_ins_s_right, (), _h, {
    let a = &crate::input::edit::retired::reovim_insert_arrow_host;
    let e = &crate::input::edit::retired::reovim_edit_host;
    let end_change = *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() == 0;
    prepare();
    if (*cursor(e)).line
        < *buffer(e)
            .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
            .cast::<i32>()
        || crate::input::edit::lifecycle::cursor_character() != 0
    {
        arrow::reovim_start_arrow_with_change(cursor(e), end_change, a);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(
                crate::input::edit::lifecycle::SELECTION_KEYS[7],
                crate::input::edit::edit_hf::buffers(),
            );
        }
        forward_word(1, false, false);
        *window().add(SET_WANT_OFFSET).cast::<bool>() = true;
    } else {
        beep(BEEP_FLAGS);
    }
    *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() = 0;
});
unsafe fn vertical(start_column: bool, up: bool) {
    unsafe {
        let a = &crate::input::edit::retired::reovim_insert_arrow_host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        let top = *window().add(TOP_LINE_OFFSET).cast::<i32>();
        let fill = *window().add(TOP_FILL_OFFSET).cast::<i32>();
        super::ui::reovim_undisplay_dollar(
            (&raw const crate::input::edit::retired::reovim_insert_ui_host),
        );
        let mut saved = *cursor(e);
        if (if up {
            super::motion::reovim_cursor_up
        } else {
            super::motion::reovim_cursor_down
        })(
            1,
            true,
            (&raw const crate::input::edit::retired::reovim_insert_motion_host),
        ) == 1
        {
            if start_column {
                crate::input::edit::lifecycle::advance(
                    window().cast(),
                    crate::input::edit::movement::start_column(
                        (&raw mut crate::startup::globals_retired::Insstart)
                            .cast::<crate::value::mbyte::Position>(),
                    ),
                );
            }
            if top != *window().add(TOP_LINE_OFFSET).cast::<i32>()
                || fill != *window().add(TOP_FILL_OFFSET).cast::<i32>()
            {
                redraw(window().cast(), REDRAW_VALID);
            }
            arrow::reovim_start_arrow(&mut saved, a);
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
        let a = &crate::input::edit::retired::reovim_insert_arrow_host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        super::ui::reovim_undisplay_dollar(
            (&raw const crate::input::edit::retired::reovim_insert_ui_host),
        );
        if *crate::input::buffer::buffer_hf::modifiers() & 4 != 0 {
            if !(*(*(&raw const crate::startup::globals_retired::first_tabpage)
                .cast::<*mut core::ffi::c_void>())
            .cast::<u8>()
            .add(NEXT_TAB_OFFSET)
            .cast::<*mut c_void>())
            .is_null()
            {
                arrow::reovim_start_arrow(cursor(e), a);
                tab(if up { -1 } else { 0 });
            }
            return;
        }
        let mut saved = *cursor(e);
        if scroll_page(if up { -1 } else { 1 }, 1, false) == 1 {
            arrow::reovim_start_arrow(&mut saved, a);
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
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let _v = super::viewport(e);
        crate::cursor::plines::reovim_getvcol_nolist(a0, crate::cursor::hosts::plines())
    }
}
#[inline]
pub(crate) unsafe fn scroll_page(a0: i32, a1: i32, a2: bool) -> i32 {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let _v = super::viewport(e);
        let mut op = core::mem::MaybeUninit::<crate::input::buffer::OperatorArguments>::zeroed();
        let mut cmd = core::mem::MaybeUninit::<crate::cursor::mouse::control::Command>::zeroed();
        (*cmd.as_mut_ptr()).operator = op.as_mut_ptr();
        crate::cursor::viewport::scroll::reovim_pagescroll(
            a0,
            a1,
            a2,
            op.as_mut_ptr().cast(),
            cmd.as_mut_ptr().cast(),
            crate::cursor::hosts::scroll(),
        )
    }
}
