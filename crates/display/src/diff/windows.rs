//! Save and restore window-local settings when entering or leaving diff mode.
use super::{
    reovim_diff_buf_add, reovim_diff_buf_adjust, reovim_diff_buf_clear,
    retired::{diff_update_host, diff_window_host},
    update_current_diff,
};
use crate::value::ex_command::ExCommand;
use crate::{
    allocation::xstrdup as copy_text,
    fold,
    options::{
        self, OptionData, OptionString, OptionValue, field, load,
        strings::reovim_free_string_option as release,
    },
    upcalls_l6_screen::reovim_upcall_l6s_redraw_later,
};
use crate::{storage::buffer, value::abi_types::Exarg, value::window, value::window::host};
use core::{
    ffi::{CStr, c_char, c_void},
    mem::MaybeUninit,
};
use reovim_base::arena::WindowId;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::diff_options::{
    FOLLOW_WRAP, diff_split_flags, format_diff_foldcolumn, horizontal_scroll_command,
    restored_fold_enabled, should_restore_wrap,
};
use reovim_base::live_state::DrawnExpression;
use reovim_base::option_text::OptionText;
use reovim_base::typed_refs::{BufferRef, LiveWindow, buf, win};

pub(super) struct SavedOptions {
    pub(super) saved: usize,
    pub(super) scroll: usize,
    pub(super) cursor: usize,
    pub(super) wrap: usize,
    pub(super) method: usize,
    pub(super) enabled: usize,
    pub(super) level: usize,
    pub(super) column: usize,
    pub(super) diff_option: i32,
    pub(super) split_command: i32,
}

fn horizontal_scroll(enable: bool) {
    let sbo = reovim_base::option_values::SCROLLOPT.read();
    if let Some(command) = horizontal_scroll_command(sbo.to_bytes(), enable) {
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(command);
    }
}

/// The window `id`, unless an autocommand has closed it. A closed window keeps its memory until the
/// autocommands are done, so only the tab pages tell.
fn open_window(id: Option<WindowId>) -> Option<LiveWindow<'static>> {
    reovim_base::live_state::all_windows().find(|window| window.id() == id)
}

/// Whether the window `id` is open in the current tab page.
fn in_this_tab(id: Option<WindowId>) -> bool {
    open_window(id).is_some_and(|window| window::control::reovim_win_valid(window.as_ptr()))
}

/// Adds `by` to the count that keeps `buffer` in its window.
fn lock_buffer(buffer: BufferNumber, by: i32) {
    if let Some(mut buffer) = buffer.get_mut() {
        let locks = buffer.read(buf::READ_LOCK);
        buffer.write(buf::READ_LOCK, locks + by);
    }
}

/// Sets 'diff' in `window`. The OptionSet autocommands can close any window; when the current window
/// is gone afterwards, the one that took its place stays the current window.
fn set_diff_option(window: LiveWindow<'_>, enable: bool) {
    let old = host::curwin_live().and_then(LiveWindow::id);
    let buffer = BufferNumber::of_opt(window.buffer());
    host::set_current_win_and_buf(window);
    lock_buffer(buffer, 1);
    // SAFETY: 'diff' takes a boolean value.
    unsafe {
        options::reovim_set_option_value_give_err(
            diff_window_host().diff_option,
            OptionValue {
                kind: 0,
                data: OptionData {
                    boolean: i32::from(enable),
                },
            },
            2,
        );
    }
    lock_buffer(buffer, -1);
    if let Some(old) = open_window(old) {
        host::set_current_win_and_buf(old);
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
        // Updating the folds can run the function in 'diffexpr'.
        let kept = DrawnExpression::enter(LiveWindow::from_raw(win));
        let old = reovim_base::live_state::current_window_ptr();
        reovim_base::live_state::set_current_window(reovim_base::typed_refs::LiveWindow::from_raw(
            win,
        ));
        fold::reovim_fold_new_level();
        reovim_base::live_state::set_current_window(reovim_base::typed_refs::LiveWindow::from_raw(
            old,
        ));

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
        let diff_foldcolumn = reovim_base::editor_globals::diff_foldcolumn();
        win_ref.as_live_mut().set_text(
            reovim_state::typed_refs::win::FOLDCOLUMN,
            Some(OptionText::copy_of(
                CStr::from_ptr(format_diff_foldcolumn(diff_foldcolumn).as_ptr().cast()).to_bytes(),
            )),
        );
        *field::<i32>(win, crate::fold::host::enabled()) = 1;
        *win_ref.field(reovim_state::typed_refs::win::FOLDLEVEL) = 0;
        fold::update_all(&mut win_ref.as_live_mut());
        crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(win_ref.as_live());
        drop(kept);
        // Both of these run the OptionSet autocommands, which can close the window.
        let id = win_ref.as_live().id();
        horizontal_scroll(true);
        let Some(window) = open_window(id) else {
            return;
        };
        *field::<i32>(win, h.saved) = 1;
        set_diff_option(window, true);
        if open_window(id).is_none() {
            return;
        }
        if add_buffer
            && let Some(buffer) = win_ref
                .as_live()
                .buffer()
                .map(reovim_base::typed_refs::LiveBuffer::raw)
            && !reovim_diff_buf_add(buffer)
        {
            (diff_update_host().files.error)(4);
        }
        reovim_upcall_l6s_redraw_later(win_ref.as_live(), 40);
    }
}

pub fn reovim_ex_diffthis() {
    // SAFETY: Main-thread `:diffthis` on `curwin`.
    unsafe {
        reovim_diff_win_options(reovim_base::live_state::current_window_ptr(), true);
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

/// Ends diff mode in `window`, and tells whether it is still open: the OptionSet autocommands can
/// have closed it.
fn end_diff(window: LiveWindow<'_>) -> bool {
    let id = window.id();
    set_diff_option(window, false);
    let Some(window) = open_window(id) else {
        return false;
    };
    // SAFETY: `window` is open, so its saved diff options can be read and set.
    unsafe {
        if load::<i32>(window.as_ptr(), diff_window_host().saved) != 0 {
            restore_options(window.as_ptr());
        }
    }
    if let Some(mut window) = id.and_then(WindowId::live_mut) {
        window.write(win::TOPFILL, 0);
    }
    crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(window);
    if !reovim_diff_buf_adjust(window) {
        (diff_update_host().files.error)(4);
    }
    true
}

pub(super) fn reovim_ex_diffoff(force: bool) {
    let mut any = false;
    let current = host::curwin_live().and_then(LiveWindow::id);
    let windows: Vec<_> = reovim_base::live_state::windows()
        .map(LiveWindow::id)
        .collect();
    for id in windows {
        let Some(window) = open_window(id) else {
            continue;
        };
        let chosen = if force {
            window.read(win::DIFF) != 0
        } else {
            id == current
        };
        any |= (!chosen || end_diff(window)) && window.read(win::DIFF) != 0;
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

fn split_window() -> bool {
    crate::value::window::host::set_tab_modifier(0);
    let flags = diff_split_flags(reovim_base::diff_state::diff_flags());
    window::reovim_win_split(0, flags) != 0
}

pub fn reovim_ex_diffsplit(e: &mut ExCommand<'_>) {
    // SAFETY: The current window is live on the main editor thread.
    unsafe {
        let old = reovim_base::live_state::current_window_ptr();
        let old_window = host::curwin_live().and_then(LiveWindow::id);
        let old_buffer = BufferNumber::of_opt(crate::value::window::host::curbuf_live());
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(
            crate::value::window::host::curwin(),
        );
        window::set_fraction_opt(crate::value::window::host::curwin_live_mut());
        if !split_window() {
            return;
        }
        e.set_cmdidx(diff_window_host().split_command);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            reovim_base::live_state::current_window_ptr(),
        )
        .field(reovim_state::typed_refs::win::DIFF) = 1;
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_exedit(e, old);
        if reovim_base::live_state::current_window_ptr() == old {
            return;
        }
        reovim_diff_win_options(reovim_base::live_state::current_window_ptr(), true);
        if in_this_tab(old_window) {
            reovim_diff_win_options(old, true);
            if let Some(old_buffer) = old_buffer.get()
                && in_this_tab(old_window)
            {
                let line = load::<i32>(old, crate::value::window::host::win_cursor());
                let mapped = super::reovim_diff_get_corresponding_line(old_buffer.raw(), line);
                *field::<i32>(
                    reovim_base::live_state::current_window_ptr(),
                    crate::value::window::host::win_cursor(),
                ) = mapped;
            }
        }
        let height = host::curwin().read(reovim_state::typed_refs::win::HEIGHT);
        window::scroll_to_fraction(host::curwin_live_mut(), height);
    }
}

pub(super) fn open_patch(e: &mut ExCommand<'_>, old: *mut c_void, path: &CStr) -> bool {
    // SAFETY: Caller passes the live window `old`.
    unsafe {
        if !split_window() {
            return false;
        }
        e.set_cmdidx(diff_window_host().split_command);
        e.with_arg(&mut path.to_bytes_with_nul().to_vec(), |e| {
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_exedit(e, old);
        });
        if reovim_base::live_state::current_window_ptr() == old
            || !window::control::reovim_win_valid(old)
        {
            return false;
        }
        let old_window = LiveWindow::from_raw(old).and_then(LiveWindow::id);
        reovim_diff_win_options(reovim_base::live_state::current_window_ptr(), true);
        if in_this_tab(old_window) {
            reovim_diff_win_options(old, true);
        }
        true
    }
}

pub(crate) use reovim_diff_win_options as diff_win_options;
