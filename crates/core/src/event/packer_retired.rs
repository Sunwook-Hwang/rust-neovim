//! Retired `msgpack_rpc/packer.c` host constants and Lua ref hook.
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};

/// Test-only `api_free_luaref` callback override used by the standalone C/Rust MessagePack
/// packer comparison tests (`tests/rpc_*`, `tests/event_packer_compare.py`).
pub static REOVIM_RPC_PACKER_FREE_LUAREF_HOOK: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

pub(super) unsafe fn api_free_luaref(reference: i32) {
    let hook = REOVIM_RPC_PACKER_FREE_LUAREF_HOOK.load(Ordering::Acquire);
    if !hook.is_null() {
        // SAFETY: `REOVIM_RPC_PACKER_FREE_LUAREF_HOOK` stores a valid `unsafe extern "C" fn(i32)` when non-null.
        let cb: unsafe extern "C" fn(i32) = unsafe { core::mem::transmute(hook) };
        // SAFETY: Test hook obeys `api_free_luaref(i32)` ABI.
        unsafe { cb(reference) };
        return;
    }
    // SAFETY: `reference` is a valid Lua registry reference owned by the caller.
    unsafe {
        crate::upcalls::reovim_lua_free_ref(reference);
    }
}

/// `LUA_NOREF` (lauxlib.h).
pub(super) const LUA_NOREF: i32 = -2;
/// `EXT_OBJECT_TYPE_SHIFT` = `kObjectTypeBuffer`.
pub(super) const EXT_OBJECT_TYPE_SHIFT: i32 = 8;
