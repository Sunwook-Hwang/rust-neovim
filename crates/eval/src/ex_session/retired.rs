//! Retired `ex_session.c` (REOVIM_RUST_CORE): its C entry points,
//! `did_lcd` state, and offset/command/default arrays now live here.
#![allow(unused_imports, non_upper_case_globals, non_snake_case)]

use super::{path::ex_loadview, write::ex_mkrc};
use core::{
    ffi::c_void,
    sync::atomic::{AtomicBool, Ordering},
};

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
pub(super) use crate::paths::retired::entry_vim_full_name as vim_FullName;
pub(super) use crate::profile_retired::hash_removed;
pub(super) use crate::runtime::commands::do_source;
pub(super) use crate::storage::buffer_retired::buflist_findnr;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_map_makemap as makemap;
pub(super) use crate::value::expression::evaluator::vars::get_globvar_dict;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_set_vim_var_string as set_vim_var_string;
pub(super) use crate::value::window::retired::tabpage_index;

/// `DOSO_NONE`
pub(super) const DOSO_NONE: i32 = 0;
/// `kCdCauseOther`
pub(super) const CD_CAUSE_OTHER: i32 = -1;
/// `VV_THIS_SESSION`
pub(super) const VV_THIS_SESSION: i32 = 7;
/// `EVENT_SESSIONWRITEPOST`
pub(super) const EVENT_SESSIONWRITEPOST: i32 = 99;

/// Whether `:lcd` or `:tcd` was produced for a session (`static int did_lcd`).
static DID_LCD: AtomicBool = AtomicBool::new(false);

#[inline]
pub(super) fn did_lcd() -> bool {
    DID_LCD.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_did_lcd(value: bool) {
    DID_LCD.store(value, Ordering::Relaxed);
}

/// `CMD_mkview`, `CMD_mksession`, `CMD_mkvimrc`.
pub(super) static reovim_write_commands: [i32; 3] = [286, 283, 285];

#[inline]
pub(crate) const fn ssop_flags_ptr() -> *const u32 {
    crate::startup::globals_retired::ssop_flags
        .get()
        .cast_const()
        .cast::<u32>()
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
        let arg = (*eap.cast::<crate::value::abi_types::Exarg>()).arg;
        ex_loadview(*arg);
    }
}

/// `void ex_mkrc(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_mkrc")]
pub unsafe extern "C-unwind" fn c_ex_mkrc(eap: *mut c_void) {
    // SAFETY: Caller provides a live `exarg_T` obeying `ex_mkrc`'s contract.
    unsafe { ex_mkrc(eap) }
}
