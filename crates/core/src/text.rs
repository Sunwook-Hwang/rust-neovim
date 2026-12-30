//! `text` lives in L0 `reovim-base`. The retired `strings.c` shims stay
//! here because they read L1 state (value, mbyte, options).
pub use reovim_base::text::*;

pub mod strings_retired;
