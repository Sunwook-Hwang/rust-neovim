//! Quit preconditions and suspend/sleep controllers compose Native services.
use super::{
    buffer_commands::{BufferCommandHost, reovim_cmd_autowrite_all},
    navigation::NavigationHost,
    ranges::{Exarg, RangeHost},
};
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
#[repr(C)]
pub struct LifecycleHost(pub u8);
impl LifecycleHost {
    #[inline(always)]
    pub(crate) fn range(&self) -> *const RangeHost {
        &raw const super::ex_docmd_retired::reovim_ex_range_host
    }
    #[inline(always)]
    pub(crate) fn navigation(&self) -> *const NavigationHost {
        &raw const super::ex_docmd_retired::reovim_ex_navigation_host
    }
    #[inline(always)]
    pub(crate) fn buffers(&self) -> *const BufferCommandHost {
        &raw const super::ex_cmds_retired::reovim_buffer_command_host
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        super::ex_docmd_retired::reovim_lifecycle_offsets.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        super::ex_docmd_retired::reovim_lifecycle_ids.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn had_last(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::arg_had_last).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn quit_more(&self) -> *mut i32 {
        &raw mut super::ex_docmd_retired::quitmore
    }
    #[inline(always)]
    pub(crate) fn mapping_lock(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::expr_map_lock).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn interrupted(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::got_int).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn loop_(&self) -> *mut c_void {
        ((&raw mut crate::startup::globals_retired::main_loop).cast::<u8>()).cast()
    }
    #[inline(always)]
    pub(crate) fn events(&self) -> *const *mut c_void {
        ((&raw const crate::startup::globals_retired::main_loop).cast::<u8>())
            .wrapping_add(1072)
            .cast()
    }
    #[inline(always)]
    pub(crate) unsafe fn empty(&self, q: *mut c_void) -> bool {
        unsafe { crate::event::multiqueue::entry_multiqueue_empty(q.cast()) }
    }
}
unsafe fn id(h: &LifecycleHost, i: usize) -> i32 {
    unsafe { *h.ids().add(i) }
}
unsafe fn field<T: Copy>(p: *mut c_void, i: usize, h: &LifecycleHost) -> T {
    unsafe { *p.cast::<u8>().add(*h.offsets().add(i)).cast::<T>() }
}
unsafe fn window(h: &LifecycleHost) -> *mut c_void {
    unsafe { *(*h.range()).window() }
}
unsafe fn buffer(h: &LifecycleHost) -> *mut c_void {
    unsafe { *(*h.range()).buffer() }
}
unsafe fn arguments(h: &LifecycleHost) -> i32 {
    unsafe { field(field(window(h), 0, h), 1, h) }
}
/// # Safety
/// Current argument-list and confirmation state remain live across dialogs.
pub unsafe extern "C-unwind" fn reovim_cmd_check_more(
    message: bool,
    force: bool,
    host: *const LifecycleHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let n = arguments(h) - field::<i32>(window(h), 2, h) - 1;
        if !force
            && only_one_window()
            && arguments(h) > 1
            && !*h.had_last()
            && n > 0
            && *h.quit_more() == 0
        {
            if message {
                let b = &*h.buffers();
                if (*b.confirm() != 0 || *b.modifier_flags() & id(h, 0) != 0)
                    && !field::<*mut u8>(buffer(h), 3, h).is_null()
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
                *h.quit_more() = 2;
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
    host: *const LifecycleHost,
) -> bool {
    unsafe {
        let h = &*host;
        let _nav = &*h.navigation();
        if *super::ex_docmd_retired::get_vim_var_str(id(h, 1)) == 0 {
            set_vim_var_string(id(h, 1), c"quit".as_ptr().cast(), 4);
        }
        apply_autocmds(id(h, 2), ptr::null(), ptr::null(), false, field(w, 4, h));
        if !crate::command::ex_docmd_retired::win_valid(w)
            || super::ex_docmd_retired::curbuf_locked()
            || {
                let b = field::<*mut c_void>(w, 4, h);
                field::<i32>(b, 5, h) == 1 && field::<i32>(b, 6, h) > 0
            }
        {
            set_vim_var_string(id(h, 1), ptr::null(), -1);
            return true;
        }
        if all || (reovim_cmd_check_more(false, force, host) == 1 && only_one_window()) {
            apply_autocmds(id(h, 3), ptr::null(), ptr::null(), false, buffer(h));
            if !crate::command::ex_docmd_retired::win_valid(w)
                || super::ex_docmd_retired::curbuf_locked()
                || (field::<i32>(buffer(h), 5, h) == 1 && field::<i32>(buffer(h), 6, h) > 0)
            {
                set_vim_var_string(id(h, 1), ptr::null(), -1);
                return true;
            }
        }
        false
    }
}
/// # Safety
/// Exarg and command-window/text-lock globals follow Native quit-all preconditions.
pub unsafe extern "C-unwind" fn reovim_cmd_before_quit_all(
    e: *mut Exarg,
    host: *const LifecycleHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let nav = &*h.navigation();
        if *nav.command_window_type() != 0 {
            *nav.command_window_result() = if (*e).forceit != 0 {
                id(h, 4)
            } else {
                id(h, 5)
            };
            return 0;
        }
        if crate::command::ex_docmd_retired::text_locked() {
            super::ex_docmd_retired::text_locked_msg();
            return 0;
        }
        i32::from(!reovim_cmd_before_quit(
            window(h),
            true,
            (*e).forceit != 0,
            host,
        ))
    }
}
/// # Safety
/// Current buffer flags use Native BF_DUMMY and expression mapping lock state.
pub unsafe extern "C" fn reovim_cmd_expression_locked(host: *const LifecycleHost) -> bool {
    unsafe {
        let h = &*host;
        *h.mapping_lock() > 0 && field::<i32>(buffer(h), 7, h) & id(h, 6) == 0
    }
}
/// # Safety
/// Suspend callbacks observe completed autowrite and original UI notification order.
pub unsafe extern "C-unwind" fn reovim_ex_stop(e: *mut Exarg, host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        if (*e).forceit == 0 {
            reovim_cmd_autowrite_all(h.buffers());
        }
        may_trigger_vim_suspend_resume(true);
        super::ex_docmd_retired::ui_call_suspend();
        ui_flush();
    }
}
/// # Safety
/// Timeout and event queue services preserve LOOP_PROCESS_EVENTS_UNTIL ordering.
pub unsafe extern "C-unwind" fn reovim_cmd_sleep(
    msec: i64,
    hide: bool,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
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
            if *h.interrupted() {
                break;
            }
            let queue = *h.events();
            if !queue.is_null() && !h.empty(queue) {
                super::ex_docmd_retired::multiqueue_process_events(queue);
            } else {
                super::ex_docmd_retired::loop_poll_events(h.loop_(), remaining);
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
        if *h.interrupted() {
            super::ex_docmd_retired::vpeekc();
        }
        if hide {
            ui_busy_stop();
        }
    }
}
/// # Safety
/// Ex sleep arguments obey Native milliseconds/seconds syntax and cursor lifetime.
pub unsafe extern "C-unwind" fn reovim_ex_sleep(e: *mut Exarg, host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        if super::ex_docmd_retired::cursor_valid(window(h)) != 0 {
            super::ex_docmd_retired::setcursor_mayforce(window(h), true);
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
        reovim_cmd_sleep(len, (*e).forceit != 0, host);
    }
}
