//! Retired `help.c` (REOVIM_RUST_CORE): its eleven C entry points, the
//! `reovim_help_host` table (still named by the C tables of ex_cmds.c and quickfix.c), the
//! `reovim_help_offsets` / `reovim_help_ids` arrays and the `static` callbacks the table
//! named now live here. Every scalar host field is the value of the original C initializer
//! and every pointer names the same object or function (checked by
//! `tests/misc2_retired_help_verify.py`).
#![allow(unused_imports, non_upper_case_globals, non_snake_case)]
use super::{
    reovim_ex_help, reovim_ex_helpclose, reovim_ex_helptags, reovim_help_cleanup,
    reovim_help_find_tags, reovim_help_heuristic, reovim_help_language,
    reovim_help_local_additions, reovim_help_prepare_buffer,
};
use crate::command::{ranges::Exarg, services::reovim_do_cmdline_cmd};
use crate::decoration::{ApiArray, ApiError, ApiObject, ApiString};
use crate::garray::string_len;
use core::{
    ffi::{CStr, c_void},
    mem::{align_of, size_of},
    ptr,
};

// C functions and globals still needed by `reovim_help_host` or direct retired helpers.
use crate::completion::retired::ExpandInit;
use crate::completion::retired::ExpandOne;
pub(crate) use crate::fileio::stdio::vim_fgets;
pub(crate) use crate::filesystem::descriptors::reovim_os_fopen as os_fopen;
pub(crate) use crate::paths::retired::entry_add_pathsep as add_pathsep;
pub(crate) use crate::paths::retired::entry_free_wild as FreeWild;
pub(crate) use crate::paths::retired::entry_gen_expand_wildcards as gen_expand_wildcards;
pub(super) use crate::paths::retired::entry_path_full_compare as path_full_compare;
use crate::upcalls::nlua_exec;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck;

pub(crate) use crate::ffi::libc_ext::fclose;
pub(super) use crate::upcalls_features::reovim_upcall_feat_tag_do_tag as do_tag;
pub(super) use crate::upcalls_features::reovim_upcall_feat_tag_find_tags as find_tags;
pub(crate) use crate::value::window::retired::win_split;

#[inline]
pub(super) fn do_in_path(
    path: *mut u8,
    prefix: *const u8,
    name: *const u8,
    flags: i32,
    callback: unsafe extern "C-unwind" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool,
    cookie: *mut c_void,
) -> i32 {
    // SAFETY: Neovim's `do_in_path` C ABI callback accepts `extern "C-unwind"` function pointers.
    let callback: unsafe extern "C" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool =
        unsafe { core::mem::transmute(callback) };
    // SAFETY: Caller passes valid path/prefix/name pointers on the editor main thread.
    unsafe {
        crate::runtime::retired::c_do_in_path(
            path.cast_const(),
            prefix,
            name.cast_mut(),
            flags,
            callback,
            cookie,
        )
    }
}

/// `kOptValTypeString` (option_defs.h).
const OPT_VAL_STRING: i32 = 2;
/// `kRetObject` and `kRetNilBool` (lua/executor.h).
const RET_OBJECT: i32 = 0;
const RET_NIL_BOOL: i32 = 1;
/// `offsetof(expand_T, xp_context)` and `sizeof(expand_T)`; the expand-directory callback
/// keeps one `expand_T` on the stack.
const XP_CONTEXT: usize = 8;
const EXPAND_SIZE: usize = 392;

/// `expand_T` (392 bytes, pointer aligned).
#[repr(C, align(8))]
struct Expand([u8; EXPAND_SIZE]);
const _: () = assert!(size_of::<Expand>() == EXPAND_SIZE);

// File-scope data of the retired file.

/// `static const size_t reovim_help_offsets[]`: `win_T` / `buf_T` offsets of `w_buffer`,
/// `w_config.hide`, `w_config.focusable`, `b_nwindows`, `w_width`, `w_height`,
/// `w_alt_fnum`, `0`, `b_help`, `b_p_isk`, `b_p_ts`, `w_p_list`, `b_p_ma`, `b_p_bin`,
/// `w_p_nu`, `w_p_rnu`, `w_p_scb`, `w_p_crb`, `w_p_arab`, `w_p_rl`, `w_p_fen`, `w_p_diff`,
/// `w_p_spell`.
pub(super) static reovim_help_offsets: [usize; 23] = [
    8, 10894, 10473, 136, 444, 420, 768, 0, 11170, 10448, 10696, 948, 10584, 10136, 952, 956, 1096,
    1136, 808, 1008, 856, 824, 1036,
];
/// `static const int reovim_help_ids[]`: `TAG_HELP|TAG_REGEXP|TAG_NAMES|TAG_VERBOSE|
/// TAG_NO_TAGFUNC`, `TAG_KEEP_LANG`, `TAG_MANY`, `kOptBuftype`, `kOptIskeyword`,
/// `kOptFoldmethod`, `OPT_LOCAL`, `WSP_HELP`, `WSP_BOT`, `WSP_TOP`, `ECMD_LASTL`,
/// `ECMD_HIDE|ECMD_SET_HELP`, `CMOD_KEEPALT`, `DT_HELP`, `EW_FILE|EW_SILENT`, `kEqualFiles`,
/// `DIP_ALL|DIP_DIR`, `EXPAND_DIRECTORIES`, `WILD_LIST_NOTFOUND|WILD_SILENT`,
/// `WILD_EXPAND_FREE`.
pub(super) static reovim_help_ids: [i32; 20] = [
    295, 128, 300, 29, 154, 109, 2, 32, 16, 8, 0, 3, 256, 8, 34, 1, 3, 3, 65, 2,
];

fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

fn borrowed_cstr(text: &CStr) -> ApiString {
    ApiString {
        data: text.as_ptr().cast_mut().cast(),
        size: text.to_bytes().len(),
    }
}

// `static` C callbacks of the retired file, ported one to one. `reovim_help_case_compare`
// only called `STRICMP` (`strcasecmp`), so the table names `strcasecmp`.

/// `reovim_help_lua`: run `vim._core.help.resolve_tag()` (kind 0) or `.local_additions()`.
/// `escape_subject` is native (`native.rs`).
pub(super) fn help_lua(kind: i32, error: *mut ApiError) -> ApiObject {
    let empty = ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    };
    // SAFETY: Static Lua chunk string and live `ApiError` pointer on the editor main thread.
    unsafe {
        if kind == 0 {
            return nlua_exec(
                borrowed_cstr(c"return require'vim._core.help'.resolve_tag()"),
                ptr::null(),
                empty,
                RET_OBJECT,
                ptr::null_mut(),
                error,
            );
        }
        nlua_exec(
            borrowed_cstr(c"return require'vim._core.help'.local_additions()"),
            ptr::null(),
            empty,
            RET_NIL_BOOL,
            ptr::null_mut(),
            error,
        )
    }
}

/// `reovim_help_set_option`: `set_option_direct(index, CSTR_AS_OPTVAL(value), flags, sid)`.
pub(crate) extern "C-unwind" fn reovim_help_native_set_option(
    index: i32,
    value: *const u8,
    flags: i32,
    sid: i32,
) {
    // SAFETY: `value` is a NUL-terminated string and we are on the editor thread.
    unsafe {
        let val = crate::options::OptionValue {
            kind: OPT_VAL_STRING,
            data: reovim_base::options_consts::OptionData {
                string: reovim_base::options_consts::OptionString {
                    data: value.cast_mut(),
                    size: string_len(value),
                },
            },
        };
        crate::options::option_retired::c_set_option_direct(index, val, flags, sid);
    }
}

/// `reovim_help_expand_directory`: expand `arg` with a fresh `expand_T` of `context`.
pub(super) fn help_expand_directory(arg: *mut u8, context: i32, flags: i32, mode: i32) -> *mut u8 {
    let mut xp = Expand([0; EXPAND_SIZE]);
    // SAFETY: `xp` provides aligned `expand_T` scratch storage on the editor main thread.
    unsafe {
        let xp = (&raw mut xp).cast::<c_void>();
        ExpandInit(xp);
        *xp.cast::<u8>().add(XP_CONTEXT).cast::<i32>() = context;
        ExpandOne(xp, arg, ptr::null_mut(), flags, mode)
    }
}

// C entry points of the retired file.

pub use super::{
    reovim_ex_help as ex_help, reovim_ex_helpclose as ex_helpclose,
    reovim_ex_helptags as ex_helptags, reovim_help_cleanup as cleanup_help_tags,
    reovim_help_find_tags as find_help_tags, reovim_help_local_additions as get_local_additions,
    reovim_help_prepare_buffer as prepare_help_buffer,
};

/// `void ex_exusage(exarg_T *eap)`
///
/// # Safety
/// Runs on the editor thread.
pub unsafe extern "C-unwind" fn ex_exusage(_eap: *mut Exarg) {
    // SAFETY: Runs on the editor thread with a static NUL-terminated command string.
    unsafe {
        reovim_do_cmdline_cmd(s(c"help ex-cmd-index"));
    }
}
/// `void ex_viusage(exarg_T *eap)`
///
/// # Safety
/// Runs on the editor thread.
pub unsafe extern "C-unwind" fn ex_viusage(_eap: *mut Exarg) {
    // SAFETY: Runs on the editor thread with a static NUL-terminated command string.
    unsafe {
        reovim_do_cmdline_cmd(s(c"help normal-index"));
    }
}
