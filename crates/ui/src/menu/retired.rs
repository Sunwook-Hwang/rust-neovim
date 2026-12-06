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
use crate::garray::GArray;
use crate::startup::globals_retired;
use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_show_popupmenu as dn_pum_show_popupmenu;
use crate::value::Value;
use crate::value::abi_types::EvalFuncData as Data;
use reovim_base::SyncCell;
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
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_exec_normal_cmd as exec_normal_cmd;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_restore_current_state as restore_current_state;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_save_current_state as save_current_state;

pub(super) use crate::autocmd::retired::apply_autocmds;
pub use crate::message::reovim_msg_outtrans as msg_outtrans;
pub(super) use crate::message::{emsg, msg_putchar};
pub(super) use crate::message::{
    reovim_msg_outnum as msg_outnum, reovim_msg_outtrans_special as msg_outtrans_special,
    reovim_msg_puts as msg_puts, reovim_msg_puts_hl as msg_puts_hl,
    reovim_msg_puts_title as msg_puts_title, reovim_str2special_save as str2special_save,
};
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_x_del_menutrans_vars as del_menutrans_vars;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_ins_typebuf as ins_typebuf;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_st_get_real_state as get_real_state;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_c_update_menu as ui_call_update_menu;
pub(super) use crate::value::mbyte::retired::utfc_ptr2len;
pub(super) use crate::value::typval_retired::entry_tv_get_string_chk as tv_get_string_chk;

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
pub(super) static menus_locked: SyncCell<i32> = SyncCell::new(0);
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
pub(super) static menutrans_ga: SyncCell<GArray> = SyncCell::new(GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 1,
    data: ptr::null_mut(),
});
/// `static vimmenu_T *expand_menu = NULL;`, `static int expand_modes = 0x0;`,
/// `static int expand_emenu;`
pub(super) static expand_menu: SyncCell<*mut Menu> = SyncCell::new(ptr::null_mut());
pub(super) static expand_modes: SyncCell<i32> = SyncCell::new(0);
pub(super) static expand_emenu: SyncCell<i32> = SyncCell::new(0);
/// The `static ReovimMenuCompletionCursor cursor;` of `get_menu_name` and `get_menu_names`.
static name_cursor: SyncCell<CompletionCursor> = SyncCell::new(CompletionCursor {
    menu: ptr::null_mut(),
    advance: false,
    buffer: [0; 257],
});
static names_cursor: SyncCell<CompletionCursor> = SyncCell::new(CompletionCursor {
    menu: ptr::null_mut(),
    advance: false,
    buffer: [0; 257],
});

// `static` C callbacks of the retired file, ported one to one. `save` and `restore` only
// cast the argument for `save_current_state` / `restore_current_state`, so the table names
// those functions.
pub unsafe extern "C-unwind" fn reovim_menu_native_tree_error(kind: i32, argument: *const u8) {
    unsafe {
        match kind {
            0 => {
                emsg(s(c"E327: Part of menu-item path is not sub-menu"));
            }
            1 => {
                emsg((&raw const globals_retired::e_menu_only_exists_in_another_mode).cast());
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
                emsg((&raw const globals_retired::e_cannot_change_menus_while_listing).cast());
            }
            _ => {}
        }
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_menu_native_translation_error() {
    unsafe {
        emsg((&raw const globals_retired::e_invarg).cast());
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
        apply_autocmds(
            EVENT_MENUPOPUP,
            mode,
            ptr::null_mut(),
            false,
            *globals_retired::curbuf
                .get()
                .cast_const()
                .cast::<*mut c_void>(),
        );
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
                (&raw const globals_retired::e_invarg2).cast(),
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
                    (&raw const globals_retired::e_invarg2).cast(),
                    &[crate::message::FormatArg::Str(argument)],
                );
            }
            6 => {
                crate::message::semsg_fmt(
                    (&raw const globals_retired::e_trailing_arg).cast(),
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
///
/// # Safety
/// Called from the single editor thread by ExpandGeneric().
pub unsafe extern "C" fn get_menu_name(_xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_menu_completion(idx, true, name_cursor.get()) }
}
/// `char *get_menu_names(expand_T *xp, int idx)`
///
/// # Safety
/// Called from the single editor thread by ExpandGeneric().
pub unsafe extern "C" fn get_menu_names(_xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_menu_completion(idx, false, names_cursor.get()) }
}
/// `int get_menu_mode_flag(void)`
///
/// # Safety
/// Reads editor globals on the editor thread.
pub unsafe extern "C" fn get_menu_mode_flag() -> i32 {
    unsafe {
        reovim_get_menu_mode_flag(
            *globals_retired::State.get().cast_const().cast::<i32>(),
            *globals_retired::VIsual_active
                .get()
                .cast_const()
                .cast::<bool>(),
            *globals_retired::VIsual_select
                .get()
                .cast_const()
                .cast::<bool>(),
            *globals_retired::finish_op.get().cast_const().cast::<bool>(),
        )
    }
}
/// `void show_popupmenu(void)`
///
/// # Safety
/// Runs on the editor thread.
pub unsafe extern "C" fn show_popupmenu() {
    unsafe {
        reovim_show_popupmenu(
            *globals_retired::State.get().cast_const().cast::<i32>(),
            *globals_retired::VIsual_active
                .get()
                .cast_const()
                .cast::<bool>(),
            *globals_retired::VIsual_select
                .get()
                .cast_const()
                .cast::<bool>(),
            *globals_retired::finish_op.get().cast_const().cast::<bool>(),
        )
    }
}
/// `void execute_menu(const exarg_T *eap, vimmenu_T *menu, int mode_idx)`
///
/// # Safety
/// Arguments follow the C contract (`eap` may be NULL).
pub unsafe extern "C" fn execute_menu(eap: *const c_void, menu: *mut Menu, mode_idx: i32) {
    let mut saved = core::mem::MaybeUninit::<SaveState>::uninit();
    unsafe { reovim_execute_menu(eap, menu, mode_idx, saved.as_mut_ptr().cast()) }
}
/// `void ex_emenu(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
pub unsafe extern "C" fn ex_emenu(eap: *const c_void) {
    let mut saved = core::mem::MaybeUninit::<SaveState>::uninit();
    unsafe { reovim_ex_emenu(eap, saved.as_mut_ptr().cast()) }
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
            menutrans_ga.get(),
            reovim_menu_native_translation_error,
        )
    }
}
/// `void f_menu_info(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// Arguments follow the C builtin-function contract.
pub unsafe extern "C" fn f_menu_info(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    unsafe { reovim_f_menu_info(argvars, rettv) }
}

pub static reovim_menu_execution_host: u8 = 0;
pub static reovim_menu_popup_host: u8 = 0;
