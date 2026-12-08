//! Protected Lua calls and worker VM hooks for the native binding.

use super::{CfCpcall, CfPcall, FUNCTION, LuaFn, LuvCtx, NIL, STRING, State, context, lua};
use crate::lua::stack::LuaStack;
use core::ffi::c_void;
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

pub(in crate::lua) fn set_thread_hooks(acquire: Option<AcquireVm>, release: Option<ReleaseVm>) {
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

pub(in crate::lua) unsafe fn set_callback(l: *mut State, pcall: Option<CfPcall>) {
    // SAFETY: The caller supplies a live Lua state; its registry owns the context.
    unsafe { (*context(l)).event_pcall = pcall };
}

pub(in crate::lua) unsafe fn set_thread(l: *mut State, pcall: Option<CfPcall>) {
    // SAFETY: The caller supplies a live Lua state; its registry owns the context.
    unsafe { (*context(l)).thread_pcall = pcall };
}

pub(in crate::lua) unsafe fn set_cthread(l: *mut State, pcall: Option<CfCpcall>) {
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

extern "C-unwind" fn traceback(lua: LuaStack) -> i32 {
    if !lua.is_string(1) {
        return 1;
    }
    lua.get_field(GLOBALS, c"debug");
    if lua.type_at(-1) != TABLE {
        lua.pop(1);
        return 1;
    }
    lua.get_field(-1, c"traceback");
    if lua.type_at(-1) != FUNCTION {
        lua.pop(2);
        return 1;
    }
    lua.push_value(1);
    lua.push_integer(2);
    lua.call(2, 1);
    1
}

fn push_error_string(lua: LuaStack) {
    let index = lua.get_top();
    if lua.get_metafield(index, c"__tostring") {
        lua.push_value(index);
        lua.call(1, 1);
        if !lua.is_string(-1) {
            lua.raise_error("'__tostring' must return a string");
        }
        return;
    }
    match lua.type_at(index) {
        NUMBER | STRING => lua.push_value(index),
        NIL => lua.push_cstr(c"nil"),
        BOOLEAN => {
            lua.push_cstr(if lua.to_bool(index) {
                c"true"
            } else {
                c"false"
            });
        }
        kind => {
            let name = if lua.get_metafield(index, c"__name") {
                let n = if lua.type_at(-1) == STRING {
                    String::from_utf8_lossy(lua.bytes_at(-1)).into_owned()
                } else {
                    super::lua_type_name(kind).to_owned()
                };
                lua.pop(1);
                n
            } else {
                super::lua_type_name(kind).to_owned()
            };
            // SAFETY: `lua.as_ptr()` is a live `lua_State*`; `lua_topointer` never errors.
            let ptr = unsafe { lua::lua_topointer(lua.as_ptr(), index) };
            let formatted = format!("{name}: {ptr:p}");
            lua.push_str(&formatted);
        }
    }
}

/// Default protected Lua hook for a standalone or worker VM.
///
/// # Safety
/// The function and its `nargs` arguments are on a live Lua stack.
pub(super) unsafe extern "C-unwind" fn protected_call(
    l: *mut State,
    nargs: i32,
    results: i32,
    flags: i32,
) -> i32 {
    // SAFETY: Caller supplies a live `lua_State*` with function and `nargs` arguments on stack.
    let lua = unsafe { LuaStack::from_raw(l) };
    let top = lua.get_top();
    let error_handler = if flags & (NO_TRACEBACK | NO_MESSAGE) == 0 {
        lua.push_cclosure(traceback, 0);
        lua.insert(-2 - nargs);
        top - nargs
    } else {
        0
    };
    let status = lua.pcall(nargs, results, error_handler);
    if status != 0 {
        if flags & NO_MESSAGE == 0 {
            push_error_string(lua);
            let text = String::from_utf8_lossy(lua.bytes_at(-1)).into_owned();
            let prefix = if status == MEMORY_ERROR {
                "System Error"
            } else {
                "Uncaught Error"
            };
            eprintln!("{prefix}: {text}");
            lua.pop(1);
        }
        if flags & NO_EXIT == 0 {
            std::process::exit(-1);
        }
        lua.pop(1);
    }
    if error_handler != 0 {
        lua.remove(error_handler);
    }
    if status != 0 {
        -status
    } else if results == MULTRET {
        lua.get_top() - top + nargs + 1
    } else {
        results
    }
}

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
