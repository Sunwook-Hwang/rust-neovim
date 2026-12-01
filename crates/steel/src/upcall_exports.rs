//! Link-time upcall exports from `L10 reovim-steel` (`R1b`).

#![allow(improper_ctypes_definitions)]

use reovim_base::allocation::Arena;
use reovim_state::script::api_object::{ApiArray, ApiError, ApiObject, ApiString};
use reovim_state::value::Value;
use reovim_state::value::expression::evaluator::userfunc::ExCommand;

#[unsafe(export_name = "reovim_upcall_l10_ex_steel")]
pub unsafe extern "C-unwind" fn reovim_upcall_l10_ex_steel(command: *mut ExCommand) {
    // SAFETY: Caller upholds Ex-command pointer contract.
    unsafe { crate::steel::commands::ex_steel(command.cast()) }
}

#[unsafe(export_name = "reovim_upcall_l10_ex_steeldo")]
pub unsafe extern "C-unwind" fn reovim_upcall_l10_ex_steeldo(command: *mut ExCommand) {
    // SAFETY: Caller upholds Ex-command pointer contract.
    unsafe { crate::steel::commands::ex_steeldo(command.cast()) }
}

#[unsafe(export_name = "reovim_upcall_l10_ex_steelfile")]
pub unsafe extern "C-unwind" fn reovim_upcall_l10_ex_steelfile(command: *mut ExCommand) {
    // SAFETY: Caller upholds Ex-command pointer contract.
    unsafe { crate::steel::commands::ex_steelfile(command.cast()) }
}

#[unsafe(export_name = "reovim_upcall_l10_f_steeleval")]
pub unsafe extern "C-unwind" fn reovim_upcall_l10_f_steeleval(
    args: *mut Value,
    result: *mut Value,
    data: reovim_state::value::expression::evaluator::funcs_retired::Data,
) {
    // SAFETY: Caller upholds Vimscript eval argument/result pointer contract.
    unsafe { crate::steel::commands::f_steeleval(args, result, data) }
}

#[unsafe(export_name = "reovim_upcall_l10_nvim_exec_steel")]
pub unsafe extern "C-unwind" fn reovim_upcall_l10_nvim_exec_steel(
    code: ApiString,
    args: ApiArray,
    arena: *mut Arena,
    err: *mut ApiError,
) -> ApiObject {
    // SAFETY: Caller upholds Neovim API dispatch pointer contract.
    unsafe { crate::steel::api::nvim_exec_steel(code, args, arena, err) }
}
