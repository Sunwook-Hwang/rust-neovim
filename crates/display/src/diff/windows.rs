//! Save and restore window-local settings when entering or leaving diff mode.
use super::{
    reovim_diff_buf_add, reovim_diff_buf_adjust, reovim_diff_buf_clear,
    retired::{diff_update_host, diff_window_host},
    update_current_diff,
};
use crate::{
    allocation::xstrdup as copy_text,
    fold,
    options::{
        self, OptionData, OptionString, OptionValue, field, load,
        strings::reovim_free_string_option as release,
    },
    upcalls_l6_screen::reovim_upcall_l6s_redraw_later,
};
use crate::{storage::buffer, value::abi_types::Exarg, value::window};
use core::{
    ffi::{CStr, c_char, c_void},
    mem::MaybeUninit,
};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::diff_options::{
    FOLLOW_WRAP, diff_split_flags, format_diff_foldcolumn, horizontal_scroll_command,
    restored_fold_enabled, should_restore_wrap,
};
use reovim_base::typed_refs::{BufferRef, LiveWindow};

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
}

fn horizontal_scroll(enable: bool) {
    let sbo = reovim_base::option_values::SCROLLOPT.read();
    if let Some(command) = horizontal_scroll_command(sbo.to_bytes(), enable) {
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(command);
    }
}

fn reovim_set_diff_option(win: *mut c_void, enable: bool) {
    // SAFETY: `win` is a live `win_T` pointer on the main editor thread.
    unsafe {
        let h = diff_window_host();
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

fn remember_text(win: *mut c_void, current: usize, saved: usize) {
    // SAFETY: `win` is a live `win_T` with verified option offsets `current` and `saved`.
    unsafe {
        let dest = field::<*mut u8>(win, saved);
        if load::<i32>(win, diff_window_host().saved) != 0 {
            release(*dest);
        }
        *dest = copy_text(load(win, current));
    }
}

fn restore_text(win: *mut c_void, current: usize, saved: usize, default: &CStr) {
    // SAFETY: `win` is a live `win_T` with verified option offsets `current` and `saved`.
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
    // SAFETY: Caller passes a live `win_T` pointer on the main editor thread.
    unsafe {
        let h = diff_window_host();
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
        let old = *crate::value::window::host::current_win();
        *crate::value::window::host::current_win() = win;
        fold::reovim_fold_new_level();
        *crate::value::window::host::current_win() = old;

        for (current, saved) in [
            (crate::value::window::WIN_SCROLLBIND, h.scroll),
            (crate::value::window::WIN_CURSORBIND, h.cursor),
        ] {
            if win_ref.read(reovim_state::typed_refs::win::DIFF) == 0 {
                *field::<i32>(win, saved) = load(win, current);
            }
            *field::<i32>(win, current) = 1;
        }
        if reovim_base::diff_state::diff_flags() & FOLLOW_WRAP == 0 {
            if win_ref.read(reovim_state::typed_refs::win::DIFF) == 0 {
                *field::<i32>(win, h.wrap) = win_ref.read(reovim_state::typed_refs::win::WRAP);
            }
            *win_ref.field(reovim_state::typed_refs::win::WRAP) = 0;
            *win_ref.field(reovim_state::typed_refs::win::SKIPCOL) = 0;
        }
        if win_ref.read(reovim_state::typed_refs::win::DIFF) == 0 {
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

        if win_ref.read(reovim_state::typed_refs::win::DIFF) == 0 {
            *field::<i32>(win, h.enabled) = load(win, crate::fold::host::enabled());
            *field::<i64>(win, h.level) = win_ref.read(reovim_state::typed_refs::win::FOLDLEVEL);
            remember_text(win, crate::value::window::WIN_FOLDCOLUMN, h.column);
        }
        let column = win_ref.field(reovim_state::typed_refs::win::FOLDCOLUMN);
        release(*column);
        let diff_foldcolumn = reovim_base::editor_globals::diff_foldcolumn();
        *column = copy_text(format_diff_foldcolumn(diff_foldcolumn).as_ptr());
        *field::<i32>(win, crate::fold::host::enabled()) = 1;
        *win_ref.field(reovim_state::typed_refs::win::FOLDLEVEL) = 0;
        fold::update_all(&mut win_ref.as_live_mut());
        crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(win_ref.as_live());
        horizontal_scroll(true);
        *field::<i32>(win, h.saved) = 1;
        reovim_set_diff_option(win, true);
        if add_buffer
            && let Some(buffer) =
                BufferRef::from_raw(win_ref.read(reovim_state::typed_refs::win::BUFFER).cast())
            && !reovim_diff_buf_add(buffer)
        {
            (diff_update_host().files.error)(4);
        }
        reovim_upcall_l6s_redraw_later(win_ref.as_live(), 40);
    }
}

pub(super) fn reovim_ex_diffthis() {
    // SAFETY: Main-thread `:diffthis` on `curwin`.
    unsafe {
        reovim_diff_win_options(*crate::value::window::host::current_win(), true);
    }
}

fn restore_options(win: *mut c_void) {
    // SAFETY: Caller passes a live window pointer `win` whose saved diff option fields are initialized.
    unsafe {
        let h = diff_window_host();
        for (current, saved) in [
            (crate::value::window::WIN_SCROLLBIND, h.scroll),
            (crate::value::window::WIN_CURSORBIND, h.cursor),
        ] {
            if load::<i32>(win, current) != 0 {
                *field::<i32>(win, current) = load(win, saved);
            }
        }
        let current_wrap = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::WRAP);
        if should_restore_wrap(
            reovim_base::diff_state::diff_flags(),
            current_wrap,
            load::<i32>(win, h.wrap),
        ) {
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
        if let Some(enabled) = restored_fold_enabled(
            load::<i32>(win, crate::fold::host::enabled()),
            fold::reovim_fold_method_manual(win),
            load(win, h.enabled),
        ) {
            *field::<i32>(win, crate::fold::host::enabled()) = enabled;
        }
        fold::update_all(
            &mut reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).as_live_mut(),
        );
    }
}

pub(super) fn reovim_ex_diffoff(force: bool) {
    // SAFETY: Main-thread `:diffoff` walking the live window list.
    unsafe {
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
                crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).as_live(),
                );
                if !LiveWindow::from_raw(win).is_some_and(reovim_diff_buf_adjust) {
                    (diff_update_host().files.error)(4);
                }
            }
            any |= reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::DIFF)
                != 0;
            win = reovim_state::typed_refs::LiveWindow::from_raw(win)
                .and_then(|win| win.next())
                .map_or(core::ptr::null_mut(), |win| win.as_ptr());
        }
        if force {
            reovim_diff_buf_clear();
        }
        if !any {
            reovim_base::diff_state::set_diff_pending(false);
            update_current_diff(|diff| {
                diff.invalid.set(false);
                diff.update = false;
                diff.blocks.clear();
            });
            horizontal_scroll(false);
        }
    }
}

fn split_window() -> bool {
    crate::value::window::host::set_tab_modifier(0);
    let flags = diff_split_flags(reovim_base::diff_state::diff_flags());
    window::reovim_win_split(0, flags) != 0
}

pub unsafe extern "C-unwind" fn reovim_ex_diffsplit(e: *mut Exarg) {
    // SAFETY: Caller passes a valid `Exarg` pointer on the main editor thread.
    unsafe {
        let old = *crate::value::window::host::current_win();
        let old_buffer = BufferNumber::of_opt(crate::value::window::host::curbuf_live());
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(
            crate::value::window::host::curwin(),
        );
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
            if let Some(old_buffer) = old_buffer.get() {
                let line = load::<i32>(old, crate::value::window::host::win_cursor());
                let mapped = super::reovim_diff_get_corresponding_line(old_buffer.raw(), line);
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

pub(super) fn open_patch(e: *mut Exarg, old: *mut c_void, path: *mut u8) -> bool {
    // SAFETY: Caller passes live `Exarg`, `old` window, and NUL-terminated `path`.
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

pub(crate) use reovim_diff_win_options as diff_win_options;
