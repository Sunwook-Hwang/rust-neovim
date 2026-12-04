//! Centralized external C library FFI isolation layer.
//!
//! Direct `extern "C"` / `extern "C-unwind"` declarations for external C
//! dependencies (`libc`/`iconv`, `libuv`, `LuaJIT`, `Tree-sitter`)
//! live here so non-FFI modules import typed `pub(crate)` bindings
//! instead of scattering local `extern` blocks.

pub use reovim_base::libc_ext;
pub mod libuv;
pub mod luajit;
pub mod treesitter;
#[allow(unused_imports)]
pub use reovim_base::win32;
