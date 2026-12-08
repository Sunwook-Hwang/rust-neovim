//! Retired `cursor_shape.c` (REOVIM_RUST_CORE): its C entry points, the `shape_table`
//! global and the `reovim_cursor_shape_host` table now live here. Every scalar is the
//! value of the original C initializer and every pointer names the same object or
//! function (checked by `tests/display_retired_cursor_verify.py`).
#![allow(non_upper_case_globals)]
use super::shape::{
    Entry, reovim_cursor_get_mode_idx, reovim_cursor_is_block_during_visual,
    reovim_cursor_mode_str2int, reovim_cursor_mode_uses_syn_id, reovim_mode_style_array,
    reovim_parse_shape_opt,
};
use crate::decoration::ApiArray;
use core::{ffi::c_void, ptr};
use reovim_base::SyncCell;

/// One `shape_table` row: `{ full_name, 0, 0, 0, blinkwait, blinkon, blinkoff, 0, 0, name, used_for }`.
const fn row(
    full: &'static core::ffi::CStr,
    wait: i32,
    on: i32,
    off: i32,
    name: &'static core::ffi::CStr,
    used: u8,
) -> Entry {
    Entry {
        full_name: full.as_ptr().cast_mut().cast(),
        shape: 0,
        mouse_shape: 0,
        percentage: 0,
        blinkwait: wait,
        blinkon: on,
        blinkoff: off,
        id: 0,
        language_id: 0,
        name: name.as_ptr().cast_mut().cast(),
        used_for: used,
    }
}
// SHAPE_MOUSE, SHAPE_CURSOR
const M: u8 = 1;
const C: u8 = 2;

/// `cursorentry_T shape_table[SHAPE_IDX_COUNT]` of the retired `cursor_shape.c`.
pub static shape_table: SyncCell<[Entry; 18]> = SyncCell::new([
    row(c"normal", 700, 400, 250, c"n", C + M),
    row(c"visual", 700, 400, 250, c"v", C + M),
    row(c"insert", 700, 400, 250, c"i", C + M),
    row(c"replace", 700, 400, 250, c"r", C + M),
    row(c"cmdline_normal", 700, 400, 250, c"c", C + M),
    row(c"cmdline_insert", 700, 400, 250, c"ci", C + M),
    row(c"cmdline_replace", 700, 400, 250, c"cr", C + M),
    row(c"operator", 700, 400, 250, c"o", C + M),
    row(c"visual_select", 700, 400, 250, c"ve", C + M),
    row(c"cmdline_hover", 0, 0, 0, c"e", M),
    row(c"statusline_hover", 0, 0, 0, c"s", M),
    row(c"statusline_drag", 0, 0, 0, c"sd", M),
    row(c"vsep_hover", 0, 0, 0, c"vs", M),
    row(c"vsep_drag", 0, 0, 0, c"vd", M),
    row(c"more", 0, 0, 0, c"m", M),
    row(c"more_lastline", 0, 0, 0, c"ml", M),
    row(c"showmatch", 100, 100, 100, c"sm", C),
    row(c"terminal", 0, 0, 0, c"t", C),
]);

/// `static void reovim_shape_unknown_mode(const char *mode) { WLOG("Unknown mode %s", mode); }`
pub(super) fn unknown_mode(mode: &core::ffi::CStr) {
    let mode_s = mode.to_string_lossy();
    // SAFETY: `log_fmt` takes static metadata and formatted args in the single-threaded runtime.
    unsafe {
        crate::logging::log_fmt(
            3,
            ptr::null(),
            c"reovim_shape_unknown_mode",
            420,
            true,
            format_args!("Unknown mode {mode_s}"),
        );
    }
}

/// `reovim_cursor_shape_host` of the retired `cursor_shape.c`.
macro_rules! entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, safe $body:expr) => {
        entry!(@emit $c, $name, ($($arg: $ty),*) -> $ret, $body);
    };
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        entry!(@emit $c, $name, ($($arg: $ty),*) -> $ret, {
            // SAFETY: Caller upholds the C entry-point contract of the retired `cursor_shape.c`.
            unsafe { $body }
        });
    };
    (@emit $c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `cursor_shape.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
}
entry!(
    "mode_style_array",
    entry_mode_style_array,
    (arena: *mut c_void) -> ApiArray,
    reovim_mode_style_array(arena)
);
entry!(
    "parse_shape_opt",
    entry_parse_shape_opt,
    (what: i32) -> *const u8,
    safe reovim_parse_shape_opt(what)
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
    reovim_cursor_get_mode_idx()
);
