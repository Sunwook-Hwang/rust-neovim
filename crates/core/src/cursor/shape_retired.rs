//! Retired `cursor_shape.c` (REOVIM_RUST_CORE): its C entry points, the `shape_table`
//! global and the `reovim_cursor_shape_host` table now live here. Every scalar is the
//! value of the original C initializer and every pointer names the same object or
//! function (checked by `tests/display_retired_cursor_verify.py`).
#![allow(non_upper_case_globals)]
use super::shape::{
    Entry, Host, reovim_cursor_get_mode_idx, reovim_cursor_is_block_during_visual,
    reovim_cursor_mode_str2int, reovim_cursor_mode_uses_syn_id, reovim_mode_style_array,
    reovim_parse_shape_opt,
};
use crate::decoration::ApiArray;
use core::{ffi::c_void, ptr};

unsafe extern "C" {
    static p_guicursor: *mut u8;
    static State: i32;
    static finish_op: bool;
    static VIsual_active: bool;
    static p_sel: *const u8;
    static reovim_text_host: u8;
    static reovim_highlight_group_boundary_host: u8;
    static reovim_command_boundary_host: u8;
    static reovim_ui_host: u8;
    static reovim_decoration_host: u8;
    static reovim_option_host: u8;

    fn logmsg(
        level: i32,
        context: *const u8,
        function: *const u8,
        line: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
}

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
#[unsafe(no_mangle)]
pub static mut shape_table: [Entry; 18] = [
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
];

/// `static void reovim_shape_unknown_mode(const char *mode) { WLOG("Unknown mode %s", mode); }`
unsafe extern "C" fn unknown_mode(mode: *const u8) {
    unsafe {
        // WLOG: logmsg(LOGLVL_WRN, NULL, __func__, __LINE__, true, ...)
        logmsg(
            3,
            ptr::null(),
            c"reovim_shape_unknown_mode".as_ptr().cast(),
            420,
            true,
            c"Unknown mode %s".as_ptr().cast(),
            mode,
        );
    }
}

// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
unsafe impl Sync for Host {}

/// `reovim_cursor_shape_host` of the retired `cursor_shape.c`.
#[unsafe(no_mangle)]
pub static reovim_cursor_shape_host: Host = Host {
    table: (&raw mut shape_table).cast(),
    option: &raw const p_guicursor,
    state: &raw const State,
    finish_operator: &raw const finish_op,
    visual: &raw const VIsual_active,
    selection: (&raw const p_sel).cast(),
    text: (&raw const reovim_text_host).cast(),
    groups: (&raw const reovim_highlight_group_boundary_host).cast(),
    commandline: (&raw const reovim_command_boundary_host).cast(),
    ui: (&raw const reovim_ui_host).cast(),
    decorations: (&raw const reovim_decoration_host).cast(),
    options: (&raw const reovim_option_host).cast(),
    unknown_mode,
};

const HOST: *const Host = &raw const reovim_cursor_shape_host;

macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `cursor_shape.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("mode_style_array",entry_mode_style_array,(arena:*mut c_void)->ApiArray,reovim_mode_style_array(arena,HOST));
entry!("parse_shape_opt",entry_parse_shape_opt,(what:i32)->*const u8,reovim_parse_shape_opt(what,HOST));
entry!("cursor_is_block_during_visual",entry_cursor_is_block_during_visual,(exclusive:bool)->bool,
    reovim_cursor_is_block_during_visual(exclusive,HOST));
entry!("cursor_mode_str2int",entry_cursor_mode_str2int,(mode:*const u8)->i32,reovim_cursor_mode_str2int(mode,HOST));
entry!("cursor_mode_uses_syn_id",entry_cursor_mode_uses_syn_id,(syn_id:i32)->bool,
    reovim_cursor_mode_uses_syn_id(syn_id,HOST));
entry!("cursor_get_mode_idx",entry_cursor_get_mode_idx,()->i32,reovim_cursor_get_mode_idx(HOST));
