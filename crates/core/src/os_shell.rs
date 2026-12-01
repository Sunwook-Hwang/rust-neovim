//! External commands, output and shell expansion.
pub(crate) use reovim_base::os_shell_argv as argv;
pub(crate) mod command;
mod display;
mod io;
pub(crate) mod process;
pub(crate) mod wildcard;
pub(crate) use argv::reovim_shell_free_argv;
#[cfg(not(windows))]
pub(crate) use command::reovim_get_cmd_output;
pub use command::{message_host, reovim_call_shell, reovim_text_gettext};

/// Return the byte length of the UTF-8 grapheme cluster at `p` using the active message host.
///
/// # Safety
/// `p` must point to a NUL-terminated UTF-8 byte string while the message host is live.
pub(crate) unsafe fn utfc_ptr2len(p: *const u8) -> i32 {
    // SAFETY: caller guarantees `p` is NUL-terminated and the global message host is live.
    unsafe {
        let m = &*message_host();
        crate::grapheme::cluster_len_with(p, m.breaks(), *m.arabic() != 0 && *m.bidi() == 0)
    }
}
