//! External commands, output and shell expansion (implementation in `reovim-display::os_shell`).
pub use argv::reovim_shell_free_argv;
pub use reovim_base::os_shell_argv as argv;

pub fn message_host() -> *const crate::message::Host {
    &raw const crate::decoration_provider::reovim_message_core_host
}

pub unsafe fn reovim_text_gettext(message: *const u8) -> *const u8 {
    unsafe { crate::text::strings_retired::reovim_text_gettext(message).cast_const() }
}

/// Return the byte length of the UTF-8 grapheme cluster at `p` using the active message host.
///
/// # Safety
/// `p` must point to a NUL-terminated UTF-8 byte string while the message host is live.
pub unsafe fn utfc_ptr2len(p: *const u8) -> i32 {
    // SAFETY: caller guarantees `p` is NUL-terminated and the global message host is live.
    unsafe {
        let m = &*message_host();
        crate::grapheme::cluster_len_with(p, m.breaks(), *m.arabic() != 0 && *m.bidi() == 0)
    }
}

pub unsafe extern "C" fn reovim_call_shell(cmd: *mut u8, flags: i32, extra: *mut u8) -> i32 {
    unsafe { crate::upcalls_l4_display::reovim_upcall_l4d_os_call_shell(cmd, flags, extra) }
}

#[cfg(not(windows))]
pub(crate) unsafe fn reovim_get_cmd_output(
    cmd: *mut u8,
    infile: *mut u8,
    flags: i32,
    ret_len: *mut usize,
) -> *mut u8 {
    unsafe {
        crate::upcalls_l4_display::reovim_upcall_l2_path_get_cmd_output(cmd, infile, flags, ret_len)
    }
}

pub mod process {
    pub unsafe extern "C" fn entry_os_system(
        argv: *mut *mut u8,
        input: *const u8,
        len: usize,
        output: *mut *mut u8,
        nread: *mut usize,
    ) -> i32 {
        unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_os_system(argv, input, len, output, nread)
        }
    }
}
