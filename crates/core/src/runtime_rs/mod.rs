//! Rust runtime services shared by the editor and script interfaces.

#[cfg_attr(not(test), allow(dead_code))]
pub mod defaults;
pub mod diagnostic;
#[cfg_attr(not(test), allow(dead_code))]
pub mod filetype;
pub mod glob;
pub mod health;
#[cfg(feature = "steel")]
pub mod man;
pub mod plugins;
pub mod process;
pub mod ui;
pub mod upcall_exports_l8;
pub mod uv;
pub mod wait;
