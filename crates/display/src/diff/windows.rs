//! Save and restore window-local settings when entering or leaving diff mode.
use super::{
    reovim_diff_buf_add, reovim_diff_buf_adjust, reovim_diff_buf_clear,
    retired::{DIFF_OPTION, SPLIT_COMMAND, diff_update_host},
    update_current_diff,
};
use crate::value::ex_command::ExCommand;
use crate::{
    fold,
    options::{self, GivenValue},
    upcalls_l6_screen::reovim_upcall_l6s_redraw_later,
};
use crate::{value::window, value::window::host};
use core::ffi::{CStr, c_void};
use reovim_base::arena::WindowId;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::diff_options::{
    FOLLOW_WRAP, diff_split_flags, format_diff_foldcolumn, horizontal_scroll_command,
    restored_fold_enabled, should_restore_wrap,
};
use reovim_base::live_state::DrawnExpression;
use reovim_base::option_text::{OptionText, StringOption};
use reovim_base::typed_refs::{FieldOffset, LiveWindow, LiveWindowMut, WindowTag, buf, win};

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
    options::set_value_or_report(DIFF_OPTION, GivenValue::Boolean(enable), 2);
    lock_buffer(buffer, -1);
    if let Some(old) = open_window(old) {
        host::set_current_win_and_buf(old);
    }
}

fn remember_text(
    window: &mut LiveWindowMut<'_>,
    current: FieldOffset<WindowTag, StringOption>,
    saved: FieldOffset<WindowTag, StringOption>,
) {
    let copy = OptionText::copy_of(&window.read_cstr_bytes(current));
    window.set_text(saved, Some(copy));
}

fn restore_text(
    window: &mut LiveWindowMut<'_>,
    current: FieldOffset<WindowTag, StringOption>,
    saved: FieldOffset<WindowTag, StringOption>,
    default: &[u8],
) {
    let copy = {
        let text = window.read_cstr_bytes(saved);
        OptionText::copy_of(if text.is_empty() { default } else { &text })
    };
    window.set_text(current, Some(copy));
}

/// Sets the options of `window` for diff mode, and adds its buffer when `add_buffer` is set.
pub fn diff_win_options(window: LiveWindow<'_>, add_buffer: bool) {
    // Updating the folds can run the function in 'diffexpr'.
    let kept = DrawnExpression::enter(Some(window));
    let old = reovim_base::live_state::current_window();
    reovim_base::live_state::set_current_window(Some(window));
    fold::reovim_fold_new_level();
    reovim_base::live_state::set_current_window(old);

    let mut win = window.to_mut();
    for (current, saved) in [
        (win::SCROLLBIND, win::saved::SCROLLBIND),
        (win::CURSORBIND, win::saved::CURSORBIND),
    ] {
        if win.read(win::DIFF) == 0 {
            let value = win.read(current);
            win.write(saved, value);
        }
        win.write(current, 1);
    }
    if reovim_base::diff_state::diff_flags() & FOLLOW_WRAP == 0 {
        if win.read(win::DIFF) == 0 {
            let wrap = win.read(win::WRAP);
            win.write(win::saved::WRAP, wrap);
        }
        win.write(win::WRAP, 0);
        win.write(win::SKIPCOL, 0);
    }
    if win.read(win::DIFF) == 0 {
        remember_text(&mut win, win::FOLDMETHOD, win::saved::FOLDMETHOD);
    }
    options::set_direct_in_window(
        win.as_ref(),
        crate::options::FOLDMETHOD_INDEX,
        GivenValue::Text(c"diff"),
        2,
        0,
    );

    if win.read(win::DIFF) == 0 {
        let enabled = win.read(win::FOLDENABLE);
        win.write(win::saved::FOLDENABLE, enabled);
        let level = win.read(win::FOLDLEVEL);
        win.write(win::saved::FOLDLEVEL, level);
        remember_text(&mut win, win::FOLDCOLUMN, win::saved::FOLDCOLUMN);
    }
    let diff_foldcolumn = reovim_base::editor_globals::diff_foldcolumn();
    win.set_text(
        win::FOLDCOLUMN,
        Some(OptionText::copy_of(
            &format_diff_foldcolumn(diff_foldcolumn)[..1],
        )),
    );
    win.write(win::FOLDENABLE, 1);
    win.write(win::FOLDLEVEL, 0);
    fold::update_all(&mut win);
    crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(win.as_ref());
    drop(kept);
    // Both of these run the OptionSet autocommands, which can close the window.
    let id = win.as_ref().id();
    drop(win);
    horizontal_scroll(true);
    let Some(window) = open_window(id) else {
        return;
    };
    window.to_mut().write(win::OPTION_DIFF_SAVED, 1);
    set_diff_option(window, true);
    let Some(window) = open_window(id) else {
        return;
    };
    if add_buffer
        && let Some(buffer) = window
            .buffer()
            .map(reovim_base::typed_refs::LiveBuffer::raw)
        && !reovim_diff_buf_add(buffer)
    {
        (diff_update_host().files.error)(4);
    }
    reovim_upcall_l6s_redraw_later(window, 40);
}

pub fn reovim_ex_diffthis() {
    if let Some(window) = reovim_base::live_state::current_window() {
        diff_win_options(window, true);
    }
}

fn restore_options(window: &mut LiveWindowMut<'_>) {
    for (current, saved) in [
        (win::SCROLLBIND, win::saved::SCROLLBIND),
        (win::CURSORBIND, win::saved::CURSORBIND),
    ] {
        if window.read(current) != 0 {
            let value = window.read(saved);
            window.write(current, value);
        }
    }
    let current_wrap = window.read(win::WRAP);
    if should_restore_wrap(
        reovim_base::diff_state::diff_flags(),
        current_wrap,
        window.read(win::saved::WRAP),
    ) {
        window.write(win::WRAP, 1);
        window.write(win::LEFTCOL, 0);
    }
    restore_text(window, win::FOLDMETHOD, win::saved::FOLDMETHOD, b"manual");
    restore_text(window, win::FOLDCOLUMN, win::saved::FOLDCOLUMN, b"0");
    if window.read(win::FOLDLEVEL) == 0 {
        let level = window.read(win::saved::FOLDLEVEL);
        window.write(win::FOLDLEVEL, level);
    }
    if let Some(enabled) = restored_fold_enabled(
        window.read(win::FOLDENABLE),
        fold::reovim_fold_method_manual(window.as_ptr()),
        window.read(win::saved::FOLDENABLE),
    ) {
        window.write(win::FOLDENABLE, enabled);
    }
    fold::update_all(window);
}

/// Ends diff mode in `window`, and tells whether it is still open: the OptionSet autocommands can
/// have closed it.
fn end_diff(window: LiveWindow<'_>) -> bool {
    let id = window.id();
    set_diff_option(window, false);
    let Some(window) = open_window(id) else {
        return false;
    };
    if window.read(win::OPTION_DIFF_SAVED) != 0 {
        restore_options(&mut window.to_mut());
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
    e.set_cmdidx(SPLIT_COMMAND);
    if let Some(mut current) = host::curwin_live_mut() {
        current.write(win::DIFF, 1);
    }
    crate::upcalls_l4_eval::reovim_upcall_l4e_do_exedit(e, old);
    if reovim_base::live_state::current_window_ptr() == old {
        return;
    }
    if let Some(window) = reovim_base::live_state::current_window() {
        diff_win_options(window, true);
    }
    if let Some(window) = open_window(old_window).filter(|_| in_this_tab(old_window)) {
        diff_win_options(window, true);
        if let Some(old_buffer) = old_buffer.get()
            && let Some(old_win) = open_window(old_window).filter(|_| in_this_tab(old_window))
        {
            let line = old_win.read(win::CURSOR).line;
            let mapped = super::reovim_diff_get_corresponding_line(old_buffer.raw(), line);
            if let Some(mut current) = host::curwin_live_mut() {
                let mut cursor = current.read(win::CURSOR);
                cursor.line = mapped;
                current.write(win::CURSOR, cursor);
            }
        }
    }
    let height = host::curwin().read(win::HEIGHT);
    window::scroll_to_fraction(host::curwin_live_mut(), height);
}

pub(super) fn open_patch(e: &mut ExCommand<'_>, old: *mut c_void, path: &CStr) -> bool {
    if !split_window() {
        return false;
    }
    e.set_cmdidx(SPLIT_COMMAND);
    e.with_arg(path.to_bytes(), |e| {
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_exedit(e, old);
    });
    if reovim_base::live_state::current_window_ptr() == old
        || !window::control::reovim_win_valid(old)
    {
        return false;
    }
    let old_window = LiveWindow::from_raw(old).and_then(LiveWindow::id);
    if let Some(window) = reovim_base::live_state::current_window() {
        diff_win_options(window, true);
    }
    if let Some(window) = open_window(old_window).filter(|_| in_this_tab(old_window)) {
        diff_win_options(window, true);
    }
    true
}
