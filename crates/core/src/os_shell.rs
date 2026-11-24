//! External commands, output and shell expansion.
pub(crate) mod argv;
pub(crate) mod command;
mod display;
mod io;
pub(crate) mod process;
pub(crate) mod wildcard;
pub(crate) use argv::reovim_shell_free_argv;
#[cfg(not(windows))]
pub(crate) use command::reovim_get_cmd_output;
pub(crate) use command::{message_host, reovim_call_shell, reovim_text_gettext};
