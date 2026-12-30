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

/// Truncates a namespace name at its first NUL byte, matching Neovim's C string `ns_name`.
fn ns_cstr_bytes(ns: &[u8]) -> &[u8] {
    ns.split(|&b| b == 0).next().unwrap_or(ns)
}

pub(crate) fn report(namespace: i32, name: &CStr, message: &[u8]) {
    let ns_name = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_describe_ns_native(namespace);
    let ns_bytes = ns_cstr_bytes(ns_name.as_deref().unwrap_or(b"(UNKNOWN PLUGIN)"));
    let (log_msg, scheduled_msg) = format_provider_diagnostics(name.to_bytes(), ns_bytes, message);
    let log_text = CStr::from_bytes_until_nul(&log_msg).unwrap_or(c"");
    // LOGLVL_ERR
    crate::logging::log_bytes(4, c"reovim_provider_log", 40, log_text.to_bytes());
    crate::message::schedule_semsg_fmt(
        true,
        c"%s",
        &[crate::message::FormatArg::Bytes(&scheduled_msg)],
    );
}

#[cfg(test)]
mod tests {
    use super::{format_provider_diagnostics, ns_cstr_bytes};

    #[test]
    fn truncates_namespace_name_at_first_nul() {
        let (log_msg, scheduled_msg) =
            format_provider_diagnostics(b"win", ns_cstr_bytes(b"a\0b"), b"boom");
        assert_eq!(
            log_msg,
            b"Error in decoration provider \"win\" (ns=a):\nboom\0"
        );
        assert_eq!(
            scheduled_msg,
            b"Decoration provider \"win\" (ns=a):\nboom\0"
        );
    }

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
