//! Save and restore window-local settings when entering or leaving diff mode.
use super::{
    reovim_diff_buf_add, reovim_diff_buf_adjust, reovim_diff_buf_clear, reovim_diff_clear,
    retired::diff_update_host,
    retired::{diff_tabs, diff_window_host},
    status::{reovim_fold_host, reovim_fold_mutation_host, reovim_fold_query_host},
};
use crate::{
    allocation::xstrdup,
    command::services,
    cursor::viewport,
    fold,
    options::{self, OptionData, OptionString, OptionValue, field, load, strings},
    screen::reovim_redraw_later,
};
use crate::{
    command::{editing, ranges::Exarg},
    storage::buffer,
    value::window,
};
use core::{
    ffi::{CStr, c_void},
    mem::MaybeUninit,
};

#[repr(C)]
pub(super) struct SavedOptions {
    pub(super) saved: usize,
    pub(super) scroll: usize,
    pub(super) cursor: usize,
    pub(super) wrap: usize,
    pub(super) method: usize,
    pub(super) enabled: usize,
    pub(super) level: usize,
    pub(super) column: usize,
    pub(super) lock: usize,
    pub(super) diff_option: i32,
    pub(super) split_command: i32,
    pub(super) tab_modifier: *mut i32,
}
pub(super) use crate::command::ex_docmd_retired::reovim_ex_service_host;

unsafe extern "C" {
    static reovim_option_string_host: strings::StringHost;
}

pub(super) unsafe fn option_string_host() -> *const strings::StringHost {
    &raw const reovim_option_string_host
}

const FOLLOW_WRAP: i32 = 0x800;

unsafe fn copy_text(source: *const u8) -> *mut u8 {
    unsafe { xstrdup(source) }
}

unsafe fn release(text: *mut u8) {
    unsafe { strings::reovim_free_string_option(text, &raw const reovim_option_string_host) }
}

unsafe fn horizontal_scroll(enable: bool) {
    unsafe {
        if CStr::from_ptr(
            (*(&raw const crate::startup::globals_retired::p_sbo).cast::<*const i8>()).cast(),
        )
        .to_bytes()
        .contains(&b'h')
            != enable
        {
            let command = if enable {
                c"set sbo+=hor"
            } else {
                c"set sbo-=hor"
            };
            services::reovim_do_cmdline_cmd(
                command.as_ptr().cast(),
                &raw const reovim_ex_service_host,
            );
        }
    }
}

unsafe extern "C" fn reovim_set_diff_option(win: *mut c_void, enable: bool) {
    unsafe {
        let h = diff_window_host();
        let tabs = diff_tabs();
        let w = tabs.windows();
        let old = *w.current_win;
        *w.current_win = win;
        *w.current_buf = load(win, crate::value::window::WIN_BUFFER);
        *field::<i32>(*w.current_buf, h.lock) += 1;
        options::reovim_set_option_value_give_err(
            h.diff_option,
            OptionValue {
                kind: 0,
                data: OptionData {
                    boolean: i32::from(enable),
                },
            },
            2,
            (*tabs.view).options,
        );
        *field::<i32>(*w.current_buf, h.lock) -= 1;
        *w.current_win = old;
        *w.current_buf = load(old, crate::value::window::WIN_BUFFER);
    }
}

unsafe fn remember_text(win: *mut c_void, current: usize, saved: usize) {
    unsafe {
        let dest = field::<*mut u8>(win, saved);
        if load::<i32>(win, diff_window_host().saved) != 0 {
            release(*dest);
        }
        *dest = copy_text(load(win, current));
    }
}

unsafe fn restore_text(win: *mut c_void, current: usize, saved: usize, default: &CStr) {
    unsafe {
        let dest = field::<*mut u8>(win, current);
        release(*dest);
        let saved = load::<*const u8>(win, saved);
        *dest = copy_text(if *saved == 0 {
            default.as_ptr().cast()
        } else {
            saved
        });
    }
}

pub(super) unsafe fn reovim_diff_win_options(win: *mut c_void, add_buffer: bool) {
    unsafe {
        let tabs = diff_tabs();
        let w = tabs.windows();
        let h = diff_window_host();
        let folds = &reovim_fold_host;
        let old = *w.current_win;
        *w.current_win = win;
        fold::reovim_fold_new_level(&raw const reovim_fold_query_host);
        *w.current_win = old;

        for (current, saved) in [
            (crate::value::window::WIN_SCROLLBIND, h.scroll),
            (crate::value::window::WIN_CURSORBIND, h.cursor),
        ] {
            if load::<i32>(win, crate::value::window::WIN_DIFF) == 0 {
                *field::<i32>(win, saved) = load(win, current);
            }
            *field::<i32>(win, current) = 1;
        }
        if *tabs.flags & FOLLOW_WRAP == 0 {
            if load::<i32>(win, crate::value::window::WIN_DIFF) == 0 {
                *field::<i32>(win, h.wrap) = load(win, crate::value::window::WIN_WRAP);
            }
            *field::<i32>(win, crate::value::window::WIN_WRAP) = 0;
            *field::<i32>(win, crate::value::window::WIN_SKIPCOL) = 0;
        }
        if load::<i32>(win, crate::value::window::WIN_DIFF) == 0 {
            remember_text(win, folds.method, h.method);
        }
        let opts = (*tabs.view).options;
        let diff = OptionString {
            data: c"diff".as_ptr().cast_mut().cast(),
            size: 4,
        };
        options::reovim_set_option_direct_for(
            crate::options::FOLDMETHOD_INDEX,
            OptionValue {
                kind: 2,
                data: OptionData { string: diff },
            },
            2,
            0,
            1,
            win,
            opts,
        );

        if load::<i32>(win, crate::value::window::WIN_DIFF) == 0 {
            *field::<i32>(win, h.enabled) = load(win, folds.enabled);
            *field::<i64>(win, h.level) = load(win, crate::value::window::WINDOW_FOLDLEVEL);
            remember_text(win, crate::value::window::WIN_FOLDCOLUMN, h.column);
        }
        let column = field::<*mut u8>(win, crate::value::window::WIN_FOLDCOLUMN);
        release(*column);
        let diff_foldcolumn =
            *(&raw const crate::startup::globals_retired::diff_foldcolumn).cast::<i32>();
        debug_assert!((0..=9).contains(&diff_foldcolumn));
        *column = copy_text([b'0' + diff_foldcolumn as u8, 0].as_ptr());
        *field::<i32>(win, folds.enabled) = 1;
        *field::<i64>(win, crate::value::window::WINDOW_FOLDLEVEL) = 0;
        fold::reovim_fold_update_all(win, &raw const reovim_fold_mutation_host);
        viewport::reovim_changed_window_setting(win, tabs.view);
        horizontal_scroll(true);
        *field::<i32>(win, h.saved) = 1;
        reovim_set_diff_option(win, true);
        if add_buffer && !reovim_diff_buf_add(load(win, crate::value::window::WIN_BUFFER), tabs) {
            ((*diff_update_host().files).error)(4);
        }
        reovim_redraw_later(win, 40, (*tabs.view).screen);
    }
}

pub(super) unsafe fn reovim_ex_diffthis() {
    unsafe {
        reovim_diff_win_options(*diff_tabs().windows().current_win, true);
    }
}

unsafe fn restore_options(win: *mut c_void) {
    unsafe {
        let tabs = diff_tabs();
        let h = diff_window_host();
        let folds = &reovim_fold_host;
        for (current, saved) in [
            (crate::value::window::WIN_SCROLLBIND, h.scroll),
            (crate::value::window::WIN_CURSORBIND, h.cursor),
        ] {
            if load::<i32>(win, current) != 0 {
                *field::<i32>(win, current) = load(win, saved);
            }
        }
        if *tabs.flags & FOLLOW_WRAP == 0
            && load::<i32>(win, crate::value::window::WIN_WRAP) == 0
            && load::<i32>(win, h.wrap) != 0
        {
            *field::<i32>(win, crate::value::window::WIN_WRAP) = 1;
            *field::<i32>(win, crate::value::window::WIN_LEFTCOL) = 0;
        }
        restore_text(win, folds.method, h.method, c"manual");
        restore_text(win, crate::value::window::WIN_FOLDCOLUMN, h.column, c"0");
        if load::<i64>(win, crate::value::window::WINDOW_FOLDLEVEL) == 0 {
            *field::<i64>(win, crate::value::window::WINDOW_FOLDLEVEL) = load(win, h.level);
        }
        if load::<i32>(win, folds.enabled) != 0 {
            *field::<i32>(win, folds.enabled) = if fold::reovim_fold_method_manual(win, folds) {
                0
            } else {
                load(win, h.enabled)
            };
        }
        fold::reovim_fold_update_all(win, &raw const reovim_fold_mutation_host);
    }
}

pub(super) unsafe fn reovim_ex_diffoff(force: bool) {
    unsafe {
        let tabs = diff_tabs();
        let w = tabs.windows();
        let mut any = false;
        let mut win = *w.first_win;
        while !win.is_null() {
            if if force {
                load::<i32>(win, crate::value::window::WIN_DIFF) != 0
            } else {
                win == *w.current_win
            } {
                reovim_set_diff_option(win, false);
                if load::<i32>(win, diff_window_host().saved) != 0 {
                    restore_options(win);
                }
                *field::<i32>(win, crate::value::window::WIN_TOPFILL) = 0;
                viewport::reovim_changed_window_setting(win, tabs.view);
                if !reovim_diff_buf_adjust(win, tabs) {
                    ((*diff_update_host().files).error)(4);
                }
            }
            any |= load::<i32>(win, crate::value::window::WIN_DIFF) != 0;
            win = load(win, crate::value::window::WIN_NEXT);
        }
        if force {
            reovim_diff_buf_clear(tabs);
        }
        if !any {
            *diff_update_host().pending = false;
            let tab = *w.current_tab;
            *field::<i32>(tab, tabs.invalid) = 0;
            *field::<i32>(tab, tabs.update) = 0;
            reovim_diff_clear(field(tab, tabs.first));
            horizontal_scroll(false);
        }
    }
}

unsafe fn split_window() -> bool {
    unsafe {
        *diff_window_host().tab_modifier = 0;
        let flags = if *diff_tabs().flags & 0x080 != 0 {
            2
        } else {
            0
        };
        window::reovim_win_split(0, flags, diff_tabs().windows()) != 0
    }
}

pub(super) unsafe fn reovim_ex_diffsplit(e: *mut Exarg) {
    unsafe {
        let tabs = diff_tabs();
        let w = tabs.windows();
        let old = *w.current_win;
        let mut reference = MaybeUninit::<buffer::Reference>::uninit();
        buffer::reovim_buffer_reference(
            reference.as_mut_ptr(),
            *w.current_buf,
            (&raw const crate::storage::buffer_retired::reovim_storage_buffer_host).cast(),
        );
        viewport::reovim_validate_cursor(old, tabs.view);
        window::reovim_set_fraction(*w.current_win, w);
        if !split_window() {
            return;
        }
        (*e).cmdidx = diff_window_host().split_command;
        *field::<i32>(*w.current_win, crate::value::window::WIN_DIFF) = 1;
        editing::reovim_do_exedit(
            e,
            old,
            &raw const crate::command::ex_docmd_retired::reovim_editing_host,
        );
        if *w.current_win == old {
            return;
        }
        reovim_diff_win_options(*w.current_win, true);
        if window::control::reovim_win_valid(
            old,
            &raw const crate::value::window::retired::reovim_window_control_host,
        ) {
            reovim_diff_win_options(old, true);
            if window::reovim_bufref_valid(reference.as_mut_ptr().cast(), w) {
                let line = load::<i32>(old, w.win_cursor);
                let mapped = super::reovim_diff_get_corresponding_line(
                    (*reference.as_ptr()).buffer,
                    line,
                    tabs,
                );
                *field::<i32>(*w.current_win, w.win_cursor) = mapped;
            }
        }
        let current = *w.current_win;
        window::reovim_scroll_to_fraction(
            current,
            load(current, crate::value::window::WIN_HEIGHT),
            w,
        );
    }
}

pub(super) unsafe fn open_patch(e: *mut Exarg, old: *mut c_void, path: *mut u8) -> bool {
    unsafe {
        if !split_window() {
            return false;
        }
        (*e).cmdidx = diff_window_host().split_command;
        (*e).arg = path;
        editing::reovim_do_exedit(
            e,
            old,
            &raw const crate::command::ex_docmd_retired::reovim_editing_host,
        );
        let w = diff_tabs().windows();
        if *w.current_win == old
            || !window::control::reovim_win_valid(
                old,
                &raw const crate::value::window::retired::reovim_window_control_host,
            )
        {
            return false;
        }
        reovim_diff_win_options(*w.current_win, true);
        reovim_diff_win_options(old, true);
        true
    }
}

pub(crate) unsafe fn diff_win_options(win: *mut c_void, add_buffer: bool) {
    unsafe { reovim_diff_win_options(win, add_buffer) }
}
