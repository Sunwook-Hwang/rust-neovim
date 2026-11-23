//! Centralized accessors for globally exported Neovim C host tables.
//!
//! Every `static` declared here is already referenced as an external C symbol
//! elsewhere in `reovim_core` and is defined with external linkage (`const`,
//! non-`static`) in Neovim's C sources. Nested host tables are resolved via
//! typed pointers inside those existing root tables so we add zero new extern
//! static symbols.

unsafe extern "C" {
    static reovim_api_helpers_host: crate::api::helpers::Host;
    static reovim_api_ui_host: crate::api::ui::Host;
    static reovim_api_vim_host: crate::api::vim::Host;
    static reovim_autocmd_context_host: crate::autocmd::context::ContextHost;
    static reovim_autocmd_dispatch_host: crate::autocmd::dispatch::DispatchHost;
    static reovim_cursor_shape_host: crate::cursor::shape::Host;
    static reovim_evaluator_host: crate::value::expression::evaluator::EvaluatorHost;
    static reovim_ex_service_host: crate::command::services::ServiceHost;
    static reovim_input_buffer_host: crate::input::buffer::BufferHost;
    static reovim_input_host: crate::input::InputHost;
    static reovim_lua_runtime_host: crate::lua::converter::executor::RuntimeHost;
    static reovim_mark_host: crate::value::marks::MarkHost;
    static reovim_mbyte_host: crate::value::mbyte::MbyteHost;
    static reovim_memline_host: crate::storage::memline::Host;
    static reovim_message_core_host: crate::message::Host;
    static reovim_normal_mode_host: crate::value::normal_mode::NormalHost;
    static reovim_option_host: crate::options::OptionHost;
    static reovim_option_string_host: crate::options::strings::StringHost;
    static reovim_os_input_host: crate::input::os::OsHost;
    static reovim_profile_host: crate::profile::ProfileHost;
    static reovim_regex_host: crate::regex::RegexHost;
    static reovim_scroll_host: crate::cursor::viewport::scroll::ScrollHost;
    static reovim_server_host: crate::event::server::Host;
    static reovim_socket_host: crate::event::socket_host::Host;
    static reovim_startup_host: crate::profile::startup::StartupHost;
    static reovim_storage_buffer_host: crate::storage::buffer::Host;
    static reovim_storage_change_host: crate::storage::change::ChangeHost;
    static reovim_storage_view_host: crate::storage::change::views::ViewHost;
    static reovim_ui_host: crate::ui::UiHost;
    static reovim_unpacker_host: crate::event::unpacker::Host;
    static reovim_value_control_host: crate::value::control::ControlHost;
    static reovim_value_host: crate::value::ValueHost;
    static reovim_var_runtime_host: crate::value::expression::evaluator::vars::VarRuntimeHost;
    static reovim_window_control_host: crate::value::window::control::ControlHost;
    static reovim_window_host: crate::value::window::WindowHost;
}

// Direct root host table pointers.
pub(crate) fn api_helpers() -> *const crate::api::helpers::Host {
    &raw const reovim_api_helpers_host
}

pub(crate) fn api_ui() -> *const crate::api::ui::Host {
    &raw const reovim_api_ui_host
}

pub(crate) fn api_vim() -> *const crate::api::vim::Host {
    &raw const reovim_api_vim_host
}

pub(crate) fn autocmd_context() -> *const crate::autocmd::context::ContextHost {
    &raw const reovim_autocmd_context_host
}

pub(crate) fn autocmd_dispatch() -> *const crate::autocmd::dispatch::DispatchHost {
    &raw const reovim_autocmd_dispatch_host
}

pub(crate) fn cursor_shape() -> *const crate::cursor::shape::Host {
    &raw const reovim_cursor_shape_host
}

pub(crate) fn evaluator() -> *const crate::value::expression::evaluator::EvaluatorHost {
    &raw const reovim_evaluator_host
}

pub(crate) fn ex_service() -> *const crate::command::services::ServiceHost {
    &raw const reovim_ex_service_host
}

pub(crate) fn input_buffer() -> *const crate::input::buffer::BufferHost {
    &raw const reovim_input_buffer_host
}

pub(crate) fn input() -> *const crate::input::InputHost {
    &raw const reovim_input_host
}

pub(crate) fn lua_runtime() -> *const crate::lua::converter::executor::RuntimeHost {
    &raw const reovim_lua_runtime_host
}

pub(crate) fn mark() -> *const crate::value::marks::MarkHost {
    &raw const reovim_mark_host
}

pub(crate) fn mbyte() -> *const crate::value::mbyte::MbyteHost {
    &raw const reovim_mbyte_host
}

pub(crate) fn memline() -> *const crate::storage::memline::Host {
    &raw const reovim_memline_host
}

pub(crate) fn normal_mode() -> *const crate::value::normal_mode::NormalHost {
    &raw const reovim_normal_mode_host
}

pub(crate) fn option() -> *const crate::options::OptionHost {
    &raw const reovim_option_host
}

pub(crate) fn option_string() -> *const crate::options::strings::StringHost {
    &raw const reovim_option_string_host
}

pub(crate) fn os_input() -> *const crate::input::os::OsHost {
    &raw const reovim_os_input_host
}

pub(crate) fn profile() -> *const crate::profile::ProfileHost {
    &raw const reovim_profile_host
}

pub(crate) fn regex() -> *const crate::regex::RegexHost {
    &raw const reovim_regex_host
}

pub(crate) fn scroll() -> *const crate::cursor::viewport::scroll::ScrollHost {
    &raw const reovim_scroll_host
}

pub(crate) fn server() -> *const crate::event::server::Host {
    &raw const reovim_server_host
}

pub(crate) fn socket() -> *const crate::event::socket_host::Host {
    &raw const reovim_socket_host
}

pub(crate) fn startup_profile() -> *const crate::profile::startup::StartupHost {
    &raw const reovim_startup_host
}

pub(crate) fn storage_buffer() -> *const crate::storage::buffer::Host {
    &raw const reovim_storage_buffer_host
}

pub(crate) fn storage_change() -> *const crate::storage::change::ChangeHost {
    &raw const reovim_storage_change_host
}

pub(crate) fn storage_view() -> *const crate::storage::change::views::ViewHost {
    &raw const reovim_storage_view_host
}

pub(crate) fn ui() -> *const crate::ui::UiHost {
    &raw const reovim_ui_host
}

pub(crate) fn unpacker() -> *const crate::event::unpacker::Host {
    &raw const reovim_unpacker_host
}

pub(crate) fn value_control() -> *const crate::value::control::ControlHost {
    &raw const reovim_value_control_host
}

pub(crate) fn value() -> *const crate::value::ValueHost {
    &raw const reovim_value_host
}

pub(crate) fn var_runtime() -> *const crate::value::expression::evaluator::vars::VarRuntimeHost {
    &raw const reovim_var_runtime_host
}

pub(crate) fn window_control() -> *const crate::value::window::control::ControlHost {
    &raw const reovim_window_control_host
}

pub(crate) fn window() -> *const crate::value::window::WindowHost {
    &raw const reovim_window_host
}

// Nested host table pointers resolved through existing root tables.
pub(crate) unsafe fn command_boundary() -> *const crate::completion::boundary::BoundaryHost {
    unsafe { (*window_control()).commandline }
}

pub(crate) unsafe fn commandline() -> *const crate::command::commandline::CommandlineHost {
    unsafe { (*(*(*option()).completion_status).digraph).commandline }
}

pub(crate) unsafe fn compositor() -> *const crate::compositor::CompositorHost {
    unsafe { reovim_message_core_host.compositor }
}

pub(crate) unsafe fn decode() -> *const crate::value::decode::DecodeHost {
    unsafe { (*api_helpers()).decode }
}

pub(crate) unsafe fn ex_exception() -> *const crate::ex_eval::ExceptionHost {
    unsafe { (*(*api_helpers()).exceptions).primitive }
}

pub(crate) unsafe fn ex_setting() -> *const crate::command::settings::SettingHost {
    unsafe { (*(*(*api_vim()).screen).matches).settings }
}

pub(crate) unsafe fn file_edit() -> *const crate::command::file_edit::FileEditHost {
    unsafe { (*(*api_vim()).popup).file_edit }
}

pub(crate) unsafe fn gc() -> *const crate::value::expression::evaluator::gc::GcHost {
    unsafe { (*evaluator()).gc }
}

pub(crate) unsafe fn grid() -> *const crate::grid::controller::Host {
    unsafe { (*api_ui()).grids }
}

pub(crate) unsafe fn highlight_core() -> *const crate::highlight::core::Host {
    unsafe { (*api_ui()).highlights }
}

pub(crate) unsafe fn highlight_group() -> *const crate::highlight_group::GroupHost {
    unsafe { (*option()).highlight_groups }
}

pub(crate) unsafe fn mouse() -> *const crate::cursor::mouse::Host {
    unsafe { (*window()).mouse }
}

pub(crate) unsafe fn mouse_control() -> *const crate::cursor::mouse::control::Host {
    unsafe { (*(*normal_mode()).mouse_click).control }
}

pub(crate) unsafe fn ops() -> *const crate::value::operators::OpsHost {
    unsafe { (*normal_mode()).ops }
}

pub(crate) unsafe fn option_lifecycle() -> *const crate::options::lifecycle::LifecycleHost {
    unsafe { (*option()).table }
}

pub(crate) unsafe fn provider() -> *const crate::value::expression::evaluator::provider::ProviderHost
{
    unsafe { (*(*normal_mode()).mouse_click).provider }
}

pub(crate) unsafe fn register() -> *const crate::input::register::RegisterHost {
    unsafe { (*api_vim()).registers }
}

pub(crate) unsafe fn screen() -> *const crate::screen::ScreenHost {
    unsafe { (*option()).screen }
}

pub(crate) unsafe fn state() -> *const crate::input::state::StateHost {
    unsafe { (*input_buffer()).state }
}

pub(crate) unsafe fn syntax() -> *const crate::syntax::SyntaxHost {
    unsafe { (*option()).completion_syntax }
}

pub(crate) unsafe fn user_function()
-> *const crate::value::expression::evaluator::userfunc::UserFunctionHost {
    unsafe { (*api_helpers()).user }
}

pub(crate) unsafe fn viewport() -> *const crate::cursor::viewport::Host {
    unsafe { (*scroll()).viewport }
}
