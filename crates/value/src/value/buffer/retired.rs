//! Retired `eval/buffer.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its 25
//! entry points, `reovim_buffer_host` and the static C callbacks the table named live
//! here. Every scalar host field is the value of the original C initializer on the build
//! target (checked by `tests/evalrpc_retired_deprecated_buffer_verify.py`).
#![allow(non_upper_case_globals)]
use super::ChangeContext;
use crate::value::abi_types::EvalFuncData as Data;
use crate::value::{List, Value};
use core::{ffi::c_void, mem::MaybeUninit, ptr};

pub(super) use crate::autocmd::block_autocmds;
use crate::autocmd::unblock_autocmds;
use crate::paths::retired::entry_path_with_url as path_with_url;
use crate::upcalls_l2::{
    reovim_upcall_l2_buf_has_signs as buf_has_signs,
    reovim_upcall_l2_get_buffer_signs as get_buffer_signs,
};
pub(super) use crate::upcalls_l2_storage::{
    reovim_upcall_l2s_appended_lines_mark as appended_lines_mark,
    reovim_upcall_l2s_deleted_lines_mark as deleted_lines_mark,
    reovim_upcall_l2s_inserted_bytes as inserted_bytes, reovim_upcall_l2s_u_save as u_save,
    reovim_upcall_l2s_u_savesub as u_savesub, reovim_upcall_l2s_undo_sync as u_sync,
};
use crate::upcalls_l2_storage::{
    reovim_upcall_l2s_bt_nofilename as bt_nofilename, reovim_upcall_l2s_bt_prompt as bt_prompt,
    reovim_upcall_l2s_buf_ensure_loaded as buf_ensure_loaded,
    reovim_upcall_l2s_buf_is_changed as bufIsChanged, reovim_upcall_l2s_buflist_add as buflist_add,
    reovim_upcall_l2s_buflist_findlnum as buflist_findlnum,
    reovim_upcall_l2s_buflist_findname_exp as buflist_findname_exp,
    reovim_upcall_l2s_buflist_findnr as buflist_findnr,
    reovim_upcall_l2s_buflist_new as buflist_new, reovim_upcall_l2s_bufref_valid as bufref_valid,
    reovim_upcall_l2s_changed_lines as changed_lines,
    reovim_upcall_l2s_ml_delete_current as ml_delete_flags,
    reovim_upcall_l2s_ml_get_buf_len as ml_get_buf_len, reovim_upcall_l2s_set_bufref as set_bufref,
    reovim_upcall_l2s_undo_clear_and_free as u_clearallandblockfree,
};
use crate::upcalls_l4_display::reovim_upcall_l4d_em_splice_cols as extmark_splice_cols;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure as check_secure;
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_e_get_buf_arg as get_buf_arg,
    reovim_upcall_l4e_e_tv_check_str_or_nr as tv_check_str_or_nr,
    reovim_upcall_l4e_e_tv_get_buf as tv_get_buf,
    reovim_upcall_l4e_e_tv_get_buf_from_arg as tv_get_buf_from_arg,
    reovim_upcall_l4e_e_tv_get_lnum as tv_get_lnum,
    reovim_upcall_l4e_e_tv_get_lnum_buf as tv_get_lnum_buf,
};
use crate::value::window::eval_retired::win_has_winnr;

/// `ML_DEL_MESSAGE` (memline.h) and `kExtmarkNoUndo` (extmark_defs.h).
const ML_DEL_MESSAGE: i32 = 1;
const EXTMARK_NO_UNDO: i32 = 2;
/// `changedtick_di.di_tv.vval.v_number`, read by the inline `buf_get_changedtick()`.
const B_CHANGEDTICK: usize = 224;
/// `sizeof(cob_T)`; `ChangeContext` is the stack scratch the C `f_deletebufline` kept.
pub(super) const COB_SIZE: usize = 72;
const _: () = assert!(size_of::<ChangeContext>() >= COB_SIZE && align_of::<ChangeContext>() >= 8);

// Static C callbacks of the retired file, ported.
pub(super) unsafe extern "C" fn native_find_nr(n: i32) -> *mut c_void {
    unsafe { buflist_findnr(n) }
}
pub(super) unsafe extern "C" fn native_find_name(s: *const u8) -> *mut c_void {
    unsafe { buflist_findname_exp(s.cast_mut()) }
}
pub(super) unsafe extern "C" fn native_url(s: *const u8) -> bool {
    unsafe { path_with_url(s) != 0 }
}
pub(super) unsafe extern "C" fn native_nofilename(b: *mut c_void) -> bool {
    unsafe { bt_nofilename(b) }
}
pub(super) unsafe extern "C" fn native_prep(a: *mut c_void, b: *mut c_void) {
    // SAFETY: Caller passes valid autocmd save storage and buffer pointer.
    unsafe { crate::autocmd::context::aucmd_prepbuf(a.cast(), b) }
}
pub(super) unsafe extern "C" fn native_restore(a: *mut c_void) {
    // SAFETY: Caller passes autocmd save storage initialized by `aucmd_prepbuf`.
    unsafe { crate::autocmd::context::aucmd_restbuf(a.cast()) }
}
pub(super) unsafe extern "C" fn native_buf_arg(a: *mut Value) -> *mut c_void {
    unsafe { tv_get_buf_from_arg(a) }
}
pub(super) unsafe extern "C" fn native_get_buf(a: *mut Value, d: bool) -> *mut c_void {
    unsafe { tv_get_buf(a, i32::from(d)) }
}
pub(super) unsafe extern "C" fn native_get_arg(a: *mut Value) -> *mut c_void {
    unsafe { get_buf_arg(a) }
}
pub(super) unsafe extern "C" fn native_check_arg(a: *const Value) -> bool {
    unsafe { tv_check_str_or_nr(a) }
}
pub(super) unsafe extern "C" fn native_new_buf(s: *const u8) -> *mut c_void {
    unsafe { buflist_new(s.cast_mut(), ptr::null_mut(), 1, 0) }
}
pub(super) unsafe extern "C" fn native_ensure_loaded(b: *mut c_void) {
    unsafe {
        buf_ensure_loaded(b);
    }
}
pub(super) unsafe extern "C" fn native_has_winnr(w: *mut c_void, t: *mut c_void) -> bool {
    unsafe { win_has_winnr(w, t) }
}
pub(super) unsafe extern "C" fn native_find_lnum(b: *mut c_void) -> i32 {
    unsafe { buflist_findlnum(b) }
}
pub(super) unsafe extern "C" fn native_changed(b: *mut c_void) -> bool {
    unsafe { bufIsChanged(b) }
}
pub(super) unsafe extern "C" fn native_changedtick(b: *mut c_void) -> i64 {
    unsafe { *b.cast::<u8>().add(B_CHANGEDTICK).cast::<i64>() }
}
pub(super) unsafe extern "C" fn native_has_signs(b: *mut c_void) -> bool {
    unsafe { buf_has_signs(b) }
}
pub(super) unsafe extern "C" fn native_signs(b: *mut c_void) -> *mut List {
    unsafe { get_buffer_signs(b) }
}
pub(super) unsafe extern "C" fn native_line(b: *mut c_void, n: i32) -> *const u8 {
    // SAFETY: Caller passes a valid buffer pointer and 1-based line number.
    unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_ml_get_buf(b, n).cast_const() }
}
pub(super) unsafe extern "C" fn native_line_len(b: *mut c_void, n: i32) -> i32 {
    unsafe { ml_get_buf_len(b, n) }
}
pub(super) unsafe extern "C" fn native_lnum_buf(a: *mut Value, b: *mut c_void) -> i32 {
    unsafe { tv_get_lnum_buf(a, b) }
}
pub(super) unsafe extern "C" fn native_lnum(a: *mut Value) -> i32 {
    unsafe { tv_get_lnum(a) }
}
pub(super) unsafe extern "C" fn native_unblock() {
    unsafe { unblock_autocmds() }
}
pub(super) unsafe extern "C" fn native_ref_valid(r: *mut c_void) -> bool {
    unsafe { bufref_valid(r.cast()) }
}
pub(super) unsafe extern "C" fn native_delete_line(n: i32) {
    unsafe {
        ml_delete_flags(n, ML_DEL_MESSAGE);
    }
}
pub(super) unsafe extern "C" fn native_replace(line: i32, text: *const u8, copy: bool) -> i32 {
    // SAFETY: Caller passes a valid line number and NUL-terminated replacement text.
    unsafe {
        crate::upcalls_l2_storage::reovim_upcall_l2s_ml_replace_current(line, text.cast_mut(), copy)
    }
}
pub(super) unsafe extern "C" fn native_append(
    line: i32,
    text: *const u8,
    length: i32,
    file: bool,
) -> i32 {
    // SAFETY: Caller passes a valid line number and NUL-terminated text buffer.
    unsafe {
        crate::upcalls_l2_storage::reovim_upcall_l2s_ml_append_current(
            line,
            text.cast_mut(),
            length,
            i32::from(file),
        )
    }
}
pub(super) unsafe extern "C" fn native_add(name: *const u8, flags: i32) -> i32 {
    unsafe { buflist_add(name.cast_mut(), flags) }
}
pub(super) unsafe extern "C" fn native_prompt(buffer: *mut c_void) -> bool {
    unsafe { bt_prompt(buffer) }
}
pub(super) unsafe extern "C" fn native_set_ref(r: *mut c_void, buffer: *mut c_void) {
    unsafe { set_bufref(r.cast(), buffer) }
}
pub(super) unsafe extern "C" fn native_prompt_string(buffer: *mut c_void) -> *const u8 {
    // SAFETY: Caller passes a valid prompt buffer pointer.
    unsafe {
        crate::upcalls_l5_input::reovim_upcall_l5i_edit_buf_prompt_text(buffer.cast_const())
            .cast_const()
    }
}
pub(super) unsafe extern "C" fn native_replace_buf(
    buffer: *mut c_void,
    line: i32,
    text: *const u8,
    copy: bool,
    noalloc: bool,
) -> i32 {
    // SAFETY: Caller passes a valid buffer pointer, line number, and NUL-terminated text.
    unsafe {
        crate::upcalls_l2_storage::reovim_upcall_l2s_ml_replace_buf(
            buffer,
            line,
            text.cast_mut(),
            copy,
            noalloc,
        )
    }
}
pub(super) unsafe extern "C" fn native_splice(
    buffer: *mut c_void,
    row: i32,
    col: i32,
    old: i32,
    new: i32,
) {
    unsafe { extmark_splice_cols(buffer, row, col, old, new, EXTMARK_NO_UNDO) }
}
pub(super) unsafe extern "C" fn native_changed_lines(
    buffer: *mut c_void,
    line: i32,
    col: i32,
    end: i32,
    extra: i32,
    deleted: bool,
) {
    unsafe { changed_lines(buffer, line, col, end, extra, deleted) }
}
pub(super) unsafe extern "C" fn native_clear_undo(buffer: *mut c_void) {
    unsafe { u_clearallandblockfree(buffer) }
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for the retirement test.
pub static reovim_buffer_native_callbacks: [NativeCallback; 35] = [
    NativeCallback(native_find_nr as *const ()),
    NativeCallback(native_find_name as *const ()),
    NativeCallback(native_url as *const ()),
    NativeCallback(native_nofilename as *const ()),
    NativeCallback(native_prep as *const ()),
    NativeCallback(native_restore as *const ()),
    NativeCallback(native_buf_arg as *const ()),
    NativeCallback(native_get_buf as *const ()),
    NativeCallback(native_get_arg as *const ()),
    NativeCallback(native_check_arg as *const ()),
    NativeCallback(native_new_buf as *const ()),
    NativeCallback(native_ensure_loaded as *const ()),
    NativeCallback(native_has_winnr as *const ()),
    NativeCallback(native_find_lnum as *const ()),
    NativeCallback(native_changed as *const ()),
    NativeCallback(native_changedtick as *const ()),
    NativeCallback(native_has_signs as *const ()),
    NativeCallback(native_signs as *const ()),
    NativeCallback(native_line as *const ()),
    NativeCallback(native_line_len as *const ()),
    NativeCallback(native_lnum_buf as *const ()),
    NativeCallback(native_lnum as *const ()),
    NativeCallback(native_unblock as *const ()),
    NativeCallback(native_ref_valid as *const ()),
    NativeCallback(native_delete_line as *const ()),
    NativeCallback(native_replace as *const ()),
    NativeCallback(native_append as *const ()),
    NativeCallback(native_add as *const ()),
    NativeCallback(native_prompt as *const ()),
    NativeCallback(native_set_ref as *const ()),
    NativeCallback(native_prompt_string as *const ()),
    NativeCallback(native_replace_buf as *const ()),
    NativeCallback(native_splice as *const ()),
    NativeCallback(native_changed_lines as *const ()),
    NativeCallback(native_clear_undo as *const ()),
];

// C entry points of the retired file.
macro_rules! builtin {
    ($c:literal, $name:ident, $kernel:ident) => {
        /// # Safety
        /// Retains the C builtin of the retired `eval/buffer.c`; same contract.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name(args: *mut Value, ret: *mut Value, data: *mut c_void) {
            // SAFETY: Caller passes valid builtin `argvars`, `rettv`, and `data` on the main thread.
            unsafe { super::$kernel(args, ret, data) }
        }
    };
    (eval $c:literal, $name:ident, $kernel:ident) => {
        /// # Safety
        /// Retains the C builtin of the retired `eval/buffer.c`; same contract.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name(args: *mut Value, ret: *mut Value, _data: *mut c_void) {
            // SAFETY: Caller passes valid `UNKNOWN`-terminated `argvars` and writable `rettv` on the main thread.
            let (eval_args, mut ret_val) = unsafe {
                (
                    super::EvalArgs::from_raw(args),
                    super::ValueMut::from_raw(ret),
                )
            };
            super::$kernel(eval_args, &mut ret_val);
        }
    };
}
builtin!(eval "f_append", entry_f_append, f_append);
builtin!(eval "f_appendbufline", entry_f_appendbufline, f_appendbufline);
builtin!(
    "f_prompt_appendbuf",
    entry_f_prompt_appendbuf,
    f_prompt_appendbuf
);
builtin!("f_bufadd", entry_f_bufadd, f_bufadd);
builtin!(eval "f_bufexists", entry_f_bufexists, f_bufexists);
builtin!(eval "f_buflisted", entry_f_buflisted, f_buflisted);
builtin!(eval "f_bufload", entry_f_bufload, f_bufload);
builtin!(eval "f_bufloaded", entry_f_bufloaded, f_bufloaded);
builtin!(eval "f_bufname", entry_f_bufname, f_bufname);
builtin!(eval "f_bufnr", entry_f_bufnr, f_bufnr);
builtin!(eval "f_bufwinid", entry_f_bufwinid, f_bufwinid);
builtin!(eval "f_bufwinnr", entry_f_bufwinnr, f_bufwinnr);
builtin!(eval "f_getbufinfo", entry_f_getbufinfo, f_getbufinfo);
builtin!(eval "f_getbufline", entry_f_getbufline, f_getbufline);
builtin!(eval "f_getbufoneline", entry_f_getbufoneline, f_getbufoneline);
builtin!(eval "f_getline", entry_f_getline, f_getline);
builtin!(eval "f_setbufline", entry_f_setbufline, f_setbufline);
builtin!(eval "f_setline", entry_f_setline, f_setline);
builtin!(
    eval "f_prompt_setcallback",
    entry_f_prompt_setcallback,
    f_prompt_setcallback
);
builtin!(
    eval "f_prompt_setinterrupt",
    entry_f_prompt_setinterrupt,
    f_prompt_setinterrupt
);
builtin!(
    "f_prompt_setprompt",
    entry_f_prompt_setprompt,
    f_prompt_setprompt
);

/// # Safety
/// Retains `f_deletebufline()`, which kept a `cob_T` on its stack for the Rust kernel.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_deletebufline(args: *mut Value, ret: *mut Value, data: Data) {
    let mut context = MaybeUninit::<ChangeContext>::uninit();
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { super::f_deletebufline(args, ret, data.null.cast_mut(), context.as_mut_ptr().cast()) }
}
/// # Safety
/// Retains `find_buffer()`; same contract as the C function.
pub unsafe extern "C" fn entry_find_buffer(avar: *mut Value) -> *mut c_void {
    // SAFETY: `avar` follows the `find_buffer` argument contract.
    unsafe { super::find_buffer(avar) }
}
