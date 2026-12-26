//! Link-time downcalls from L1 (`reovim-state`) to L2 (`storage` core modules).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l2_storage`.

use crate::value::List;
use crate::value::abi_types::UpdateCallbacks;
use crate::value::mbyte::Position;
use core::ffi::c_void;
use reovim_base::typed_refs::LiveBufferMut;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // --- buffer & buffer_retired ---
    pub fn reovim_upcall_l2s_buffer_type(b: *mut c_void, kind: i32) -> bool;
    pub fn reovim_upcall_l2s_buffer_init_tick(b: *mut c_void);
    pub safe fn reovim_upcall_l2s_buffer_reset_title();
    pub fn reovim_upcall_l2s_buffer_empty(b: *mut c_void) -> bool;
    pub fn reovim_upcall_l2s_buffer_next_number() -> *mut i32;
    pub safe fn reovim_upcall_l2s_buffer_check_current();
    pub fn reovim_upcall_l2s_buffer_last_title_value(icon: bool) -> *mut *mut u8;
    pub fn reovim_upcall_l2s_buflist_findnr(number: i32) -> *mut c_void;
    pub safe fn reovim_upcall_l2s_do_modelines(flags: i32);
    pub fn reovim_upcall_l2s_bt_prompt(buffer: *mut c_void) -> bool;
    pub fn reovim_upcall_l2s_bt_help(buffer: *mut c_void) -> bool;
    pub fn reovim_upcall_l2s_bt_nofilename(buffer: *mut c_void) -> bool;
    pub fn reovim_upcall_l2s_buf_ensure_loaded(buffer: *mut c_void) -> bool;
    pub fn reovim_upcall_l2s_buflist_add(filename: *mut u8, flags: i32) -> i32;
    pub fn reovim_upcall_l2s_buflist_findlnum(buffer: *mut c_void) -> i32;
    pub fn reovim_upcall_l2s_buflist_findname_exp(filename: *mut u8) -> *mut c_void;
    pub fn reovim_upcall_l2s_buflist_new(
        full: *mut u8,
        short: *mut u8,
        line: i32,
        flags: i32,
    ) -> *mut c_void;
    pub safe fn reovim_upcall_l2s_maketitle();
    pub safe fn reovim_upcall_l2s_do_autochdir();

    // --- change ---
    pub safe fn reovim_upcall_l2s_change_save_format(buffer: &mut LiveBufferMut<'_>);
    pub safe fn reovim_upcall_l2s_change_line_marks(line: i32, count: i32, delete: bool);
    pub fn reovim_upcall_l2s_change_unchanged(b: *mut c_void, format: bool, always: bool);
    pub fn reovim_upcall_l2s_change_modified(buffer: *mut c_void);
    pub fn reovim_upcall_l2s_changed_lines(
        buf: *mut c_void,
        lnum: i32,
        col: i32,
        lnume: i32,
        xtra: i32,
        do_buf_event: bool,
    );
    pub safe fn reovim_upcall_l2s_appended_lines_mark(lnum: i32, count: i32);
    pub safe fn reovim_upcall_l2s_deleted_lines_mark(lnum: i32, count: i32);
    pub safe fn reovim_upcall_l2s_inserted_bytes(
        lnum: i32,
        start_col: i32,
        old_col: i32,
        new_col: i32,
    );

    // --- memline & memfile ---
    pub fn reovim_upcall_l2s_ml_get(n: i32) -> *mut u8;
    pub fn reovim_upcall_l2s_ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8;
    pub fn reovim_upcall_l2s_ml_get_buf_len(buf: *mut c_void, lnum: i32) -> i32;
    pub safe fn reovim_upcall_l2s_ml_delete_current(n: i32, flags: i32) -> i32;
    pub fn reovim_upcall_l2s_ml_increment_skip(p: *mut Position) -> i32;
    pub fn reovim_upcall_l2s_ml_decrement_skip(p: *mut Position) -> i32;
    pub fn reovim_upcall_l2s_ml_append_current(
        n: i32,
        text: *mut u8,
        len: usize,
        flags: i32,
    ) -> i32;
    pub fn reovim_upcall_l2s_ml_replace_current(n: i32, text: *mut u8, copy: bool) -> i32;
    pub fn reovim_upcall_l2s_ml_replace_buf(
        b: *mut c_void,
        n: i32,
        text: *mut u8,
        copy: bool,
        noalloc: bool,
    ) -> i32;
    pub safe fn reovim_upcall_l2s_ml_recover(checkext: bool);
    pub safe fn reovim_upcall_l2s_ml_forget_lines(buf: &mut LiveBufferMut<'_>);
    pub safe fn reovim_upcall_l2s_ml_unloaded(buf: &mut LiveBufferMut<'_>);
    pub safe fn reovim_upcall_l2s_ml_loads_again(buf: &mut LiveBufferMut<'_>);
    pub fn reovim_upcall_l2s_ml_open(buf: *mut c_void) -> i32;
    pub safe fn reovim_upcall_l2s_storage_open_file(buffer: &mut LiveBufferMut<'_>);
    pub safe fn reovim_upcall_l2s_storage_all(mode: i32, delete: bool);
    pub fn reovim_upcall_l2s_storage_set_flags(b: *mut c_void);
    pub fn reovim_upcall_l2s_storage_set_name(b: *mut c_void);
    pub fn reovim_upcall_l2s_storage_close(b: *mut c_void, delete: i32);
    pub fn reovim_upcall_l2s_storage_update_header(b: *mut c_void, what: i32);
    pub fn reovim_upcall_l2s_storage_preserve(b: *mut c_void, fsync: bool);
    pub fn reovim_upcall_l2s_storage_percent_name(
        directory: *mut u8,
        end: *mut u8,
        name: *const u8,
    ) -> *mut u8;
    pub fn reovim_upcall_l2s_storage_file_in_directory(
        name: *mut u8,
        directory: *mut u8,
    ) -> *mut u8;
    pub safe fn reovim_upcall_l2s_ml_close_all(del_file: bool);
    pub safe fn reovim_upcall_l2s_ml_close_notmod();
    pub fn reovim_upcall_l2s_ml_sync_all(check_file: i32, check_char: i32, dofsync: bool);
    pub safe fn reovim_upcall_l2s_mf_close_file(buffer: &mut LiveBufferMut<'_>, getlines: bool);

    // --- undo & updates ---
    pub safe fn reovim_upcall_l2s_undo_current_changed() -> bool;
    pub safe fn reovim_upcall_l2s_undo_sync(force: bool);
    pub fn reovim_upcall_l2s_undo_clear(b: *mut c_void);
    pub fn reovim_upcall_l2s_undo_clear_and_free(b: *mut c_void);
    pub fn reovim_upcall_l2s_undo_unchanged(b: *mut c_void);
    pub fn reovim_upcall_l2s_undo_save_number(b: *mut c_void);
    pub fn reovim_upcall_l2s_undo_block_free(b: *mut c_void);
    pub fn reovim_upcall_l2s_undo_hash(b: *mut c_void, hash: *mut u8);
    pub fn reovim_upcall_l2s_undo_read_file(name: *mut u8, hash: *const u8, original: *const u8);
    pub fn reovim_upcall_l2s_undo_write_file(
        name: *const u8,
        force: bool,
        b: *mut c_void,
        hash: *mut u8,
    );
    pub fn reovim_upcall_l2s_u_undo_and_forget(count: i32, event: bool) -> bool;
    pub fn reovim_upcall_l2s_buf_is_changed(b: *mut c_void) -> bool;
    pub fn reovim_upcall_l2s_undo_fmt_time(out: *mut u8, capacity: usize, stamp: i64);
    pub safe fn reovim_upcall_l2s_u_save(top: i32, bot: i32) -> i32;
    pub safe fn reovim_upcall_l2s_u_savesub(line: i32) -> i32;
    pub fn reovim_upcall_l2s_update_unload(b: *mut c_void, reload: bool);
    pub fn reovim_upcall_l2s_update_free(b: *mut c_void);
    pub fn reovim_upcall_l2s_attach_listener(buf: i32, cb: UpdateCallbacks) -> bool;
}
// A `List` is a Rust type without a fixed layout, so the Rust ABI is used.
unsafe extern "Rust" {
    pub fn reovim_upcall_l2s_recover_names(
        fname: *mut u8,
        do_list: bool,
        ret_list: *mut List,
        nr: i32,
        fname_out: *mut *mut u8,
    ) -> i32;
}

/// Safe L1 -> L2 wrapper for checking a live buffer's `buftype` kind.
#[inline]
pub(crate) fn buffer_type_live(b: reovim_base::typed_refs::LiveBuffer<'_>, kind: i32) -> bool {
    // SAFETY: `b` is a live `buf_T` on the editor main thread; `reovim_upcall_l2s_buffer_type`
    // reads `b_p_bt` without mutating or retaining the pointer.
    unsafe { reovim_upcall_l2s_buffer_type(b.as_ptr(), kind) }
}
