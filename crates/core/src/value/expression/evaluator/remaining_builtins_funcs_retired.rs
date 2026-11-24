//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_remaining_builtin_host`,
//! `reovim_search_flag_host`, `get_function_name()` and the expansion/tag/menu builtin table
//! wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `expand_T` stack storage for `expand()`: `sizeof(expand_T)`, 8-byte aligned.
pub(crate) const EXPAND_SIZE: usize = 392;
type ExpandStorage = core::mem::MaybeUninit<[u64; EXPAND_SIZE / 8]>;

/// The completion cursor of `get_function_name()`.
#[unsafe(no_mangle)]
pub static mut reovim_remaining_name_index: i32 = -1;
/// `offsetof(expand_T, xp_context / xp_numfiles / xp_files)`.
#[unsafe(no_mangle)]
pub static reovim_remaining_expand_fields: [usize; 3] = [8, 80, 104];
/// `WILD_SILENT|WILD_USE_NL|WILD_LIST_NOTFOUND, WILD_KEEP_ALL, WILD_ICASE, 0, EXPAND_FILES,
/// WILD_ALL, WILD_ALL_KEEP`.
#[unsafe(no_mangle)]
pub static reovim_remaining_expand_constants: [i32; 7] = [69, 32, 256, 0, 2, 6, 8];

// SAFETY: the hosts only name immutable tables, C globals and C services.
unsafe impl Sync for Host {}
unsafe impl Sync for SearchFlagHost {}

#[unsafe(no_mangle)]
pub static reovim_remaining_builtin_host: Host = Host {
    evaluator: &raw const reovim_evaluator_host,
    user: &raw const reovim_user_function_host,
    definitions: funcs_retired::BUILTIN_FUNCTIONS,
    name_index: &raw mut reovim_remaining_name_index,
    io: &raw mut IObuff,
    tag_next: get_tagfname,
    tag_free: tagname_free,
    // MAXPATHL
    path_capacity: 4096,
    menu_modes: get_menu_cmd_modes,
    menu_get,
    // MENU_ALL_MODES
    menu_all: 127,
    emsg_off: &raw mut emsg_off,
    verbose: &raw const p_verbose,
    wild_ignore_case: &raw const p_wic,
    // BACKSLASH_IN_FILENAME: &p_csl, empty_string_option
    #[cfg(windows)]
    completeslash: &raw mut p_csl,
    #[cfg(windows)]
    empty_option: &raw mut empty_string_option,
    #[cfg(not(windows))]
    completeslash: ptr::null_mut(),
    #[cfg(not(windows))]
    empty_option: ptr::null_mut(),
    expand_init: ExpandInit,
    expand_one: ExpandOne,
    expand_cleanup: ExpandCleanup,
    expand_fields: (&raw const reovim_remaining_expand_fields).cast(),
    expand_constants: (&raw const reovim_remaining_expand_constants).cast(),
    eval_vars,
    expand_filename,
    // CMD_USER, EX_NOSPC
    user_command: -1,
    nospace: 16,
};

#[unsafe(no_mangle)]
pub static reovim_search_flag_host: SearchFlagHost = SearchFlagHost {
    values: &raw const reovim_value_host,
    wrapscan: &raw mut p_ws,
    // SP_START, SP_END, SP_RETCOUNT, SP_NOMOVE, SP_SUBPAT, SP_REPEAT, SP_SETPCMARK, SP_COLUMN
    masks: [0x10, 0x40, 0x04, 0x01, 0x20, 0x02, 0x08, 0x80],
    invalid: rpc_builtins::rpc_builtins_funcs_retired::reovim_rpc_invalid,
};

/// # Safety
/// As the C function: `xp` is the live completion context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_function_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { super::reovim_remaining_function_name(xp, idx, &reovim_remaining_builtin_host) }
}

/// `"expand({expr} [, {nosuf} [, {list}]])"` function.
///
/// # Safety
/// As every builtin.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_expand(args: *mut Value, ret: *mut Value, _: funcs_retired::Data) {
    let mut context = ExpandStorage::uninit();
    unsafe {
        super::reovim_remaining_expand(
            args,
            ret,
            context.as_mut_ptr().cast(),
            &reovim_remaining_builtin_host,
        )
    }
}

/// `"tagfiles()"` function.
///
/// # Safety
/// As every builtin.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_tagfiles(_: *mut Value, ret: *mut Value, _: funcs_retired::Data) {
    unsafe { super::reovim_remaining_tagfiles(ret, &reovim_remaining_builtin_host) }
}

funcs_retired::builtin_wrappers!(@last &raw const reovim_remaining_builtin_host;
    f_expandcmd => super::reovim_remaining_expandcmd,
    f_menu_get => super::reovim_remaining_menu,
);
