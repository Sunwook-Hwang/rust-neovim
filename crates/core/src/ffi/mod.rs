//! Centralized external C library FFI isolation layer.
//!
//! Direct `extern "C"` / `extern "C-unwind"` declarations for external C
//! dependencies (`libc`/`iconv`, `libuv`, `LuaJIT`, `luv`, `Tree-sitter`, `utf8proc`,
//! `libvterm`) live here so non-FFI modules import typed `pub(crate)` bindings
//! instead of scattering local `extern` blocks.

pub(crate) mod libc_ext;
pub(crate) mod libuv;
pub(crate) mod luajit;
pub(crate) mod luv;
pub(crate) mod mpack;
pub(crate) mod termkey;
pub(crate) mod treesitter;
pub(crate) mod unibilium;
pub(crate) mod utf8proc;
pub(crate) mod vterm;
pub(crate) mod win32;
