//! Protected Lua calls and worker VM hooks for the native binding.

use super::{CfCpcall, CfPcall, FUNCTION, LuvStack, NIL, STRING, with_ctx_mut};
use crate::lua::stack::{LuaStack, OwnedLuaState, SafeLuaFn};
use core::ffi::c_void;
use std::sync::Mutex;

const GLOBALS: i32 = -10002;
const BOOLEAN: i32 = 1;
const NUMBER: i32 = 3;
const TABLE: i32 = 5;
const MULTRET: i32 = -1;
pub(super) const MEMORY_ERROR: i32 = 4;
pub(super) const NO_EXIT: i32 = 1;
const NO_TRACEBACK: i32 = 2;
const NO_MESSAGE: i32 = 4;

/// Makes the state of a worker thread.
pub(in crate::lua) type AcquireVm = fn() -> Option<OwnedLuaState>;

static THREAD_VM: Mutex<AcquireVm> = Mutex::new(acquire_default_vm);

pub(in crate::lua) fn set_thread_vm(acquire: AcquireVm) {
    *THREAD_VM
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = acquire;
}

pub(super) struct WorkerVm(Option<OwnedLuaState>);

// SAFETY: A worker state can move for ownership and final cleanup. Only its
// creating worker uses the Lua state, and work requests root it until completion.
unsafe impl Send for WorkerVm {}

impl Drop for WorkerVm {
    fn drop(&mut self) {
        // Record this VM's existing `luv_context` on whichever thread is closing it (e.g.
        // `WorkerPool::drop` running on the spawning thread) so `__gc` finalizers and libuv close
        // callbacks during `lua_close` resolve `Ctx::get()`, then remove it once closed.
        if let Some(vm) = self.0.take() {
            let ctx = super::record_existing_ctx(LuvStack::from_lua(vm.stack()));
            drop(vm);
            if let Some(ctx) = ctx {
                super::forget_ctx(ctx);
            }
        }
    }
}

impl WorkerVm {
    #[inline(never)]
    pub(super) fn acquire() -> Option<Self> {
        let acquire = *THREAD_VM
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let vm = Self(Some(acquire()?));
        let lua = vm.stack();
        lua.push_bool(true);
        lua.set_field(GLOBALS, c"_THREAD");
        Some(vm)
    }

    pub(super) fn stack(&self) -> LuaStack<'_> {
        self.0.as_ref().expect("live WorkerVm").stack()
    }
}

#[inline(never)]
fn acquire_default_vm() -> Option<OwnedLuaState> {
    let vm = OwnedLuaState::try_new()?;
    vm.open_libs();
    let s = super::LuvStack::from_lua(vm.stack());
    s.get_field(GLOBALS, c"package");
    s.get_field(-1, c"loaded");
    super::module::open_common_stack(s);
    s.set_field(-2, c"luv");
    s.pop(2);
    Some(vm)
}

pub(in crate::lua) fn set_callback(lua: LuaStack, pcall: Option<CfPcall>) {
    with_ctx_mut(LuvStack::from_lua(lua), |ctx| ctx.event_pcall = pcall);
}

pub(in crate::lua) fn set_thread(lua: LuaStack, pcall: Option<CfPcall>) {
    with_ctx_mut(LuvStack::from_lua(lua), |ctx| ctx.thread_pcall = pcall);
}

pub(in crate::lua) fn set_cthread(lua: LuaStack, pcall: Option<CfCpcall>) {
    with_ctx_mut(LuvStack::from_lua(lua), |ctx| ctx.thread_cpcall = pcall);
}

pub(super) fn install_defaults(s: LuvStack) {
    with_ctx_mut(s, |ctx| {
        ctx.event_pcall.get_or_insert(protected_call);
        ctx.thread_pcall.get_or_insert(protected_call);
        ctx.thread_cpcall.get_or_insert(protected_c_call);
    });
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
            let ptr = lua.to_pointer(index);
            let formatted = format!("{name}: {ptr:p}");
            lua.push_str(&formatted);
        }
    }
}

/// Default protected Lua hook for a standalone or worker VM.
///
/// # Safety
/// The function and its `nargs` arguments are on a live Lua stack.
pub(super) extern "C-unwind" fn protected_call(
    lua: LuaStack,
    nargs: i32,
    results: i32,
    flags: i32,
) -> i32 {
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

pub(super) extern "C-unwind" fn protected_c_call(
    lua: LuaStack,
    function: SafeLuaFn,
    value: *mut c_void,
    flags: i32,
) -> i32 {
    lua.push_cclosure(function, 0);
    lua.push_lightuserdata(value);
    protected_call(lua, 1, 0, flags)
}
