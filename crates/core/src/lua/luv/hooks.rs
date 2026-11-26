//! Protected Lua calls and worker VM hooks for the native binding.

use super::{CfCpcall, CfPcall, FUNCTION, LuaFn, LuvCtx, NIL, STRING, State, context, lua};
use crate::ffi::libc_ext::{fprintf, stderr};
use core::{ffi::c_void, ptr};
use std::sync::Mutex;

const GLOBALS: i32 = -10002;
const BOOLEAN: i32 = 1;
const NUMBER: i32 = 3;
const TABLE: i32 = 5;
const MULTRET: i32 = -1;
const MEMORY_ERROR: i32 = 4;
pub(super) const NO_EXIT: i32 = 1;
const NO_TRACEBACK: i32 = 2;
const NO_MESSAGE: i32 = 4;

pub(super) type AcquireVm = unsafe extern "C-unwind" fn() -> *mut State;
pub(super) type ReleaseVm = unsafe extern "C-unwind" fn(*mut State);

static THREAD_HOOKS: Mutex<(Option<AcquireVm>, Option<ReleaseVm>)> = Mutex::new((None, None));

pub(super) fn set_thread_hooks(acquire: Option<AcquireVm>, release: Option<ReleaseVm>) {
    *THREAD_HOOKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = (acquire, release);
}

pub(super) fn thread_hooks() -> (Option<AcquireVm>, Option<ReleaseVm>) {
    *THREAD_HOOKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) struct WorkerVm {
    state: *mut State,
    release: ReleaseVm,
}

// SAFETY: A worker state can move for ownership and final cleanup. Only its
// creating worker uses the Lua state, and work requests root it until completion.
unsafe impl Send for WorkerVm {}

impl WorkerVm {
    #[inline(never)]
    pub(super) fn acquire() -> Option<Self> {
        let (acquire, release) = thread_hooks();
        // SAFETY: The hook returns an independent VM for this thread; the
        // default creates the same private Lua state and loads luv into it.
        let state = unsafe { acquire.unwrap_or(acquire_default_vm)() };
        if state.is_null() {
            return None;
        }
        // SAFETY: This worker exclusively owns the returned Lua state.
        unsafe {
            lua::lua_pushboolean(state, 1);
            lua::lua_setfield(state, GLOBALS, c"_THREAD".as_ptr().cast());
        }
        Some(Self {
            state,
            release: release.unwrap_or(lua::lua_close),
        })
    }

    pub(super) fn state(&self) -> *mut State {
        self.state
    }
}

impl Drop for WorkerVm {
    fn drop(&mut self) {
        // SAFETY: The worker has finished using the VM and calls its release hook once.
        unsafe { (self.release)(self.state) };
    }
}

#[inline(never)]
unsafe extern "C-unwind" fn acquire_default_vm() -> *mut State {
    // SAFETY: This creates an owned Lua state and populates its package.loaded table.
    unsafe {
        let state = lua::luaL_newstate();
        if state.is_null() {
            return state;
        }
        lua::luaL_openlibs(state);
        lua::lua_getfield(state, GLOBALS, c"package".as_ptr().cast());
        lua::lua_getfield(state, -1, c"loaded".as_ptr().cast());
        super::module::open_common(state);
        lua::lua_setfield(state, -2, c"luv".as_ptr().cast());
        lua::lua_settop(state, -3);
        state
    }
}

pub(super) unsafe fn set_callback(l: *mut State, pcall: Option<CfPcall>) {
    // SAFETY: The caller supplies a live Lua state; its registry owns the context.
    unsafe { (*context(l)).event_pcall = pcall };
}

pub(super) unsafe fn set_thread(l: *mut State, pcall: Option<CfPcall>) {
    // SAFETY: The caller supplies a live Lua state; its registry owns the context.
    unsafe { (*context(l)).thread_pcall = pcall };
}

pub(super) unsafe fn set_cthread(l: *mut State, pcall: Option<CfCpcall>) {
    // SAFETY: The caller supplies a live Lua state; its registry owns the context.
    unsafe { (*context(l)).thread_cpcall = pcall };
}

pub(super) unsafe fn install_defaults(ctx: *mut LuvCtx) {
    // SAFETY: ctx remains live in its Lua registry. These writes make no Lua calls.
    unsafe {
        (*ctx).event_pcall.get_or_insert(protected_call);
        (*ctx).thread_pcall.get_or_insert(protected_call);
        (*ctx).thread_cpcall.get_or_insert(protected_c_call);
    }
}

unsafe extern "C-unwind" fn traceback(l: *mut State) -> i32 {
    // SAFETY: Lua passes the error at stack index 1 while invoking this handler.
    unsafe {
        if lua::lua_isstring(l, 1) == 0 {
            return 1;
        }
        lua::lua_getfield(l, GLOBALS, c"debug".as_ptr().cast());
        if lua::lua_type(l, -1) != TABLE {
            lua::lua_settop(l, -2);
            return 1;
        }
        lua::lua_getfield(l, -1, c"traceback".as_ptr().cast());
        if lua::lua_type(l, -1) != FUNCTION {
            lua::lua_settop(l, -3);
            return 1;
        }
        lua::lua_pushvalue(l, 1);
        lua::lua_pushinteger(l, 2);
        lua::lua_call(l, 2, 1);
    }
    1
}

unsafe fn push_error_string(l: *mut State) {
    // SAFETY: The caller has an error object at the top of a live Lua stack.
    unsafe {
        let index = lua::lua_gettop(l);
        if lua::luaL_callmeta(l, index, c"__tostring".as_ptr().cast()) != 0 {
            if lua::lua_isstring(l, -1) == 0 {
                lua::luaL_error(l, c"'__tostring' must return a string".as_ptr().cast());
            }
            return;
        }
        match lua::lua_type(l, index) {
            NUMBER | STRING => lua::lua_pushvalue(l, index),
            NIL => lua::lua_pushstring(l, c"nil".as_ptr().cast()),
            BOOLEAN => {
                let name = if lua::lua_toboolean(l, index) != 0 {
                    c"true"
                } else {
                    c"false"
                };
                lua::lua_pushstring(l, name.as_ptr().cast());
            }
            kind => {
                let has_name = lua::luaL_getmetafield(l, index, c"__name".as_ptr().cast()) != 0;
                let name = if has_name && lua::lua_type(l, -1) == STRING {
                    lua::lua_tolstring(l, -1, ptr::null_mut())
                } else {
                    lua::lua_typename(l, kind)
                };
                lua::lua_pushfstring(
                    l,
                    c"%s: %p".as_ptr().cast(),
                    name,
                    lua::lua_topointer(l, index),
                );
                if has_name {
                    lua::lua_remove(l, -2);
                }
            }
        }
    }
}

/// Default protected Lua hook for a standalone or worker VM.
///
/// # Safety
/// The function and its `nargs` arguments are on a live Lua stack.
#[unsafe(export_name = "luv_cfpcall")]
pub(super) unsafe extern "C-unwind" fn protected_call(
    l: *mut State,
    nargs: i32,
    results: i32,
    flags: i32,
) -> i32 {
    // SAFETY: Lua owns the stack values. No Rust-owned value spans a throwing Lua call.
    let (status, top, error_handler) = unsafe {
        let top = lua::lua_gettop(l);
        let error_handler = if flags & (NO_TRACEBACK | NO_MESSAGE) == 0 {
            lua::lua_pushcclosure(l, traceback, 0);
            lua::lua_insert(l, -2 - nargs);
            top - nargs
        } else {
            0
        };
        (
            lua::lua_pcall(l, nargs, results, error_handler),
            top,
            error_handler,
        )
    };
    if status != 0 {
        if flags & NO_MESSAGE == 0 {
            // SAFETY: The protected call left an error object; Lua owns both
            // the formatted string and the original until this frame pops them.
            unsafe {
                push_error_string(l);
                let text = lua::lua_tolstring(l, -1, ptr::null_mut());
                let prefix = if status == MEMORY_ERROR {
                    c"System Error"
                } else {
                    c"Uncaught Error"
                };
                fprintf(stderr, c"%s: %s\n".as_ptr().cast(), prefix.as_ptr(), text);
                lua::lua_settop(l, -2);
            }
        }
        if flags & NO_EXIT == 0 {
            std::process::exit(-1);
        }
        // SAFETY: The original protected-call error object is still at the top.
        unsafe { lua::lua_settop(l, -2) };
    }
    // SAFETY: The inserted traceback handler remains at the saved index after pcall.
    unsafe {
        if error_handler != 0 {
            lua::lua_remove(l, error_handler);
        }
        if status != 0 {
            -status
        } else if results == MULTRET {
            lua::lua_gettop(l) - top + nargs + 1
        } else {
            results
        }
    }
}

#[unsafe(export_name = "luv_cfcpcall")]
pub(super) unsafe extern "C-unwind" fn protected_c_call(
    l: *mut State,
    function: LuaFn,
    value: *mut c_void,
    flags: i32,
) -> i32 {
    // SAFETY: The caller supplies a live Lua state and C function; the lightuserdata is borrowed.
    unsafe {
        lua::lua_pushcclosure(l, function, 0);
        lua::lua_pushlightuserdata(l, value);
        protected_call(l, 1, 0, flags)
    }
}
