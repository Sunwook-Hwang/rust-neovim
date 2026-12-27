//! Where messages go without a UI: the callback of `stdioopen()`, or the terminal.
use crate::value::Callback;
use core::cell::RefCell;
use std::rc::Rc;

thread_local! {
    /// What `on_print` of `stdioopen()` gave.
    static PRINT_CALLBACK: RefCell<Option<Rc<Callback>>> = const { RefCell::new(None) };
}

/// Lets `callback` get the messages; `Callback::None` lets the terminal have them again.
pub fn set_print_callback(callback: Callback) {
    PRINT_CALLBACK.set((!callback.is_none()).then(|| Rc::new(callback)));
}

/// The callback that gets the messages. It lives on when it sets another one.
pub(super) fn print_callback() -> Option<Rc<Callback>> {
    PRINT_CALLBACK.with_borrow(Clone::clone)
}

/// Writes to the `stdout` of C, whose buffer Lua's `io.write()` shares.
pub(super) fn write_stdout(text: &[u8]) {
    // SAFETY: `stdout` is open as long as the process lives, and `text` is read during the call.
    unsafe {
        crate::ffi::libc_ext::fwrite(
            text.as_ptr().cast(),
            1,
            text.len(),
            crate::ffi::libc_ext::stdout,
        );
    }
}
