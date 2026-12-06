//! Retired `quickfix.c` (REOVIM_RUST_CORE): its 40 C entry points, file-scope state,
//! and static C callback shims.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{Delete, Stack, command, parser::Format};
pub(super) use crate::fileio::retired::c_shorten_buf_fname as shorten_buf_fname;
pub(super) use crate::filesystem::descriptors::os_open_stdin_fd;
pub(super) use crate::message::reovim_internal_error as internal_error;
pub(super) use crate::storage::undo::retired::entry_u_clearallandblockfree as u_clearallandblockfree;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_alist_exp as get_arglist_exp;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_v_internal_str as set_internal_string_var;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure as check_secure;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_coladvance as coladvance;
use crate::upcalls_l5_edit::reovim_upcall_l5e_op_get_region_bytecount as operators_get_region_bytecount;
pub(super) use crate::upcalls_l6_screen::{
    reovim_upcall_l6s_redraw_buf_later as redraw_buf_later,
    reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later,
};
pub(super) use crate::value::typval_retired::entry_tv_get_string_chk as tv_get_string_chk;
pub(super) use crate::value::window::retired::check_lnums;
use crate::{
    filesystem::reovim_os_fileinfo_link,
    garray::GArray,
    startup::globals_retired,
    storage::buffer,
    upcalls_l4_display::reovim_upcall_l4d_em_splice as extmark_splice,
    value::abi_types::Exarg,
    value::{
        Callback, Value, abi_types::EvalFuncData,
        typval_retired::reovim_dictionary_number_buffer as dict_num_buf,
    },
};
use core::{
    ffi::c_void,
    mem::{MaybeUninit, size_of},
    ptr,
};
use reovim_base::SyncCell;

#[inline]
pub(super) unsafe fn get_region_bytecount(
    buf: *mut c_void,
    start_row: i32,
    end_row: i32,
    start_col: i32,
    end_col: i32,
) -> isize {
    // SAFETY: Caller passes a valid buffer pointer and region coordinates.
    unsafe { operators_get_region_bytecount(buf, start_row, end_row, start_col, end_col) as isize }
}

macro_rules! global_ptr {
    ($fn_name:ident, $sym:ident, $ty:ty) => {
        #[inline]
        pub(super) fn $fn_name() -> *mut $ty {
            (&raw mut globals_retired::$sym).cast()
        }
    };

    (cell $fn_name:ident, $sym:ident, $ty:ty) => {
        #[inline]
        pub(super) fn $fn_name() -> *mut $ty {
            globals_retired::$sym.get().cast()
        }
    };
}
global_ptr!(cell iobuff_ptr, IObuff, u8);
global_ptr!(cell key_typed_ptr, KeyTyped, bool);
global_ptr!(cell got_int_ptr, got_int, bool);
global_ptr!(textlock_ptr, textlock, i32);
global_ptr!(cell p_efm_ptr, p_efm, *mut u8);
global_ptr!(cell p_qftf_ptr, p_qftf, *mut u8);
global_ptr!(cell p_swb_ptr, p_swb, *mut u8);
global_ptr!(cell swb_flags_ptr, swb_flags, u32);
global_ptr!(cell p_hh_ptr, p_hh, i64);
global_ptr!(cell fdo_flags_ptr, fdo_flags, u32);
global_ptr!(cell must_redraw_ptr, must_redraw, i32);
global_ptr!(cell p_ef_ptr, p_ef, *mut u8);
global_ptr!(cell p_menc_ptr, p_menc, *mut u8);
global_ptr!(cell p_shq_ptr, p_shq, *mut u8);
global_ptr!(cell p_sp_ptr, p_sp, *mut u8);
global_ptr!(cell p_mef_ptr, p_mef, *mut u8);
global_ptr!(cell p_gp_ptr, p_gp, *mut u8);
global_ptr!(cell p_gefm_ptr, p_gefm, *mut u8);
global_ptr!(cell p_cpo_ptr, p_cpo, *mut u8);
global_ptr!(cell p_mls_ptr, p_mls, i64);
global_ptr!(cell p_ic_ptr, p_ic, i32);

#[inline]
pub(super) fn dict_number_buffer_ptr() -> *mut u8 {
    (&raw mut dict_num_buf).cast()
}

#[cfg(target_os = "linux")]
use crate::ffi::libc_ext::__errno_location;
#[cfg(target_os = "macos")]
use crate::ffi::libc_ext::__error;
#[cfg(windows)]
use crate::ffi::libc_ext::_errno;
pub(super) use crate::ffi::libc_ext::{fclose, fdopen, ferror, fgets};

pub(super) unsafe fn eval_expr(arg: *mut u8, eap: *mut Exarg) -> *mut Value {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_expr(arg.cast(), eap.cast()).cast() }
}

pub const IOSIZE: usize = 1025;
const OPT_VAL_STRING: i32 = 2;
pub(super) const OPT_LOCAL: i32 = 2;
use crate::options::ids::K_OPT_FILETYPE;
const EVENT_BUFREADPOST: i32 = 13;
const EVENT_BUFWINENTER: i32 = 16;
const K_EXTMARK_NO_UNDO: i32 = 2;
const _: () = assert!(size_of::<crate::options::OptionValue>() == 24);

// File-scope state owned by the retired `quickfix.c`.
pub(super) static ql_info_actual: SyncCell<MaybeUninit<Stack>> =
    SyncCell::new(MaybeUninit::zeroed());
pub(super) static ql_info: SyncCell<*mut Stack> = SyncCell::new(ptr::null_mut());
pub(super) static last_qf_id: SyncCell<u32> = SyncCell::new(0);
pub(super) static quickfix_busy: SyncCell<i32> = SyncCell::new(0);
pub(super) static qf_delq_head: SyncCell<*mut Delete> = SyncCell::new(ptr::null_mut());
pub(super) static fmt_start: SyncCell<*mut Format> = SyncCell::new(ptr::null_mut());
pub(super) static qf_last_bufname: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
pub(super) static qf_last_bufref: SyncCell<MaybeUninit<buffer::Reference>> =
    SyncCell::new(MaybeUninit::zeroed());
pub(super) static reovim_qf_format_cache: SyncCell<*mut Format> = SyncCell::new(ptr::null_mut());
pub(super) static reovim_qf_last_format: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
pub(super) static reovim_qf_buffer_error_seen: SyncCell<bool> = SyncCell::new(false);
pub(super) static qftf_cb: SyncCell<MaybeUninit<Callback>> = SyncCell::new(MaybeUninit::zeroed());
pub(super) static qfga: SyncCell<MaybeUninit<GArray>> = SyncCell::new(MaybeUninit::zeroed());
pub(super) static reovim_qf_render_initialized: SyncCell<bool> = SyncCell::new(false);
pub(super) static reovim_qf_render_recursive: SyncCell<bool> = SyncCell::new(false);
pub(super) static reovim_qf_render_short: SyncCell<[u8; 3]> = SyncCell::new([0; 3]);
pub(super) static reovim_qf_render_number: SyncCell<[u8; 20]> = SyncCell::new([0; 20]);
pub(super) static reovim_qf_command_recursive: SyncCell<i32> = SyncCell::new(0);
pub(super) static reovim_qf_command_title_buffer: SyncCell<[u8; IOSIZE]> =
    SyncCell::new([0; IOSIZE]);
pub(super) static qfFile_hl_id: SyncCell<i32> = SyncCell::new(0);
pub(super) static qfSep_hl_id: SyncCell<i32> = SyncCell::new(0);
pub(super) static qfLine_hl_id: SyncCell<i32> = SyncCell::new(0);
pub(super) static reovim_qf_make_start: SyncCell<i32> = SyncCell::new(-1);
pub(super) static reovim_qf_make_offset: SyncCell<i32> = SyncCell::new(0);

// Static callback shims matching the retired `quickfix.c` helpers.
pub(super) unsafe fn reovim_qf_input_errno() -> *mut i32 {
    #[cfg(target_os = "macos")]
    unsafe {
        __error()
    }
    #[cfg(target_os = "linux")]
    unsafe {
        __errno_location()
    }
    #[cfg(windows)]
    unsafe {
        _errno()
    }
}

pub(super) unsafe fn reovim_qf_buffer_filetype() {
    unsafe {
        crate::options::reovim_set_option_value_give_err(
            K_OPT_FILETYPE,
            crate::options::OptionValue {
                kind: OPT_VAL_STRING,
                data: crate::options::OptionData {
                    string: crate::options::OptionString {
                        data: c"qf".as_ptr().cast::<u8>().cast_mut(),
                        size: 2,
                    },
                },
            },
            OPT_LOCAL,
        )
    }
}

pub(super) unsafe fn reovim_qf_buffer_autocmd(event: i32, b: *mut c_void) {
    unsafe {
        crate::autocmd::apply_autocmds(
            if event != 0 {
                EVENT_BUFWINENTER
            } else {
                EVENT_BUFREADPOST
            },
            c"quickfix".as_ptr().cast(),
            ptr::null(),
            false,
            b,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_qf_buffer_splice(
    b: *mut c_void,
    row: i32,
    col: i32,
    old_row: i32,
    old_col: i32,
    old_bytes: isize,
    new_row: i32,
    new_col: i32,
    new_bytes: isize,
) {
    unsafe {
        extmark_splice(
            b,
            row,
            col,
            old_row,
            old_col,
            old_bytes,
            new_row,
            new_col,
            new_bytes,
            K_EXTMARK_NO_UNDO,
        )
    }
}

pub(super) unsafe fn reovim_qf_make_exists(name: *const u8) -> bool {
    let mut info = MaybeUninit::<crate::filesystem::Stat>::uninit();
    unsafe { reovim_os_fileinfo_link(name, info.as_mut_ptr()) }
}

// Exported C entry points and stateful startup shim of the retired `quickfix.c`.

/// `const char *did_set_quickfixtextfunc(optset_T *args)`
///
/// # Safety
/// `args` obeys the option callback contract.
#[unsafe(export_name = "did_set_quickfixtextfunc")]
pub unsafe extern "C" fn did_set_quickfixtextfunc(args: *mut c_void) -> *const u8 {
    // SAFETY: Caller obeys the Neovim option-set callback contract.
    unsafe { command::reovim_qf_command_option(args) }
}

/// `void f_getloclist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_getloclist")]
pub unsafe extern "C" fn f_getloclist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    // SAFETY: Caller obeys the Vimscript builtin contract.
    unsafe { command::reovim_qf_command_get_location(argvars, rettv) }
}

/// `void f_getqflist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_getqflist")]
pub unsafe extern "C" fn f_getqflist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    // SAFETY: Caller obeys the Vimscript builtin contract.
    unsafe { command::reovim_qf_command_get_quick(argvars, rettv) }
}

/// `void f_setloclist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_setloclist")]
pub unsafe extern "C" fn f_setloclist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    // SAFETY: Caller obeys the Vimscript builtin contract.
    unsafe { command::reovim_qf_command_set_location(argvars, rettv) }
}

/// `void f_setqflist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
///
/// # Safety
/// `argvars` and `rettv` obey the Vimscript builtin contract.
#[unsafe(export_name = "f_setqflist")]
pub unsafe extern "C" fn f_setqflist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    // SAFETY: Caller obeys the Vimscript builtin contract.
    unsafe { command::reovim_qf_command_set_quick(argvars, rettv) }
}

/// `void qf_init_stack(void)`
///
/// # Safety
/// Runs once during editor startup.
pub unsafe extern "C" fn qf_init_stack() {
    // SAFETY: Runs on the editor thread during startup with initialized `p_chi`.
    unsafe {
        super::reovim_qf_init_stack(*globals_retired::p_chi.get().cast_const().cast::<i64>() as i32)
    }
}
