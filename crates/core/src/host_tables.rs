//! Centralized accessors for globally exported Neovim C host tables.
//!
//! Every root table is named by its Rust definition (`crate::` path); nested host
//! tables are resolved via typed pointers inside those root tables.

use crate::cursor::shape_retired::reovim_cursor_shape_host;
use crate::decoration_provider::reovim_message_core_host;
use crate::foundations::cmdhist_retired::reovim_input_host;
use crate::lua::converter::executor::retired::reovim_lua_runtime_host;
use crate::profile_retired::{reovim_profile_host, reovim_startup_host};
use crate::value::normal_mode::retired::reovim_normal_mode_host;

// Direct root host table pointers.
pub(crate) fn api_helpers() -> *const crate::api::helpers::Host {
    &raw const crate::api::helpers::reovim_api_helpers_host
}

pub(crate) fn autocmd_context() -> *const crate::autocmd::context::ContextHost {
    &raw const crate::autocmd::retired::reovim_autocmd_context_host
}

pub(crate) fn autocmd_dispatch() -> *const crate::autocmd::dispatch::DispatchHost {
    &raw const crate::autocmd::retired::reovim_autocmd_dispatch_host
}

pub(crate) fn cursor() -> *const crate::cursor::CursorHost {
    &raw const crate::cursor::retired::reovim_cursor_host
}

pub(crate) fn cursor_shape() -> *const crate::cursor::shape::Host {
    &raw const reovim_cursor_shape_host
}

pub(crate) fn plines() -> *const crate::cursor::plines::Host {
    &raw const crate::cursor::plines::retired::reovim_plines_host
}

pub(crate) fn evaluator() -> *const crate::value::expression::evaluator::EvaluatorHost {
    (&raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host).cast()
}

pub(crate) fn ex_service() -> *const crate::command::services::ServiceHost {
    &raw const crate::command::ex_docmd_retired::reovim_ex_service_host
}

pub(crate) fn input_buffer() -> *const crate::input::buffer::BufferHost {
    (&raw const crate::input::buffer::retired::reovim_input_buffer_host).cast()
}

pub(crate) fn input() -> *const crate::input::InputHost {
    &raw const reovim_input_host
}

pub(crate) fn lua_runtime() -> *const crate::lua::converter::executor::RuntimeHost {
    &raw const reovim_lua_runtime_host
}

pub(crate) fn mark() -> *const crate::value::marks::MarkHost {
    (&raw const crate::value::marks::retired::reovim_mark_host).cast()
}

pub(crate) fn mbyte() -> *const crate::value::mbyte::MbyteHost {
    (&raw const crate::value::mbyte::retired::reovim_mbyte_host).cast()
}

pub(crate) fn memline() -> *const crate::storage::memline::Host {
    (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST).cast()
}

pub(crate) fn normal_mode() -> *const crate::value::normal_mode::NormalHost {
    &raw const reovim_normal_mode_host
}

pub(crate) fn option() -> *const crate::options::OptionHost {
    (&raw const crate::options::retired::REOVIM_OPTION_HOST).cast()
}

pub(crate) fn os_input() -> *const crate::input::os::OsHost {
    (&raw const crate::input::os::retired::reovim_os_input_host).cast()
}

pub(crate) fn profile() -> *const crate::profile::ProfileHost {
    (&raw const reovim_profile_host).cast()
}

pub(crate) fn regex() -> *const crate::regex::RegexHost {
    &raw const crate::regex::reovim_regex_host
}

pub(crate) fn scroll() -> *const crate::cursor::viewport::scroll::ScrollHost {
    &raw const crate::cursor::viewport::retired::reovim_scroll_host
}

pub(crate) fn server() -> *const crate::event::server::Host {
    (&raw const crate::event::libuv_proc::retired::reovim_server_host).cast()
}

pub(crate) fn socket() -> *const crate::event::socket_host::Host {
    (&raw const crate::event::libuv_proc::retired::reovim_socket_host).cast()
}

pub(crate) fn startup_profile() -> *const crate::profile::startup::StartupHost {
    (&raw const reovim_startup_host).cast()
}

pub(crate) fn storage_buffer() -> *const crate::storage::buffer::Host {
    (&raw const crate::storage::buffer_retired::reovim_storage_buffer_host).cast()
}

pub(crate) fn storage_change() -> *const crate::storage::change::ChangeHost {
    &raw const crate::storage::change::retired::reovim_storage_change_host
}

pub(crate) fn storage_view() -> *const crate::storage::change::views::ViewHost {
    &raw const crate::storage::change::retired::reovim_storage_view_host
}

pub(crate) fn ui() -> *const crate::ui::UiHost {
    (&raw const crate::ui::retired::reovim_ui_host).cast()
}

pub(crate) fn unpacker() -> *const crate::event::unpacker::Host {
    unsafe { crate::event::unpacker::native_host() }
}

pub(crate) fn value_control() -> *const crate::value::control::ControlHost {
    &raw const crate::value::typval_retired::reovim_value_control_host
}

pub(crate) fn value() -> *const crate::value::ValueHost {
    &raw const crate::value::typval_retired::reovim_value_host
}

pub(crate) fn var_runtime() -> *const crate::value::expression::evaluator::vars::VarRuntimeHost {
    (&raw const crate::value::expression::evaluator::vars::retired::reovim_var_runtime_host).cast()
}

pub(crate) fn window_control() -> *const crate::value::window::control::ControlHost {
    &raw const crate::value::window::retired::reovim_window_control_host
}

pub(crate) fn window() -> *const crate::value::window::WindowHost {
    &raw const crate::value::window::reovim_window_host.0
}

// Nested host table pointers resolved through existing root tables.
pub(crate) unsafe fn command_boundary() -> *const crate::completion::boundary::BoundaryHost {
    &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host
}

pub(crate) unsafe fn commandline() -> *const crate::command::commandline::CommandlineHost {
    &raw const crate::input::digraph::retired::reovim_commandline_host
}

pub(crate) unsafe fn compositor() -> *const crate::compositor::CompositorHost {
    reovim_message_core_host.compositor()
}

pub(crate) unsafe fn decode() -> *const crate::value::decode::DecodeHost {
    crate::api::helpers::helpers_hf::decode()
}

pub(crate) unsafe fn ex_exception() -> *const crate::ex_eval::ExceptionHost {
    &raw const crate::ex_eval::retired::reovim_ex_exception_host
}

pub(crate) unsafe fn ex_setting() -> *const crate::command::settings::SettingHost {
    &raw const crate::command::ex_docmd_retired::reovim_ex_setting_host
}

pub(crate) unsafe fn file_edit() -> *const crate::command::file_edit::FileEditHost {
    &raw const crate::command::ex_cmds_retired::reovim_file_edit_host
}

pub(crate) unsafe fn gc() -> *const crate::value::expression::evaluator::gc::GcHost {
    unsafe { (*evaluator()).gc() }
}

pub(crate) unsafe fn grid() -> *const crate::grid::controller::Host {
    &raw const crate::grid::retired::reovim_grid_host
}

pub(crate) unsafe fn highlight_core() -> *const crate::highlight::core::Host {
    &raw const crate::highlight::core::retired::reovim_highlight_core_host
}

pub(crate) unsafe fn highlight_group() -> *const crate::highlight_group::GroupHost {
    unsafe { (*option()).highlight_groups() }
}

pub(crate) unsafe fn mouse() -> *const crate::cursor::mouse::Host {
    unsafe { (*window()).mouse }
}

pub(crate) unsafe fn mouse_control() -> *const crate::cursor::mouse::control::Host {
    &raw const crate::cursor::mouse::retired::reovim_mouse_control_host
}

pub(crate) unsafe fn ops() -> *const crate::value::operators::OpsHost {
    unsafe { (*normal_mode()).ops() }
}

pub(crate) unsafe fn provider() -> *const crate::value::expression::evaluator::provider::ProviderHost
{
    &raw const crate::value::expression::evaluator::funcs_retired::native::reovim_provider_host
}

pub(crate) unsafe fn register() -> *const crate::input::register::RegisterHost {
    crate::api::vim::vim_hf::registers()
}

pub(crate) unsafe fn screen() -> *const crate::screen::ScreenHost {
    unsafe { (*option()).screen() }
}

pub(crate) unsafe fn state() -> *const crate::input::state::StateHost {
    crate::input::buffer::buffer_hf::state()
}

pub(crate) unsafe fn syntax() -> *const crate::syntax::SyntaxHost {
    unsafe { (*option()).completion_syntax() }
}

pub(crate) unsafe fn user_function()
-> *const crate::value::expression::evaluator::userfunc::UserFunctionHost {
    crate::api::helpers::helpers_hf::user()
}

pub(crate) unsafe fn viewport() -> *const crate::cursor::viewport::Host {
    &raw const crate::cursor::viewport::retired::reovim_viewport_host
}
