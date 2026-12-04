//! Pure Rust replacements for `libuv` subsystems (incremental replacement for `libuv.1.dylib`).
//!
//! Each submodule mirrors the exact `libuv 1.52.1` (Neovim 0.12.6 pin) behavior and error codes so callers
//! in `runtime_rs::uv`, `lua::luv`, and `event` keep 100% identical Lua/editor semantics
//! while monotonically eliminating `_uv_*` dynamic imports from `libuv.1.dylib`.

pub mod callbacks;
pub mod dl;
pub mod error;
pub mod handle;
pub mod helpers;
pub mod ip;
pub mod loop_core;
pub mod os;
pub mod reactor;
pub mod req;
pub mod thread;
pub mod timer;
