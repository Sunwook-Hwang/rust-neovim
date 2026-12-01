//! `text` lives in L0 `reovim-base`. The retired `strings.c` shims and `vim_strsize`
//! stay here because they read L1 state (value, mbyte, options).
pub use reovim_base::text::*;

pub(crate) mod strings_retired;
mod strings_retired_prep;

/// # Safety
/// `s` must point to a NUL-terminated string.
pub(crate) unsafe fn vim_strsize(s: *const u8) -> i32 {
    // SAFETY: caller guarantees `s` is NUL-terminated and host/option statics are initialized.
    unsafe {
        let m = &*crate::os_shell::message_host();
        let o = &*m.options();
        let width = crate::value::mbyte::retired::reovim_width_options();
        reovim_text_screen_size(
            s,
            i32::MAX,
            &width,
            o.unicode_property(),
            m.breaks(),
            *m.arabic() != 0 && *m.bidi() == 0,
        )
    }
}
