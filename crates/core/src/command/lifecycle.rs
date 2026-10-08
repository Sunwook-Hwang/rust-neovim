//! Quit preconditions and suspend/sleep controllers compose Native services.
use super::{
    buffer_commands::{BufferCommandHost, reovim_cmd_autowrite_all},
    navigation::NavigationHost,
    ranges::{Exarg, RangeHost},
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct LifecycleHost {
    pub range: *const RangeHost,
    pub navigation: *const NavigationHost,
    pub buffers: *const BufferCommandHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub had_last: *const bool,
    pub quit_more: *mut i32,
    pub mapping_lock: *const i32,
    pub interrupted: *const bool,
    pub get_string: unsafe extern "C" fn(i32) -> *mut u8,
    pub set_string: unsafe extern "C" fn(i32, *const u8, isize),
    pub autocmd: unsafe extern "C-unwind" fn(i32, *mut u8, *mut u8, bool, *mut c_void) -> bool,
    pub current_locked: unsafe extern "C" fn() -> bool,
    pub only_window: unsafe extern "C" fn() -> bool,
    pub locked_message: unsafe extern "C-unwind" fn(),
    pub confirm_more: unsafe extern "C-unwind" fn(i32) -> i32,
    pub error_more: unsafe extern "C-unwind" fn(i32),
    pub suspend_resume: unsafe extern "C-unwind" fn(bool),
    pub suspend: unsafe extern "C" fn(),
    pub flush: unsafe extern "C" fn(),
    pub cursor_valid: unsafe extern "C" fn(*mut c_void) -> i32,
    pub cursor: unsafe extern "C" fn(*mut c_void, bool),
    pub invalid_argument: unsafe extern "C-unwind" fn(*const u8),
    pub busy_start: unsafe extern "C" fn(),
    pub busy_stop: unsafe extern "C" fn(),
    pub peek: unsafe extern "C-unwind" fn() -> i32,
    pub loop_: *mut c_void,
    pub events: *const *mut c_void,
    pub empty: unsafe extern "C" fn(*mut c_void) -> bool,
    pub process: unsafe extern "C-unwind" fn(*mut c_void),
    pub poll: unsafe extern "C-unwind" fn(*mut c_void, i64) -> bool,
    pub clock: unsafe extern "C" fn() -> u64,
}
unsafe fn id(h: &LifecycleHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn field<T: Copy>(p: *mut c_void, i: usize, h: &LifecycleHost) -> T {
    unsafe { *p.cast::<u8>().add(*h.offsets.add(i)).cast::<T>() }
}
unsafe fn window(h: &LifecycleHost) -> *mut c_void {
    unsafe { *(*h.range).window }
}
unsafe fn buffer(h: &LifecycleHost) -> *mut c_void {
    unsafe { *(*h.range).buffer }
}
unsafe fn arguments(h: &LifecycleHost) -> i32 {
    unsafe { field(field(window(h), 0, h), 1, h) }
}
/// # Safety
/// Current argument-list and confirmation state remain live across dialogs.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_check_more(
    message: bool,
    force: bool,
    host: *const LifecycleHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let n = arguments(h) - field::<i32>(window(h), 2, h) - 1;
        if !force
            && (h.only_window)()
            && arguments(h) > 1
            && !*h.had_last
            && n > 0
            && *h.quit_more == 0
        {
            if message {
                let b = &*h.buffers;
                if (*b.confirm != 0 || *b.modifier_flags & id(h, 0) != 0)
                    && !field::<*mut u8>(buffer(h), 3, h).is_null()
                {
                    return i32::from((h.confirm_more)(n) == 2);
                }
                (h.error_more)(n);
                *h.quit_more = 2;
            }
            return 0;
        }
        1
    }
}
/// # Safety
/// Quit callbacks may close windows or lock buffers; current identities are revalidated.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_before_quit(
    w: *mut c_void,
    all: bool,
    force: bool,
    host: *const LifecycleHost,
) -> bool {
    unsafe {
        let h = &*host;
        let nav = &*h.navigation;
        if *(h.get_string)(id(h, 1)) == 0 {
            (h.set_string)(id(h, 1), c"quit".as_ptr().cast(), 4);
        }
        (h.autocmd)(
            id(h, 2),
            ptr::null_mut(),
            ptr::null_mut(),
            false,
            field(w, 4, h),
        );
        if !(nav.valid_window)(w) || (h.current_locked)() || {
            let b = field::<*mut c_void>(w, 4, h);
            field::<i32>(b, 5, h) == 1 && field::<i32>(b, 6, h) > 0
        } {
            (h.set_string)(id(h, 1), ptr::null(), -1);
            return true;
        }
        if all || (reovim_cmd_check_more(false, force, host) == 1 && (h.only_window)()) {
            (h.autocmd)(id(h, 3), ptr::null_mut(), ptr::null_mut(), false, buffer(h));
            if !(nav.valid_window)(w)
                || (h.current_locked)()
                || (field::<i32>(buffer(h), 5, h) == 1 && field::<i32>(buffer(h), 6, h) > 0)
            {
                (h.set_string)(id(h, 1), ptr::null(), -1);
                return true;
            }
        }
        false
    }
}
/// # Safety
/// Exarg and command-window/text-lock globals follow Native quit-all preconditions.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_before_quit_all(
    e: *mut Exarg,
    host: *const LifecycleHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let nav = &*h.navigation;
        if *nav.command_window_type != 0 {
            *nav.command_window_result = if (*e).forceit != 0 {
                id(h, 4)
            } else {
                id(h, 5)
            };
            return 0;
        }
        if (nav.text_locked)() {
            (h.locked_message)();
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmd_expression_locked(host: *const LifecycleHost) -> bool {
    unsafe {
        let h = &*host;
        *h.mapping_lock > 0 && field::<i32>(buffer(h), 7, h) & id(h, 6) == 0
    }
}
/// # Safety
/// Suspend callbacks observe completed autowrite and original UI notification order.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_stop(e: *mut Exarg, host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        if (*e).forceit == 0 {
            reovim_cmd_autowrite_all(h.buffers);
        }
        (h.suspend_resume)(true);
        (h.suspend)();
        (h.flush)();
    }
}
/// # Safety
/// Timeout and event queue services preserve LOOP_PROCESS_EVENTS_UNTIL ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_cmd_sleep(
    msec: i64,
    hide: bool,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        if hide {
            (h.busy_start)();
        }
        (h.flush)();
        let mut remaining = msec;
        let mut before = if remaining > 0 { (h.clock)() } else { 0 };
        loop {
            // Native polling/command callbacks can mutate the shared interrupt flag.
            if *h.interrupted {
                break;
            }
            let queue = *h.events;
            if !queue.is_null() && !(h.empty)(queue) {
                (h.process)(queue);
            } else {
                (h.poll)(h.loop_, remaining);
            }
            if remaining == 0 {
                break;
            } else if remaining > 0 {
                let now = (h.clock)();
                remaining = remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i64);
                before = now;
                if remaining <= 0 {
                    break;
                }
            }
        }
        if *h.interrupted {
            (h.peek)();
        }
        if hide {
            (h.busy_stop)();
        }
    }
}
/// # Safety
/// Ex sleep arguments obey Native milliseconds/seconds syntax and cursor lifetime.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_sleep(e: *mut Exarg, host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        if (h.cursor_valid)(window(h)) != 0 {
            (h.cursor)(window(h), true);
        }
        let mut len = i64::from((*e).line2);
        match *(*e).arg {
            b'm' => {}
            0 => len *= 1000,
            _ => {
                (h.invalid_argument)((*e).arg);
                return;
            }
        }
        reovim_cmd_sleep(len, (*e).forceit != 0, host);
    }
}

crate::foundations::layout!(
    reovim_ex_quit_host_layout,
    LifecycleHost {
        range,
        navigation,
        buffers,
        offsets,
        ids,
        had_last,
        quit_more,
        mapping_lock,
        interrupted,
        get_string,
        set_string,
        autocmd,
        current_locked,
        only_window,
        locked_message,
        confirm_more,
        error_more,
        suspend_resume,
        suspend,
        flush,
        cursor_valid,
        cursor,
        invalid_argument,
        busy_start,
        busy_stop,
        peek,
        loop_,
        events,
        empty,
        process,
        poll,
        clock
    }
);
