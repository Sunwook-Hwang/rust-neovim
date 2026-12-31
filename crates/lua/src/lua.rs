//! Lua 5.1 conversion control borrows Native state and allocation services.
//! Lua calls may jump to their Native error handler; no Rust-owned drop state
//! is kept live across a potentially throwing Lua API call.
pub mod converter;
mod diagnostic_store;
mod lpeg_match;
mod luv;
mod rvim_explorer;
mod rvim_git;
mod rvim_live;
mod rvim_review;
mod rvim_whichkey;
pub(crate) mod stack;

// LuaJIT may propagate a foreign exception to an outer protected Lua frame.
// The Release build permits unwinding. The Lua FFI, exported entry points
// and Lua host callbacks use
// C-unwind; plain C would prohibit propagation across the Rust boundary.
// Potentially throwing calls retain only borrowed or Native-owned POD state.
