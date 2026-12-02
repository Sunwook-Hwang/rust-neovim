//! External commands, output and shell expansion.
pub use reovim_base::os_shell_argv as argv;
pub mod command;
mod display;
mod io;
pub mod process;
pub mod wildcard;
pub use argv::reovim_shell_free_argv;
pub use command::reovim_call_shell;
#[cfg(not(windows))]
pub use command::reovim_get_cmd_output;
pub use reovim_state::os_shell::{message_host, reovim_text_gettext, utfc_ptr2len};
