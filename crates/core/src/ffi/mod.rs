//! Centralized external C library FFI isolation layer.
//!
//! Direct `extern "C"` / `extern "C-unwind"` declarations for external C
//! dependencies (`libc`/`iconv`, `libuv`, `LuaJIT`, `Tree-sitter`)
//! live here so non-FFI modules import typed `pub(crate)` bindings
//! instead of scattering local `extern` blocks.

pub(crate) use reovim_base::libc_ext;
pub(crate) mod libuv;
pub(crate) mod luajit;
pub(crate) mod treesitter;
#[allow(unused_imports)]
pub(crate) use reovim_base::win32;
