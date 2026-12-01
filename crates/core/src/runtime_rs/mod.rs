//! Rust runtime services shared by the editor and script interfaces.

#[cfg(feature = "steel")]
pub(crate) mod breadcrumbs;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Lua startup is the active defaults entry point")
)]
pub(crate) mod defaults;
pub(crate) mod diagnostic;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the native filetype registry has test callers")
)]
pub(crate) mod filetype;
pub(crate) mod glob;
pub(crate) mod health;
pub(crate) mod lsp;
#[cfg(feature = "steel")]
pub(crate) mod man;
pub(crate) mod plugins;
pub(crate) mod process;
#[cfg(feature = "steel")]
pub(crate) mod statusline;
pub(crate) mod treesitter;
pub(crate) mod ui;
pub(crate) mod upcall_exports_l8;
pub(crate) mod uv;
pub(crate) mod wait;
