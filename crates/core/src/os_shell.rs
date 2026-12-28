//! External commands, output and shell expansion (implementation in `reovim-display::os_shell`).
pub use reovim_base::os_shell_argv as argv;

/// A word for a process: `bytes` up to the first NUL.
pub fn word(bytes: &[u8]) -> std::ffi::CString {
    let text = bytes.split(|&byte| byte == 0).next().unwrap_or_default();
    std::ffi::CString::new(text).unwrap_or_default()
}

pub extern "C" fn reovim_text_gettext(message: *const u8) -> *const u8 {
    crate::text::strings_retired::reovim_text_gettext(message).cast_const()
}

/// Return the byte length of the UTF-8 grapheme cluster at `p` using the active message host.
///
/// # Safety
/// `p` must point to a NUL-terminated UTF-8 byte string while the message host is live.
pub unsafe fn utfc_ptr2len(p: *const u8) -> i32 {
    // SAFETY: caller guarantees `p` is NUL-terminated and the global message host is live.
    unsafe { crate::grapheme::cluster_len_with(p, reovim_base::live_state::arabic_shaping()) }
}

pub use crate::upcalls_l4_display::reovim_upcall_l4d_os_call_shell as reovim_call_shell;

#[cfg(not(windows))]
pub(crate) use crate::upcalls_l4_display::reovim_upcall_l2_path_get_cmd_output as reovim_get_cmd_output;

pub mod process {
    pub use crate::upcalls_l4_display::reovim_upcall_l4d_os_system as entry_os_system;
}
