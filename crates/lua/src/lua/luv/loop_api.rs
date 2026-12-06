//! Rust `luv` event loop and metrics functions (`loop.c`, `metrics.c`).

use core::{
    ffi::{CStr, c_void},
    ptr,
};

use crate::ffi::{libc_ext, libuv, luajit};
use crate::lua::converter::State;
use crate::runtime_rs::uv::luv_loop;

use super::{FUNCTION, Method, NIL, REGISTRY, RawHandle, context, error, handle, result};

const UV_RUN_DEFAULT: i32 = 0;
const UV_RUN_ONCE: i32 = 1;
const UV_RUN_NOWAIT: i32 = 2;

pub(super) const FUNCTIONS: &[Method] = &[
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
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        super::register_functions(l, FUNCTIONS);
    }
}

unsafe extern "C-unwind" fn luv_loop_close(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `context(l)` returns its `LuvCtx`.
    unsafe {
        let ctx = context(l);
        let status = libuv::uv_loop_close((*ctx).loop_);
        if status >= 0 {
            super::set_loop(l, ptr::null_mut());
        }
        result(l, status)
    }
}

unsafe extern "C-unwind" fn luv_loop_configure(l: *mut State) -> i32 {
    const UV_LOOP_BLOCK_SIGNAL: i32 = 0;
    const UV_METRICS_IDLE_TIME: i32 = 1;
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        let options = [
            c"block_signal".as_ptr().cast(),
            c"metrics_idle_time".as_ptr().cast(),
            ptr::null(),
        ];
        let option = luajit::luaL_checkoption(l, 1, ptr::null(), options.as_ptr());
        let ret = if option == UV_LOOP_BLOCK_SIGNAL {
            if luajit::lua_isstring(l, 2) == 0 {
                return luajit::luaL_argerror(
                    l,
                    2,
                    c"block_signal option: expected signal as string or number"
                        .as_ptr()
                        .cast(),
                );
            }
            let signal = super::process::parse_signal(l, 2);
            libuv::uv_loop_configure((*ctx).loop_, UV_LOOP_BLOCK_SIGNAL, signal)
        } else {
            libuv::uv_loop_configure((*ctx).loop_, UV_METRICS_IDLE_TIME)
        };
        result(l, ret)
    }
}

unsafe extern "C-unwind" fn luv_print_all_handles(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `uv_print_all_handles` writes to stderr.
    unsafe {
        let ctx = context(l);
        libuv::uv_print_all_handles((*ctx).loop_, libc_ext::stderr);
        0
    }
}

unsafe extern "C-unwind" fn luv_print_active_handles(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `uv_print_active_handles` writes to stderr.
    unsafe {
        let ctx = context(l);
        libuv::uv_print_active_handles((*ctx).loop_, libc_ext::stderr);
        0
    }
}

unsafe extern "C-unwind" fn luv_run(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        let modes = [
            c"default".as_ptr().cast(),
            c"once".as_ptr().cast(),
            c"nowait".as_ptr().cast(),
            ptr::null(),
        ];
        let mode = luajit::luaL_checkoption(l, 1, modes[0], modes.as_ptr());
        if (*ctx).mode != -1 {
            luajit::lua_pushnil(l);
            luajit::lua_pushstring(l, c"loop already running".as_ptr().cast());
            return 2;
        }
        (*ctx).mode = mode;
        let ret = luv_loop::run((*ctx).loop_, mode);
        (*ctx).mode = -1;
        if ret < 0 {
            return error(l, ret);
        }
        luajit::lua_pushboolean(l, i32::from(ret != 0));
        1
    }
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

unsafe extern "C-unwind" fn luv_loop_mode(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        match loop_mode_name((*ctx).mode) {
            Some(s) => luajit::lua_pushstring(l, s.as_ptr().cast()),
            None => luajit::lua_pushnil(l),
        }
        1
    }
}

unsafe extern "C-unwind" fn luv_loop_alive(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        let ret = libuv::uv_loop_alive((*ctx).loop_);
        if ret < 0 {
            return error(l, ret);
        }
        luajit::lua_pushboolean(l, i32::from(ret != 0));
        1
    }
}

unsafe extern "C-unwind" fn luv_stop(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        libuv::uv_stop((*ctx).loop_);
        0
    }
}

unsafe extern "C-unwind" fn luv_backend_fd(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        let fd = libuv::uv_backend_fd((*ctx).loop_);
        if fd < 0 {
            luajit::lua_pushnil(l);
        } else {
            luajit::lua_pushinteger(l, fd as isize);
        }
        1
    }
}

unsafe extern "C-unwind" fn luv_backend_timeout(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        luajit::lua_pushinteger(l, libuv::uv_backend_timeout((*ctx).loop_) as isize);
        1
    }
}

unsafe extern "C-unwind" fn luv_now(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        luajit::lua_pushnumber(l, libuv::uv_now((*ctx).loop_) as f64);
        1
    }
}

unsafe extern "C-unwind" fn luv_update_time(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        libuv::uv_update_time((*ctx).loop_);
        0
    }
}

unsafe extern "C-unwind" fn walk_cb(raw: RawHandle, arg: *mut c_void) {
    // SAFETY: The synchronous walk keeps the caller's Lua stack alive.
    // Only sidecars registered in that stack's VM belong to luv.
    unsafe {
        let l = arg.cast::<State>();
        let data = handle::data(raw);
        luajit::lua_pushlightuserdata(l, data.cast());
        luajit::lua_rawget(l, 2);
        let registered = luajit::lua_type(l, -1) != NIL;
        luajit::lua_settop(l, 2);
        if !registered {
            return;
        }

        luajit::lua_pushvalue(l, 1);
        handle::push_handle(l, data);
        let slot = luajit::lua_touserdata(l, -1).cast::<RawHandle>();
        if slot.is_null()
            || luajit::lua_objlen(l, -1) != size_of::<RawHandle>()
            || slot.read() != raw
        {
            luajit::lua_settop(l, 2);
            return;
        }
        ((*(*data).ctx)
            .event_pcall
            .expect("initialized luv event hook"))(l, 1, 0, 0);
    }
}

unsafe extern "C-unwind" fn luv_walk(l: *mut State) -> i32 {
    // SAFETY: libuv calls walk_cb synchronously. The caller stack roots both
    // the function at index 1 and the handle registry table at index 2.
    unsafe {
        luajit::luaL_checktype(l, 1, FUNCTION);
        luajit::lua_settop(l, 1);
        luajit::lua_getfield(l, REGISTRY, c"LUV_HANDLES".as_ptr().cast());
        luv_loop::walk((*context(l)).loop_, walk_cb, l.cast());
        0
    }
}

unsafe extern "C-unwind" fn luv_metrics_idle_time(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        luajit::lua_pushnumber(l, libuv::uv_metrics_idle_time((*ctx).loop_) as f64);
        1
    }
}

unsafe extern "C-unwind" fn luv_metrics_info(l: *mut State) -> i32 {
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
    // SAFETY: `UvMetrics` matches libuv's `uv_metrics_t` layout (3 u64 + 13 ptrs).
    unsafe {
        let ctx = context(l);
        let ret = libuv::uv_metrics_info((*ctx).loop_, (&raw mut m).cast());
        if ret < 0 {
            return error(l, ret);
        }
        luajit::lua_createtable(l, 0, 3);
        luajit::lua_pushnumber(l, m.loop_count as f64);
        luajit::lua_setfield(l, -2, c"loop_count".as_ptr().cast());
        luajit::lua_pushnumber(l, m.events as f64);
        luajit::lua_setfield(l, -2, c"events".as_ptr().cast());
        luajit::lua_pushnumber(l, m.events_waiting as f64);
        luajit::lua_setfield(l, -2, c"events_waiting".as_ptr().cast());
        1
    }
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
