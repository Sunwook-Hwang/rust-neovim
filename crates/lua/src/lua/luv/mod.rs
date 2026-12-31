//! Common Lua stack and context operations for the native luv binding.
//!
//! The Lua interface and registry conventions follow luv 1.52.1-0, licensed
//! under Apache-2.0 by the Luvit Authors.
// The notice of luv.c:
//
// Copyright 2014 The Luvit Authors. All Rights Reserved.
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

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

/// Thread-safe handle to wake a `uv_async` Lua userdata from a background worker thread.
pub(in crate::lua) struct LuvAsyncWaker(handle::Live<native::Async>);

impl LuvAsyncWaker {
    /// Signals the `uv_async` handle on the main loop (`uv_async_send` is libuv's thread-safe wake).
    pub(in crate::lua) fn wake(&self) {
        let _ = native::uv_async_send(self.0.native());
    }
}

/// Validate a `uv_async` Lua userdata at `index` and return a thread-safe waker for it.
pub(in crate::lua) fn async_waker(lua: crate::lua::stack::LuaStack, index: i32) -> LuvAsyncWaker {
    LuvAsyncWaker(handle::check::<native::Async>(
        LuvStack::from_lua(lua),
        index,
    ))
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
    /// Fast 1-entry cache of `(luv_context addr, LuvCtx)` for the active VM on this thread.
    static LAST_CTX: core::cell::Cell<Option<(usize, LuvCtx<'static>)>> =
        const { core::cell::Cell::new(None) };
    /// Cached `LuvCtx` snapshots per initialized `luv_context` userdata address on this thread.
    static VM_CTXS: core::cell::RefCell<Vec<(usize, LuvCtx<'static>)>> =
        const { core::cell::RefCell::new(Vec::new()) };
    /// Set when a worker thread hits `LUA_ERRMEM` so no subsequent callback or Lua statement runs.
    static THREAD_ENDED: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

extern "C-unwind" fn thread_ended_hook(
    lua: crate::lua::stack::LuaStack<'_>,
    _: &crate::lua::stack::HookDebug,
) {
    if is_thread_ended() {
        raise_thread_ended(lua);
    }
}

/// Whether the current worker thread was ended by an out-of-memory error in a callback.
#[inline]
pub(in crate::lua) fn is_thread_ended() -> bool {
    THREAD_ENDED
        .try_with(core::cell::Cell::get)
        .unwrap_or(false)
}

/// Mark the current worker thread as ended and install an abort hook on every Lua event/instruction
/// so even `pcall`/`xpcall` around `uv.run()` cannot resume the thread function.
pub(in crate::lua) fn mark_thread_ended(lua: crate::lua::stack::LuaStack<'_>) {
    let _ = THREAD_ENDED.try_with(|ended| ended.set(true));
    lua.set_abort_hook(thread_ended_hook);
}

/// Clear the worker-ended flag and remove the abort hook before closing the worker VM.
pub(in crate::lua) fn clear_thread_ended(lua: crate::lua::stack::LuaStack<'_>) {
    let _ = THREAD_ENDED.try_with(|ended| ended.set(false));
    lua.clear_hook();
}

/// Unwind out of a C function or debug hook without allocating a Lua error message.
pub(super) fn raise_thread_ended(lua: crate::lua::stack::LuaStack<'_>) -> ! {
    lua.push_nil();
    lua.rethrow_error();
    unreachable!("lua_error never returns")
}

fn record_ctx(addr: usize, ctx: LuvCtx<'static>) {
    let _ = LAST_CTX.try_with(|last| last.set(Some((addr, ctx))));
    let _ = VM_CTXS.try_with(|list| {
        if let Ok(mut list) = list.try_borrow_mut() {
            if let Some((_, slot)) = list.iter_mut().find(|(k, _)| *k == addr) {
                *slot = ctx;
            } else {
                list.push((addr, ctx));
            }
        }
    });
}

fn forget_ctx(ctx: Ctx) {
    let _ = LAST_CTX.try_with(|last| {
        if last.get().is_some_and(|(addr, _)| addr == ctx.0) {
            last.set(None);
        }
    });
    let _ = VM_CTXS.try_with(|list| {
        if let Ok(mut list) = list.try_borrow_mut()
            && let Some(idx) = list.iter().position(|(k, _)| *k == ctx.0)
        {
            list.swap_remove(idx);
        }
    });
}

/// If `s` already has an initialized `luv_context` in its registry, record it for the current
/// thread without allocating new Lua objects (used before `lua_close` on cross-thread VM drops).
fn record_existing_ctx(s: LuvStack) -> Option<Ctx> {
    s.push_cstr(c"luv_context");
    s.raw_get(REGISTRY);
    let ctx = if s.type_at(-1) != NIL
        && let Some(stored) = s.inner().read_copy_userdata::<LuvCtx<'static>>(-1)
    {
        let addr = s.inner().to_userdata(-1).addr();
        record_ctx(addr, stored);
        Some(Ctx(addr))
    } else {
        None
    };
    s.pop(1);
    ctx
}

impl Ctx {
    #[cfg(test)]
    const fn empty() -> Self {
        Self(0)
    }

    fn addr(self) -> usize {
        self.0
    }

    #[inline]
    fn get(self) -> LuvCtx<'static> {
        if let Ok(Some((addr, ctx))) = LAST_CTX.try_with(core::cell::Cell::get)
            && addr == self.0
        {
            return ctx;
        }
        self.get_slow()
    }

    #[cold]
    #[inline(never)]
    fn get_slow(self) -> LuvCtx<'static> {
        let ctx = VM_CTXS
            .try_with(|list| {
                list.borrow()
                    .iter()
                    .find_map(|&(addr, ctx)| (addr == self.0).then_some(ctx))
            })
            .ok()
            .flatten()
            .expect("initialized luv context on owning thread");
        let _ = LAST_CTX.try_with(|last| last.set(Some((self.0, ctx))));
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
        if is_thread_ended() {
            self.state.pop(nargs + 1);
            if let Some(loop_) = self.loop_ {
                native::uv_stop(loop_);
            }
            return;
        }
        let pcall = self.event_pcall.expect("initialized luv callback hook");
        let status = pcall(self.state.inner(), nargs, 0, 0);
        if (status == -hooks::MEMORY_ERROR || is_thread_ended())
            && let Some(loop_) = self.loop_
        {
            native::uv_stop(loop_);
        }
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
        record_ctx(addr, stored);
        addr
    } else {
        let addr = s.inner().to_userdata(-1).addr();
        let stored = s
            .inner()
            .read_copy_userdata::<LuvCtx<'static>>(-1)
            .expect("initialized luv_context");
        s.pop(1);
        record_ctx(addr, stored);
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
    record_ctx(ctx_handle.addr(), stored);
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
    lua.begin_entry();
    let results = func(LuvStack::from_lua(lua));
    lua.end_entry(results)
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
        3 => "number",
        4 => "string",
        5 => "table",
        6 => "function",
        // LuaJIT has one name for both kinds.
        2 | 7 => "userdata",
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
        let mut small = OwnedUvStorage::new_zeroed(0);
        assert_eq!(small.0.len(), 1);
        assert_eq!(small.as_non_null().addr().get() % 16, 0);

        let mut large = OwnedUvStorage::new_zeroed(97);
        assert_eq!(large.0.len(), 7);
        let before = large.as_non_null();
        let mut moved = large;
        assert_eq!(moved.as_non_null(), before);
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
