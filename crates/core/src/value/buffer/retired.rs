//! Retired `eval/buffer.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its 25
//! entry points, `reovim_buffer_host` and the static C callbacks the table named live
//! here. Every scalar host field is the value of the original C initializer on the build
//! target (checked by `tests/evalrpc_retired_deprecated_buffer_verify.py`).
#![allow(non_upper_case_globals)]
use super::{BufferHost, ChangeContext};
use crate::value::{List, Value, ValueHost};
use core::{ffi::c_void, mem::MaybeUninit, ptr};

// C globals, and C functions the host fields name or the ported callbacks call. Other
// modules declare some of the same symbols with other pointee types or unwind markers.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_value_host: u8;
    static reovim_cursor_host: u8;
    static reovim_evaluator_host: u8;
    static reovim_expression_host: u8;
    static mut curbuf: *mut c_void;
    static mut firstbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static mut curtab: *mut c_void;
    static mut first_tabpage: *mut c_void;
    static mut cmdwin_buf: *mut c_void;
    static mut firstwin: *mut c_void;
    static mut VIsual_active: bool;
    static mut swap_exists_action: i32;
    static mut emsg_off: i32;
    static mut did_emsg: i32;
    static mut u_sync_once: i32;

    fn check_secure() -> bool;
    fn u_savesub(line: i32) -> i32;
    fn inserted_bytes(line: i32, col: i32, old: i32, new: i32);
    fn appended_lines_mark(line: i32, count: i32);
    fn block_autocmds();
    fn u_sync(force: bool);
    fn u_save(top: i32, bot: i32) -> i32;
    fn deleted_lines_mark(line: i32, count: i32);

    fn buflist_findnr(nr: i32) -> *mut c_void;
    fn buflist_findname_exp(name: *const u8) -> *mut c_void;
    fn path_with_url(name: *const u8) -> i32;
    fn bt_nofilename(buf: *mut c_void) -> bool;
    fn aucmd_prepbuf(aco: *mut c_void, buf: *mut c_void);
    fn aucmd_restbuf(aco: *mut c_void);
    fn tv_get_buf_from_arg(tv: *mut Value) -> *mut c_void;
    fn tv_get_buf(tv: *mut Value, curtab_only: i32) -> *mut c_void;
    fn get_buf_arg(tv: *mut Value) -> *mut c_void;
    fn tv_check_str_or_nr(tv: *const Value) -> bool;
    fn buflist_new(ffname: *const u8, sfname: *const u8, line: i32, flags: i32) -> *mut c_void;
    fn buf_ensure_loaded(buf: *mut c_void) -> bool;
    fn win_has_winnr(win: *mut c_void, tab: *mut c_void) -> bool;
    fn buflist_findlnum(buf: *mut c_void) -> i32;
    fn bufIsChanged(buf: *mut c_void) -> bool;
    fn buf_has_signs(buf: *mut c_void) -> bool;
    fn get_buffer_signs(buf: *mut c_void) -> *mut List;
    fn ml_get_buf(buf: *mut c_void, line: i32) -> *const u8;
    fn ml_get_buf_len(buf: *mut c_void, line: i32) -> i32;
    fn tv_get_lnum_buf(tv: *mut Value, buf: *mut c_void) -> i32;
    fn tv_get_lnum(tv: *mut Value) -> i32;
    fn unblock_autocmds();
    fn bufref_valid(bufref: *mut c_void) -> bool;
    fn ml_delete_flags(line: i32, flags: i32) -> i32;
    fn ml_replace(line: i32, text: *const u8, copy: bool) -> i32;
    fn ml_append(line: i32, text: *const u8, length: i32, newfile: bool) -> i32;
    fn buflist_add(name: *const u8, flags: i32) -> i32;
    fn bt_prompt(buf: *mut c_void) -> bool;
    fn set_bufref(bufref: *mut c_void, buf: *mut c_void);
    fn buf_prompt_text(buf: *mut c_void) -> *const u8;
    fn ml_replace_buf(
        buf: *mut c_void,
        line: i32,
        text: *const u8,
        copy: bool,
        noalloc: bool,
    ) -> i32;
    fn extmark_splice_cols(buf: *mut c_void, row: i32, col: i32, old: i32, new: i32, undo: i32);
    fn changed_lines(buf: *mut c_void, line: i32, col: i32, last: i32, extra: i32, event: bool);
    fn u_clearallandblockfree(buf: *mut c_void);
}

/// `ML_DEL_MESSAGE` (memline.h) and `kExtmarkNoUndo` (extmark_defs.h).
const ML_DEL_MESSAGE: i32 = 1;
const EXTMARK_NO_UNDO: i32 = 2;
/// `changedtick_di.di_tv.vval.v_number`, read by the inline `buf_get_changedtick()`.
const B_CHANGEDTICK: usize = 224;
/// `sizeof(cob_T)`; `ChangeContext` is the stack scratch the C `f_deletebufline` kept.
const COB_SIZE: usize = 72;
const _: () = assert!(size_of::<ChangeContext>() >= COB_SIZE && align_of::<ChangeContext>() >= 8);

// Static C callbacks of the retired file, ported.
unsafe extern "C" fn native_find_nr(n: i32) -> *mut c_void {
    unsafe { buflist_findnr(n) }
}
unsafe extern "C" fn native_find_name(s: *const u8) -> *mut c_void {
    unsafe { buflist_findname_exp(s) }
}
unsafe extern "C" fn native_url(s: *const u8) -> bool {
    unsafe { path_with_url(s) != 0 }
}
unsafe extern "C" fn native_nofilename(b: *mut c_void) -> bool {
    unsafe { bt_nofilename(b) }
}
unsafe extern "C" fn native_prep(a: *mut c_void, b: *mut c_void) {
    unsafe { aucmd_prepbuf(a, b) }
}
unsafe extern "C" fn native_restore(a: *mut c_void) {
    unsafe { aucmd_restbuf(a) }
}
unsafe extern "C" fn native_buf_arg(a: *mut Value) -> *mut c_void {
    unsafe { tv_get_buf_from_arg(a) }
}
unsafe extern "C" fn native_get_buf(a: *mut Value, d: bool) -> *mut c_void {
    unsafe { tv_get_buf(a, i32::from(d)) }
}
unsafe extern "C" fn native_get_arg(a: *mut Value) -> *mut c_void {
    unsafe { get_buf_arg(a) }
}
unsafe extern "C" fn native_check_arg(a: *const Value) -> bool {
    unsafe { tv_check_str_or_nr(a) }
}
unsafe extern "C" fn native_new_buf(s: *const u8) -> *mut c_void {
    unsafe { buflist_new(s, ptr::null(), 1, 0) }
}
unsafe extern "C" fn native_ensure_loaded(b: *mut c_void) {
    unsafe {
        buf_ensure_loaded(b);
    }
}
unsafe extern "C" fn native_has_winnr(w: *mut c_void, t: *mut c_void) -> bool {
    unsafe { win_has_winnr(w, t) }
}
unsafe extern "C" fn native_find_lnum(b: *mut c_void) -> i32 {
    unsafe { buflist_findlnum(b) }
}
unsafe extern "C" fn native_changed(b: *mut c_void) -> bool {
    unsafe { bufIsChanged(b) }
}
unsafe extern "C" fn native_changedtick(b: *mut c_void) -> i64 {
    unsafe { *b.cast::<u8>().add(B_CHANGEDTICK).cast::<i64>() }
}
unsafe extern "C" fn native_has_signs(b: *mut c_void) -> bool {
    unsafe { buf_has_signs(b) }
}
unsafe extern "C" fn native_signs(b: *mut c_void) -> *mut List {
    unsafe { get_buffer_signs(b) }
}
unsafe extern "C" fn native_line(b: *mut c_void, n: i32) -> *const u8 {
    unsafe { ml_get_buf(b, n) }
}
unsafe extern "C" fn native_line_len(b: *mut c_void, n: i32) -> i32 {
    unsafe { ml_get_buf_len(b, n) }
}
unsafe extern "C" fn native_lnum_buf(a: *mut Value, b: *mut c_void) -> i32 {
    unsafe { tv_get_lnum_buf(a, b) }
}
unsafe extern "C" fn native_lnum(a: *mut Value) -> i32 {
    unsafe { tv_get_lnum(a) }
}
unsafe extern "C" fn native_unblock() {
    unsafe { unblock_autocmds() }
}
unsafe extern "C" fn native_ref_valid(r: *mut c_void) -> bool {
    unsafe { bufref_valid(r) }
}
unsafe extern "C" fn native_delete_line(n: i32) {
    unsafe {
        ml_delete_flags(n, ML_DEL_MESSAGE);
    }
}
unsafe extern "C" fn native_replace(line: i32, text: *const u8, copy: bool) -> i32 {
    unsafe { ml_replace(line, text, copy) }
}
unsafe extern "C" fn native_append(line: i32, text: *const u8, length: i32, file: bool) -> i32 {
    unsafe { ml_append(line, text, length, file) }
}
unsafe extern "C" fn native_add(name: *const u8, flags: i32) -> i32 {
    unsafe { buflist_add(name, flags) }
}
unsafe extern "C" fn native_prompt(buffer: *mut c_void) -> bool {
    unsafe { bt_prompt(buffer) }
}
unsafe extern "C" fn native_set_ref(r: *mut c_void, buffer: *mut c_void) {
    unsafe { set_bufref(r, buffer) }
}
unsafe extern "C" fn native_prompt_string(buffer: *mut c_void) -> *const u8 {
    unsafe { buf_prompt_text(buffer) }
}
unsafe extern "C" fn native_replace_buf(
    buffer: *mut c_void,
    line: i32,
    text: *const u8,
    copy: bool,
    noalloc: bool,
) -> i32 {
    unsafe { ml_replace_buf(buffer, line, text, copy, noalloc) }
}
unsafe extern "C" fn native_splice(buffer: *mut c_void, row: i32, col: i32, old: i32, new: i32) {
    unsafe { extmark_splice_cols(buffer, row, col, old, new, EXTMARK_NO_UNDO) }
}
unsafe extern "C" fn native_changed_lines(
    buffer: *mut c_void,
    line: i32,
    col: i32,
    end: i32,
    extra: i32,
    deleted: bool,
) {
    unsafe { changed_lines(buffer, line, col, end, extra, deleted) }
}
unsafe extern "C" fn native_clear_undo(buffer: *mut c_void) {
    unsafe { u_clearallandblockfree(buffer) }
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for the retirement test.
#[unsafe(no_mangle)]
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

// SAFETY: the table is immutable; its pointers name process-lifetime objects.
unsafe impl Sync for BufferHost {}
#[unsafe(no_mangle)]
pub static reovim_buffer_host: BufferHost = BufferHost {
    values: (&raw const reovim_value_host).cast::<ValueHost>(),
    current_buf: &raw mut curbuf,
    first_buf: &raw mut firstbuf,
    current_win: &raw mut curwin,
    current_tab: &raw mut curtab,
    first_tab: &raw mut first_tabpage,
    command_buf: &raw mut cmdwin_buf,
    visual_active: &raw mut VIsual_active,
    swap_action: &raw mut swap_exists_action,
    emsg_off: &raw mut emsg_off,
    did_emsg: &raw mut did_emsg,
    buf_next: 120,
    buf_name: 176,
    buf_fullname: 160,
    buf_number: 0,
    buf_loaded: 16,
    buf_lines: 8,
    buf_listed: 10172,
    buf_changed: 208,
    buf_nwindows: 136,
    buf_vars: 11160,
    buf_last_used: 376,
    buf_wininfo_len: 288,
    buf_wininfo_data: 304,
    wininfo_window: 0,
    win_buffer: 8,
    win_next: 112,
    win_handle: 0,
    win_cursor_line: 136,
    tab_next: 8,
    tab_firstwin: 40,
    first_win: &raw mut firstwin,
    cob_window: 0,
    cob_aco: 8,
    cob_using: 64,
    cob_visual: 68,
    ref_buffer: 0,
    cob_size: COB_SIZE,
    find_nr: native_find_nr,
    find_name: native_find_name,
    url: native_url,
    nofilename: native_nofilename,
    prep: native_prep,
    restore: native_restore,
    buf_arg: native_buf_arg,
    get_buf: native_get_buf,
    get_arg: native_get_arg,
    check_arg: native_check_arg,
    new_buf: native_new_buf,
    ensure_loaded: native_ensure_loaded,
    has_winnr: native_has_winnr,
    find_lnum: native_find_lnum,
    changed: native_changed,
    changedtick: native_changedtick,
    has_signs: native_has_signs,
    signs: native_signs,
    line: native_line,
    line_len: native_line_len,
    lnum_buf: native_lnum_buf,
    lnum: native_lnum,
    unblock: native_unblock,
    ref_valid: native_ref_valid,
    cursor: (&raw const reovim_cursor_host).cast(),
    sync_once: &raw mut u_sync_once,
    undo_sync: u_sync,
    undo_save: u_save,
    delete_line: native_delete_line,
    deleted: deleted_lines_mark,
    evaluator: (&raw const reovim_evaluator_host).cast(),
    expression: (&raw const reovim_expression_host).cast(),
    secure: check_secure,
    undo_sub: u_savesub,
    replace: native_replace,
    append: native_append,
    inserted: inserted_bytes,
    appended: appended_lines_mark,
    add_buffer: native_add,
    prompt: native_prompt,
    block: block_autocmds,
    set_ref: native_set_ref,
    prompt_new_line: 11216,
    prompt_line: 11224,
    prompt_callback: 11184,
    prompt_interrupt: 11200,
    prompt_text: 11176,
    prompt_column: 11228,
    win_cursor_column: 140,
    prompt_string: native_prompt_string,
    replace_buffer: native_replace_buf,
    splice_columns: native_splice,
    changed_lines: native_changed_lines,
    clear_undo: native_clear_undo,
};

// C entry points of the retired file.
const HOST: *const BufferHost = &raw const reovim_buffer_host;
macro_rules! builtin {
    ($c:literal, $name:ident, $kernel:ident) => {
        /// # Safety
        /// Retains the C builtin of the retired `eval/buffer.c`; same contract.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name(args: *mut Value, ret: *mut Value, data: *mut c_void) {
            unsafe { super::$kernel(&*HOST, args, ret, data) }
        }
    };
}
builtin!("f_append", entry_f_append, f_append);
builtin!("f_appendbufline", entry_f_appendbufline, f_appendbufline);
builtin!(
    "f_prompt_appendbuf",
    entry_f_prompt_appendbuf,
    f_prompt_appendbuf
);
builtin!("f_bufadd", entry_f_bufadd, f_bufadd);
builtin!("f_bufexists", entry_f_bufexists, f_bufexists);
builtin!("f_buflisted", entry_f_buflisted, f_buflisted);
builtin!("f_bufload", entry_f_bufload, f_bufload);
builtin!("f_bufloaded", entry_f_bufloaded, f_bufloaded);
builtin!("f_bufname", entry_f_bufname, f_bufname);
builtin!("f_bufnr", entry_f_bufnr, f_bufnr);
builtin!("f_bufwinid", entry_f_bufwinid, f_bufwinid);
builtin!("f_bufwinnr", entry_f_bufwinnr, f_bufwinnr);
builtin!("f_getbufinfo", entry_f_getbufinfo, f_getbufinfo);
builtin!("f_getbufline", entry_f_getbufline, f_getbufline);
builtin!("f_getbufoneline", entry_f_getbufoneline, f_getbufoneline);
builtin!("f_getline", entry_f_getline, f_getline);
builtin!("f_setbufline", entry_f_setbufline, f_setbufline);
builtin!("f_setline", entry_f_setline, f_setline);
builtin!(
    "f_prompt_setcallback",
    entry_f_prompt_setcallback,
    f_prompt_setcallback
);
builtin!(
    "f_prompt_setinterrupt",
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
#[unsafe(export_name = "f_deletebufline")]
pub unsafe extern "C" fn entry_f_deletebufline(
    args: *mut Value,
    ret: *mut Value,
    data: *mut c_void,
) {
    let mut context = MaybeUninit::<ChangeContext>::uninit();
    unsafe { super::f_deletebufline(&*HOST, args, ret, data, context.as_mut_ptr().cast()) }
}
/// # Safety
/// Retains `find_buffer()`; same contract as the C function.
#[unsafe(export_name = "find_buffer")]
pub unsafe extern "C" fn entry_find_buffer(avar: *mut Value) -> *mut c_void {
    unsafe { super::find_buffer(&*HOST, avar) }
}
/// # Safety
/// Retains `switch_buffer()`; same contract as the C function.
#[unsafe(export_name = "switch_buffer")]
pub unsafe extern "C" fn entry_switch_buffer(save: *mut c_void, buffer: *mut c_void) {
    unsafe { super::switch_buffer(&*HOST, save, buffer) }
}
/// # Safety
/// Retains `restore_buffer()`; same contract as the C function.
#[unsafe(export_name = "restore_buffer")]
pub unsafe extern "C" fn entry_restore_buffer(save: *mut c_void) {
    unsafe { super::restore_buffer(&*HOST, save) }
}
