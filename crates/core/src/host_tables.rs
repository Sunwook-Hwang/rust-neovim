//! Centralized accessors for globally exported Neovim C host tables.
//!
//! Every root table is named by its Rust definition (`crate::` path); nested host
//! tables are resolved via typed pointers inside those root tables.

use crate::profile_retired::{reovim_profile_host, reovim_startup_host};
use crate::script::lua_abi::reovim_lua_runtime_host;

// Direct root host table pointers.
pub fn autocmd_context() -> *const crate::autocmd::context::ContextHost {
    &raw const crate::autocmd::retired::reovim_autocmd_context_host
}

pub fn autocmd_dispatch() -> *const crate::autocmd::dispatch::DispatchHost {
    &raw const crate::autocmd::retired::reovim_autocmd_dispatch_host
}

pub fn evaluator() -> *const crate::value::expression::evaluator::EvaluatorHost {
    (&raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host).cast()
}

pub fn ex_service() -> *const crate::command::services::ServiceHost {
    &raw const crate::command::ex_docmd_retired::reovim_ex_service_host
}

pub fn lua_runtime() -> *const crate::script::lua_abi::RuntimeHost {
    &raw const reovim_lua_runtime_host
}

pub fn mbyte() -> *const crate::value::mbyte::MbyteHost {
    (&raw const crate::value::mbyte::retired::reovim_mbyte_host).cast()
}

pub fn memline() -> *const crate::storage::memline::Host {
    (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST).cast()
}

pub fn option() -> *const crate::options::OptionHost {
    (&raw const crate::options::retired::REOVIM_OPTION_HOST).cast()
}

pub fn profile() -> *const crate::profile::ProfileHost {
    (&raw const reovim_profile_host).cast()
}

pub fn regex() -> *const crate::regex::RegexHost {
    &raw const crate::regex::reovim_regex_host
}

pub fn server() -> *const crate::event::server::Host {
    (&raw const crate::event::libuv_proc::retired::reovim_server_host).cast()
}

pub fn socket() -> *const crate::event::socket_host::Host {
    (&raw const crate::event::libuv_proc::retired::reovim_socket_host).cast()
}

pub fn startup_profile() -> *const crate::profile::startup::StartupHost {
    (&raw const reovim_startup_host).cast()
}

pub fn storage_buffer() -> *const crate::storage::buffer::Host {
    (&raw const crate::storage::buffer_retired::reovim_storage_buffer_host).cast()
}

pub fn storage_change() -> *const crate::storage::change::ChangeHost {
    &raw const crate::storage::change::retired::reovim_storage_change_host
}

pub fn storage_view() -> *const crate::storage::change::views::ViewHost {
    &raw const crate::storage::change::retired::reovim_storage_view_host
}

pub fn unpacker() -> *const crate::event::unpacker::Host {
    unsafe { crate::event::unpacker::native_host() }
}

pub fn value_control() -> *const crate::value::control::ControlHost {
    &raw const crate::value::typval_retired::reovim_value_control_host
}

pub fn value() -> *const crate::value::ValueHost {
    &raw const crate::value::typval_retired::reovim_value_host
}

pub fn var_runtime() -> *const crate::value::expression::evaluator::vars::VarRuntimeHost {
    (&raw const crate::value::expression::evaluator::vars::retired::reovim_var_runtime_host).cast()
}

pub fn window_control() -> *const crate::value::window::control::ControlHost {
    &raw const crate::value::window::retired::reovim_window_control_host
}

pub fn window() -> *const crate::value::window::WindowHost {
    &raw const crate::value::window::reovim_window_host
}

// Nested host table pointers resolved through existing root tables.
pub unsafe fn command_boundary() -> *const crate::completion::boundary::BoundaryHost {
    &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host
}

pub unsafe fn decode() -> *const crate::value::decode::DecodeHost {
    &raw const crate::value::decode::json::retired::reovim_decode_host
}

pub unsafe fn ex_exception() -> *const crate::ex_eval::ExceptionHost {
    &raw const crate::ex_eval::retired::reovim_ex_exception_host
}

pub unsafe fn ex_setting() -> *const crate::command::settings::SettingHost {
    &raw const crate::command::ex_docmd_retired::reovim_ex_setting_host
}

pub unsafe fn gc() -> *const crate::value::expression::evaluator::gc::GcHost {
    unsafe { (*evaluator()).gc() }
}

pub unsafe fn highlight_core() -> *const crate::highlight::core::Host {
    &raw const crate::highlight::core::retired::reovim_highlight_core_host
}

pub unsafe fn highlight_group() -> *const crate::highlight_group::GroupHost {
    (&raw const crate::highlight_group::retired::reovim_highlight_group_host).cast()
}

pub unsafe fn provider() -> *const crate::value::expression::evaluator::provider::ProviderHost {
    &raw const crate::value::expression::evaluator::funcs_retired::native::reovim_provider_host
}

pub unsafe fn syntax() -> *const crate::syntax::SyntaxHost {
    &raw const crate::syntax::reovim_syntax_host
}

pub unsafe fn user_function()
-> *const crate::value::expression::evaluator::userfunc::UserFunctionHost {
    &raw const crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host
}
