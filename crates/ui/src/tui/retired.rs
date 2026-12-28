//! The descriptor that the TUI reads the terminal from.
use core::ffi::CStr;
use std::{ffi::CString, sync::OnceLock};

const STDIN: i32 = 0;

/// Set whether reads from the terminal block, as other programs sharing it expect.
pub(super) fn set_blocking(blocking: bool) {
    // SAFETY: it is the open descriptor that the input stream reads.
    unsafe { crate::event::stream::set_blocking(STDIN, blocking) };
}

/// The tty's erase character as it was at the first call, or no text when it has none.
pub(super) fn erase_text() -> &'static CStr {
    static ERASE: OnceLock<CString> = OnceLock::new();
    ERASE.get_or_init(|| CString::new([erase_char()]).unwrap_or_default())
}

fn erase_char() -> u8 {
    #[cfg(unix)]
    {
        #[cfg(target_os = "macos")]
        const VERASE_OFFSET: usize = 32 + 3;
        #[cfg(not(target_os = "macos"))]
        const VERASE_OFFSET: usize = 17 + 2;
        let mut termios = [0u8; 128];
        // SAFETY: `termios` is larger than the C struct on every supported system.
        let code = unsafe { crate::ffi::libc_ext::tcgetattr(STDIN, termios.as_mut_ptr().cast()) };
        if code != -1 {
            return termios[VERASE_OFFSET];
        }
    }
    0
}
