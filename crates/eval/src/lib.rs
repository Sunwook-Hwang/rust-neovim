//! L4 `reovim-eval`: the evaluator-layer modules that no lower layer calls (ex_session and the
//! deprecated/testing builtins).
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_command::{arglist, command};
pub(crate) use reovim_features::fold;
pub(crate) use reovim_features::{profile, profile_retired};
pub(crate) use reovim_state::*;

pub mod ex_session;
pub mod upcall_exports;
pub mod value;
pub mod version;
pub mod viml;

pub(crate) use reovim_features::ex_eval;
