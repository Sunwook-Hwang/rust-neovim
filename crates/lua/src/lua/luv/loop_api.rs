//! Rust `luv` event loop and metrics functions (`loop.c`, `metrics.c`).

use core::{
    ffi::{CStr, c_void},
    ptr,
};

use crate::ffi::{libc_ext, libuv};
use crate::lua::converter::State;
use crate::runtime_rs::uv::luv_loop;

use super::{FUNCTION, LuvStack, NIL, RawHandle, SafeMethod, handle};

const UV_RUN_DEFAULT: i32 = 0;
const UV_RUN_ONCE: i32 = 1;
const UV_RUN_NOWAIT: i32 = 2;

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"loop_close", luv_loop_close),
    (c"loop_configure", luv_loop_configure),
    (c"run", luv_run),
    (c"loop_mode", luv_loop_mode),
    (c"loop_alive", luv_loop_alive),
    (c"stop", luv_stop),
    (c"backend_fd", luv_backend_fd),
    (c"backend_timeout", luv_backend_timeout),
    (c"now", luv_now),
    (c"update_time", luv_update_time),
    (c"walk", luv_walk),
    (c"print_all_handles", luv_print_all_handles),
    (c"print_active_handles", luv_print_active_handles),
    (c"metrics_idle_time", luv_metrics_idle_time),
    (c"metrics_info", luv_metrics_info),
];

/// Register loop and metrics module functions.
///
fn luv_loop_close(s: LuvStack) -> i32 {
    let status = loop_mut_op(s, libuv::uv_loop_close);
    if status >= 0 {
        super::set_loop_stack(s, ptr::null_mut());
    }
    s.push_result(status)
}

fn luv_loop_configure(s: LuvStack) -> i32 {
    const UV_LOOP_BLOCK_SIGNAL: i32 = 0;
    const UV_METRICS_IDLE_TIME: i32 = 1;
    let option = s.check_option(1, &[c"block_signal", c"metrics_idle_time"]);
    let signal = if option == UV_LOOP_BLOCK_SIGNAL {
        if !s.is_string(2) {
            s.arg_error(
                2,
                c"block_signal option: expected signal as string or number",
            );
        }
        Some(super::process::parse_signal(s, 2))
    } else {
        None
    };
    let loop_ = super::with_ctx(s, |ctx| ctx.loop_);
    // SAFETY: `loop_` is the live event loop owned by this Lua VM's `LuvCtx`.
    let ret = unsafe {
        match signal {
            Some(sig) => libuv::uv_loop_configure(loop_, UV_LOOP_BLOCK_SIGNAL, sig),
            None => libuv::uv_loop_configure(loop_, UV_METRICS_IDLE_TIME),
        }
    };
    s.push_result(ret)
}

fn loop_print_handles(s: LuvStack, op: unsafe extern "C" fn(*mut c_void, *mut c_void)) -> i32 {
    let loop_ = super::with_ctx(s, |ctx| ctx.loop_);
    // SAFETY: `loop_` is the live event loop owned by this Lua VM's `LuvCtx`; `op` writes to stderr.
    unsafe {
        op(loop_, libc_ext::stderr);
    }
    0
}

fn luv_print_all_handles(s: LuvStack) -> i32 {
    loop_print_handles(s, libuv::uv_print_all_handles)
}

fn luv_print_active_handles(s: LuvStack) -> i32 {
    loop_print_handles(s, libuv::uv_print_active_handles)
}

fn luv_run(s: LuvStack) -> i32 {
    let mode = if s.type_at(1) <= 0 {
        UV_RUN_DEFAULT
    } else {
        s.check_option(1, &[c"default", c"once", c"nowait"])
    };
    let Some(loop_) = super::with_ctx_mut(s, |ctx| {
        if ctx.mode != -1 {
            None
        } else {
            ctx.mode = mode;
            Some(ctx.loop_)
        }
    }) else {
        s.push_nil();
        s.push_cstr(c"loop already running");
        return 2;
    };
    // SAFETY: `loop_` is the live event loop owned by this Lua VM's `LuvCtx`.
    let ret = unsafe { luv_loop::run(loop_, mode) };
    super::with_ctx_mut(s, |ctx| ctx.mode = -1);
    if ret < 0 {
        return s.push_error(ret);
    }
    s.push_bool(ret != 0);
    1
}

/// Pure Safe Rust formatter for `luv` event loop run modes (`"default"`, `"once"`, `"nowait"`).
pub const fn loop_mode_name(mode: i32) -> Option<&'static CStr> {
    match mode {
        UV_RUN_DEFAULT => Some(c"default"),
        UV_RUN_ONCE => Some(c"once"),
        UV_RUN_NOWAIT => Some(c"nowait"),
        _ => None,
    }
}

fn luv_loop_mode(s: LuvStack) -> i32 {
    let mode = super::with_ctx(s, |ctx| ctx.mode);
    match loop_mode_name(mode) {
        Some(name) => s.push_cstr(name),
        None => s.push_nil(),
    }
    1
}

fn loop_const_query<R>(s: LuvStack, op: unsafe extern "C" fn(*const c_void) -> R) -> R {
    let loop_ = super::with_ctx(s, |ctx| ctx.loop_);
    // SAFETY: `loop_` is the live event loop owned by this Lua VM's `LuvCtx`.
    unsafe { op(loop_) }
}

fn loop_mut_op<R>(s: LuvStack, op: unsafe extern "C" fn(*mut c_void) -> R) -> R {
    let loop_ = super::with_ctx(s, |ctx| ctx.loop_);
    // SAFETY: `loop_` is the live event loop owned by this Lua VM's `LuvCtx`.
    unsafe { op(loop_) }
}

fn luv_loop_alive(s: LuvStack) -> i32 {
    let ret = loop_const_query(s, libuv::uv_loop_alive);
    if ret < 0 {
        return s.push_error(ret);
    }
    s.push_bool(ret != 0);
    1
}

fn luv_stop(s: LuvStack) -> i32 {
    loop_mut_op(s, libuv::uv_stop);
    0
}

fn luv_backend_fd(s: LuvStack) -> i32 {
    let fd = loop_const_query(s, libuv::uv_backend_fd);
    if fd < 0 {
        s.push_nil();
    } else {
        s.push_integer(fd as isize);
    }
    1
}

fn luv_backend_timeout(s: LuvStack) -> i32 {
    let timeout = loop_const_query(s, libuv::uv_backend_timeout);
    s.push_integer(timeout as isize);
    1
}

fn luv_now(s: LuvStack) -> i32 {
    s.push_number(loop_const_query(s, libuv::uv_now) as f64);
    1
}

fn luv_update_time(s: LuvStack) -> i32 {
    loop_mut_op(s, libuv::uv_update_time);
    0
}

unsafe extern "C-unwind" fn walk_cb(raw: RawHandle, arg: *mut c_void) {
    // SAFETY: The synchronous walk keeps the caller's Lua stack alive.
    // Only sidecars registered in that stack's VM belong to luv.
    unsafe {
        let s = LuvStack::from_raw(arg.cast::<State>());
        let data = handle::data(raw);
        s.inner().push_lightuserdata(data.cast());
        s.raw_get(2);
        let registered = s.type_at(-1) != NIL;
        s.set_top(2);
        if !registered {
            return;
        }

        s.push_value(1);
        handle::push_handle(s, &*data);
        if s.inner().read_copy_userdata::<RawHandle>(-1) != Some(raw) {
            s.set_top(2);
            return;
        }
        ((*(*data).ctx)
            .event_pcall
            .expect("initialized luv event hook"))(s.raw(), 1, 0, 0);
    }
}

fn luv_walk(s: LuvStack) -> i32 {
    s.check_type(1, FUNCTION);
    s.set_top(1);
    s.get_registry_field(c"LUV_HANDLES");
    let l = s.raw();
    let loop_ = super::with_ctx(s, |ctx| ctx.loop_);
    // SAFETY: libuv calls walk_cb synchronously. The caller stack roots both
    // the function at index 1 and the handle registry table at index 2.
    unsafe { luv_loop::walk(loop_, walk_cb, l.cast()) };
    0
}

fn luv_metrics_idle_time(s: LuvStack) -> i32 {
    s.push_number(loop_mut_op(s, libuv::uv_metrics_idle_time) as f64);
    1
}

fn luv_metrics_info(s: LuvStack) -> i32 {
    // It tells the number of turns.
    core::mem::forget(crate::event::loop_state::TurnsAreSeen::begin());
    #[repr(C)]
    struct UvMetrics {
        loop_count: u64,
        events: u64,
        events_waiting: u64,
        reserved: [*mut c_void; 13],
    }
    let mut m = UvMetrics {
        loop_count: 0,
        events: 0,
        events_waiting: 0,
        reserved: [core::ptr::null_mut(); 13],
    };
    let loop_ = super::with_ctx(s, |ctx| ctx.loop_);
    // SAFETY: `UvMetrics` matches libuv's `uv_metrics_t` layout (3 u64 + 13 ptrs).
    let ret = unsafe { libuv::uv_metrics_info(loop_, (&raw mut m).cast()) };
    if ret < 0 {
        return s.push_error(ret);
    }
    s.create_table(0, 3);
    s.set_num_field(c"loop_count", m.loop_count as f64);
    s.set_num_field(c"events", m.events as f64);
    s.set_num_field(c"events_waiting", m.events_waiting as f64);
    1
}

#[cfg(test)]
mod loop_api_safe_tests {
    use super::{UV_RUN_DEFAULT, UV_RUN_NOWAIT, UV_RUN_ONCE, loop_mode_name};

    #[test]
    fn loop_mode_name_maps_known_modes() {
        assert_eq!(loop_mode_name(UV_RUN_DEFAULT), Some(c"default"));
        assert_eq!(loop_mode_name(UV_RUN_ONCE), Some(c"once"));
        assert_eq!(loop_mode_name(UV_RUN_NOWAIT), Some(c"nowait"));
        assert_eq!(loop_mode_name(-1), None);
        assert_eq!(loop_mode_name(99), None);
    }
}
