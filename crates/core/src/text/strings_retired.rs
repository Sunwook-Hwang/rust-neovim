//! Retired `src/nvim/strings.c` symbols, backed directly by `crate::text`, `crate::format`,
//! `crate::value::expression::text`, and `crate::allocation`.
use core::ffi::c_char;

pub extern "C" fn reovim_text_gettext(message: *const u8) -> *mut u8 {
    message.cast_mut()
}

use crate::grapheme::utf8proc_grapheme_break_stateful;
unsafe extern "C" fn rem_backslash_c(s: *const u8) -> bool {
    // SAFETY: C callback adapter for L4 rem_backslash upcall.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_rem_backslash(s) }
}

use crate::xmalloc_u8 as alloc_u8;

// --- String utilities ------------------------------------------------------------------

pub use crate::allocation::reovim_xstrnsave as xstrnsave;

/// # Safety
/// `string` and `esc_chars` are NUL-terminated strings.
pub unsafe extern "C" fn vim_strsave_escaped(string: *const u8, esc_chars: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees `string` and `esc_chars` are valid NUL-terminated strings.
    unsafe {
        crate::text_unicode::reovim_text_escape(
            string,
            esc_chars,
            b'\\' as c_char,
            false,
            rem_backslash_c,
            utf8proc_grapheme_break_stateful,
            reovim_base::live_state::arabic_shaping(),
            alloc_u8,
        )
    }
}

pub use crate::upcalls_l4_eval::reovim_upcall_l4e_t_shellescape as vim_strsave_shellescape;
pub use crate::upcalls_l4_eval::reovim_upcall_l4e_t_strcase_save as strcase_save;
pub use reovim_base::text::concat_str_cstr as concat_str;

pub use super::reovim_sort_strings as sort_strings;
