//! Retired `src/nvim/strings.c` symbols, backed directly by `crate::text`, `crate::format`,
//! `crate::value::expression::text`, and `crate::allocation`.

pub extern "C" fn reovim_text_gettext(message: *const u8) -> *mut u8 {
    message.cast_mut()
}

// --- String utilities ------------------------------------------------------------------

pub use crate::allocation::reovim_xstrnsave as xstrnsave;
