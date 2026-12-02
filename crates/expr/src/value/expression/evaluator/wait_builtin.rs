//! Vimscript wait owns condition order and event timeout accounting in Rust.
#[allow(unused_imports)]
use self::wait_builtin_funcs_retired::*;
use super::*;
const LOOP_POINTER: *mut c_void = (&raw mut main_loop).cast();
const EVENTS: *const *mut c_void = (&raw const main_loop).wrapping_byte_add(LOOP_EVENTS).cast();
const CLOSING: *const bool = (&raw const main_loop)
    .wrapping_byte_add(LOOP_CLOSING)
    .cast();
const WATCHER_SIZE: usize = 192;
const WATCHER_EVENTS: usize = 176;
const CALLED_EMSG: *const i32 = (&raw const called_emsg).cast();
const GOT_INT: *mut bool = (&raw mut got_int).cast();
unsafe fn values() -> *const ValueHost {
    &raw const crate::value::typval_retired::reovim_value_host
}
/// # Safety
/// Watcher uses Native allocation and may outlive this call until its close callback runs.
pub unsafe extern "C" fn reovim_wait_closed(watcher: *mut c_void) {
    unsafe {
        crate::allocation::xfree(watcher);
    }
}
/// # Safety
/// Native loop close state and watcher lifetime are read on the event loop thread.
pub unsafe extern "C" fn reovim_wait_due(watcher: *mut c_void) {
    unsafe {
        if *CLOSING {
            funcs_retired::native::time_watcher_stop(watcher);
            funcs_retired::native::time_watcher_close(
                watcher,
                wait_builtin_funcs_retired::reovim_wait_timer_closed,
            );
        }
    }
}
/// # Safety
/// Arguments have the Native wait contract; callbacks may reenter the evaluator and mutate error state.
pub unsafe extern "C" fn reovim_wait_builtin(args: *mut Value, result: *mut Value) {
    unsafe {
        let v = values();
        (*result).kind = NUMBER;
        (*result).data.number = -1;
        if (*args).kind != NUMBER {
            wait_builtin_funcs_retired::reovim_wait_invalid(c"1".as_ptr().cast());
            return;
        }
        if !matches!((*args.add(2)).kind, NUMBER | UNKNOWN)
            || ((*args.add(2)).kind == NUMBER && (*args.add(2)).data.number <= 0)
        {
            wait_builtin_funcs_retired::reovim_wait_invalid(c"3".as_ptr().cast());
            return;
        }
        let timeout = (*args).data.number as i32;
        let expression = *args.add(1);
        let interval = if (*args.add(2)).kind == NUMBER {
            (*args.add(2)).data.number as i32
        } else {
            200
        };
        let watcher = crate::allocation::xmalloc(WATCHER_SIZE);
        funcs_retired::native::time_watcher_init(LOOP_POINTER, watcher, ptr::null_mut());
        *watcher.byte_add(WATCHER_EVENTS).cast::<*mut c_void>() = ptr::null_mut();
        funcs_retired::native::time_watcher_start(
            watcher,
            wait_builtin_funcs_retired::reovim_wait_timer_due,
            interval as u64,
            interval as u64,
        );
        let mut argv = Value {
            kind: UNKNOWN,
            lock: 0,
            data: Payload { number: 0 },
        };
        let mut value = argv;
        let mut error = false;
        let before_errors = *CALLED_EMSG;
        funcs_retired::native::ui_flush();
        let mut remaining = i64::from(timeout);
        let mut before = if remaining > 0 {
            funcs_retired::native::os_hrtime()
        } else {
            0
        };
        loop {
            if reovim_eval_expr_typval(
                (&raw const vars::retired::reovim_evaluator_host),
                &expression,
                false,
                &mut argv,
                0,
                &mut value,
            ) != 1
                || crate::value::reovim_tv_get_number_chk(v, &value, &mut error) != 0
                || *CALLED_EMSG > before_errors
                || error
                || *GOT_INT
            {
                break;
            }
            let queue = *EVENTS;
            if !queue.is_null() && !funcs_retired::native::multiqueue_empty(queue) {
                funcs_retired::native::multiqueue_process_events(*EVENTS);
            } else {
                funcs_retired::native::loop_poll_events(LOOP_POINTER, remaining);
            }
            if remaining == 0 {
                break;
            } else if remaining > 0 {
                let now = funcs_retired::native::os_hrtime();
                remaining = remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i64);
                before = now;
                if remaining <= 0 {
                    break;
                }
            }
        }
        if *CALLED_EMSG > before_errors || error {
            (*result).data.number = -3;
        } else if *GOT_INT {
            *GOT_INT = false;
            funcs_retired::native::vgetc();
            (*result).data.number = -2;
        } else if crate::value::reovim_tv_get_number_chk(v, &value, &mut error) != 0 {
            (*result).data.number = 0;
        }
        // Original expression result cleanup belongs to its evaluator; no new clear is added here.
        funcs_retired::native::time_watcher_stop(watcher);
        funcs_retired::native::time_watcher_close(
            watcher,
            wait_builtin_funcs_retired::reovim_wait_timer_closed,
        );
    }
}

#[path = "wait_builtin_funcs_retired.rs"]
pub(crate) mod wait_builtin_funcs_retired;
