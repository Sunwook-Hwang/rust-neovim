//! Retired `ex_session.c` (REOVIM_RUST_CORE): its C entry points,
//! `did_lcd` state, and offset/command/default arrays now live here.
#![allow(unused_imports, non_upper_case_globals, non_snake_case)]

use super::{path::reovim_ex_loadview, write::reovim_ex_mkrc};
use core::ffi::c_void;
use reovim_base::SyncCell;

pub(super) use crate::arglist::retired::alist_name;
pub(super) use crate::autocmd::apply_autocmds;
pub(super) use crate::command::ex_docmd_retired::{open_exfile, vim_mkdir_emsg};
pub(super) use crate::environment::home::home_replace_save_c;
pub(super) use crate::ffi::libc_ext::fclose;
pub(super) use crate::fileio::retired::c_shorten_fnames as shorten_fnames;
pub(super) use crate::filesystem::executable::os_chdir;
pub(super) use crate::filesystem::operations::reovim_os_dirname as os_dirname;
pub(super) use crate::filesystem::reovim_os_isdir as os_isdir;
pub(super) use crate::fold::retired::entry_put_folds as put_folds;
pub(super) use crate::message::emsg;
pub(super) use crate::paths::file_search::vim_chdirfile;
pub(super) use crate::paths::native::add_pathsep;
pub(super) use crate::paths::retired::entry_vim_full_name as vim_FullName;
pub(super) use crate::profile_retired::hash_removed;
pub(super) use crate::runtime::commands::do_source;
pub(super) use crate::storage::buffer_retired::buflist_findnr;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_map_makemap as makemap;
pub(super) use crate::value::expression::evaluator::vars::get_globvar_dict;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_set_vim_var_string as set_vim_var_string;
pub(super) use crate::value::mbyte::retired::utfc_ptr2len;
pub(super) use crate::value::window::retired::tabpage_index;

/// `DOSO_NONE`
pub(super) const DOSO_NONE: i32 = 0;
/// `kCdCauseOther`
pub(super) const CD_CAUSE_OTHER: i32 = -1;
/// `VV_THIS_SESSION`
pub(super) const VV_THIS_SESSION: i32 = 7;
/// `EVENT_SESSIONWRITEPOST`
pub(super) const EVENT_SESSIONWRITEPOST: i32 = 99;
/// `offsetof(exarg_T, arg)`
pub(super) const EXARG_ARG_OFFSET: usize = 0;

/// Whether `:lcd` or `:tcd` was produced for a session (`static int did_lcd`).
pub(super) static did_lcd: SyncCell<i32> = SyncCell::new(0);

#[repr(transparent)]
pub(super) struct ConstPtr(pub(super) *const u8);
// SAFETY: pointers refer to immutable process-lifetime C string literals.
unsafe impl Sync for ConstPtr {}

pub(super) static reovim_session_path_offsets: [usize; 2] = [168, 160];

pub(super) static reovim_view_offsets: [usize; 19] = [
    776, 0, 224, 792, 784, 788, 10296, 10300, 9016, 0, 160, 768, 10172, 500, 136, 364, 140, 1108,
    384,
];

pub(super) static reovim_opens_offsets: [usize; 8] = [120, 136, 288, 304, 8, 8, 40, 16];

pub(super) static reovim_write_offsets: [usize; 3] = [64, 0, 76];

/// `CMD_mkview`, `CMD_mksession`, `CMD_mkvimrc`.
pub(super) static reovim_write_commands: [i32; 3] = [286, 283, 285];

/// `VIMRC_FILE`, `SESSION_FILE`, `EXRC_FILE`.
pub(super) static reovim_write_defaults: [ConstPtr; 3] = [
    ConstPtr(c".nvimrc".as_ptr().cast()),
    ConstPtr(c"Session.vim".as_ptr().cast()),
    ConstPtr(c".exrc".as_ptr().cast()),
];

#[inline]
pub(crate) const fn ssop_flags_ptr() -> *const u32 {
    crate::startup::globals_retired::ssop_flags
        .get()
        .cast_const()
        .cast::<u32>()
}

#[inline]
pub(crate) const fn topframe_ptr() -> *const *const c_void {
    crate::startup::globals_retired::topframe
        .get()
        .cast_const()
        .cast::<*const c_void>()
}

#[inline]
pub(crate) const fn rows_ptr() -> *const i32 {
    crate::startup::globals_retired::Rows
        .get()
        .cast_const()
        .cast::<i32>()
}

#[inline]
pub(crate) const fn columns_ptr() -> *const i32 {
    crate::startup::globals_retired::Columns
        .get()
        .cast_const()
        .cast::<i32>()
}

// C entry points of the retired `ex_session.c`.

/// `void ex_loadview(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument with a NUL-terminated `arg`.
#[unsafe(export_name = "ex_loadview")]
pub unsafe extern "C-unwind" fn c_ex_loadview(eap: *mut c_void) {
    // SAFETY: Caller provides a valid `exarg_T` whose `arg` field is NUL-terminated.
    unsafe {
        let arg = eap
            .cast::<u8>()
            .add(EXARG_ARG_OFFSET)
            .cast::<*const u8>()
            .read();
        reovim_ex_loadview(*arg);
    }
}

/// `void ex_mkrc(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_mkrc")]
pub unsafe extern "C-unwind" fn c_ex_mkrc(eap: *mut c_void) {
    // SAFETY: Caller provides a live `exarg_T` obeying `reovim_ex_mkrc`'s contract.
    unsafe { reovim_ex_mkrc(eap) }
}
