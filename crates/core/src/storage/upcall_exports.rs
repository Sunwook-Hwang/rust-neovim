//! L2 (`storage` core modules) link-time downcall shims for L1 (`upcalls_l2_storage.rs`).

use crate::value::List;
use crate::value::abi_types::UpdateCallbacks;
use crate::value::mbyte::Position;
use core::ffi::c_void;

macro_rules! upcall_export {
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys target L2 storage ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) {
            // SAFETY: Caller obeys target L2 storage ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
}

// --- buffer & buffer_retired ---
upcall_export!(reovim_upcall_l2s_buffer_type, (b: *mut c_void, kind: i32) -> bool, super::buffer::reovim_buffer_type(b, kind, (&raw const super::buffer_retired::reovim_storage_buffer_host).cast()));
upcall_export!(reovim_upcall_l2s_buffer_init_tick, (b: *mut c_void), super::buffer::reovim_storage_buffer_init_tick(b, (&raw const super::buffer_retired::reovim_storage_buffer_host).cast()));
upcall_export!(
    reovim_upcall_l2s_buffer_reset_title,
    (),
    super::buffer::reovim_buffer_reset_title(
        (&raw const super::buffer_retired::reovim_storage_buffer_host).cast()
    )
);
upcall_export!(reovim_upcall_l2s_buffer_empty, (b: *mut c_void) -> bool, super::buffer::buf_is_empty(b));
upcall_export!(reovim_upcall_l2s_buffer_free_count, () -> *mut i32, super::buffer_retired::reovim_buffer_free_count());
upcall_export!(reovim_upcall_l2s_buffer_next_number, () -> *mut i32, super::buffer_retired::reovim_buffer_next_number());
upcall_export!(reovim_upcall_l2s_buffer_register, (buffer: *mut c_void, number: i32), super::buffer_retired::reovim_buffer_register(buffer, number));
upcall_export!(
    reovim_upcall_l2s_buffer_check_current,
    (),
    super::buffer_retired::reovim_buffer_check_current()
);
upcall_export!(reovim_upcall_l2s_buffer_last_title_value, (icon: bool) -> *mut *mut u8, super::buffer_retired::reovim_buffer_last_title_value(icon));
upcall_export!(reovim_upcall_l2s_set_bufref, (reference: *mut c_void, buffer: *mut c_void), super::buffer_retired::set_bufref(reference.cast(), buffer));
upcall_export!(reovim_upcall_l2s_bufref_valid, (reference: *mut c_void) -> bool, super::buffer_retired::bufref_valid(reference.cast()));
upcall_export!(reovim_upcall_l2s_buflist_findnr, (number: i32) -> *mut c_void, super::buffer_retired::buflist_findnr(number));
upcall_export!(reovim_upcall_l2s_do_modelines, (flags: i32), super::buffer_retired::do_modelines(flags));
upcall_export!(reovim_upcall_l2s_bt_prompt, (buffer: *mut c_void) -> bool, super::buffer_retired::bt_prompt(buffer));
upcall_export!(reovim_upcall_l2s_bt_help, (buffer: *mut c_void) -> bool, super::buffer_retired::bt_help(buffer));
upcall_export!(reovim_upcall_l2s_bt_nofilename, (buffer: *mut c_void) -> bool, super::buffer_retired::bt_nofilename(buffer));
upcall_export!(reovim_upcall_l2s_buf_ensure_loaded, (buffer: *mut c_void) -> bool, super::buffer_retired::buf_ensure_loaded(buffer));
upcall_export!(reovim_upcall_l2s_buflist_add, (filename: *mut u8, flags: i32) -> i32, super::buffer_retired::buflist_add(filename, flags));
upcall_export!(reovim_upcall_l2s_buflist_findlnum, (buffer: *mut c_void) -> i32, super::buffer_retired::buflist_findlnum(buffer));
upcall_export!(reovim_upcall_l2s_buflist_findname_exp, (filename: *mut u8) -> *mut c_void, super::buffer_retired::buflist_findname_exp(filename));
upcall_export!(reovim_upcall_l2s_buflist_new, (full: *mut u8, short: *mut u8, line: i32, flags: i32) -> *mut c_void, super::buffer_retired::buflist_new(full, short, line, flags));
upcall_export!(
    reovim_upcall_l2s_maketitle,
    (),
    super::buffer_retired::maketitle()
);
upcall_export!(
    reovim_upcall_l2s_do_autochdir,
    (),
    super::buffer_retired::do_autochdir()
);

// --- change ---
upcall_export!(reovim_upcall_l2s_change_save_format, (b: *mut c_void), super::change::reovim_change_save_format(b, &raw const super::change::retired::reovim_storage_change_host));
upcall_export!(reovim_upcall_l2s_change_line_marks, (line: i32, count: i32, delete: bool), super::change::reovim_change_line_marks(line, count, delete, &raw const super::change::retired::reovim_storage_change_host));
upcall_export!(reovim_upcall_l2s_change_unchanged, (b: *mut c_void, format: bool, always: bool), super::change::reovim_change_unchanged(b, format, always, &raw const super::change::retired::reovim_storage_change_host));
upcall_export!(reovim_upcall_l2s_change_modified, (buffer: *mut c_void), super::change::notify::reovim_change_modified(buffer));
upcall_export!(reovim_upcall_l2s_changed_lines, (buf: *mut c_void, lnum: i32, col: i32, lnume: i32, xtra: i32, do_buf_event: bool), super::change::retired::changed_lines(buf, lnum, col, lnume, xtra, do_buf_event));
upcall_export!(reovim_upcall_l2s_appended_lines_mark, (lnum: i32, count: i32), super::change::retired::appended_lines_mark(lnum, count));
upcall_export!(reovim_upcall_l2s_deleted_lines_mark, (lnum: i32, count: i32), super::change::retired::deleted_lines_mark(lnum, count));
upcall_export!(reovim_upcall_l2s_inserted_bytes, (lnum: i32, start_col: i32, old_col: i32, new_col: i32), super::change::retired::inserted_bytes(lnum, start_col, old_col, new_col));

// --- memline & memfile ---
upcall_export!(reovim_upcall_l2s_ml_get, (n: i32) -> *mut u8, super::memline::reovim_ml_get(n, &raw const super::memline::native::REOVIM_MEMLINE_HOST.0));
upcall_export!(reovim_upcall_l2s_ml_get_buf, (buf: *mut c_void, lnum: i32) -> *mut u8, super::memline::native::ml_get_buf(buf, lnum));
upcall_export!(reovim_upcall_l2s_ml_get_buf_len, (buf: *mut c_void, lnum: i32) -> i32, super::memline::native::ml_get_buf_len(buf, lnum));
upcall_export!(reovim_upcall_l2s_ml_delete_current, (n: i32, flags: i32) -> i32, super::memline::reovim_ml_delete_current(n, flags, &raw const super::memline::native::REOVIM_MEMLINE_HOST.0));
upcall_export!(reovim_upcall_l2s_ml_increment_skip, (p: *mut Position) -> i32, super::memline::reovim_ml_increment_skip(p, &raw const super::memline::native::REOVIM_MEMLINE_HOST.0));
upcall_export!(reovim_upcall_l2s_ml_decrement_skip, (p: *mut Position) -> i32, super::memline::reovim_ml_decrement_skip(p, &raw const super::memline::native::REOVIM_MEMLINE_HOST.0));
upcall_export!(reovim_upcall_l2s_ml_append_current, (n: i32, text: *mut u8, len: i32, flags: i32) -> i32, super::memline::reovim_ml_append_current(n, text, len, flags, &raw const super::memline::native::REOVIM_MEMLINE_HOST.0));
upcall_export!(reovim_upcall_l2s_ml_replace_current, (n: i32, text: *mut u8, copy: bool) -> i32, super::memline::reovim_ml_replace_current(n, text, copy, &raw const super::memline::native::REOVIM_MEMLINE_HOST.0));
upcall_export!(reovim_upcall_l2s_ml_replace_buf, (b: *mut c_void, n: i32, text: *mut u8, copy: bool, noalloc: bool) -> i32, super::memline::ml_replace_buf(b, n, text, copy, noalloc));
upcall_export!(reovim_upcall_l2s_ml_recover, (checkext: bool), super::memline::native::ml_recover(checkext));
upcall_export!(reovim_upcall_l2s_ml_open, (buf: *mut c_void) -> i32, super::memline::native::ml_open(buf));
upcall_export!(reovim_upcall_l2s_recover_names, (fname: *mut u8, do_list: bool, ret_list: *mut List, nr: i32, fname_out: *mut *mut u8) -> i32, super::memline::native::recover_names(fname, do_list, ret_list, nr, fname_out));
upcall_export!(reovim_upcall_l2s_storage_open_file, (b: *mut c_void), super::memline::lifecycle::reovim_storage_open_file(b, &raw const super::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0));
upcall_export!(reovim_upcall_l2s_storage_all, (mode: i32, delete: bool), super::memline::lifecycle::reovim_storage_all(mode, delete, &raw const super::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0));
upcall_export!(reovim_upcall_l2s_storage_set_flags, (b: *mut c_void), super::memline::lifecycle::reovim_storage_set_flags(b, &raw const super::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0));
upcall_export!(reovim_upcall_l2s_storage_set_name, (b: *mut c_void), super::memline::lifecycle::reovim_storage_set_name(b, &raw const super::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0));
upcall_export!(reovim_upcall_l2s_storage_close, (b: *mut c_void, delete: i32), super::memline::lifecycle::reovim_storage_close(b, delete, &raw const super::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0));
upcall_export!(reovim_upcall_l2s_storage_update_header, (b: *mut c_void, what: i32), super::memline::lifecycle::reovim_storage_update_header(b, what, &raw const super::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0));
upcall_export!(reovim_upcall_l2s_storage_preserve, (b: *mut c_void, message: bool, fsync: bool), super::memline::lifecycle::reovim_storage_preserve(b, message, fsync, &raw const super::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0));
upcall_export!(reovim_upcall_l2s_storage_percent_name, (directory: *mut u8, end: *mut u8, name: *const u8) -> *mut u8, super::memline::lifecycle::reovim_storage_percent_name(directory, end, name, &raw const super::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0));
upcall_export!(reovim_upcall_l2s_storage_file_in_directory, (name: *mut u8, directory: *mut u8) -> *mut u8, super::memline::lifecycle::reovim_storage_file_in_directory(name, directory, &raw const super::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST.0));
upcall_export!(reovim_upcall_l2s_ml_close_all, (del_file: bool), super::memline::lifecycle::close_all(del_file));
upcall_export!(
    reovim_upcall_l2s_ml_close_notmod,
    (),
    super::memline::lifecycle::close_notmod()
);
upcall_export!(reovim_upcall_l2s_ml_sync_all, (check_file: i32, check_char: i32, dofsync: bool), super::memline::lifecycle::sync_all(check_file, check_char, dofsync));
upcall_export!(reovim_upcall_l2s_mf_close_file, (buf: *mut c_void, getlines: bool), super::memfile::reovim_mf_close_file(buf, getlines, &raw const super::memfile::reovim_memfile_host));

// --- undo & updates ---
upcall_export!(reovim_upcall_l2s_undo_current_changed, () -> bool, super::undo::reovim_undo_current_changed(&raw const super::undo::retired::reovim_storage_undo_host));
upcall_export!(reovim_upcall_l2s_undo_sync, (force: bool), super::undo::reovim_undo_sync(force, &raw const super::undo::retired::reovim_storage_undo_host));
upcall_export!(reovim_upcall_l2s_undo_clear, (b: *mut c_void), super::undo::reovim_undo_clear(b, &raw const super::undo::retired::reovim_storage_undo_host));
upcall_export!(reovim_upcall_l2s_undo_clear_and_free, (b: *mut c_void), super::undo::reovim_undo_clear_and_free(b, &raw const super::undo::retired::reovim_storage_undo_host));
upcall_export!(reovim_upcall_l2s_undo_unchanged, (b: *mut c_void), super::undo::reovim_undo_unchanged(b, &raw const super::undo::retired::reovim_storage_undo_host));
upcall_export!(reovim_upcall_l2s_undo_save_number, (b: *mut c_void), super::undo::reovim_undo_save_number(b, &raw const super::undo::retired::reovim_storage_undo_host));
upcall_export!(reovim_upcall_l2s_undo_block_free, (b: *mut c_void), super::undo::reovim_undo_block_free(b, &raw const super::undo::retired::reovim_storage_undo_host));
upcall_export!(reovim_upcall_l2s_undo_hash, (b: *mut c_void, hash: *mut u8), super::undo::metadata::reovim_undo_hash(b, hash, &raw const super::undo::retired::reovim_storage_undo_host));
upcall_export!(reovim_upcall_l2s_undo_read_file, (name: *mut u8, hash: *const u8, original: *const u8), super::undo::file::reovim_undo_read_file(name, hash, original));
upcall_export!(reovim_upcall_l2s_undo_write_file, (name: *const u8, force: bool, b: *mut c_void, hash: *mut u8), super::undo::file::reovim_undo_write_file(name, force, b, hash));
upcall_export!(reovim_upcall_l2s_u_undo_and_forget, (count: i32, event: bool) -> bool, super::undo::retired::entry_u_undo_and_forget(count, event));
upcall_export!(reovim_upcall_l2s_buf_is_changed, (b: *mut c_void) -> bool, super::undo::retired::entry_bufIsChanged(b));
upcall_export!(reovim_upcall_l2s_undo_fmt_time, (out: *mut u8, capacity: usize, stamp: i64), super::undo::retired::entry_undo_fmt_time(out, capacity, stamp));
upcall_export!(reovim_upcall_l2s_u_save, (top: i32, bot: i32) -> i32, super::undo::retired::entry_u_save(top, bot));
upcall_export!(reovim_upcall_l2s_u_savesub, (line: i32) -> i32, super::undo::retired::entry_u_savesub(line));
upcall_export!(reovim_upcall_l2s_update_unload, (b: *mut c_void, reload: bool), super::updates::reovim_update_unload(b, reload, &raw const super::updates::reovim_storage_update_host));
upcall_export!(reovim_upcall_l2s_update_free, (b: *mut c_void), super::updates::reovim_update_free(b, &raw const super::updates::reovim_storage_update_host));
upcall_export!(reovim_upcall_l2s_attach_listener, (buf: i32, cb: UpdateCallbacks) -> bool, super::updates::attach_listener(buf, cb));
