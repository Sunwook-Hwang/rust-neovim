//! Lua 5.1 conversion control borrows Native state and allocation services.
//! Lua calls may jump to their Native error handler; no Rust-owned drop state
//! is kept live across a potentially throwing Lua API call.
pub mod converter;
#[cfg(all(feature = "steel", not(test)))]
mod loader;
#[cfg(all(feature = "steel", not(test)))]
pub use loader::{loader_enabled, set_loader_enabled};
mod luv;
mod rvim_explorer;
mod rvim_git;
mod rvim_whichkey;
mod stack;

// LuaJIT may propagate a foreign exception to an outer protected Lua frame.
// The Release build permits unwinding. The Lua FFI, exported entry points
// and Lua host callbacks use
// C-unwind; plain C would prohibit propagation across the Rust boundary.
// Potentially throwing calls retain only borrowed or Native-owned POD state.
