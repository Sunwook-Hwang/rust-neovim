//! Windows console attachment, terminal detection and saved window state.

#[path = "os_win_console_impl.rs"]
mod imp;
#[cfg(windows)]
#[path = "os_win_console_retired.rs"]
mod retired;

pub(crate) use imp::*;
#[cfg(windows)]
pub use imp::{reovim_os_open_conin_fd, reovim_os_tty_guess_term};

/// Swaps the current Windows console to a hidden one for `:ui` detach.
pub fn swap_to_hidden_console() {
    imp::reovim_os_swap_to_hidden_console();
}
