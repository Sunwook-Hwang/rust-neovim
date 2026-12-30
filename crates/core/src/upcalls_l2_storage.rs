//! Link-time downcalls from L1 (`reovim-state`) to L2 (`storage` core modules).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l2_storage`.

use crate::value::abi_types::UpdateCallbacks;
use crate::value::mbyte::Position;
use core::ffi::c_void;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut};

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // --- buffer & buffer_retired ---
    pub safe fn reovim_upcall_l2s_buffer_reset_title();
    pub safe fn reovim_upcall_l2s_buffer_empty(b: *mut c_void) -> bool;
    pub safe fn reovim_upcall_l2s_buffer_check_current();
    pub safe fn reovim_upcall_l2s_buflist_findnr(number: i32) -> *mut c_void;
    pub safe fn reovim_upcall_l2s_do_modelines(flags: i32);
    pub safe fn reovim_upcall_l2s_maketitle();
    pub safe fn reovim_upcall_l2s_do_autochdir();

    pub safe fn reovim_upcall_l2s_change_line_marks(line: i32, count: i32, delete: bool);
    pub safe fn reovim_upcall_l2s_change_modified(buffer: *mut c_void);
    pub safe fn reovim_upcall_l2s_appended_lines_mark(lnum: i32, count: i32);
    pub safe fn reovim_upcall_l2s_deleted_lines_mark(lnum: i32, count: i32);
    pub safe fn reovim_upcall_l2s_inserted_bytes(
        lnum: i32,
        start_col: i32,
        old_col: i32,
        new_col: i32,
    );

    // --- memline & memfile ---
    pub safe fn reovim_upcall_l2s_ml_get(n: i32) -> *mut u8;
    pub safe fn reovim_upcall_l2s_ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8;
    pub safe fn reovim_upcall_l2s_ml_get_buf_len(buf: *mut c_void, lnum: i32) -> i32;
    pub safe fn reovim_upcall_l2s_ml_delete_current(n: i32, flags: i32) -> i32;
    pub safe fn reovim_upcall_l2s_ml_increment_skip(p: &mut Position) -> i32;
    pub safe fn reovim_upcall_l2s_ml_decrement_skip(p: &mut Position) -> i32;
    pub safe fn reovim_upcall_l2s_ml_recover(checkext: bool);
    pub safe fn reovim_upcall_l2s_storage_all(mode: i32, delete: bool);
    pub safe fn reovim_upcall_l2s_ml_close_all(del_file: bool);
    pub safe fn reovim_upcall_l2s_ml_close_notmod();
    pub safe fn reovim_upcall_l2s_ml_sync_all(check_file: i32, check_char: i32, dofsync: bool);

    // --- undo & updates ---
    pub safe fn reovim_upcall_l2s_undo_current_changed() -> bool;
    pub safe fn reovim_upcall_l2s_undo_sync(force: bool);
    pub safe fn reovim_upcall_l2s_u_save(top: i32, bot: i32) -> i32;
    pub safe fn reovim_upcall_l2s_u_savesub(line: i32) -> i32;
    pub safe fn reovim_upcall_l2s_attach_listener(buf: i32, cb: UpdateCallbacks) -> bool;
}

unsafe extern "Rust" {
    // --- change ---
    pub safe fn reovim_upcall_l2s_change_save_format(buffer: &mut LiveBufferMut<'_>);
    pub safe fn reovim_upcall_l2s_ml_forget_lines(buf: &mut LiveBufferMut<'_>);
    pub safe fn reovim_upcall_l2s_ml_unloaded(buf: &mut LiveBufferMut<'_>);
    pub safe fn reovim_upcall_l2s_ml_loads_again(buf: &mut LiveBufferMut<'_>);
    /// Gives a buffer without a text an empty one; false when that fails.
    pub safe fn reovim_upcall_l2s_ml_open(buf: &mut LiveBufferMut<'_>) -> bool;
    pub safe fn reovim_upcall_l2s_storage_open_file(buffer: &mut LiveBufferMut<'_>);
    pub safe fn reovim_upcall_l2s_storage_set_flags(b: &mut LiveBufferMut<'_>);
    pub safe fn reovim_upcall_l2s_storage_set_name(b: &mut LiveBufferMut<'_>);
    pub safe fn reovim_upcall_l2s_storage_close(b: &mut LiveBufferMut<'_>, delete: bool);
    pub safe fn reovim_upcall_l2s_storage_update_header(b: &mut LiveBufferMut<'_>, what: i32);
    pub safe fn reovim_upcall_l2s_mf_close_file(buffer: &mut LiveBufferMut<'_>, getlines: bool);
    pub safe fn reovim_upcall_l2s_undo_reread(b: LiveBuffer<'_>);
    pub safe fn reovim_upcall_l2s_buf_is_changed(b: LiveBuffer<'_>) -> bool;
    pub safe fn reovim_upcall_l2s_update_unload(b: &mut LiveBufferMut<'_>, reload: bool);
    pub safe fn reovim_upcall_l2s_update_free(b: &mut LiveBufferMut<'_>);
}
// A `List` is a Rust type without a fixed layout, so the Rust ABI is used.
unsafe extern "Rust" {
    pub safe fn reovim_upcall_l2s_changed_lines(
        buf: LiveBuffer<'_>,
        lnum: i32,
        col: i32,
        lnume: i32,
        xtra: i32,
        do_buf_event: bool,
    );
    /// The title or, with `icon`, the icon text that the UIs have.
    pub safe fn reovim_upcall_l2s_buffer_last_title(icon: bool) -> Option<std::ffi::CString>;
    /// Keeps `text` as the title or the icon text; whether it is another one than before.
    pub safe fn reovim_upcall_l2s_buffer_change_last_title(
        icon: bool,
        text: Option<&core::ffi::CStr>,
    ) -> bool;
    /// The number of a new buffer, and whether it was the last one.
    pub safe fn reovim_upcall_l2s_buffer_take_number() -> (i32, bool);
    /// Puts the count of changes in the variables of `buffer`.
    pub safe fn reovim_upcall_l2s_buffer_init_tick(buffer: &LiveBufferMut<'_>);
    /// Writes the swap file of `buffer` before its file is written.
    pub safe fn reovim_upcall_l2s_preserve_before_write(
        buffer: &mut LiveBufferMut<'_>,
        fsync: bool,
    );
    /// Shows the names of the swap files.
    pub safe fn reovim_upcall_l2s_list_swap_files();
    pub safe fn reovim_upcall_l2s_ml_append_current(n: i32, line: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_l2s_ml_replace_current(n: i32, text: &core::ffi::CStr) -> bool;
    pub safe fn reovim_upcall_l2s_ml_replace_buf(
        buf: &mut LiveBufferMut<'_>,
        n: i32,
        text: &core::ffi::CStr,
    ) -> bool;
    /// Puts the bytes of a line behind those that `text` holds.
    pub safe fn reovim_upcall_l2s_append_line_bytes(
        buffer: LiveBuffer<'_>,
        line: i32,
        text: &mut Vec<u8>,
    );
    /// Lends line `lnum` of `buf`, without its trailing NUL, to `read`, which does not read another line.
    pub safe fn reovim_upcall_l2s_ml_with_line(
        buf: LiveBuffer<'_>,
        lnum: i32,
        read: &mut dyn FnMut(&[u8]),
    );
}
