//! L4 `reovim-expr`: the Vim script expression evaluator (`value::expression`) and the
//! builtin function table (`value::{builtin, context}`).
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]
pub(crate) use reovim_features::{profile, profile_retired};
pub(crate) use reovim_state::*;

/// L4 evaluator host-table accessors on top of the lower-layer ones in `reovim-state`.
pub mod host_tables {
    pub use reovim_state::host_tables::*;
    pub unsafe fn gc() -> *const crate::value::expression::evaluator::gc::GcHost {
        crate::value::expression::evaluator::eval_host::gc()
    }
    pub unsafe fn provider() -> *const crate::value::expression::evaluator::provider::ProviderHost {
        &raw const crate::value::expression::evaluator::funcs_retired::native::reovim_provider_host
    }
}
pub mod upcall_exports;
pub mod value;

#[cfg(unix)]
pub(crate) use reovim_features::os_pty;
#[cfg(windows)]
pub(crate) use reovim_features::os_win_pty;
