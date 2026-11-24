//! Insert movements share Rust undo boundaries while retaining window motion services.
use super::{Position, arrow, buffer, cursor};
use core::ffi::c_void;
#[repr(C)]
pub struct MovementHost {
    pub horizontal_fold: u32,
    pub beep_flags: u32,
    pub next_tab_offset: usize,
    pub want_offset: usize,
    pub set_want_offset: usize,
    pub top_line_offset: usize,
    pub top_fill_offset: usize,
    pub max_column: i32,
    pub control_home: i32,
    pub control_end: i32,
    pub left_key: i32,
    pub right_key: i32,
    pub redraw_valid: i32,
    pub motion: *const super::motion::MotionHost,
}
impl MovementHost {
    #[inline]
    pub(crate) unsafe fn back_word(&self, count: i32, bigword: bool, stop: bool) -> i32 {
        unsafe { crate::value::textobject_retired::bck_word(count, bigword, stop) }
    }
    #[inline]
    pub(crate) unsafe fn forward_word(&self, count: i32, bigword: bool, eol: bool) -> i32 {
        unsafe { crate::value::textobject_retired::fwd_word(count, bigword, eol) }
    }
    #[inline]
    pub(crate) unsafe fn tab(&self, count: i32) {
        unsafe {
            let m = super::messages(
                &*(*(*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
                    .cast::<crate::input::edit::lifecycle::LifecycleHost>())
                .arrow)
                    .edit,
            );
            crate::value::window::reovim_goto_tabpage(count, (*(*m).screen).windows)
        }
    }
}

impl MovementHost {
    #[inline]
    pub(crate) unsafe fn redraw(&self, window: *mut c_void, kind: i32) {
        unsafe {
            let m = super::messages(
                &*(*(*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
                    .cast::<crate::input::edit::lifecycle::LifecycleHost>())
                .arrow)
                    .edit,
            );
            crate::screen::reovim_redraw_later(window, kind, (*m).screen)
        }
    }
    #[inline]
    pub(crate) unsafe fn beep(&self, flags: u32) {
        unsafe {
            let m = super::messages(
                &*(*(*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
                    .cast::<crate::input::edit::lifecycle::LifecycleHost>())
                .arrow)
                    .edit,
            );
            crate::ui::reovim_vim_beep(flags, (*m).ui)
        }
    }
}

unsafe fn window() -> *mut u8 {
    unsafe {
        *(*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
            .cast::<crate::input::edit::lifecycle::LifecycleHost>())
        .arrow)
            .edit)
            .buffers)
            .current_window as *mut u8
    }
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
unsafe fn prepare(h: &MovementHost) {
    unsafe {
        let l = &*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
            .cast::<crate::input::edit::lifecycle::LifecycleHost>();
        if *(&raw const crate::startup::globals_retired::fdo_flags).cast::<u32>()
            & h.horizontal_fold
            != 0
            && *(&raw const crate::startup::globals_retired::KeyTyped).cast::<bool>()
        {
            (*l.arrow).open_fold();
        }
        super::ui::reovim_undisplay_dollar(l.ui);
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
movement!(reovim_ins_left, (), h, {
    let l = &*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
        .cast::<crate::input::edit::lifecycle::LifecycleHost>();
    let a = &*l.arrow;
    let e = &*a.edit;
    let end_change = *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() == 0;
    prepare(h);
    let mut saved = *cursor(e);
    if super::motion::reovim_oneleft(h.motion) == 1 {
        arrow::reovim_start_arrow_with_change(&mut saved, end_change, a);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(h.left_key, e.buffers);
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
        l.advance(window().cast(), h.max_column);
        *window().add(h.set_want_offset).cast::<bool>() = true;
    } else {
        h.beep(h.beep_flags);
    }
    *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() = 0;
});
movement!(reovim_ins_home,(character:i32),h,{
 let l=&*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host).cast::<crate::input::edit::lifecycle::LifecycleHost>();let a=&*l.arrow;let e=&*a.edit;prepare(h);let mut saved= *cursor(e);
 if character==h.control_home{(*cursor(e)).line=1;}(*cursor(e)).col=0;(*cursor(e)).extra=0;*window().add(h.want_offset).cast::<i32>()=0;arrow::reovim_start_arrow(&mut saved,a);
});
movement!(reovim_ins_end,(character:i32),h,{
 let l=&*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host).cast::<crate::input::edit::lifecycle::LifecycleHost>();let a=&*l.arrow;let e=&*a.edit;prepare(h);let mut saved= *cursor(e);
 if character==h.control_end{(*cursor(e)).line= *buffer(e).add(a.line_count_offset).cast::<i32>();}l.advance(window().cast(),h.max_column);*window().add(h.want_offset).cast::<i32>()=h.max_column;arrow::reovim_start_arrow(&mut saved,a);
});
movement!(reovim_ins_s_left, (), h, {
    let l = &*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
        .cast::<crate::input::edit::lifecycle::LifecycleHost>();
    let a = &*l.arrow;
    let e = &*a.edit;
    let end_change = *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() == 0;
    prepare(h);
    if (*cursor(e)).line > 1 || (*cursor(e)).col > 0 {
        arrow::reovim_start_arrow_with_change(cursor(e), end_change, a);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(l.selection_keys[6], e.buffers);
        }
        h.back_word(1, false, false);
        *window().add(h.set_want_offset).cast::<bool>() = true;
    } else {
        h.beep(h.beep_flags);
    }
    *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() = 0;
});
movement!(reovim_ins_right, (), h, {
    let l = &*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
        .cast::<crate::input::edit::lifecycle::LifecycleHost>();
    let a = &*l.arrow;
    let e = &*a.edit;
    let end_change = *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() == 0;
    prepare(h);
    if l.character() != 0 || super::lifecycle::virtual_active(l, window().cast()) {
        arrow::reovim_start_arrow_with_change(cursor(e), end_change, a);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(h.right_key, e.buffers);
        }
        *window().add(h.set_want_offset).cast::<bool>() = true;
        if super::lifecycle::virtual_active(l, window().cast()) {
            super::motion::reovim_oneright(h.motion);
        } else {
            (*cursor(e)).col += crate::grapheme::reovim_utfc_ptr2len(
                super::lifecycle::cursor_text(l),
                (*e.mbyte).compose,
            );
        }
        *(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>() += 1;
        if *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() != 0 {
            *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() -= 1;
        }
    } else if wraps(b']') && (*cursor(e)).line < *buffer(e).add(a.line_count_offset).cast::<i32>() {
        arrow::reovim_start_arrow(cursor(e), a);
        *window().add(h.set_want_offset).cast::<bool>() = true;
        (*cursor(e)).line += 1;
        (*cursor(e)).col = 0;
    } else {
        h.beep(h.beep_flags);
    }
    *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() = 0;
});
movement!(reovim_ins_s_right, (), h, {
    let l = &*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
        .cast::<crate::input::edit::lifecycle::LifecycleHost>();
    let a = &*l.arrow;
    let e = &*a.edit;
    let end_change = *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() == 0;
    prepare(h);
    if (*cursor(e)).line < *buffer(e).add(a.line_count_offset).cast::<i32>() || l.character() != 0 {
        arrow::reovim_start_arrow_with_change(cursor(e), end_change, a);
        if !end_change {
            super::super::buffer::reovim_AppendCharToRedobuff(l.selection_keys[7], e.buffers);
        }
        h.forward_word(1, false, false);
        *window().add(h.set_want_offset).cast::<bool>() = true;
    } else {
        h.beep(h.beep_flags);
    }
    *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() = 0;
});
unsafe fn vertical(h: &MovementHost, start_column: bool, up: bool) {
    unsafe {
        let l = &*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
            .cast::<crate::input::edit::lifecycle::LifecycleHost>();
        let a = &*l.arrow;
        let e = &*a.edit;
        let top = *window().add(h.top_line_offset).cast::<i32>();
        let fill = *window().add(h.top_fill_offset).cast::<i32>();
        super::ui::reovim_undisplay_dollar(l.ui);
        let mut saved = *cursor(e);
        if (if up {
            super::motion::reovim_cursor_up
        } else {
            super::motion::reovim_cursor_down
        })(1, true, h.motion)
            == 1
        {
            if start_column {
                l.advance(window().cast(), h.start_column(a.start));
            }
            if top != *window().add(h.top_line_offset).cast::<i32>()
                || fill != *window().add(h.top_fill_offset).cast::<i32>()
            {
                h.redraw(window().cast(), h.redraw_valid);
            }
            arrow::reovim_start_arrow(&mut saved, a);
            *e.cindent = true;
        } else {
            h.beep(h.beep_flags);
        }
    }
}
movement!(reovim_ins_up,(start_column:bool),h,{vertical(h,start_column,true);});
movement!(reovim_ins_down,(start_column:bool),h,{vertical(h,start_column,false);});
unsafe fn page(h: &MovementHost, up: bool) {
    unsafe {
        let l = &*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
            .cast::<crate::input::edit::lifecycle::LifecycleHost>();
        let a = &*l.arrow;
        let e = &*a.edit;
        super::ui::reovim_undisplay_dollar(l.ui);
        if *(*e.buffers).modifiers & 4 != 0 {
            if !(*(*(&raw const crate::startup::globals_retired::first_tabpage)
                .cast::<*mut core::ffi::c_void>())
            .cast::<u8>()
            .add(h.next_tab_offset)
            .cast::<*mut c_void>())
            .is_null()
            {
                arrow::reovim_start_arrow(cursor(e), a);
                h.tab(if up { -1 } else { 0 });
            }
            return;
        }
        let mut saved = *cursor(e);
        if h.page(if up { -1 } else { 1 }, 1, false) == 1 {
            arrow::reovim_start_arrow(&mut saved, a);
            *e.cindent = true;
        } else {
            h.beep(h.beep_flags);
        }
    }
}
movement!(reovim_ins_pageup, (), h, {
    page(h, true);
});
movement!(reovim_ins_pagedown, (), h, {
    page(h, false);
});

impl MovementHost {
    #[inline]
    pub(crate) unsafe fn start_column(&self, a0: *mut Position) -> i32 {
        unsafe {
            let e = &*(*(*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
                .cast::<crate::input::edit::lifecycle::LifecycleHost>())
            .arrow)
                .edit;
            let v = super::viewport(e);
            crate::cursor::plines::reovim_getvcol_nolist(a0, (*v).text)
        }
    }
    #[inline]
    pub(crate) unsafe fn page(&self, a0: i32, a1: i32, a2: bool) -> i32 {
        unsafe {
            let e = &*(*(*(&raw const crate::input::edit::retired::reovim_insert_lifecycle_host)
                .cast::<crate::input::edit::lifecycle::LifecycleHost>())
            .arrow)
                .edit;
            let v = super::viewport(e);
            let mut op =
                core::mem::MaybeUninit::<crate::input::buffer::OperatorArguments>::zeroed();
            let mut cmd =
                core::mem::MaybeUninit::<crate::cursor::mouse::control::Command>::zeroed();
            (*cmd.as_mut_ptr()).operator = op.as_mut_ptr();
            crate::cursor::viewport::scroll::reovim_pagescroll(
                a0,
                a1,
                a2,
                op.as_mut_ptr().cast(),
                cmd.as_mut_ptr().cast(),
                (*v).scroll,
            )
        }
    }
}
