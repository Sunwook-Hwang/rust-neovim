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

pub use reovim_edit::{cursor, input, value};
pub use reovim_eval::ex_session;
pub use reovim_lua::lua;
pub use reovim_state::*;
#[cfg(feature = "steel")]
pub use reovim_steel::steel;
pub use reovim_ui::{
    api, compositor, drawline, grid, popupmenu, screen, statusline, terminal, terminfo, tui, ui,
    ui_client,
};

mod upcall_checks;
mod upcall_checks_l4_eval_b7;
mod upcall_checks_l5_cursor;
mod upcall_checks_l5_edit;
mod upcall_checks_l5_input;
mod upcall_checks_l6_api;
mod upcall_checks_l6_grid;
mod upcall_checks_l6_screen;
mod upcall_checks_l6_ui;
