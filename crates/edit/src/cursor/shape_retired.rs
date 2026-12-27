//! The C entry points of the retired `cursor_shape.c`.
use super::shape::{
    parse_shape_opt, reovim_cursor_get_mode_idx, reovim_cursor_is_block_during_visual,
    reovim_cursor_mode_str2int, reovim_cursor_mode_uses_syn_id,
};
use core::ptr;

/// `static void reovim_shape_unknown_mode(const char *mode) { WLOG("Unknown mode %s", mode); }`
pub(super) fn unknown_mode(mode: &core::ffi::CStr) {
    let mode_s = mode.to_string_lossy();
    crate::logging::log_line(
        3,
        c"reovim_shape_unknown_mode",
        420,
        true,
        format_args!("Unknown mode {mode_s}"),
    );
}

/// `reovim_cursor_shape_host` of the retired `cursor_shape.c`.
macro_rules! entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, safe $body:expr) => {
        entry!(@emit [] $c, $name, ($($arg: $ty),*) -> $ret, $body);
    };
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        entry!(@emit [unsafe] $c, $name, ($($arg: $ty),*) -> $ret, {
            // SAFETY: Caller upholds the C entry-point contract of the retired `cursor_shape.c`.
            unsafe { $body }
        });
    };
    (@emit [$($uns:tt)*] $c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `cursor_shape.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub $($uns)* extern "C" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
}
entry!(
    "parse_shape_opt",
    entry_parse_shape_opt,
    (what: i32) -> *const u8,
    safe parse_shape_opt(what).map_or_else(|refused| refused.as_ptr().cast(), |()| ptr::null())
);
entry!(
    "cursor_is_block_during_visual",
    entry_cursor_is_block_during_visual,
    (exclusive: bool) -> bool,
    safe reovim_cursor_is_block_during_visual(exclusive)
);
entry!(
    "cursor_mode_str2int",
    entry_cursor_mode_str2int,
    (mode: *const u8) -> i32,
    reovim_cursor_mode_str2int(core::ffi::CStr::from_ptr(mode.cast()))
);
entry!(
    "cursor_mode_uses_syn_id",
    entry_cursor_mode_uses_syn_id,
    (syn_id: i32) -> bool,
    safe reovim_cursor_mode_uses_syn_id(syn_id)
);
entry!(
    "cursor_get_mode_idx",
    entry_cursor_get_mode_idx,
    () -> i32,
    safe reovim_cursor_get_mode_idx()
);
