//! Save and restore window-local settings when entering or leaving diff mode.
use super::{
    reovim_diff_buf_add, reovim_diff_buf_adjust, reovim_diff_buf_clear, reovim_diff_clear,
    retired::diff_update_host,
    retired::{diff_tabs, diff_window_host},
};
use crate::{
    allocation::xstrdup,
    fold,
    options::{self, OptionData, OptionString, OptionValue, field, load, strings},
    upcalls_l6_screen::reovim_upcall_l6s_redraw_later,
};
use crate::{storage::buffer, value::abi_types::Exarg, value::window};
use core::{
    ffi::{CStr, c_char, c_void},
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

const FOLLOW_WRAP: i32 = 0x800;

unsafe fn copy_text(source: *const u8) -> *mut u8 {
    unsafe { xstrdup(source) }
}

unsafe fn release(text: *mut u8) {
    unsafe { strings::reovim_free_string_option(text) }
}

unsafe fn horizontal_scroll(enable: bool) {
    unsafe {
        if CStr::from_ptr(
            (*crate::startup::globals_retired::p_sbo
                .get()
                .cast_const()
                .cast::<*const c_char>())
            .cast(),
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
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(command.as_ptr().cast());
        }
    }
}

unsafe extern "C" fn reovim_set_diff_option(win: *mut c_void, enable: bool) {
    unsafe {
        let h = diff_window_host();
        let _tabs = diff_tabs();
        let old = *crate::value::window::host::current_win();
        *crate::value::window::host::current_win() = win;
        *crate::value::window::host::current_buf() =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::BUFFER)
                .cast();
        *field::<i32>(*crate::value::window::host::current_buf(), h.lock) += 1;
        options::reovim_set_option_value_give_err(
            h.diff_option,
            OptionValue {
                kind: 0,
                data: OptionData {
                    boolean: i32::from(enable),
                },
            },
            2,
        );
        *field::<i32>(*crate::value::window::host::current_buf(), h.lock) -= 1;
        *crate::value::window::host::current_win() = old;
        *crate::value::window::host::current_buf() =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(old)
                .read(reovim_state::typed_refs::win::BUFFER)
                .cast();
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

pub unsafe extern "C" fn reovim_diff_win_options(win: *mut c_void, add_buffer: bool) {
    unsafe {
        let tabs = diff_tabs();
        let h = diff_window_host();
        let old = *crate::value::window::host::current_win();
        *crate::value::window::host::current_win() = win;
        fold::reovim_fold_new_level();
        *crate::value::window::host::current_win() = old;

        for (current, saved) in [
            (crate::value::window::WIN_SCROLLBIND, h.scroll),
            (crate::value::window::WIN_CURSORBIND, h.cursor),
        ] {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::DIFF)
                == 0
            {
                *field::<i32>(win, saved) = load(win, current);
            }
            *field::<i32>(win, current) = 1;
        }
        if *tabs.flags & FOLLOW_WRAP == 0 {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::DIFF)
                == 0
            {
                *field::<i32>(win, h.wrap) =
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::WRAP);
            }
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::WRAP) = 0;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::SKIPCOL) = 0;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::DIFF)
            == 0
        {
            remember_text(win, crate::fold::host::method(), h.method);
        }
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
        );

        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::DIFF)
            == 0
        {
            *field::<i32>(win, h.enabled) = load(win, crate::fold::host::enabled());
            *field::<i64>(win, h.level) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::FOLDLEVEL);
            remember_text(win, crate::value::window::WIN_FOLDCOLUMN, h.column);
        }
        let column = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::FOLDCOLUMN);
        release(*column);
        let diff_foldcolumn = *crate::startup::globals_retired::diff_foldcolumn
            .get()
            .cast_const()
            .cast::<i32>();
        *column = copy_text(format_diff_foldcolumn(diff_foldcolumn).as_ptr());
        *field::<i32>(win, crate::fold::host::enabled()) = 1;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::FOLDLEVEL) = 0;
        fold::reovim_fold_update_all(win);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(win);
        horizontal_scroll(true);
        *field::<i32>(win, h.saved) = 1;
        reovim_set_diff_option(win, true);
        if add_buffer
            && !reovim_diff_buf_add(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                tabs,
            )
        {
            ((*diff_update_host().files).error)(4);
        }
        reovim_upcall_l6s_redraw_later(win, 40);
    }
}

/// Matches Neovim's `vim_snprintf(buf, 2, "%d", diff_foldcolumn)`:
/// emits the leading byte of the decimal representation of `value` followed by NUL.
fn format_diff_foldcolumn(value: i32) -> [u8; 2] {
    if value < 0 {
        return [b'-', 0];
    }
    let mut n = value as u32;
    while n >= 10 {
        n /= 10;
    }
    [b'0' + n as u8, 0]
}

pub(super) unsafe fn reovim_ex_diffthis() {
    unsafe {
        reovim_diff_win_options(*crate::value::window::host::current_win(), true);
    }
}

unsafe fn restore_options(win: *mut c_void) {
    unsafe {
        let tabs = diff_tabs();
        let h = diff_window_host();
        for (current, saved) in [
            (crate::value::window::WIN_SCROLLBIND, h.scroll),
            (crate::value::window::WIN_CURSORBIND, h.cursor),
        ] {
            if load::<i32>(win, current) != 0 {
                *field::<i32>(win, current) = load(win, saved);
            }
        }
        if *tabs.flags & FOLLOW_WRAP == 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::WRAP)
                == 0
            && load::<i32>(win, h.wrap) != 0
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::WRAP) = 1;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::LEFTCOL) = 0;
        }
        restore_text(win, crate::fold::host::method(), h.method, c"manual");
        restore_text(win, crate::value::window::WIN_FOLDCOLUMN, h.column, c"0");
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::FOLDLEVEL)
            == 0
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::FOLDLEVEL) = load(win, h.level);
        }
        if load::<i32>(win, crate::fold::host::enabled()) != 0 {
            *field::<i32>(win, crate::fold::host::enabled()) =
                if fold::reovim_fold_method_manual(win) {
                    0
                } else {
                    load(win, h.enabled)
                };
        }
        fold::reovim_fold_update_all(win);
    }
}

pub(super) unsafe fn reovim_ex_diffoff(force: bool) {
    unsafe {
        let tabs = diff_tabs();
        let mut any = false;
        let mut win = *crate::value::window::host::first_win();
        while !win.is_null() {
            if if force {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::DIFF)
                    != 0
            } else {
                win == *crate::value::window::host::current_win()
            } {
                reovim_set_diff_option(win, false);
                if load::<i32>(win, diff_window_host().saved) != 0 {
                    restore_options(win);
                }
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::TOPFILL) = 0;
                crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(win);
                if !reovim_diff_buf_adjust(win, tabs) {
                    ((*diff_update_host().files).error)(4);
                }
            }
            any |= reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::DIFF)
                != 0;
            win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        if force {
            reovim_diff_buf_clear(tabs);
        }
        if !any {
            *diff_update_host().pending = false;
            let tab = *crate::value::window::host::current_tab();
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
        window::reovim_win_split(0, flags) != 0
    }
}

pub unsafe extern "C" fn reovim_ex_diffsplit(e: *mut Exarg) {
    unsafe {
        let tabs = diff_tabs();
        let old = *crate::value::window::host::current_win();
        let mut reference = MaybeUninit::<buffer::Reference>::uninit();
        buffer::reovim_buffer_reference(
            reference.as_mut_ptr(),
            *crate::value::window::host::current_buf(),
        );
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(old);
        window::reovim_set_fraction(*crate::value::window::host::current_win());
        if !split_window() {
            return;
        }
        (*e).cmdidx = diff_window_host().split_command;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .field(reovim_state::typed_refs::win::DIFF) = 1;
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_exedit(e, old);
        if *crate::value::window::host::current_win() == old {
            return;
        }
        reovim_diff_win_options(*crate::value::window::host::current_win(), true);
        if window::control::reovim_win_valid(old) {
            reovim_diff_win_options(old, true);
            if window::reovim_bufref_valid(reference.as_mut_ptr().cast()) {
                let line = load::<i32>(old, crate::value::window::host::win_cursor());
                let mapped = super::reovim_diff_get_corresponding_line(
                    (*reference.as_ptr()).buffer,
                    line,
                    tabs,
                );
                *field::<i32>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::host::win_cursor(),
                ) = mapped;
            }
        }
        let current = *crate::value::window::host::current_win();
        window::reovim_scroll_to_fraction(
            current,
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                .read(reovim_state::typed_refs::win::HEIGHT),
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
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_exedit(e, old);
        if *crate::value::window::host::current_win() == old
            || !window::control::reovim_win_valid(old)
        {
            return false;
        }
        reovim_diff_win_options(*crate::value::window::host::current_win(), true);
        reovim_diff_win_options(old, true);
        true
    }
}

pub(crate) unsafe fn diff_win_options(win: *mut c_void, add_buffer: bool) {
    unsafe { reovim_diff_win_options(win, add_buffer) }
}
