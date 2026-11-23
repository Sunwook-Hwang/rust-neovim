//! External commands, output and shell expansion.
mod argv;
mod command;
mod display;
mod io;
mod process;
mod wildcard;
#[cfg(not(windows))]
pub(crate) use command::reovim_get_cmd_output;
pub(crate) use command::{message_host, reovim_call_shell, reovim_text_gettext};
