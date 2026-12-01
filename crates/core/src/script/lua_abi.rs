//! Shared Lua ABI types, statics, and cold counters owned by `L1` (`reovim-state`)
//! so `L0..L6` never import `L7` (`reovim-lua`).

use crate::ffi::luajit::State;
use core::ptr;
#[cfg(feature = "steel")]
use core::sync::atomic::{AtomicI32, AtomicPtr, Ordering};
use core::sync::atomic::{AtomicU64, Ordering as CounterOrdering};

/// All of the former `RuntimeHost` fields are constants or direct references now;
/// the type is kept as a marker for the `reovim_lua_*` entry points.
pub type RuntimeHost = u8;

/// Static marker passed to `reovim_lua_*` entry points.
#[unsafe(no_mangle)]
pub static reovim_lua_runtime_host: RuntimeHost = 0;

/// `offsetof(expand_T, xp_luaref)`.
pub(crate) const XP_LUAREF: usize = 40;

/// Main LuaJIT state pointer (null until LuaJIT initializes).
#[allow(non_upper_case_globals)]
pub(crate) static mut global_lstate: *mut State = ptr::null_mut();

/// Non-zero while executing inside a Lua fast-event callback.
#[allow(non_upper_case_globals)]
pub(crate) static mut in_fast_callback: i32 = 0;

#[cfg(feature = "steel")]
pub(crate) static DEFERRED_LUA_ARGV: AtomicPtr<*mut u8> = AtomicPtr::new(ptr::null_mut());
#[cfg(feature = "steel")]
pub(crate) static DEFERRED_LUA_ARGC: AtomicI32 = AtomicI32::new(0);
#[cfg(feature = "steel")]
pub(crate) static DEFERRED_LUA_ARG0: AtomicI32 = AtomicI32::new(0);

/// Records process `argv` so Steel-mode startup can skip `nlua_init` and boot
/// LuaJIT lazily on the first explicit Lua entry point.
#[cfg(feature = "steel")]
pub(crate) unsafe fn defer_lua_init(args: *mut *mut u8, count: i32, arg0: i32) {
    DEFERRED_LUA_ARGV.store(args, Ordering::Release);
    DEFERRED_LUA_ARGC.store(count, Ordering::Release);
    DEFERRED_LUA_ARG0.store(arg0, Ordering::Release);
}

pub(crate) static ON_KEY_LUA_ROUNDTRIPS: AtomicU64 = AtomicU64::new(0);
pub(crate) static PCALL_DEBUG_LOOKUPS: AtomicU64 = AtomicU64::new(0);

/// Dump Lua hotpath counters (`on_key_roundtrips`, `pcall_debug_lookups`) if
/// `RVI_LUA_HOTPATH_STATS_PATH` is set.
pub fn dump_lua_hotpath_stats() {
    if let Ok(path) = std::env::var("RVI_LUA_HOTPATH_STATS_PATH")
        && !path.is_empty()
    {
        let on_key = ON_KEY_LUA_ROUNDTRIPS.load(CounterOrdering::Relaxed);
        let pcall_dbg = PCALL_DEBUG_LOOKUPS.load(CounterOrdering::Relaxed);
        let _ = std::fs::write(
            &path,
            format!("{{\"on_key_roundtrips\":{on_key},\"pcall_debug_lookups\":{pcall_dbg}}}\n"),
        );
    }
}
