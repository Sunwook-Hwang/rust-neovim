//! Pure Rust replacements for `libuv` subsystems (incremental replacement for `libuv.1.dylib`).
//!
//! Each submodule mirrors the exact `libuv 1.53.0` behavior and error codes so callers
//! in `runtime_rs::uv`, `lua::luv`, and `event` keep 100% identical Lua/editor semantics
//! while monotonically eliminating `_uv_*` dynamic imports from `libuv.1.dylib`.

pub(crate) mod callbacks;
pub(crate) mod dl;
pub(crate) mod error;
pub(crate) mod handle;
pub(crate) mod helpers;
pub(crate) mod ip;
pub(crate) mod loop_core;
pub(crate) mod os;
pub(crate) mod reactor;
pub(crate) mod req;
pub(crate) mod thread;
pub(crate) mod timer;
