//! Retired `eval/buffer.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its 25
//! entry points, `reovim_buffer_host` and the static C callbacks the table named live
//! here. Every scalar host field is the value of the original C initializer on the build
//! target (checked by `tests/evalrpc_retired_deprecated_buffer_verify.py`).
#![allow(non_upper_case_globals)]
use crate::value::abi_types::EvalFuncData as Data;
use crate::value::{List, Value};
use core::{ffi::c_void, ptr};

use crate::autocmd::unblock_autocmds;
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
    reovim_upcall_l2s_buf_ensure_loaded as buf_ensure_loaded,
    reovim_upcall_l2s_buflist_add as buflist_add,
    reovim_upcall_l2s_buflist_findlnum as buflist_findlnum,
    reovim_upcall_l2s_buflist_findname_exp as buflist_findname_exp,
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

/// `ML_DEL_MESSAGE` (memline.h) and `kExtmarkNoUndo` (extmark_defs.h).
const ML_DEL_MESSAGE: i32 = 1;
const EXTMARK_NO_UNDO: i32 = 2;
/// `sizeof(cob_T)`, verified against `CobState` in `super`.
pub(super) const COB_SIZE: usize = 72;

// Static C callbacks of the retired file, ported.
pub(super) fn did_emsg_count() -> i32 {
    // SAFETY: `did_emsg` is a main-thread editor global counter.
    unsafe { *super::did_emsg() }
}
pub(super) fn native_find_nr(n: i32) -> Option<reovim_base::typed_refs::LiveBuffer<'static>> {
    let raw = crate::value::window::reovim_buflist_findnr(n);
    // SAFETY: `reovim_buflist_findnr` returns null or a live `buf_T*` on the editor main thread.
    unsafe { reovim_base::typed_refs::LiveBuffer::from_raw(raw) }
}
pub(super) fn native_find_name(
    s: &core::ffi::CStr,
) -> Option<reovim_base::typed_refs::LiveBuffer<'static>> {
    // SAFETY: `s` is a valid NUL-terminated path C string on the editor main thread.
    unsafe {
        reovim_base::typed_refs::LiveBuffer::from_raw(buflist_findname_exp(
            s.as_ptr().cast_mut().cast(),
        ))
    }
}
pub(super) fn native_url(s: &core::ffi::CStr) -> bool {
    reovim_base::paths::with_url_bytes(s.to_bytes()) != 0
}
/// Pure Safe Rust `'buftype'` predicate for buffers without a filename (`nofile`, `acwrite`, `prompt`, or terminal).
#[inline]
fn buftype_has_no_filename(bt: &[u8], has_terminal: bool) -> bool {
    has_terminal
        || matches!(bt.first(), Some(b'a' | b'p'))
        || (bt.first() == Some(&b'n') && bt.get(2) == Some(&b'f'))
}
pub(super) fn native_nofilename(b: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
    let bt = b.read_cstr_bytes(reovim_base::typed_refs::buf::BUFTYPE);
    let has_terminal = !b.read(reovim_base::typed_refs::buf::TERMINAL).is_null();
    buftype_has_no_filename(bt, has_terminal)
}
pub(super) fn native_prep(a: &mut super::CobAco, b: reovim_base::typed_refs::LiveBuffer<'_>) {
    // SAFETY: `a` is 8-byte-aligned 56-byte autocmd save storage and `b` is a live `buf_T`.
    unsafe { crate::autocmd::context::aucmd_prepbuf((a as *mut super::CobAco).cast(), b.as_ptr()) }
}
pub(super) fn native_restore(a: &mut super::CobAco) {
    // SAFETY: `a` is autocmd save storage previously initialized by `native_prep`.
    unsafe { crate::autocmd::context::aucmd_restbuf((a as *mut super::CobAco).cast()) }
}
pub(super) fn native_buf_arg(
    a: super::ValueRef<'_>,
) -> Option<reovim_base::typed_refs::LiveBuffer<'static>> {
    // SAFETY: `a` is a valid borrowed `Value` on the editor main thread.
    unsafe { reovim_base::typed_refs::LiveBuffer::from_raw(tv_get_buf_from_arg(a.as_ptr())) }
}
pub(super) fn native_get_buf(
    a: super::ValueRef<'_>,
    d: bool,
) -> Option<reovim_base::typed_refs::LiveBuffer<'static>> {
    // SAFETY: `a` is a valid borrowed `Value` on the editor main thread.
    unsafe { reovim_base::typed_refs::LiveBuffer::from_raw(tv_get_buf(a.as_ptr(), i32::from(d))) }
}
pub(super) fn native_get_arg(
    a: super::ValueRef<'_>,
) -> Option<reovim_base::typed_refs::LiveBuffer<'static>> {
    // SAFETY: `a` is a valid borrowed `Value` on the editor main thread.
    unsafe { reovim_base::typed_refs::LiveBuffer::from_raw(get_buf_arg(a.as_ptr())) }
}
pub(super) fn native_check_arg(a: super::ValueRef<'_>) -> bool {
    // SAFETY: `a` is a valid borrowed `Value` on the editor main thread.
    unsafe { tv_check_str_or_nr(a.as_ptr()) }
}
pub(super) fn native_new_buf(
    s: &core::ffi::CStr,
) -> Option<reovim_base::typed_refs::LiveBuffer<'static>> {
    // SAFETY: `s` is a valid NUL-terminated path C string on the editor main thread.
    unsafe {
        reovim_base::typed_refs::LiveBuffer::from_raw(buflist_new(
            s.as_ptr().cast_mut().cast(),
            ptr::null_mut(),
            1,
            0,
        ))
    }
}
pub(super) fn native_ensure_loaded(b: reovim_base::typed_refs::LiveBuffer<'_>) {
    // SAFETY: `b` is a live `buf_T` on the editor main thread.
    unsafe {
        buf_ensure_loaded(b.as_ptr());
    }
}
pub(super) fn native_has_winnr(
    w: reovim_base::typed_refs::LiveWindow<'_>,
    t: reovim_base::typed_refs::LiveTabpage<'_>,
) -> bool {
    crate::value::window::win_has_winnr_live(w, t)
}
pub(super) fn native_find_lnum(b: reovim_base::typed_refs::LiveBuffer<'_>) -> i32 {
    // SAFETY: `b` is a live `buf_T` on the editor main thread.
    unsafe { buflist_findlnum(b.as_ptr()) }
}
pub(super) fn native_changed(b: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
    crate::value::window::host::is_buffer_changed(b)
}
pub(super) fn native_changedtick(b: reovim_base::typed_refs::LiveBuffer<'_>) -> i64 {
    b.changedtick()
}
pub(super) fn native_has_signs(b: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
    // SAFETY: `b` is a live `buf_T` on the editor main thread.
    unsafe { buf_has_signs(b.as_ptr()) }
}
pub(super) fn native_signs(
    b: reovim_base::typed_refs::LiveBuffer<'_>,
) -> Option<super::ListMut<'static>> {
    // SAFETY: `b` is a live `buf_T` on the editor main thread and `get_buffer_signs` returns null or a valid `List`.
    unsafe { super::ListMut::from_raw(get_buffer_signs(b.as_ptr())) }
}
pub(super) fn native_line(b: reovim_base::typed_refs::LiveBuffer<'_>, n: i32) -> *const u8 {
    // SAFETY: `b` is a live `buf_T` and `n` is a 1-based line number on the main thread.
    unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_ml_get_buf(b.as_ptr(), n).cast_const() }
}
pub(super) fn native_line_len(b: reovim_base::typed_refs::LiveBuffer<'_>, n: i32) -> i32 {
    // SAFETY: `b` is a live `buf_T` and `n` is a 1-based line number on the main thread.
    unsafe { ml_get_buf_len(b.as_ptr(), n) }
}
pub(super) fn native_line_bytes<'a>(
    b: reovim_base::typed_refs::LiveBuffer<'a>,
    n: i32,
) -> &'a [u8] {
    let ptr = native_line(b, n);
    let len = native_line_len(b, n).max(0) as usize;
    if ptr.is_null() || len == 0 {
        &[]
    } else {
        // SAFETY: `ptr` points to `len` readable bytes of line `n` in live buffer `b`.
        unsafe { core::slice::from_raw_parts(ptr, len) }
    }
}
pub(super) fn native_lnum_buf(
    a: super::ValueRef<'_>,
    b: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
) -> i32 {
    let b_ptr = b.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveBuffer::as_ptr);
    // SAFETY: `a` is a valid borrowed `Value` and `b_ptr` is null or a live `buf_T` on the main thread.
    unsafe { tv_get_lnum_buf(a.as_ptr(), b_ptr) }
}
pub(super) fn native_lnum(a: super::ValueRef<'_>) -> i32 {
    // SAFETY: `a` is a valid borrowed `Value` on the editor main thread.
    unsafe { tv_get_lnum(a.as_ptr()) }
}
pub(super) extern "C" fn native_unblock() {
    // SAFETY: Unblocks autocmds on the editor main thread.
    unsafe { unblock_autocmds() }
}
pub(super) fn native_ref_valid(r: &mut crate::value::window::BufferRef) -> bool {
    // SAFETY: `r` is a valid `BufferRef` on the editor main thread.
    unsafe { bufref_valid((r as *mut crate::value::window::BufferRef).cast()) }
}
pub(super) extern "C" fn native_delete_line(n: i32) {
    // SAFETY: Deletes 1-based line `n` from `curbuf` on the editor main thread.
    unsafe {
        ml_delete_flags(n, ML_DEL_MESSAGE);
    }
}
pub(super) fn native_replace(line: i32, text: &core::ffi::CStr, copy: bool) -> i32 {
    // SAFETY: `text` is a valid NUL-terminated replacement string on the editor main thread.
    unsafe {
        crate::upcalls_l2_storage::reovim_upcall_l2s_ml_replace_current(
            line,
            text.as_ptr().cast_mut().cast(),
            copy,
        )
    }
}
pub(super) fn native_append(line: i32, text: &core::ffi::CStr, length: i32, file: bool) -> i32 {
    // SAFETY: `text` is a valid NUL-terminated string on the editor main thread.
    unsafe {
        crate::upcalls_l2_storage::reovim_upcall_l2s_ml_append_current(
            line,
            text.as_ptr().cast_mut().cast(),
            length,
            i32::from(file),
        )
    }
}
pub(super) fn native_add(name: Option<&core::ffi::CStr>, flags: i32) -> i32 {
    let ptr = name.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    // SAFETY: `ptr` is null or a valid NUL-terminated buffer name on the editor main thread.
    unsafe { buflist_add(ptr, flags) }
}
pub(super) fn native_prompt(buffer: reovim_base::typed_refs::LiveBuffer<'_>) -> bool {
    crate::storage::buffer::buffer_type_live(buffer, crate::storage::buffer::BufferTypeKind::Prompt)
}
pub(super) fn native_set_ref(
    r: &mut crate::value::window::BufferRef,
    buffer: reovim_base::typed_refs::LiveBuffer<'_>,
) {
    // SAFETY: `r` is a valid `BufferRef` and `buffer` is a live `buf_T` on the editor main thread.
    unsafe {
        set_bufref(
            (r as *mut crate::value::window::BufferRef).cast(),
            buffer.as_ptr(),
        )
    }
}
pub(super) fn native_prompt_string(buffer: reovim_base::typed_refs::LiveBuffer<'_>) -> *const u8 {
    // SAFETY: `buffer` is a live prompt `buf_T` on the editor main thread.
    unsafe {
        crate::upcalls_l5_input::reovim_upcall_l5i_edit_buf_prompt_text(
            buffer.as_ptr().cast_const(),
        )
        .cast_const()
    }
}
pub(super) fn native_replace_buf(
    buffer: reovim_base::typed_refs::LiveBuffer<'_>,
    line: i32,
    text: &core::ffi::CStr,
    copy: bool,
    noalloc: bool,
) -> i32 {
    // SAFETY: `buffer` is a live `buf_T` and `text` is a valid NUL-terminated string on the main thread.
    unsafe {
        crate::upcalls_l2_storage::reovim_upcall_l2s_ml_replace_buf(
            buffer.as_ptr(),
            line,
            text.as_ptr().cast_mut().cast(),
            copy,
            noalloc,
        )
    }
}
pub(super) fn native_splice(
    buffer: reovim_base::typed_refs::LiveBuffer<'_>,
    row: i32,
    col: i32,
    old: i32,
    new: i32,
) {
    // SAFETY: `buffer` is a live `buf_T` on the editor main thread.
    unsafe { extmark_splice_cols(buffer.as_ptr(), row, col, old, new, EXTMARK_NO_UNDO) }
}
pub(super) fn native_changed_lines(
    buffer: reovim_base::typed_refs::LiveBuffer<'_>,
    line: i32,
    col: i32,
    end: i32,
    extra: i32,
    deleted: bool,
) {
    // SAFETY: `buffer` is a live `buf_T` on the editor main thread.
    unsafe { changed_lines(buffer.as_ptr(), line, col, end, extra, deleted) }
}
pub(super) fn native_clear_undo(buffer: reovim_base::typed_refs::LiveBuffer<'_>) {
    // SAFETY: `buffer` is a live `buf_T` on the editor main thread.
    unsafe { u_clearallandblockfree(buffer.as_ptr()) }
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
    eval "f_prompt_appendbuf",
    entry_f_prompt_appendbuf,
    f_prompt_appendbuf
);
builtin!(eval "f_bufadd", entry_f_bufadd, f_bufadd);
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
    eval "f_prompt_setprompt",
    entry_f_prompt_setprompt,
    f_prompt_setprompt
);

/// # Safety
/// Retains `f_deletebufline()` with the C builtin ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_deletebufline(args: *mut Value, ret: *mut Value, _data: Data) {
    // SAFETY: Caller passes valid `UNKNOWN`-terminated `argvars` and writable `rettv` on the main thread.
    let (eval_args, mut ret_val) = unsafe {
        (
            super::EvalArgs::from_raw(args),
            super::ValueMut::from_raw(ret),
        )
    };
    super::f_deletebufline(eval_args, &mut ret_val);
}
/// # Safety
/// Retains `find_buffer()`; same contract as the C function.
pub unsafe extern "C" fn entry_find_buffer(avar: *mut Value) -> *mut c_void {
    // SAFETY: `avar` follows the `find_buffer` argument contract.
    let val = unsafe { super::ValueRef::from_raw(avar) };
    super::find_buffer_live(val).map_or(ptr::null_mut(), |b| b.as_ptr())
}

#[cfg(test)]
mod tests {
    use super::buftype_has_no_filename;

    #[test]
    fn buftype_has_no_filename_covers_buftypes_and_terminal() {
        assert!(!buftype_has_no_filename(b"", false));
        assert!(buftype_has_no_filename(b"", true));
        assert!(buftype_has_no_filename(b"acwrite", false));
        assert!(buftype_has_no_filename(b"prompt", false));
        assert!(buftype_has_no_filename(b"nofile", false));
        assert!(!buftype_has_no_filename(b"nowrite", false));
        assert!(!buftype_has_no_filename(b"n", false));
        assert!(!buftype_has_no_filename(b"quickfix", false));
    }
}
