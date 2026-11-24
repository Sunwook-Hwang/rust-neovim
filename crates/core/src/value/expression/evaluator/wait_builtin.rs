//! Vimscript wait owns condition order and event timeout accounting in Rust.
use super::*;
#[repr(C)]
pub struct Host {
    evaluator: *const EvaluatorHost,
    loop_pointer: *mut c_void,
    events: *const *mut c_void,
    closing: *const bool,
    watcher_size: usize,
    watcher_events: usize,
    called_emsg: *const i32,
    got_int: *mut bool,
}
unsafe fn values(h: &Host) -> *const ValueHost {
    unsafe { (*(*h.evaluator).expression).value }
}
/// # Safety
/// Watcher uses Native allocation and may outlive this call until its close callback runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_wait_closed(watcher: *mut c_void, host: *const Host) {
    unsafe {
        let h = &*host;
        ((*values(h)).free)(watcher);
    }
}
/// # Safety
/// Native loop close state and watcher lifetime are read on the event loop thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_wait_due(watcher: *mut c_void, host: *const Host) {
    unsafe {
        let h = &*host;
        if *h.closing {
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_wait_builtin(
    args: *mut Value,
    result: *mut Value,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let v = values(h);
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
        let watcher = ((*v).malloc)(h.watcher_size);
        funcs_retired::native::time_watcher_init(h.loop_pointer, watcher, ptr::null_mut());
        *watcher.byte_add(h.watcher_events).cast::<*mut c_void>() = ptr::null_mut();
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
        let before_errors = *h.called_emsg;
        funcs_retired::native::ui_flush();
        let mut remaining = i64::from(timeout);
        let mut before = if remaining > 0 {
            funcs_retired::native::os_hrtime()
        } else {
            0
        };
        loop {
            if reovim_eval_expr_typval(h.evaluator, &expression, false, &mut argv, 0, &mut value)
                != 1
                || crate::value::reovim_tv_get_number_chk(v, &value, &mut error) != 0
                || *h.called_emsg > before_errors
                || error
                || *h.got_int
            {
                break;
            }
            let queue = *h.events;
            if !queue.is_null() && !funcs_retired::native::multiqueue_empty(queue) {
                funcs_retired::native::multiqueue_process_events(*h.events);
            } else {
                funcs_retired::native::loop_poll_events(h.loop_pointer, remaining);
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
        if *h.called_emsg > before_errors || error {
            (*result).data.number = -3;
        } else if *h.got_int {
            *h.got_int = false;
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

crate::foundations::layout!(
    reovim_final_layout_17,
    Host {
        evaluator,
        loop_pointer,
        events,
        closing,
        watcher_size,
        watcher_events,
        called_emsg,
        got_int
    }
);

#[path = "wait_builtin_funcs_retired.rs"]
pub(crate) mod wait_builtin_funcs_retired;
