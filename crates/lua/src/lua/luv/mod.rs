//! Common Lua stack and context operations for the native luv binding.
//!
//! The Lua interface and registry conventions follow luv 1.52.1-0, licensed
//! under Apache-2.0 by the Luvit Authors.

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
mod native;
mod pipe;
mod poll;
mod posix;
mod prepare;
mod process;
mod req;
mod request;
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
    luaopen_luv, luv_set_callback, luv_set_cthread, luv_set_loop, luv_set_thread, luv_set_thread_vm,
};

type SafeLuaFn = fn(LuvStack) -> i32;
type CfPcall = extern "C-unwind" fn(crate::lua::stack::LuaStack, i32, i32, i32) -> i32;
type CfCpcall = extern "C-unwind" fn(
    crate::lua::stack::LuaStack,
    crate::lua::stack::SafeLuaFn,
    *mut c_void,
    i32,
) -> i32;
type SafeMethod = (&'static CStr, SafeLuaFn);
pub(in crate::lua) use native::Loop;
use stack::LuvStack;
pub(super) type RawHandle = *mut c_void;

/// 16-byte aligned zeroed heap storage for opaque libuv handles and requests.
///
/// Backed by `Vec<Aligned16>` rather than `Box<[Aligned16]>` so moving ownership into
/// `HandleData`/`WorkPayload`/`ThreadNotify` does not retag or invalidate the raw pointer
/// already handed to libuv.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
struct Aligned16([u8; 16]);

pub(super) struct OwnedUvStorage(Vec<Aligned16>);

impl OwnedUvStorage {
    /// Allocates at least `byte_len` zero-initialized bytes with 16-byte alignment.
    #[inline]
    pub(super) fn new_zeroed(byte_len: usize) -> Self {
        let chunks = byte_len.div_ceil(16).max(1);
        Self(vec![Aligned16([0u8; 16]); chunks])
    }

    /// The address of the storage. It does not change when this value moves.
    #[inline]
    fn as_non_null(&mut self) -> ptr::NonNull<c_void> {
        ptr::NonNull::from(self.0.as_mut_slice()).cast()
    }

    /// Writes a native-endian `i32` at an aligned byte offset within one 16-byte chunk.
    pub(super) fn write_i32_at(&mut self, offset: usize, value: i32) {
        let chunk = offset / 16;
        let rem = offset % 16;
        debug_assert!(rem + 4 <= 16);
        self.0[chunk].0[rem..rem + 4].copy_from_slice(&value.to_ne_bytes());
    }
}

/// Validate a `uv_async` Lua userdata at `index` and return its underlying `uv_async_t` pointer.
pub(in crate::lua) fn raw_async_handle(
    lua: crate::lua::stack::LuaStack,
    index: i32,
) -> *mut c_void {
    handle::check::<native::Async>(LuvStack::from_lua(lua), index)
        .native()
        .as_ptr()
}
pub(super) type LuaRef = i32;

pub(super) const REGISTRY: i32 = -10000;
pub(super) const NOREF: LuaRef = -2;
pub(super) const REFNIL: LuaRef = -1;
const NIL: i32 = 0;
const BOOLEAN: i32 = 1;
const NUMBER: i32 = 3;
const STRING: i32 = 4;
const FUNCTION: i32 = 6;

#[derive(Clone, Copy)]
pub(super) enum CallbackSlot {
    Close,
    Event,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

impl HandleKind {
    /// Pure Safe Rust mapping from libuv `uv_handle_type` integer to static type name.
    pub(super) const fn name_from_raw(kind: i32) -> Option<&'static CStr> {
        match kind {
            1 => Some(c"async"),
            2 => Some(c"check"),
            3 => Some(c"fs_event"),
            4 => Some(c"fs_poll"),
            5 => Some(c"handle"),
            6 => Some(c"idle"),
            7 => Some(c"pipe"),
            8 => Some(c"poll"),
            9 => Some(c"prepare"),
            10 => Some(c"process"),
            11 => Some(c"stream"),
            12 => Some(c"tcp"),
            13 => Some(c"timer"),
            14 => Some(c"tty"),
            15 => Some(c"udp"),
            16 => Some(c"signal"),
            17 => Some(c"file"),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub(super) enum ReqKind {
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

impl ReqKind {
    /// Pure Safe Rust mapping from libuv `uv_req_type` integer to static type name.
    pub(super) const fn name_from_raw(kind: i32) -> Option<&'static CStr> {
        match kind {
            1 => Some(c"req"),
            2 => Some(c"connect"),
            3 => Some(c"write"),
            4 => Some(c"shutdown"),
            5 => Some(c"udp_send"),
            6 => Some(c"fs"),
            7 => Some(c"work"),
            8 => Some(c"getaddrinfo"),
            9 => Some(c"getnameinfo"),
            10 => Some(c"random"),
            _ => None,
        }
    }
}

/// Public C layout of `luv_ctx_t`. Coroutines look it up in their shared registry.
#[derive(Clone, Copy)]
#[repr(C)]
struct LuvCtx<'l> {
    /// None after the loop was closed.
    loop_: Option<Loop>,
    /// The state that runs the callbacks.
    state: LuvStack<'l>,
    event_pcall: Option<CfPcall>,
    thread_pcall: Option<CfPcall>,
    thread_cpcall: Option<CfCpcall>,
    mode: i32,
    extra: *mut c_void,
}

/// Address-keyed handle to the VM's registry-owned `LuvCtx` on its owning thread.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Ctx(usize);

thread_local! {
    /// Owning `LuvStack` per initialized `luv_context` userdata address on this thread.
    static VM_STACKS: core::cell::RefCell<std::collections::BTreeMap<usize, LuvStack<'static>>> =
        const { core::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

fn record_ctx_state(addr: usize, state: LuvStack<'static>) {
    let _ = VM_STACKS.try_with(|map| {
        if let Ok(mut map) = map.try_borrow_mut() {
            map.insert(addr, state);
        }
    });
}

impl Ctx {
    #[cfg(test)]
    const fn empty() -> Self {
        Self(0)
    }

    fn addr(self) -> usize {
        self.0
    }

    fn get(self) -> LuvCtx<'static> {
        let state = VM_STACKS
            .try_with(|map| map.borrow().get(&self.0).copied())
            .ok()
            .flatten()
            .expect("initialized luv context on owning thread");
        state.push_cstr(c"luv_context");
        state.raw_get(REGISTRY);
        let ctx = state
            .inner()
            .read_copy_userdata::<LuvCtx<'static>>(-1)
            .expect("initialized luv_context");
        state.pop(1);
        ctx
    }
}

impl LuvCtx<'_> {
    /// The loop for a call that needs one.
    fn open_loop(&self, s: LuvStack) -> Loop {
        self.loop_
            .unwrap_or_else(|| s.raise_error("the loop is closed"))
    }

    /// Run the function below the `nargs` values on the top of the stack as an event callback.
    fn call_event(&self, nargs: i32) {
        let pcall = self.event_pcall.expect("initialized luv callback hook");
        pcall(self.state.inner(), nargs, 0, 0);
    }
}

/// Find or initialize the context without changing the caller's stack height.
#[inline(never)]
fn context(s: LuvStack) -> Ctx {
    s.push_cstr(c"luv_context");
    s.raw_get(REGISTRY);
    let addr = if s.type_at(-1) == NIL {
        s.pop(1);
        s.push_cstr(c"luv_context");
        let raw = s.inner().push_copy_userdata(LuvCtx {
            loop_: None,
            state: s,
            event_pcall: None,
            thread_pcall: None,
            thread_cpcall: None,
            mode: 0,
            extra: ptr::null_mut(),
        });
        let stored = s
            .inner()
            .read_copy_userdata::<LuvCtx<'static>>(-1)
            .expect("freshly pushed luv_context");
        s.raw_set(REGISTRY);
        s.create_table(0, 0);
        s.set_field(REGISTRY, c"LUV_HANDLES");
        let addr = raw.addr();
        record_ctx_state(addr, stored.state);
        addr
    } else {
        let addr = s.inner().to_userdata(-1).addr();
        let stored = s
            .inner()
            .read_copy_userdata::<LuvCtx<'static>>(-1)
            .expect("initialized luv_context");
        s.pop(1);
        record_ctx_state(addr, stored.state);
        addr
    };
    Ctx(addr)
}

/// Borrow the VM's registry-owned `LuvCtx` mutably by copying it out of the userdata and writing it back.
fn with_ctx_mut<'l, R>(s: LuvStack<'l>, f: impl FnOnce(&mut LuvCtx<'l>) -> R) -> R {
    let ctx_handle = context(s);
    s.push_cstr(c"luv_context");
    s.raw_get(REGISTRY);
    let mut ctx = s
        .inner()
        .read_copy_userdata::<LuvCtx<'l>>(-1)
        .expect("initialized luv_context");
    s.pop(1);
    let result = f(&mut ctx);
    s.push_cstr(c"luv_context");
    s.raw_get(REGISTRY);
    s.inner().write_copy_userdata(-1, ctx);
    let stored = s
        .inner()
        .read_copy_userdata::<LuvCtx<'static>>(-1)
        .expect("updated luv_context");
    s.pop(1);
    record_ctx_state(ctx_handle.addr(), stored.state);
    result
}

/// Borrow the VM's registry-owned `LuvCtx` immutably.
fn with_ctx<'l, R>(s: LuvStack<'l>, f: impl FnOnce(&LuvCtx<'l>) -> R) -> R {
    let _ = context(s);
    s.push_cstr(c"luv_context");
    s.raw_get(REGISTRY);
    let ctx = s
        .inner()
        .read_copy_userdata::<LuvCtx<'l>>(-1)
        .expect("initialized luv_context");
    s.pop(1);
    f(&ctx)
}

/// Set the editor's borrowed loop on a live `LuaStack` before opening the module.
pub(in crate::lua) fn set_loop(lua: crate::lua::stack::LuaStack, loop_: Loop) {
    set_loop_stack(LuvStack::from_lua(lua), Some(loop_));
}

/// Set the editor's borrowed loop on a live `LuvStack`.
fn set_loop_stack(s: LuvStack, loop_: Option<Loop>) {
    let state = s;
    with_ctx_mut(s, |ctx| {
        ctx.loop_ = loop_;
        ctx.state = state;
        ctx.mode = -1;
    });
}

/// Push a metatable with the name supplied by luv's Lua 5.1 compatibility layer.
fn new_metatable_stack(s: LuvStack, name: &CStr) {
    if s.inner().new_metatable(name) {
        s.push_cstr(name);
        s.set_field(-2, c"__name");
    }
}

const LUA_UPVALUEINDEX_1: i32 = -10003;

extern "C-unwind" fn safe_lua_trampoline(lua: crate::lua::stack::LuaStack) -> i32 {
    let Some(func) = lua.read_copy_userdata::<SafeLuaFn>(LUA_UPVALUEINDEX_1) else {
        lua.raise_error("invalid luv function upvalue");
    };
    func(LuvStack::from_lua(lua))
}

/// Register Safe Rust closures in the table at the top of the Lua stack.
#[inline(never)]
fn register_safe_functions_stack(s: LuvStack, functions: &[SafeMethod]) {
    let lua = s.inner();
    for &(name, function) in functions {
        lua.push_copy_userdata(function);
        lua.push_cclosure(safe_lua_trampoline, 1);
        lua.set_field(-2, name);
    }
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

    s.arg_type_error(index, "function or callable table expected");
}

/// Push the nil, message and named code returned for a synchronous libuv error.
#[cold]
#[inline(never)]
fn error_stack(s: LuvStack, status: i32) -> i32 {
    constants::push_uv_error(s, status, None)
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

#[cfg(test)]
mod owned_uv_storage_safe_tests {
    use super::OwnedUvStorage;

    #[test]
    fn owned_uv_storage_is_16_byte_aligned_and_stable_across_move() {
        let mut s0 = OwnedUvStorage::new_zeroed(0);
        assert_eq!(s0.byte_len(), 16);
        assert_eq!(s0.as_mut_ptr().addr() % 16, 0);

        let mut s1 = OwnedUvStorage::new_zeroed(97);
        assert_eq!(s1.byte_len(), 112);
        let ptr_before = s1.as_mut_ptr();
        assert_eq!(ptr_before.addr() % 16, 0);
        let mut moved = s1;
        assert_eq!(moved.as_mut_ptr(), ptr_before);
        assert_eq!(moved.byte_len(), 112);
    }

    #[test]
    fn safe_lua_trampoline_dispatches_via_typed_copy_userdata() {
        fn add_one(s: super::LuvStack) -> i32 {
            let n = s.check_integer(1);
            s.push_integer(n + 1);
            1
        }
        let vm = crate::lua::stack::OwnedLuaState::new();
        vm.open_libs();
        let s = super::LuvStack::from_lua(vm.stack());
        s.create_table(0, 1);
        super::register_safe_functions_stack(s, &[(c"add_one", add_one)]);
        s.set_field(-10002, c"d119_mod");
        vm.eval(
            b"assert(d119_mod.add_one(41) == 42)",
            c"d119_trampoline_test",
        )
        .expect("d119_trampoline_test");
    }
}

#[cfg(test)]
mod tests;
