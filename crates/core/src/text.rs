//! `text` lives in L0 `reovim-base`. The retired `strings.c` shims and `vim_strsize`
//! stay here because they read L1 state (value, mbyte, options).
pub use reovim_base::text::*;

pub mod strings_retired;
mod strings_retired_prep;

/// # Safety
/// `s` must point to a NUL-terminated string.
pub unsafe fn vim_strsize(s: *const u8) -> i32 {
    // SAFETY: caller guarantees `s` is NUL-terminated and host/option statics are initialized.
    unsafe {
        let width = crate::value::mbyte::retired::reovim_width_options();
        reovim_text_screen_size(
            s,
            i32::MAX,
            &width,
            crate::options::host::unicode_property(),
            crate::message::host::breaks(),
            *crate::message::host::arabic() != 0 && *crate::message::host::bidi() == 0,
        )
    }
}
