//! Quit preconditions and suspend/sleep controllers compose Native services.
use super::{buffer_commands::reovim_cmd_autowrite_all, ranges::Exarg};
use crate::{
    autocmd::apply_autocmds,
    autocmd::retired::may_trigger_vim_suspend_resume,
    message::{FormatArg, semsg_fmt},
    upcalls_l6_ui::{
        reovim_upcall_l6u_busy_start as ui_busy_start, reovim_upcall_l6u_busy_stop as ui_busy_stop,
        reovim_upcall_l6u_flush as ui_flush,
    },
    value::{expression::evaluator::direct::set_vim_var_string, window::control::only_one_window},
};
use core::{ffi::c_void, ptr};

#[inline(always)]
pub(crate) fn offsets() -> *const usize {
    super::ex_docmd_retired::reovim_lifecycle_offsets.as_ptr()
}
#[inline(always)]
pub(crate) fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_lifecycle_ids.as_ptr()
}
#[inline(always)]
pub(crate) fn had_last() -> *const bool {
    crate::startup::globals_retired::arg_had_last
        .get()
        .cast_const()
        .cast::<bool>()
}
#[inline(always)]
pub(crate) fn quit_more() -> *mut i32 {
    super::ex_docmd_retired::quitmore.get()
}
#[inline(always)]
pub(crate) fn mapping_lock() -> *const i32 {
    crate::startup::globals_retired::expr_map_lock
        .get()
        .cast_const()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn interrupted() -> *const bool {
    crate::startup::globals_retired::got_int
        .get()
        .cast_const()
        .cast::<bool>()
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
pub unsafe fn empty(q: *mut c_void) -> bool {
    unsafe { crate::event::multiqueue::entry_multiqueue_empty(q.cast()) }
}
fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_lifecycle_ids[i]
}
use super::ranges::cur_buffer as buffer;
use super::ranges::cur_window as window;
unsafe fn arguments() -> i32 {
    unsafe {
        super::read_at(
            super::read_at(window(), self::offsets(), 0),
            self::offsets(),
            1,
        )
    }
}
/// # Safety
/// Current argument-list and confirmation state remain live across dialogs.
pub unsafe extern "C-unwind" fn reovim_cmd_check_more(message: bool, force: bool) -> i32 {
    unsafe {
        let n = arguments() - super::read_at::<i32>(window(), self::offsets(), 2) - 1;
        if !force
            && only_one_window()
            && arguments() > 1
            && !*self::had_last()
            && n > 0
            && *self::quit_more() == 0
        {
            if message {
                if (*super::buffer_commands::confirm() != 0
                    || *super::buffer_commands::modifier_flags() & id(0) != 0)
                    && !super::read_at::<*mut u8>(buffer(), self::offsets(), 3).is_null()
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
/// # Safety
/// Quit callbacks may close windows or lock buffers; current identities are revalidated.
pub unsafe extern "C-unwind" fn reovim_cmd_before_quit(
    w: *mut c_void,
    all: bool,
    force: bool,
) -> bool {
    unsafe {
        if *super::ex_docmd_retired::get_vim_var_str(id(1)) == 0 {
            set_vim_var_string(id(1), c"quit".as_ptr().cast(), 4);
        }
        apply_autocmds(
            id(2),
            ptr::null(),
            ptr::null(),
            false,
            super::read_at(w, self::offsets(), 4),
        );
        if !crate::command::ex_docmd_retired::win_valid(w)
            || super::ex_docmd_retired::curbuf_locked()
            || {
                let b = super::read_at::<*mut c_void>(w, self::offsets(), 4);
                super::read_at::<i32>(b, self::offsets(), 5) == 1
                    && super::read_at::<i32>(b, self::offsets(), 6) > 0
            }
        {
            set_vim_var_string(id(1), ptr::null(), -1);
            return true;
        }
        if all || (reovim_cmd_check_more(false, force) == 1 && only_one_window()) {
            apply_autocmds(id(3), ptr::null(), ptr::null(), false, buffer());
            if !crate::command::ex_docmd_retired::win_valid(w)
                || super::ex_docmd_retired::curbuf_locked()
                || (super::read_at::<i32>(buffer(), self::offsets(), 5) == 1
                    && super::read_at::<i32>(buffer(), self::offsets(), 6) > 0)
            {
                set_vim_var_string(id(1), ptr::null(), -1);
                return true;
            }
        }
        false
    }
}
/// # Safety
/// Exarg and command-window/text-lock globals follow Native quit-all preconditions.
pub unsafe extern "C-unwind" fn reovim_cmd_before_quit_all(e: *mut Exarg) -> i32 {
    unsafe {
        if reovim_base::editor_globals::cmdwin_type() != 0 {
            reovim_base::editor_globals::set_cmdwin_result(if (*e).forceit != 0 {
                id(4)
            } else {
                id(5)
            });
            return 0;
        }
        if crate::command::ex_docmd_retired::text_locked() {
            super::ex_docmd_retired::text_locked_msg();
            return 0;
        }
        i32::from(!reovim_cmd_before_quit(window(), true, (*e).forceit != 0))
    }
}
/// # Safety
/// Current buffer flags use Native BF_DUMMY and expression mapping lock state.
pub unsafe extern "C" fn reovim_cmd_expression_locked() -> bool {
    unsafe {
        *self::mapping_lock() > 0
            && super::read_at::<i32>(buffer(), self::offsets(), 7) & id(6) == 0
    }
}
/// # Safety
/// Suspend callbacks observe completed autowrite and original UI notification order.
pub unsafe extern "C-unwind" fn reovim_ex_stop(e: *mut Exarg) {
    unsafe {
        if (*e).forceit == 0 {
            reovim_cmd_autowrite_all();
        }
        may_trigger_vim_suspend_resume(true);
        super::ex_docmd_retired::ui_call_suspend();
        ui_flush();
    }
}
/// # Safety
/// Timeout and event queue services preserve LOOP_PROCESS_EVENTS_UNTIL ordering.
pub unsafe extern "C-unwind" fn reovim_cmd_sleep(msec: i64, hide: bool) {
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
            if *self::interrupted() {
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
        if *self::interrupted() {
            super::ex_docmd_retired::vpeekc();
        }
        if hide {
            ui_busy_stop();
        }
    }
}
/// # Safety
/// Ex sleep arguments obey Native milliseconds/seconds syntax and cursor lifetime.
pub unsafe extern "C-unwind" fn reovim_ex_sleep(e: *mut Exarg) {
    unsafe {
        if super::ex_docmd_retired::cursor_valid(window()) != 0 {
            super::ex_docmd_retired::setcursor_mayforce(window(), true);
        }
        let mut len = i64::from((*e).line2);
        match *(*e).arg {
            b'm' => {}
            0 => len *= 1000,
            _ => {
                semsg_fmt(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    &[FormatArg::Str((*e).arg)],
                );
                return;
            }
        }
        reovim_cmd_sleep(len, (*e).forceit != 0);
    }
}
