//! L4 `reovim-command`: Ex command parsing and execution (the `command` module).
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_expr::value;
pub(crate) use reovim_features::ex_cmd;
pub(crate) use reovim_features::fold;
pub(crate) use reovim_features::{profile, profile_retired};
pub(crate) use reovim_state::*;

/// L4 command host-table accessors on top of the lower-layer ones in `reovim-state`.
pub mod host_tables {
    pub use reovim_expr::host_tables::*;
}

pub mod arglist;
pub mod command;
pub mod upcall_exports;
#[macro_use]
mod upcalls_ui;
mod upcalls_edit;
pub use upcalls_ui::{Scalar, assert_scalar};

pub(crate) use reovim_features::ex_eval;
