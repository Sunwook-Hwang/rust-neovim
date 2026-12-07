//! Shared Lua ABI types, statics, and cold counters owned by `L1` (`reovim-state`)
//! so `L0..L6` never import `L7` (`reovim-lua`).

use crate::ffi::luajit::State;
use core::ptr;
use core::sync::atomic::{AtomicI32, AtomicU64, Ordering as CounterOrdering};
use reovim_base::SyncCell;

/// `offsetof(expand_T, xp_luaref)`.
pub const XP_LUAREF: usize = 40;

/// Main LuaJIT state pointer (null until LuaJIT initializes).
#[allow(non_upper_case_globals)]
pub static global_lstate: SyncCell<*mut State> = SyncCell::new(ptr::null_mut());

/// Non-zero while executing inside a Lua fast-event callback.
#[allow(non_upper_case_globals)]
pub static in_fast_callback: AtomicI32 = AtomicI32::new(0);

pub static ON_KEY_LUA_ROUNDTRIPS: AtomicU64 = AtomicU64::new(0);

/// Dump Lua hotpath counters (`on_key_roundtrips`) if
/// `RVI_LUA_HOTPATH_STATS_PATH` is set.
pub fn dump_lua_hotpath_stats() {
    if let Ok(path) = std::env::var("RVI_LUA_HOTPATH_STATS_PATH")
        && !path.is_empty()
    {
        let on_key = ON_KEY_LUA_ROUNDTRIPS.load(CounterOrdering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"on_key_roundtrips\":{on_key}}}\n"));
    }
}
