//! Provider diagnostic formatting preserves arbitrary Native string bytes.
use core::ffi::CStr;

/// # Safety
/// Provider namespace and name/message are live Native NUL-terminated strings.
pub unsafe fn report(namespace: i32, name: *const u8, message: *const u8) {
    unsafe {
        let allocation = &raw const crate::foundations::memory_retired::reovim_allocation_host;
        let ns = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_describe_ns_native(
            namespace,
            c"(UNKNOWN PLUGIN)".as_ptr().cast(),
        );
        let name = CStr::from_ptr(name.cast()).to_bytes();
        let ns = CStr::from_ptr(ns.cast()).to_bytes();
        let message = CStr::from_ptr(message.cast()).to_bytes();
        let capacity = name.len() + ns.len() + message.len() + 40;
        let text = crate::allocation::reovim_xmalloc(capacity, allocation).cast::<u8>();
        let mut length = 0;
        for bytes in [
            b"Error in decoration provider \"".as_slice(),
            name,
            b"\" (ns=",
            ns,
            b"):\n",
            message,
        ] {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), text.add(length), bytes.len());
            length += bytes.len();
        }
        *text.add(length) = 0;
        crate::logging::log_cstr(
            4, // LOGLVL_ERR
            core::ptr::null(),
            c"reovim_provider_log",
            40,
            true,
            CStr::from_ptr(text.cast()),
        );
        core::ptr::copy(text.add(9), text, length - 9 + 1);
        *text = b'D';
        crate::message::schedule_text(
            text,
            true,
            &crate::decoration_provider::reovim_message_core_host,
        );
        crate::allocation::reovim_xfree(text.cast(), allocation);
    }
}
