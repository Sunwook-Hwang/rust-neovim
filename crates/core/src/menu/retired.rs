//! Retired `menu.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`menus_locked`, `menu_mode_chars`, `menutrans_ga`, the completion state and the two
//! completion cursors), the nine `reovim_menu_*_host` tables and the `static` callbacks
//! the tables named now live here. Every scalar host field is the value of the original
//! C initializer and every pointer names the same object or function (checked by
//! `tests/misc_retired_menu_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::completion::{
    CompletionCursor, reovim_get_menu_completion, reovim_set_context_in_menu_cmd,
};
use super::execution::{
    Position, reovim_ex_emenu, reovim_execute_menu, reovim_get_menu_mode_flag,
    reovim_show_popupmenu,
};
use super::metadata::{reovim_f_menu_info, reovim_menu_get};
use super::ownership::Menu;
use super::registry::reovim_ex_menu;
use super::translation::ex_menutranslate_impl;
use super::tree::reovim_menu_find;
use crate::allocation::AllocationHost;
use crate::garray::{ArrayHost, GArray};
use crate::keycodes::KeyHost;
use crate::value::expression::text::TextHost;
use crate::value::{List, Value, ValueHost};
use core::{
    ffi::{CStr, c_void},
    mem::{align_of, size_of},
    ptr,
};

// C functions and globals the tables name. Other modules declare some of them with other
// pointee types or the other unwind ABI.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub(super) fn emsg(text: *const u8) -> bool;
    pub(super) fn msg_putchar(c: i32);
    pub(super) fn msg_puts(text: *const u8);
    pub(super) fn msg_outnum(n: i32);
    pub(super) fn msg_puts_title(text: *const u8);
    pub(super) fn msg_outtrans(text: *const u8, hl_id: i32, hist: bool) -> i32;
    pub(super) fn msg_puts_hl(text: *const u8, hl_id: i32, hist: bool);
    pub(super) fn msg_outtrans_special(text: *const u8, from: bool, maxlen: i32) -> i32;
    pub(super) fn apply_autocmds(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool;
    pub(super) fn save_current_state(saved: *mut c_void) -> bool;
    pub(super) fn restore_current_state(saved: *mut c_void);
    pub(super) fn del_menutrans_vars();
    pub(super) fn str2special_save(
        text: *const u8,
        replace_spaces: bool,
        replace_lt: bool,
    ) -> *mut u8;
    pub(super) fn tv_get_string_chk(tv: *const Value) -> *const u8;
    pub(super) fn pum_show_popupmenu(menu: *mut Menu);
    pub(super) fn get_real_state() -> i32;
    pub(super) fn exec_normal_cmd(cmd: *mut u8, remap: i32, silent: bool);
    pub(super) fn ins_typebuf(
        text: *mut u8,
        noremap: i32,
        offset: i32,
        nottyped: bool,
        silent: bool,
    ) -> i32;
    pub(super) fn ui_call_update_menu();
}
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) fn utfc_ptr2len(p: *const u8) -> i32;
    pub(super) static reovim_allocation_host: AllocationHost;
    pub(super) static reovim_array_host: ArrayHost;
    pub(super) static reovim_value_host: ValueHost;
    pub(super) static reovim_text_host: TextHost;
    pub(super) static reovim_key_host: KeyHost;
    pub(super) static reovim_cursor_host: crate::cursor::CursorHost;
    pub(super) static mut root_menu: *mut Menu;
    pub(super) static sys_menu: bool;
    pub(super) static got_int: bool;
    pub(super) static State: i32;
    pub(super) static restart_edit: i32;
    /// `sctx_T`; the table names `&current_sctx.sc_sid`, which is at offset 0.
    pub(super) static current_sctx: u8;
    pub(super) static mut VIsual_mode: i32;
    pub(crate) static mut VIsual_active: bool;
    pub(super) static VIsual_select: bool;
    pub(super) static mut VIsual_reselect: i32;
    pub(super) static mut VIsual: Position;
    pub(super) static finish_op: bool;
    pub(super) static mut ex_normal_busy: i32;
    pub(super) static p_sel: *const u8;
    pub(super) static p_cpo: *const u8;
    pub(super) static curbuf: *mut c_void;
    pub(super) static curwin: *mut c_void;
    pub(super) static e_menu_only_exists_in_another_mode: u8;
    pub(super) static e_cannot_change_menus_while_listing: u8;
    pub(super) static e_invarg: u8;
    pub(super) static e_invarg2: u8;
    pub(super) static e_trailing_arg: u8;
}

/// `HLF_D` and `HLF_8` (highlight_defs.h).
const HLF_D: i32 = 5;
const HLF_8: i32 = 1;
/// `EVENT_MENUPOPUP` (auevents_enum.generated.h).
const EVENT_MENUPOPUP: i32 = 83;
/// `EXPAND_MENUNAMES` and `EXPAND_MENUS` (cmdexpand_defs.h).
pub(super) const EXPAND_MENUNAMES: i32 = 21;
pub(super) const EXPAND_MENUS: i32 = 11;
/// `exarg_T`, `buf_T` and `win_T` offsets of the original initializer, in its order:
/// `addr_count`, `line1`, `line2`, `b_visual`, `w_cursor`, `w_curswant`, `arg`.
pub(super) const EXECUTION_OFFSETS: [usize; 7] = [80, 84, 88, 1424, 136, 148, 0];
/// `exarg_T` offsets the entry points read: `cmd`, `arg`, `forceit`, `addr_count`, `line2`.
const EA_CMD: usize = 40;
const EA_ARG: usize = 0;
const EA_FORCEIT: usize = 76;
const EA_ADDR_COUNT: usize = 80;
const EA_LINE2: usize = 88;
/// `expand_T` offsets: `xp_pattern`, `xp_context`.
const XP_PATTERN: usize = 0;
const XP_CONTEXT: usize = 8;
/// `sizeof(save_state_T)`; `execute_menu` and `ex_emenu` keep one on the stack.
const SAVE_STATE_SIZE: usize = 224;

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

// File-scope state of the retired file.

/// `static int menus_locked = 0;`
pub(super) static mut menus_locked: i32 = 0;
/// `static char *menu_mode_chars[] = { "n", "v", "s", "o", "i", "c", "tl", "t" };`
#[repr(transparent)]
pub struct ModeChars([*const u8; 8]);
// SAFETY: the array and the literals it points to are never written.
unsafe impl Sync for ModeChars {}
pub(super) static menu_mode_chars: ModeChars = ModeChars([
    c"n".as_ptr().cast(),
    c"v".as_ptr().cast(),
    c"s".as_ptr().cast(),
    c"o".as_ptr().cast(),
    c"i".as_ptr().cast(),
    c"c".as_ptr().cast(),
    c"tl".as_ptr().cast(),
    c"t".as_ptr().cast(),
]);
/// `static garray_T menutrans_ga = GA_EMPTY_INIT_VALUE;` (`{ 0, 0, 0, 1, NULL }`).
pub(super) static mut menutrans_ga: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 1,
    data: ptr::null_mut(),
};
/// `static vimmenu_T *expand_menu = NULL;`, `static int expand_modes = 0x0;`,
/// `static int expand_emenu;`
pub(super) static mut expand_menu: *mut Menu = ptr::null_mut();
pub(super) static mut expand_modes: i32 = 0;
pub(super) static mut expand_emenu: i32 = 0;
/// The `static ReovimMenuCompletionCursor cursor;` of `get_menu_name` and `get_menu_names`.
static mut name_cursor: CompletionCursor = CompletionCursor {
    menu: ptr::null_mut(),
    advance: false,
    buffer: [0; 257],
};
static mut names_cursor: CompletionCursor = CompletionCursor {
    menu: ptr::null_mut(),
    advance: false,
    buffer: [0; 257],
};

// `static` C callbacks of the retired file, ported one to one. `save` and `restore` only
// cast the argument for `save_current_state` / `restore_current_state`, so the table names
// those functions.
pub(crate) unsafe extern "C-unwind" fn reovim_menu_native_tree_error(
    kind: i32,
    argument: *const u8,
) {
    unsafe {
        match kind {
            0 => {
                emsg(s(c"E327: Part of menu-item path is not sub-menu"));
            }
            1 => {
                emsg(&raw const e_menu_only_exists_in_another_mode);
            }
            2 => {
                crate::message::semsg_fmt(
                    s(c"E329: No menu \"%s\""),
                    &[crate::message::FormatArg::Str(argument)],
                );
            }
            3 => {
                emsg(s(c"E333: Menu path must lead to a menu item"));
            }
            4 => {
                crate::message::semsg_fmt(
                    s(c"E334: Menu not found: %s"),
                    &[crate::message::FormatArg::Str(argument)],
                );
            }
            5 => {
                emsg(s(c"E336: Menu path must lead to a sub-menu"));
            }
            6 => {
                emsg(s(c"E337: Menu not found - check menu names"));
            }
            7 => {
                emsg(&raw const e_cannot_change_menus_while_listing);
            }
            _ => {}
        }
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_menu_native_translation_error() {
    unsafe {
        emsg(&raw const e_invarg);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_menu_native_display_title() {
    unsafe { msg_puts_title(s(c"\n--- Menus ---")) }
}
pub(super) unsafe extern "C-unwind" fn reovim_menu_native_display_name(text: *const u8) {
    unsafe {
        msg_outtrans(text, HLF_D, false);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_menu_native_display_nop() {
    unsafe { msg_puts_hl(s(c"<Nop>"), HLF_8, false) }
}
pub(super) unsafe extern "C-unwind" fn reovim_menu_native_display_mapping(text: *const u8) {
    unsafe {
        msg_outtrans_special(text, false, 0);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_menu_native_popup_autocmd(mode: *mut u8) {
    unsafe {
        apply_autocmds(EVENT_MENUPOPUP, mode, ptr::null_mut(), false, curbuf);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_menu_native_execution_error(
    kind: i32,
    argument: *const u8,
) {
    unsafe {
        if kind == 0 {
            crate::message::semsg_fmt(
                s(c"E335: Menu not defined for %s mode"),
                &[crate::message::FormatArg::Str(argument)],
            );
        } else {
            crate::message::semsg_fmt(
                &raw const e_invarg2,
                &[crate::message::FormatArg::Str(argument)],
            );
        }
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_menu_native_registry_error(
    kind: i32,
    argument: *const u8,
) {
    unsafe {
        match kind {
            0 => {
                emsg(s(c"E792: Empty menu name"));
            }
            1 => {
                emsg(s(c"E330: Menu path must not lead to a sub-menu"));
            }
            2 => {
                emsg(s(c"E327: Part of menu-item path is not sub-menu"));
            }
            3 => {
                emsg(s(c"E331: Must not add menu items directly to menu bar"));
            }
            4 => {
                emsg(s(c"E332: Separator cannot be part of a menu path"));
            }
            5 => {
                crate::message::semsg_fmt(
                    &raw const e_invarg2,
                    &[crate::message::FormatArg::Str(argument)],
                );
            }
            6 => {
                crate::message::semsg_fmt(
                    &raw const e_trailing_arg,
                    &[crate::message::FormatArg::Str(argument)],
                );
            }
            _ => {}
        }
    }
}

// C entry point field helper.
unsafe fn field<T: Copy>(object: *const c_void, offset: usize) -> T {
    unsafe { object.cast::<u8>().add(offset).cast::<T>().read() }
}

/// The `save_state_T saved;` scratch of `execute_menu` / `ex_emenu` (size and alignment
/// of the C type: 224 bytes, pointer aligned).
#[repr(C, align(8))]
struct SaveState([u8; SAVE_STATE_SIZE]);
const _: () = assert!(size_of::<SaveState>() == SAVE_STATE_SIZE);

/// The constants the ported callbacks and entry points use, in this order, for the test:
/// `HLF_D`, `HLF_8`, `EVENT_MENUPOPUP`, the `exarg_T` offsets of `cmd`, `arg`, `forceit`,
/// `addr_count`, `line2`, the `expand_T` offsets of `xp_pattern`, `xp_context`, and the
/// size and alignment of `save_state_T`.
#[unsafe(no_mangle)]
pub static reovim_menu_native_constants: [usize; 12] = [
    HLF_D as usize,
    HLF_8 as usize,
    EVENT_MENUPOPUP as usize,
    EA_CMD,
    EA_ARG,
    EA_FORCEIT,
    EA_ADDR_COUNT,
    EA_LINE2,
    XP_PATTERN,
    XP_CONTEXT,
    size_of::<SaveState>(),
    align_of::<SaveState>(),
];

// C entry points of the retired file; each calls the Rust kernel with the tables above.

/// `void ex_menu(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ex_menu(eap: *const c_void) {
    unsafe {
        reovim_ex_menu(
            field(eap, EA_CMD),
            field(eap, EA_ARG),
            field(eap, EA_FORCEIT),
            field(eap, EA_ADDR_COUNT),
            field(eap, EA_LINE2),
        )
    }
}
/// `bool menu_get(char *const path_name, int modes, list_T *list)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_get(path_name: *mut u8, modes: i32, list: *mut List) -> bool {
    unsafe { reovim_menu_get(path_name, modes, list) }
}
/// `char *set_context_in_menu_cmd(expand_T *xp, const char *cmd, char *arg, bool forceit)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_context_in_menu_cmd(
    xp: *mut c_void,
    cmd: *const u8,
    arg: *mut u8,
    forceit: bool,
) -> *mut u8 {
    unsafe {
        let xp = xp.cast::<u8>();
        reovim_set_context_in_menu_cmd(
            xp.add(XP_CONTEXT).cast(),
            xp.add(XP_PATTERN).cast(),
            cmd,
            arg,
            forceit,
        )
    }
}
/// `char *get_menu_name(expand_T *xp, int idx)`
///
/// # Safety
/// Called from the single editor thread by ExpandGeneric().
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_menu_name(_xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_menu_completion(idx, true, &raw mut name_cursor) }
}
/// `char *get_menu_names(expand_T *xp, int idx)`
///
/// # Safety
/// Called from the single editor thread by ExpandGeneric().
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_menu_names(_xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_menu_completion(idx, false, &raw mut names_cursor) }
}
/// `int get_menu_cmd_modes(const char *cmd, bool forceit, int *noremap, bool *unmenu)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_menu_cmd_modes(
    cmd: *const u8,
    forceit: bool,
    noremap: *mut i32,
    unmenu: *mut bool,
) -> i32 {
    unsafe { super::reovim_get_menu_cmd_modes(cmd, forceit, noremap, unmenu) }
}
/// `bool menu_is_menubar(const char *name)`
///
/// # Safety
/// `name` is a NUL-terminated menu name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_is_menubar(name: *const u8) -> bool {
    unsafe { super::reovim_menu_is_menubar(name) }
}
/// `bool menu_is_popup(const char *name)`
///
/// # Safety
/// `name` is a NUL-terminated menu name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_is_popup(name: *const u8) -> bool {
    unsafe { super::reovim_menu_is_popup(name) }
}
/// `bool menu_is_toolbar(const char *name)`
///
/// # Safety
/// `name` is a NUL-terminated menu name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_is_toolbar(name: *const u8) -> bool {
    unsafe { super::reovim_menu_is_toolbar(name) }
}
/// `bool menu_is_separator(char *name)`
///
/// # Safety
/// `name` is a NUL-terminated menu name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_is_separator(name: *const u8) -> bool {
    unsafe { super::reovim_menu_is_separator(name) }
}
/// `int get_menu_mode_flag(void)`
///
/// # Safety
/// Reads editor globals on the editor thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_menu_mode_flag() -> i32 {
    unsafe { reovim_get_menu_mode_flag(State, VIsual_active, VIsual_select, finish_op) }
}
/// `void show_popupmenu(void)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn show_popupmenu() {
    unsafe { reovim_show_popupmenu(State, VIsual_active, VIsual_select, finish_op) }
}
/// `void execute_menu(const exarg_T *eap, vimmenu_T *menu, int mode_idx)`
///
/// # Safety
/// Arguments follow the C contract (`eap` may be NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn execute_menu(eap: *const c_void, menu: *mut Menu, mode_idx: i32) {
    let mut saved = core::mem::MaybeUninit::<SaveState>::uninit();
    unsafe { reovim_execute_menu(eap, menu, mode_idx, saved.as_mut_ptr().cast()) }
}
/// `void ex_emenu(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ex_emenu(eap: *const c_void) {
    let mut saved = core::mem::MaybeUninit::<SaveState>::uninit();
    unsafe { reovim_ex_emenu(eap, saved.as_mut_ptr().cast()) }
}
/// `vimmenu_T *menu_find(const char *path_name)`
///
/// # Safety
/// `path_name` is a NUL-terminated menu path.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn menu_find(path_name: *const u8) -> *mut Menu {
    unsafe { reovim_menu_find(path_name) }
}
/// `void ex_menutranslate(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ex_menutranslate(eap: *const c_void) {
    unsafe {
        ex_menutranslate_impl(
            field(eap, EA_ARG),
            &raw mut menutrans_ga,
            reovim_menu_native_translation_error,
        )
    }
}
/// `void f_menu_info(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// Arguments follow the C builtin-function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_menu_info(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
    unsafe { reovim_f_menu_info(argvars, rettv) }
}

#[unsafe(no_mangle)]
pub static reovim_menu_execution_host: u8 = 0;
#[unsafe(no_mangle)]
pub static reovim_menu_popup_host: u8 = 0;
