//! Common Lua stack and context operations for the native luv binding.
//!
//! The Lua interface and registry conventions follow luv 1.52.1-0, licensed
//! under Apache-2.0 by the Luvit Authors.

use crate::{ffi::luajit as lua, lua::converter::State};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

mod async_handle;
mod check;
mod constants;
mod dns;
mod exports;
mod f1;
mod fs;
mod fs_event;
mod fs_poll;
mod handle;
mod hooks;
mod idle;
mod loop_api;
mod misc;
mod module;
mod pipe;
mod poll;
mod posix;
mod prepare;
mod process;
mod req;
mod signal;
mod stack;
mod stat;
mod stream;
mod tcp;
mod thread;
mod thread_arg;
mod timer;
mod tty;
mod udp;
mod work;
mod wtf8;

#[cfg(test)]
mod f1_tests;

pub(super) use exports::{
    luaopen_luv, luv_set_callback, luv_set_cthread, luv_set_loop, luv_set_thread, luv_set_thread_cb,
};

pub(super) type LuaFn = unsafe extern "C-unwind" fn(*mut State) -> i32;
type SafeLuaFn = fn(LuvStack) -> i32;
type CfPcall = unsafe extern "C-unwind" fn(*mut State, i32, i32, i32) -> i32;
type CfCpcall = unsafe extern "C-unwind" fn(*mut State, LuaFn, *mut c_void, i32) -> i32;
pub(super) type Method = (&'static CStr, LuaFn);
type SafeMethod = (&'static CStr, SafeLuaFn);
use stack::LuvStack;
pub(super) type RawHandle = *mut c_void;

/// Validate a `uv_async` Lua userdata at `index` and return its underlying `uv_async_t` pointer.
///
/// # Safety
/// Caller supplies a live Lua state with a `uv_async` userdata at `index`.
pub(in crate::lua) unsafe fn raw_async_handle(l: *mut State, index: i32) -> *mut c_void {
    // SAFETY: Caller supplies a valid Lua state; `handle::check_kind` validates `uv_async`.
    unsafe { handle::check_kind(l, index, HandleKind::Async) }
}
pub(super) type RawReq = *mut c_void;
pub(super) type LuaRef = i32;

pub(super) const REGISTRY: i32 = -10000;
pub(super) const NOREF: LuaRef = -2;
pub(super) const REFNIL: LuaRef = -1;
const NIL: i32 = 0;
const STRING: i32 = 4;
const FUNCTION: i32 = 6;

#[derive(Clone, Copy)]
pub(super) enum CallbackSlot {
    Close,
    Event,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub(super) enum HandleKind {
    Async = 1,
    Check = 2,
    FsEvent = 3,
    FsPoll = 4,
    Handle = 5,
    Idle = 6,
    Pipe = 7,
    Poll = 8,
    Prepare = 9,
    Process = 10,
    Stream = 11,
    Tcp = 12,
    Timer = 13,
    Tty = 14,
    Udp = 15,
    Signal = 16,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub(super) enum ReqKind {
    Req = 1,
    Connect = 2,
    Write = 3,
    Shutdown = 4,
    UdpSend = 5,
    Fs = 6,
    Work = 7,
    GetAddrInfo = 8,
    GetNameInfo = 9,
    Random = 10,
}

/// Public C layout of `luv_ctx_t`. Coroutines look it up in their shared registry.
#[repr(C)]
pub(super) struct LuvCtx {
    pub(super) loop_: *mut c_void,
    pub(super) state: *mut State,
    pub(super) event_pcall: Option<CfPcall>,
    pub(super) thread_pcall: Option<CfPcall>,
    pub(super) thread_cpcall: Option<CfCpcall>,
    pub(super) mode: i32,
    pub(super) extra: *mut c_void,
}

/// Find or initialize the context without changing the caller's stack height.
///
/// # Safety
/// `l` is live and its luv registry entries, if present, have the luv ABI layout.
#[inline(never)]
pub(super) unsafe fn context(l: *mut State) -> *mut LuvCtx {
    // SAFETY: The live registry owns any existing context and accepts these stack operations.
    unsafe {
        lua::lua_pushstring(l, c"luv_context".as_ptr().cast());
        lua::lua_rawget(l, REGISTRY);
        let context = if lua::lua_type(l, -1) == NIL {
            lua::lua_pushstring(l, c"luv_context".as_ptr().cast());
            let context = lua::lua_newuserdata(l, size_of::<LuvCtx>()).cast::<LuvCtx>();
            context.write(LuvCtx {
                loop_: ptr::null_mut(),
                state: ptr::null_mut(),
                event_pcall: None,
                thread_pcall: None,
                thread_cpcall: None,
                mode: 0,
                extra: ptr::null_mut(),
            });
            lua::lua_rawset(l, REGISTRY);
            lua::lua_createtable(l, 0, 0);
            lua::lua_setfield(l, REGISTRY, c"LUV_HANDLES".as_ptr().cast());
            context
        } else {
            lua::lua_touserdata(l, -1).cast::<LuvCtx>()
        };
        lua::lua_settop(l, -2);
        context
    }
}

/// Set the editor's borrowed loop before opening the module.
///
/// # Safety
/// `l` is live. A non-null `loop_` is initialized and outlives its use by this VM.
pub(super) unsafe fn set_loop(l: *mut State, loop_: *mut c_void) {
    // SAFETY: The registry owns a live context for this VM.
    unsafe {
        let context = context(l);
        (*context).loop_ = loop_;
        (*context).state = l;
        (*context).mode = -1;
    }
}

/// Push a metatable with the name supplied by luv's Lua 5.1 compatibility layer.
fn new_metatable_stack(s: LuvStack, name: &CStr) {
    if s.inner().new_metatable(name) {
        s.push_cstr(name);
        s.set_field(-2, c"__name");
    }
}

/// Push a metatable with the name supplied by luv's Lua 5.1 compatibility layer.
#[inline(never)]
pub(super) unsafe fn new_metatable(l: *mut State, name: &CStr) {
    // SAFETY: The caller supplies a live Lua state and a NUL-terminated name.
    let s = unsafe { LuvStack::from_raw(l) };
    new_metatable_stack(s, name);
}

const LUA_UPVALUEINDEX_1: i32 = -10003;

extern "C-unwind" fn safe_lua_trampoline(lua: crate::lua::stack::LuaStack) -> i32 {
    let ptr = lua.to_userdata(LUA_UPVALUEINDEX_1);
    // SAFETY: `safe_lua_trampoline` is only registered by `register_safe_functions_stack` with a
    // `SafeLuaFn` function pointer stored in upvalue 1 (`LUA_UPVALUEINDEX_1`).
    let func: SafeLuaFn = unsafe { core::mem::transmute::<*mut c_void, SafeLuaFn>(ptr) };
    func(LuvStack::from_lua(lua))
}

/// Register Safe Rust closures in the table at the top of the Lua stack.
#[inline(never)]
fn register_safe_functions_stack(s: LuvStack, functions: &[SafeMethod]) {
    let lua = s.inner();
    for &(name, function) in functions {
        lua.push_lightuserdata(function as *mut c_void);
        lua.push_cclosure(safe_lua_trampoline, 1);
        lua.set_field(-2, name);
    }
}

/// Register Safe Rust closures in the table at the top of the Lua stack.
///
/// # Safety
/// `l` is live and has a table on top.
#[inline(never)]
unsafe fn register_safe_functions(l: *mut State, functions: &[SafeMethod]) {
    // SAFETY: `l` is a live `lua_State*` with a table on top.
    register_safe_functions_stack(unsafe { LuvStack::from_raw(l) }, functions);
}

/// Register new closures in the table at the top of the Lua stack.
///
/// # Safety
/// `l` is live and has a table on top. The functions obey the Lua C ABI.
#[inline(never)]
pub(super) unsafe fn register_functions(l: *mut State, functions: &[Method]) {
    for &(name, function) in functions {
        // SAFETY: The closure is pushed above the caller's table and popped by lua_setfield.
        unsafe {
            lua::lua_pushcclosure(l, function, 0);
            lua::lua_setfield(l, -2, name.as_ptr().cast());
        }
    }
}

/// Read an address string with the same C-string semantics as luv 1.52.1-0.
pub(super) unsafe fn check_address_string(l: *mut State, index: i32) -> *const u8 {
    // SAFETY: The caller supplies a live Lua stack, which owns the returned bytes.
    unsafe { lua::luaL_checklstring(l, index, ptr::null_mut()) }
}

fn lua_type_name(kind: i32) -> &'static str {
    match kind {
        -1 => "no value",
        0 => "nil",
        1 => "boolean",
        2 => "light userdata",
        3 => "number",
        4 => "string",
        5 => "table",
        6 => "function",
        7 => "userdata",
        8 => "thread",
        _ => "cdata",
    }
}

/// Raise a Lua argument error unless the value is callable.
#[inline(never)]
fn check_callable_stack(s: LuvStack, index: i32) {
    let callable = if s.get_metafield(index, c"__call") {
        let is_function = s.type_at(-1) == FUNCTION;
        s.pop(1);
        is_function
    } else {
        s.type_at(index) == FUNCTION
    };
    if callable {
        return;
    }

    let got = if s.get_metafield(index, c"__name") && s.type_at(-1) == STRING {
        let name = String::from_utf8_lossy(s.bytes_at(-1)).into_owned();
        s.pop(1);
        name
    } else {
        let kind = s.type_at(index);
        lua_type_name(kind).to_owned()
    };
    let msg = std::ffi::CString::new(format!("function or callable table expected, got {got}"))
        .unwrap_or_else(|_| std::ffi::CString::new("function or callable table expected").unwrap());
    s.arg_error(index, &msg);
}

/// Raise a Lua argument error unless the value is callable.
///
/// # Safety
/// `l` is live. The caller permits the Lua error to unwind without Rust-owned state.
#[inline(never)]
pub(super) unsafe fn check_callable(l: *mut State, index: i32) {
    // SAFETY: Caller supplies a live Lua state.
    check_callable_stack(unsafe { LuvStack::from_raw(l) }, index);
}

/// Push the nil, message and named code returned for a synchronous libuv error.
#[cold]
#[inline(never)]
fn error_stack(s: LuvStack, status: i32) -> i32 {
    constants::push_uv_error(s, status, None)
}

/// Push the nil, message and named code returned for a synchronous libuv error.
///
/// # Safety
/// `l` is live and `status` is a negative libuv error code.
#[cold]
#[inline(never)]
pub(super) unsafe fn error(l: *mut State, status: i32) -> i32 {
    // SAFETY: Caller supplies a live Lua state.
    error_stack(unsafe { LuvStack::from_raw(l) }, status)
}

/// Push an integer libuv result or the synchronous error triple.
#[inline(never)]
fn result_stack(s: LuvStack, status: i32) -> i32 {
    if status < 0 {
        return error_stack(s, status);
    }
    s.push_integer(status as isize);
    1
}

/// Push an integer libuv result or the synchronous error triple.
///
/// # Safety
/// `l` is a live Lua state.
#[inline(never)]
pub(super) unsafe fn result(l: *mut State, status: i32) -> i32 {
    // SAFETY: Caller supplies a live Lua state.
    result_stack(unsafe { LuvStack::from_raw(l) }, status)
}

/// Push the error-name-or-nil argument used by callbacks.
///
/// # Safety
/// `l` is a live Lua state.
pub(super) unsafe fn push_status(l: *mut State, status: i32) {
    // SAFETY: The caller supplies a live Lua state.
    let s = unsafe { LuvStack::from_raw(l) };
    if status < 0 {
        let (name, _) = constants::uv_error_name_and_desc(status);
        s.push_bytes(name);
    } else {
        s.push_nil();
    }
}

#[cfg(test)]
mod tests;
