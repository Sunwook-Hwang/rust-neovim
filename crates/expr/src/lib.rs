//! L4 `reovim-expr`: the Vim script expression evaluator (`value::expression`) and the
//! builtin function table (`value::{builtin, context}`).
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]
pub(crate) use reovim_features::{profile, profile_retired};
pub(crate) use reovim_state::*;

/// L4 evaluator host-table accessors on top of the lower-layer ones in `reovim-state`.
pub mod host_tables {
    pub use reovim_state::host_tables::*;
    pub fn evaluator() -> *const crate::value::expression::evaluator::EvaluatorHost {
        (&raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host)
            .cast()
    }
    pub fn var_runtime() -> *const crate::value::expression::evaluator::vars::VarRuntimeHost {
        (&raw const crate::value::expression::evaluator::vars::retired::reovim_var_runtime_host)
            .cast()
    }
    pub unsafe fn gc() -> *const crate::value::expression::evaluator::gc::GcHost {
        unsafe { (*evaluator()).gc() }
    }
    pub unsafe fn provider() -> *const crate::value::expression::evaluator::provider::ProviderHost {
        &raw const crate::value::expression::evaluator::funcs_retired::native::reovim_provider_host
    }
    pub unsafe fn user_function()
    -> *const crate::value::expression::evaluator::userfunc::UserFunctionHost {
        &raw const crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host
    }
}
pub mod upcall_exports;
pub mod value;

#[cfg(unix)]
pub(crate) use reovim_features::os_pty;
#[cfg(windows)]
pub(crate) use reovim_features::os_win_pty;
