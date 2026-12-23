//! Quit preconditions and suspend/sleep controllers compose Native services.
use super::{buffer_commands::reovim_cmd_autowrite_all, ranges::Exarg};
use crate::{
    autocmd::apply_autocmds,
    autocmd::retired::may_trigger_vim_suspend_resume,
    message::{FormatArg, semsg_fmt},
    upcalls_ui::{
        reovim_upcall_l6u_busy_start as ui_busy_start, reovim_upcall_l6u_busy_stop as ui_busy_stop,
        reovim_upcall_l6u_c_suspend as ui_call_suspend, reovim_upcall_l6u_flush as ui_flush,
    },
    value::{expression::evaluator::direct::set_vim_var_string, window::control::only_one_window},
};
use core::{ffi::c_void, ptr};
use reovim_features::ex_command::ExCommand;

#[inline(always)]
pub(crate) fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_lifecycle_ids.as_ptr()
}
#[inline(always)]
pub(crate) fn quit_more() -> *mut i32 {
    super::ex_docmd_retired::quitmore_ptr()
}
#[inline(always)]
pub(crate) fn loop_() -> *mut c_void {
    (crate::startup::globals_retired::main_loop
        .get()
        .cast::<u8>())
    .cast()
}
#[inline(always)]
pub(crate) fn events() -> *const *mut c_void {
    (crate::startup::globals_retired::main_loop
        .get()
        .cast_const()
        .cast::<u8>())
    .wrapping_add(1072)
    .cast()
}
#[inline(always)]
pub(crate) fn empty(q: *mut c_void) -> bool {
    // SAFETY: `q` is a live `MultiQueue*` on the editor main thread.
    unsafe { crate::event::multiqueue::entry_multiqueue_empty(q.cast()) }
}
fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_lifecycle_ids[i]
}
use super::ranges::cur_buffer as buffer;
use super::ranges::cur_window as window;
use reovim_features::upcall_exports::{
    reovim_upcall_feat_cmp_curbuf_locked as curbuf_locked,
    reovim_upcall_feat_cmp_text_locked as text_locked,
};
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, WindowRef, buf, win};
fn arguments() -> i32 {
    super::ranges::win_arglist_len(window())
}
/// # Safety
/// Current argument-list and confirmation state remain live across dialogs.
pub fn reovim_cmd_check_more(message: bool, force: bool) -> i32 {
    // SAFETY: Main-thread `curwin` and arglist state are initialized.
    unsafe {
        let n = arguments()
            - crate::command::ranges::live_window().read(reovim_state::typed_refs::win::ARG_INDEX)
            - 1;
        if !force
            && only_one_window()
            && arguments() > 1
            && !reovim_base::editor_globals::arg_had_last()
            && n > 0
            && *self::quit_more() == 0
        {
            if message {
                if (reovim_base::option_values::CONFIRM.get()
                    || super::buffer_commands::modifier_flags() & id(0) != 0)
                    && !crate::command::ranges::live_buffer()
                        .read(reovim_state::typed_refs::buf::FNAME)
                        .is_null()
                {
                    return i32::from(
                        super::ex_docmd_retired::reovim_lifecycle_confirm_more(n) == 2,
                    );
                }
                semsg_fmt(
                    if n == 1 {
                        c"E173: %llu more file to edit".as_ptr().cast()
                    } else {
                        c"E173: %llu more files to edit".as_ptr().cast()
                    },
                    &[FormatArg::Unsigned(n as u64)],
                );
                *self::quit_more() = 2;
            }
            return 0;
        }
        1
    }
}
/// Leaves the editor.
pub(crate) fn exit_editor(status: i32) -> ! {
    // SAFETY: Leaving the editor from its main thread.
    unsafe { crate::event::lifecycle::leave::getout(status) }
}
/// Whether a text lock forbids the command, which is then reported.
pub(crate) fn report_text_lock() -> bool {
    let locked = text_locked();
    if locked {
        // SAFETY: The message needs only the editor main thread.
        unsafe { super::ex_docmd_retired::text_locked_msg() };
    }
    locked
}
/// Whether `win` is gone after an autocommand, or its buffer may not be left now.
fn quit_became_impossible(win: WindowRef, buffer_of: impl Fn() -> *mut c_void) -> bool {
    if !crate::command::ex_docmd_retired::win_valid(win.as_ptr()) || curbuf_locked() {
        return true;
    }
    // SAFETY: A valid window shows a live buffer.
    unsafe { LiveBuffer::from_raw(buffer_of()) }
        .is_some_and(|b| b.read(buf::WINDOWS) == 1 && b.read(buf::LOCKED) > 0)
}
/// Triggers QuitPre, and ExitPre when the editor is about to exit. Returns whether the quit must
/// stop, because an autocommand closed `win` or its buffer is locked.
pub(crate) fn quit_is_vetoed(win: LiveWindow<'_>, all: bool, force: bool) -> bool {
    let buffer_of_win = || win.read(win::BUFFER);
    // SAFETY: The reason is a static string of 4 bytes, or null to clear it, and the buffers
    // handed to the autocommands are live.
    unsafe {
        if *super::ex_docmd_retired::get_vim_var_str(id(1)) == 0 {
            set_vim_var_string(id(1), c"quit".as_ptr().cast(), 4);
        }
        apply_autocmds(id(2), ptr::null(), ptr::null(), false, buffer_of_win());
        let mut vetoed = quit_became_impossible(win.raw(), buffer_of_win);
        if !vetoed && (all || (reovim_cmd_check_more(false, force) == 1 && only_one_window())) {
            apply_autocmds(id(3), ptr::null(), ptr::null(), false, buffer());
            vetoed = quit_became_impossible(win.raw(), buffer);
        }
        if vetoed {
            set_vim_var_string(id(1), ptr::null(), -1);
        }
        vetoed
    }
}
/// Whether `:qall` and its kin may go on: not in the command-line window, no text lock, and no
/// QuitPre or ExitPre autocommand that took the window away.
pub(crate) fn reovim_cmd_before_quit_all(force: bool) -> bool {
    if reovim_base::editor_globals::cmdwin_type() != 0 {
        reovim_base::editor_globals::set_cmdwin_result(if force { id(4) } else { id(5) });
        return false;
    }
    if report_text_lock() {
        return false;
    }
    !quit_is_vetoed(super::ranges::live_window(), true, force)
}
pub extern "C" fn reovim_cmd_expression_locked() -> bool {
    reovim_base::editor_globals::expr_map_lock() > 0
        && crate::command::ranges::live_buffer().read(reovim_state::typed_refs::buf::FLAGS) & id(6)
            == 0
}
pub(crate) fn reovim_ex_stop(e: &mut ExCommand<'_>) {
    if e.forceit == 0 {
        reovim_cmd_autowrite_all();
    }
    // SAFETY: The autocommands run on the editor main thread, between two commands.
    unsafe { may_trigger_vim_suspend_resume(true) };
    ui_call_suspend();
    ui_flush();
}
/// # Safety
/// Timeout and event queue services preserve LOOP_PROCESS_EVENTS_UNTIL ordering.
pub extern "C-unwind" fn reovim_cmd_sleep(msec: i64, hide: bool) {
    unsafe {
        if hide {
            ui_busy_start();
        }
        ui_flush();
        let mut remaining = msec;
        let mut before = if remaining > 0 {
            super::ex_docmd_retired::os_hrtime()
        } else {
            0
        };
        loop {
            // Native polling/command callbacks can mutate the shared interrupt flag.
            if reovim_base::editor_globals::got_int() {
                break;
            }
            let queue = *self::events();
            if !queue.is_null() && !self::empty(queue) {
                super::ex_docmd_retired::multiqueue_process_events(queue.cast());
            } else {
                super::ex_docmd_retired::loop_poll_events(self::loop_(), remaining);
            }
            if remaining == 0 {
                break;
            } else if remaining > 0 {
                let now = super::ex_docmd_retired::os_hrtime();
                remaining = remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i64);
                before = now;
                if remaining <= 0 {
                    break;
                }
            }
        }
        if reovim_base::editor_globals::got_int() {
            super::ex_docmd_retired::vpeekc();
        }
        if hide {
            ui_busy_stop();
        }
    }
}
pub(crate) fn reovim_ex_sleep(e: &mut ExCommand<'_>) {
    // SAFETY: The current window is live.
    unsafe {
        if super::ex_docmd_retired::cursor_valid(window()) != 0 {
            super::ex_docmd_retired::setcursor_mayforce(window(), true);
        }
    }
    let unit = match e.arg().first() {
        Some(b'm') => 1,
        None => 1000,
        Some(_) => {
            super::services::emsg_with_arg(b"E475: Invalid argument: ", e.arg(), b"");
            return;
        }
    };
    reovim_cmd_sleep(i64::from(e.line2) * unit, e.forceit != 0);
}
