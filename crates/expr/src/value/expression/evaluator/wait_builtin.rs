//! Vimscript wait owns condition order and event timeout accounting in Rust.
#[allow(unused_imports)]
use self::wait_builtin_funcs_retired::*;
use super::*;
use crate::runtime_rs::uv::timer as uv;

/// Pure Safe Rust interval resolver for `wait({time}, {expr}[, {interval}])`.
#[inline]
pub(crate) fn resolve_wait_interval(kind: i32, value: i64) -> Option<i32> {
    match kind {
        UNKNOWN => Some(200),
        NUMBER if value > 0 => Some(value as i32),
        _ => None,
    }
}

/// Pure Safe Rust elapsed-time decrement for `wait()` timeout accounting.
#[inline]
pub(crate) fn remaining_after_elapsed(remaining_ms: i64, before_ns: u64, now_ns: u64) -> i64 {
    remaining_ms.wrapping_sub((now_ns.wrapping_sub(before_ns) / 1_000_000) as i64)
}

pub fn reovim_wait_builtin(args: &mut [Value], result: &mut Value) {
    ValueMut::from_value(result).set_number(-1);
    let Some(timeout_num) = TypvalRef::from_ref(&args[0]).as_number() else {
        wait_builtin_funcs_retired::wait_invalid(c"1");
        return;
    };
    let (interval_kind, interval_val) = match args.get(2) {
        Some(arg2) => (
            arg2.kind(),
            TypvalRef::from_ref(arg2).as_number().unwrap_or(0),
        ),
        None => (UNKNOWN, 0),
    };
    let Some(interval) = resolve_wait_interval(interval_kind, interval_val) else {
        wait_builtin_funcs_retired::wait_invalid(c"3");
        return;
    };
    let timeout = timeout_num as i32;
    let expression = &args[1];
    let mut value = crate::value::expression::empty_value();
    let mut argv = [crate::value::expression::empty_value()];
    let before_errors = reovim_base::editor_globals::called_emsg();
    let mut remaining = i64::from(timeout);

    // A tick has nothing to do but to end a poll, so that the condition is looked at again.
    let ticks = uv::timer_new();
    if let Ok(timer) = ticks {
        let _ = uv::timer_start(timer, interval as u64, interval as u64, || {});
    }
    let status = {
        let mut error = false;
        funcs_retired::native::ui_flush();
        let mut before = if remaining > 0 {
            funcs_retired::native::os_hrtime()
        } else {
            0
        };
        loop {
            if !eval_expr_value(expression, false, &mut argv, 0, &mut value) {
                break;
            }
            let (val_num, val_err) = safe_tv::get_number_checked(&value);
            error = val_err;
            if val_num != 0
                || reovim_base::editor_globals::called_emsg() > before_errors
                || error
                || reovim_base::editor_globals::got_int()
            {
                break;
            }
            crate::event::loop_state::run_or_poll(remaining);
            if remaining == 0 {
                break;
            } else if remaining > 0 {
                let now = funcs_retired::native::os_hrtime();
                remaining = remaining_after_elapsed(remaining, before, now);
                before = now;
                if remaining <= 0 {
                    break;
                }
            }
        }
        let status = if reovim_base::editor_globals::called_emsg() > before_errors || error {
            Some(-3)
        } else if reovim_base::editor_globals::got_int() {
            reovim_base::editor_globals::set_got_int(false);
            funcs_retired::native::vgetc();
            Some(-2)
        } else if safe_tv::get_number_checked(&value).0 != 0 {
            Some(0)
        } else {
            None
        };
        // Original expression result cleanup belongs to its evaluator; no new clear is added here.
        if let Ok(timer) = ticks {
            uv::timer_close(timer);
        }
        status
    };
    if let Some(code) = status {
        ValueMut::from_value(result).set_number(code);
    }
}

#[path = "wait_builtin_funcs_retired.rs"]
pub(crate) mod wait_builtin_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{NUMBER, UNKNOWN, remaining_after_elapsed, resolve_wait_interval};

    #[test]
    fn resolve_wait_interval_validates_default_and_positive_numbers() {
        assert_eq!(resolve_wait_interval(UNKNOWN, 0), Some(200));
        assert_eq!(resolve_wait_interval(NUMBER, 50), Some(50));
        assert_eq!(resolve_wait_interval(NUMBER, 0), None);
        assert_eq!(resolve_wait_interval(NUMBER, -10), None);
        assert_eq!(resolve_wait_interval(crate::value::STRING, 100), None);
    }

    #[test]
    fn remaining_after_elapsed_subtracts_whole_milliseconds() {
        assert_eq!(remaining_after_elapsed(100, 1_000_000, 26_500_000), 75);
        assert_eq!(remaining_after_elapsed(10, 5_000_000, 25_000_000), -10);
    }
}
