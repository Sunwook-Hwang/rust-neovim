//! Top-level R2 facade crate (`staticlib` + `rlib`) for the Neovim C ABI.
//!
//! Owns the feature flags, the optional Steel `#[global_allocator]`, and
//! re-exports `reovim-state` (and extracted top-down layer crates) so the
//! produced `libreovim_core.a` keeps its exact symbol surface.

/// Steel builds put the Rust allocator (Steel VM, compiler, startup image) on
/// mimalloc so pages freed after init go back to the OS. See
/// `docs/steel/m3-allocator.md`.
#[cfg(feature = "steel")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

pub use reovim_command::{arglist, command};
pub use reovim_display::{
    decoration_diagnostic, decoration_lifecycle, decoration_retired, diff, extmark, fuzzy,
    highlight_core, highlight_group,
};
pub use reovim_edit::{cursor, input, value};
pub use reovim_eval::{ex_session, version, viml};
extern crate reovim_events;
pub use reovim_features::tag;
pub use reovim_lua::lua;
extern crate reovim_options;
pub use reovim_runtime::shada;
pub use reovim_state::*;
#[cfg(feature = "steel")]
pub use reovim_steel::steel;
pub use reovim_ui::{
    api, compositor, drawline, grid, matches, menu, popupmenu, screen, signs, statusline, syntax,
    terminal, terminfo, tui, ui, ui_client,
};

mod upcall_checks;
mod upcall_checks_all;

#[cfg(unix)]
pub use reovim_features::os_pty;
#[cfg(windows)]
pub use reovim_features::os_win_pty;
