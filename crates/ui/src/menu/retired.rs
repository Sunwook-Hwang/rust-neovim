//! Retired `menu.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`menus_locked`, `menu_mode_chars`, `menutrans_ga`, the completion state and the two
//! completion cursors), the nine `reovim_menu_*_host` tables and the `static` callbacks
//! the tables named now live here. Every scalar host field is the value of the original
//! C initializer and every pointer names the same object or function (checked by
//! `tests/misc_retired_menu_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::completion::{reovim_get_menu_completion, reovim_set_context_in_menu_cmd};
use super::execution::{
    reovim_ex_emenu, reovim_execute_menu, reovim_get_menu_mode_flag, reovim_show_popupmenu,
};
use super::metadata::reovim_f_menu_info;
pub(crate) use super::metadata::reovim_menu_get as menu_get;
use super::ownership::Menu;
use super::registry::reovim_ex_menu;
use super::translation::ex_menutranslate_impl;
pub use super::tree::reovim_menu_find as menu_find;
pub use super::{
    reovim_get_menu_cmd_modes as get_menu_cmd_modes, reovim_menu_is_menubar as menu_is_menubar,
    reovim_menu_is_popup as menu_is_popup, reovim_menu_is_separator as menu_is_separator,
    reovim_menu_is_toolbar as menu_is_toolbar,
};
use crate::popupmenu::retired::pum_show_popupmenu as dn_pum_show_popupmenu;
use crate::startup::globals_retired;
use crate::value::Value;
use crate::value::abi_types::EvalFuncData as Data;
// passb-adapter:pum_show_popupmenu
#[inline]
pub(super) unsafe fn pum_show_popupmenu(menu: *mut Menu) {
    unsafe { dn_pum_show_popupmenu(menu as _) }
}
use core::{
    ffi::{CStr, c_void},
    mem::{align_of, size_of},
    ptr,
};

// C functions and globals the tables name. Other modules declare some of them with other
// pointee types or the other unwind ABI.
pub(super) use reovim_command::command::ex_docmd_retired::{
    exec_normal_cmd, restore_current_state, save_current_state,
};

pub(super) use crate::autocmd::retired::apply_autocmds;
pub use crate::message::reovim_msg_outtrans as msg_outtrans;
pub(super) use crate::message::{emsg_cstr, msg_putchar};
pub(super) use crate::message::{
    reovim_msg_outnum as msg_outnum, reovim_msg_outtrans_special as msg_outtrans_special,
    reovim_msg_puts as msg_puts, reovim_msg_puts_hl as msg_puts_hl,
    reovim_msg_puts_title as msg_puts_title, reovim_str2special_save as str2special_save,
};
pub(super) use crate::ui::retired::ui_call_update_menu;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_ins_typebuf as ins_typebuf;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_st_get_real_state as get_real_state;
pub(super) use crate::value::control::reovim_value_string_checked as tv_get_string_chk;
pub(super) use crate::value::mbyte::retired::utfc_ptr2len;
pub(super) use reovim_expr::value::expression::evaluator::vars::retired::entry_del_menutrans_vars as del_menutrans_vars;

/// `HLF_D` and `HLF_8` (highlight_defs.h).
pub(super) const HLF_D: i32 = 5;
pub(super) const HLF_8: i32 = 1;
/// `EVENT_MENUPOPUP` (auevents_enum.generated.h).
pub(super) const EVENT_MENUPOPUP: i32 = 83;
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
const EA_LINE2: usize = reovim_base::typed_refs::exarg::LAST_LINE.offset();
/// `expand_T` offsets: `xp_pattern`, `xp_context`.
const XP_PATTERN: usize = 0;
const XP_CONTEXT: usize = 8;
/// `sizeof(save_state_T)`; `execute_menu` and `ex_emenu` keep one on the stack.
const SAVE_STATE_SIZE: usize = 224;

pub(super) const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

// File-scope state of the retired file.

/// `static char *menu_mode_chars[] = { "n", "v", "s", "o", "i", "c", "tl", "t" };`
pub(super) const MENU_MODE_NAMES: [&[u8]; 8] = [b"n", b"v", b"s", b"o", b"i", b"c", b"tl", b"t"];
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

// `static` C callbacks of the retired file, ported one to one. `save` and `restore` only
// cast the argument for `save_current_state` / `restore_current_state`, so the table names
// those functions.
/// Errors of menu tree lookups and changes.
#[derive(Clone, Copy)]
pub(crate) enum MenuTreeError<'a> {
    /// E327
    NotSubmenu,
    /// E328
    OtherMode,
    /// E329, naming the missing path component.
    NoMenu(&'a [u8]),
    /// E333
    NotItem,
    /// E334, naming the whole path.
    NotFound(&'a [u8]),
    /// E336
    PathNotSubmenu,
    /// E337
    NotFoundCheckNames,
    /// E1310
    Locked,
}
impl MenuTreeError<'_> {
    pub(crate) fn report(self) {
        let fixed = |text: &CStr| {
            crate::message::emsg_cstr(text);
        };
        let named = |format: &CStr, text: &[u8]| {
            let text = text.split(|&b| b == 0).next().unwrap_or_default();
            let text = std::ffi::CString::new(text).unwrap_or_default();
            // SAFETY: `format` has one `%s`, matched by the NUL-terminated `text`.
            unsafe {
                crate::message::semsg_fmt(
                    s(format),
                    &[crate::message::FormatArg::Str(text.as_ptr().cast())],
                )
            };
        };
        match self {
            Self::NotSubmenu => fixed(c"E327: Part of menu-item path is not sub-menu"),
            Self::OtherMode => fixed(reovim_base::errors::E_MENU_ONLY_EXISTS_IN_ANOTHER_MODE),
            Self::NoMenu(part) => named(c"E329: No menu \"%s\"", part),
            Self::NotItem => fixed(c"E333: Menu path must lead to a menu item"),
            Self::NotFound(path) => named(c"E334: Menu not found: %s", path),
            Self::PathNotSubmenu => fixed(c"E336: Menu path must lead to a sub-menu"),
            Self::NotFoundCheckNames => fixed(c"E337: Menu not found - check menu names"),
            Self::Locked => fixed(reovim_base::errors::E_CANNOT_CHANGE_MENUS_WHILE_LISTING),
        }
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_menu_native_translation_error() {
    emsg_cstr(reovim_base::errors::E_INVARG);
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
                reovim_base::errors::E_INVARG2.as_ptr().cast(),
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
                emsg_cstr(c"E792: Empty menu name");
            }
            1 => {
                emsg_cstr(c"E330: Menu path must not lead to a sub-menu");
            }
            2 => {
                emsg_cstr(c"E327: Part of menu-item path is not sub-menu");
            }
            3 => {
                emsg_cstr(c"E331: Must not add menu items directly to menu bar");
            }
            4 => {
                emsg_cstr(c"E332: Separator cannot be part of a menu path");
            }
            5 => {
                crate::message::semsg_fmt(
                    reovim_base::errors::E_INVARG2.as_ptr().cast(),
                    &[crate::message::FormatArg::Str(argument)],
                );
            }
            6 => {
                crate::message::semsg_fmt(
                    reovim_base::errors::E_TRAILING_ARG.as_ptr().cast(),
                    &[crate::message::FormatArg::Str(argument)],
                );
            }
            _ => {}
        }
    }
}

use crate::screen::load as field;

/// The `save_state_T saved;` scratch of `execute_menu` / `ex_emenu` (size and alignment
/// of the C type: 224 bytes, pointer aligned).
#[repr(C, align(8))]
struct SaveState([u8; SAVE_STATE_SIZE]);
const _: () = assert!(size_of::<SaveState>() == SAVE_STATE_SIZE);

/// The constants the ported callbacks and entry points use, in this order, for the test:
/// `HLF_D`, `HLF_8`, `EVENT_MENUPOPUP`, the `exarg_T` offsets of `cmd`, `arg`, `forceit`,
/// `addr_count`, `line2`, the `expand_T` offsets of `xp_pattern`, `xp_context`, and the
/// size and alignment of `save_state_T`.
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
pub unsafe extern "C-unwind" fn ex_menu(eap: *mut crate::value::abi_types::Exarg) {
    let eap: *const c_void = eap.cast();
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
/// `char *set_context_in_menu_cmd(expand_T *xp, const char *cmd, char *arg, bool forceit)`
///
/// # Safety
/// Arguments follow the C contract.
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
pub fn get_menu_name(_xp: &reovim_base::expand::Expand, idx: i32) -> *mut u8 {
    reovim_get_menu_completion(idx, true)
}
/// `char *get_menu_names(expand_T *xp, int idx)`
pub fn get_menu_names(_xp: &reovim_base::expand::Expand, idx: i32) -> *mut u8 {
    reovim_get_menu_completion(idx, false)
}
/// `int get_menu_mode_flag(void)`
pub fn get_menu_mode_flag() -> i32 {
    // SAFETY: Reads main-thread editor mode globals.
    unsafe {
        reovim_get_menu_mode_flag(
            *globals_retired::State.get().cast_const().cast::<i32>(),
            reovim_base::editor_globals::visual_active(),
            reovim_base::editor_globals::visual_select(),
            reovim_base::editor_globals::finish_op(),
        )
    }
}
/// `void show_popupmenu(void)`
pub fn show_popupmenu() {
    // SAFETY: Reads main-thread editor mode globals.
    let (state, active, select, finish) = unsafe {
        (
            *globals_retired::State.get().cast_const().cast::<i32>(),
            reovim_base::editor_globals::visual_active(),
            reovim_base::editor_globals::visual_select(),
            reovim_base::editor_globals::finish_op(),
        )
    };
    reovim_show_popupmenu(state, active, select, finish);
}
/// `void execute_menu(const exarg_T *eap, vimmenu_T *menu, int mode_idx)`
///
/// # Safety
/// Arguments follow the C contract (`eap` may be NULL).
pub unsafe extern "C" fn execute_menu(eap: *const c_void, menu: *mut Menu, mode_idx: i32) {
    let mut saved = SaveState([0u8; SAVE_STATE_SIZE]);
    // SAFETY: `saved` is stack-owned with `save_state_T` layout; caller upholds C contract.
    unsafe { reovim_execute_menu(eap, menu, mode_idx, (&raw mut saved).cast()) }
}
/// `void ex_emenu(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
pub unsafe extern "C-unwind" fn ex_emenu(eap: *mut crate::value::abi_types::Exarg) {
    let eap: *const c_void = eap.cast();
    let mut saved = SaveState([0u8; SAVE_STATE_SIZE]);
    // SAFETY: `saved` is stack-owned with `save_state_T` layout; caller upholds C contract.
    unsafe { reovim_ex_emenu(eap, (&raw mut saved).cast()) }
}
/// `void ex_menutranslate(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_menutranslate(eap: *mut crate::value::abi_types::Exarg) {
    let eap: *const c_void = eap.cast();
    // SAFETY: `eap` is a live Ex command argument.
    unsafe { ex_menutranslate_impl(field(eap, EA_ARG), reovim_menu_native_translation_error) }
}
/// `void f_menu_info(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// Arguments follow the C builtin-function contract.
pub unsafe extern "C" fn f_menu_info(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Neovim passes a `VAR_UNKNOWN`-terminated `argvars` with at least 2 slots and writable `rettv`.
    let (args, ret) = unsafe { (core::slice::from_raw_parts(argvars, 2), &mut *rettv) };
    reovim_f_menu_info(args, ret);
}

pub static reovim_menu_execution_host: u8 = 0;
pub static reovim_menu_popup_host: u8 = 0;
