//! L4 `reovim-command`: Ex command parsing and execution (the `command` module).
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_expr::value;
pub(crate) use reovim_features::fold;
pub(crate) use reovim_features::{profile, profile_retired};
pub(crate) use reovim_state::*;

/// L4 command host-table accessors on top of the lower-layer ones in `reovim-state`.
pub mod host_tables {
    pub use reovim_expr::host_tables::*;

    pub fn ex_service() -> *const crate::command::services::ServiceHost {
        &raw const crate::command::ex_docmd_retired::reovim_ex_service_host
    }

    pub unsafe fn ex_setting() -> *const crate::command::settings::SettingHost {
        &raw const crate::command::ex_docmd_retired::reovim_ex_setting_host
    }
}

pub mod arglist;
pub mod command;
pub mod upcall_exports;

pub(crate) use reovim_features::ex_eval;
