//! Provider diagnostic formatting preserves arbitrary Native string bytes.
use crate::decoration::Provider;
use core::ffi::CStr;
#[repr(C)]
pub struct Host {
    pub allocation: *const crate::allocation::AllocationHost,
    pub describe: unsafe extern "C" fn(i32, *const u8) -> *const u8,
    pub log: unsafe extern "C" fn(*const u8),
    pub messages: *const crate::message::Host,
}
/// # Safety
/// Provider namespace and name/message are live Native NUL-terminated strings.
pub unsafe fn report(namespace: i32, name: *const u8, message: *const u8, host: *const Host) {
    unsafe {
        let h = &*host;
        let ns = (h.describe)(namespace, c"(UNKNOWN PLUGIN)".as_ptr().cast());
        let name = CStr::from_ptr(name.cast()).to_bytes();
        let ns = CStr::from_ptr(ns.cast()).to_bytes();
        let message = CStr::from_ptr(message.cast()).to_bytes();
        let capacity = name.len() + ns.len() + message.len() + 40;
        let text = crate::allocation::reovim_xmalloc(capacity, h.allocation).cast::<u8>();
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
        (h.log)(text);
        core::ptr::copy(text.add(9), text, length - 9 + 1);
        *text = b'D';
        crate::message::schedule_text(text, true, &*h.messages);
        crate::allocation::reovim_xfree(text.cast(), h.allocation);
    }
}
/// # Safety
/// Provider and strings obey the original Native provider-error contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_decor_provider_error(
    provider: *mut Provider,
    name: *const u8,
    message: *const u8,
    host: *const Host,
) {
    unsafe { report((*provider).namespace, name, message, host) }
}
