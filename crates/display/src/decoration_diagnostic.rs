//! Provider diagnostic formatting preserves arbitrary Native string bytes.
use core::ffi::CStr;

/// Formats the NUL-terminated `(log_msg, scheduled_msg)` pair for a decoration provider error,
/// preserving arbitrary non-UTF-8 Native bytes.
pub(crate) fn format_provider_diagnostics(
    name: &[u8],
    ns: &[u8],
    message: &[u8],
) -> (Vec<u8>, Vec<u8>) {
    let suffix_len = name.len() + ns.len() + message.len() + 12;
    let mut log_msg = Vec::with_capacity(30 + suffix_len);
    for chunk in [
        b"Error in decoration provider \"".as_slice(),
        name,
        b"\" (ns=",
        ns,
        b"):\n",
        message,
        b"\0",
    ] {
        log_msg.extend_from_slice(chunk);
    }

    let mut scheduled_msg = Vec::with_capacity(21 + suffix_len);
    scheduled_msg.push(b'D');
    // Skip "Error in d" (10 bytes) so "Error in decoration provider ..." becomes "Decoration provider ...".
    scheduled_msg.extend_from_slice(&log_msg[10..]);
    (log_msg, scheduled_msg)
}

/// # Safety
/// Provider namespace and name/message are live Native NUL-terminated strings.
pub unsafe fn report(namespace: i32, name: *const u8, message: *const u8) {
    // SAFETY: Caller guarantees `name` and `message` are live NUL-terminated strings, and the
    // namespace upcall returns a live NUL-terminated string on the main editor thread.
    let (name_bytes, ns_bytes, message_bytes) = unsafe {
        let ns = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_describe_ns_native(
            namespace,
            c"(UNKNOWN PLUGIN)".as_ptr().cast(),
        );
        (
            CStr::from_ptr(name.cast()).to_bytes(),
            CStr::from_ptr(ns.cast()).to_bytes(),
            CStr::from_ptr(message.cast()).to_bytes(),
        )
    };
    let (log_msg, mut scheduled_msg) =
        format_provider_diagnostics(name_bytes, ns_bytes, message_bytes);
    let log_cstr = CStr::from_bytes_until_nul(&log_msg).unwrap_or(c"");
    // SAFETY: `log_cstr` is a valid NUL-terminated CStr and `scheduled_msg` is NUL-terminated;
    // `schedule_text` copies the string before returning.
    unsafe {
        crate::logging::log_cstr(
            4, // LOGLVL_ERR
            core::ptr::null(),
            c"reovim_provider_log",
            40,
            true,
            log_cstr,
        );
        crate::message::schedule_text(scheduled_msg.as_mut_ptr(), true);
    }
}

#[cfg(test)]
mod tests {
    use super::format_provider_diagnostics;

    #[test]
    fn formats_provider_log_and_scheduled_messages() {
        let (log_msg, scheduled_msg) =
            format_provider_diagnostics(b"on_line", b"my.plugin", b"boom");
        assert_eq!(
            log_msg,
            b"Error in decoration provider \"on_line\" (ns=my.plugin):\nboom\0"
        );
        assert_eq!(
            scheduled_msg,
            b"Decoration provider \"on_line\" (ns=my.plugin):\nboom\0"
        );
    }

    #[test]
    fn preserves_empty_and_non_utf8_bytes() {
        let (log_msg, scheduled_msg) =
            format_provider_diagnostics(b"", b"\xff\xfe", b"bad\x80byte");
        assert_eq!(
            log_msg,
            b"Error in decoration provider \"\" (ns=\xff\xfe):\nbad\x80byte\0"
        );
        assert_eq!(
            scheduled_msg,
            b"Decoration provider \"\" (ns=\xff\xfe):\nbad\x80byte\0"
        );
    }
}
