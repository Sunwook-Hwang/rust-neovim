//! Where messages go without a UI: the callback of `stdioopen()`, or the terminal.
use crate::ffi::libc_ext::{fflush, stdout_stream};
use crate::value::Callback;
use core::cell::RefCell;
use std::{io::Write as _, rc::Rc};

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

/// Writes to standard output, after what Lua's `io.write()` left in the `stdout` of C.
pub(super) fn write_stdout(text: &[u8]) {
    if let Some(stream) = stdout_stream() {
        fflush(stream);
    }
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(text).and_then(|()| stdout.flush());
}
