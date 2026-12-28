//! L2 (`storage` core modules) link-time downcall shims for L1 (`upcalls_l2_storage.rs`).

use crate::value::abi_types::UpdateCallbacks;
use crate::value::mbyte::Position;
use core::ffi::c_void;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut};

macro_rules! upcall_export {
    // No argument can break the body, which is safe code.
    (safe $name:ident, ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        pub(crate) extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        upcall_export!("C-unwind" $name, ($($arg: $ty),*) -> $ret, $body);
    };
    // The Rust ABI is for a function that names a Rust type without a fixed layout, like `List`.
    ($abi:tt $name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern $abi fn $name($($arg: $ty),*) -> $ret {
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
upcall_export!(
    safe reovim_upcall_l2s_buffer_reset_title,
    (),
    super::buffer::reovim_buffer_reset_title()
);
upcall_export!(safe reovim_upcall_l2s_buffer_empty, (b: *mut c_void) -> bool, super::buffer::buf_is_empty(b));
upcall_export!(
    safe reovim_upcall_l2s_buffer_check_current,
    (),
    super::buffer_retired::reovim_buffer_check_current()
);
upcall_export!(safe reovim_upcall_l2s_buflist_findnr, (number: i32) -> *mut c_void, super::buffer_retired::buflist_findnr(number));
upcall_export!(safe reovim_upcall_l2s_do_modelines, (flags: i32), super::buffer_retired::do_modelines(flags));
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn reovim_upcall_l2s_maketitle() {
    super::buffer_retired::maketitle();
}
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn reovim_upcall_l2s_do_autochdir() {
    super::buffer_retired::do_autochdir();
}

// --- change ---
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn reovim_upcall_l2s_change_save_format(
    buffer: &mut LiveBufferMut<'_>,
) {
    super::change::change_save_format(buffer);
}
upcall_export!(safe reovim_upcall_l2s_change_line_marks, (line: i32, count: i32, delete: bool), super::change::reovim_change_line_marks(line, count, delete));
upcall_export!(safe reovim_upcall_l2s_change_modified, (buffer: *mut c_void), super::change::notify::reovim_change_modified(buffer));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2s_changed_lines(
    buf: LiveBuffer<'_>,
    lnum: i32,
    col: i32,
    lnume: i32,
    xtra: i32,
    do_buf_event: bool,
) {
    super::change::retired::changed_lines(buf.as_ptr(), lnum, col, lnume, xtra, do_buf_event);
}
upcall_export!(safe reovim_upcall_l2s_appended_lines_mark, (lnum: i32, count: i32), super::change::retired::appended_lines_mark(lnum, count));
upcall_export!(safe reovim_upcall_l2s_deleted_lines_mark, (lnum: i32, count: i32), super::change::retired::deleted_lines_mark(lnum, count));
upcall_export!(safe reovim_upcall_l2s_inserted_bytes, (lnum: i32, start_col: i32, old_col: i32, new_col: i32), super::change::retired::inserted_bytes(lnum, start_col, old_col, new_col));

// --- memline & memfile ---
upcall_export!(safe reovim_upcall_l2s_ml_get, (n: i32) -> *mut u8, super::memline::reovim_ml_get(n));
upcall_export!(reovim_upcall_l2s_ml_get_buf, (buf: *mut c_void, lnum: i32) -> *mut u8, super::memline::native::ml_get_buf(buf, lnum));
upcall_export!(reovim_upcall_l2s_ml_get_buf_len, (buf: *mut c_void, lnum: i32) -> i32, super::memline::native::ml_get_buf_len(buf, lnum));
upcall_export!(safe reovim_upcall_l2s_ml_delete_current, (n: i32, flags: i32) -> i32, super::memline::reovim_ml_delete_current(n, flags));
upcall_export!(reovim_upcall_l2s_ml_increment_skip, (p: *mut Position) -> i32, super::memline::reovim_ml_increment_skip(&mut *p));
upcall_export!(reovim_upcall_l2s_ml_decrement_skip, (p: *mut Position) -> i32, super::memline::reovim_ml_decrement_skip(&mut *p));

/// Lends line `lnum` of `buf`, without its NUL, to `read`, which does not read another line.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2s_ml_with_line(
    buf: reovim_base::typed_refs::LiveBuffer<'_>,
    lnum: i32,
    read: &mut dyn FnMut(&[u8]),
) {
    super::memline::with_buf_line(buf, lnum, read);
}

/// Adds `line` below line `n` of the current buffer; false when that is not possible.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2s_ml_append_current(n: i32, line: &core::ffi::CStr) -> bool {
    super::memline::append_current_terminated(n, line.to_bytes_with_nul())
}

/// Makes `text` line `n` of the current buffer; false when that is not possible.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2s_ml_replace_current(n: i32, text: &core::ffi::CStr) -> bool {
    super::memline::replace_current_line(n, text.to_bytes())
}

/// Makes `text` line `n` of `buf`; false when that is not possible.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2s_ml_replace_buf(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    text: &core::ffi::CStr,
) -> bool {
    super::memline::replace_line(buf, n, text.to_bytes())
}
upcall_export!(safe reovim_upcall_l2s_ml_recover, (checkext: bool), super::memline::native::ml_recover(checkext));

#[unsafe(export_name = "reovim_upcall_l2s_ml_forget_lines")]
pub(crate) extern "C-unwind" fn reovim_upcall_l2s_ml_forget_lines(buf: &mut LiveBufferMut<'_>) {
    super::memline::ml_forget_lines(buf);
}

#[unsafe(export_name = "reovim_upcall_l2s_ml_unloaded")]
pub(crate) extern "C-unwind" fn reovim_upcall_l2s_ml_unloaded(buf: &mut LiveBufferMut<'_>) {
    super::memline::ml_unloaded(buf);
}

#[unsafe(export_name = "reovim_upcall_l2s_ml_loads_again")]
pub(crate) extern "C-unwind" fn reovim_upcall_l2s_ml_loads_again(buf: &mut LiveBufferMut<'_>) {
    super::memline::ml_loads_again(buf);
}

#[unsafe(export_name = "reovim_upcall_l2s_ml_open")]
pub(crate) extern "C-unwind" fn reovim_upcall_l2s_ml_open(buf: &mut LiveBufferMut<'_>) -> bool {
    super::memline::lifecycle::open(buf)
}
#[unsafe(no_mangle)]
pub(crate) fn reovim_upcall_l2s_append_line_bytes(
    buffer: LiveBuffer<'_>,
    line: i32,
    text: &mut Vec<u8>,
) {
    super::memline::with_buf_line(buffer, line, |bytes| text.extend_from_slice(bytes));
}
/// Shows the names of the swap files.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2s_list_swap_files() {
    super::memline::native::swap_files(None);
}
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn reovim_upcall_l2s_storage_open_file(
    buffer: &mut LiveBufferMut<'_>,
) {
    super::memline::lifecycle::open_file(buffer);
}
upcall_export!(safe reovim_upcall_l2s_storage_all, (mode: i32, delete: bool), super::memline::lifecycle::reovim_storage_all(mode, delete));
upcall_export!(safe reovim_upcall_l2s_storage_set_flags, (b: *mut c_void), super::memline::lifecycle::reovim_storage_set_flags(b));
upcall_export!(safe reovim_upcall_l2s_storage_set_name, (b: &mut LiveBufferMut<'_>), super::memline::lifecycle::set_name(b));
upcall_export!(safe reovim_upcall_l2s_storage_close, (b: &mut LiveBufferMut<'_>, delete: bool), super::memline::lifecycle::close(b, delete));
upcall_export!(safe reovim_upcall_l2s_storage_update_header, (b: &mut LiveBufferMut<'_>, what: i32), super::memline::lifecycle::update_header(b, super::memline::lifecycle::HeaderUpdateKind::from_raw(what)));
upcall_export!(safe reovim_upcall_l2s_ml_close_all, (del_file: bool), super::memline::lifecycle::close_all(del_file));
upcall_export!(
    safe reovim_upcall_l2s_ml_close_notmod,
    (),
    super::memline::lifecycle::close_notmod()
);
upcall_export!(safe reovim_upcall_l2s_ml_sync_all, (check_file: i32, check_char: i32, dofsync: bool), super::memline::lifecycle::sync_all(check_file, check_char, dofsync));
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn reovim_upcall_l2s_mf_close_file(
    buffer: &mut LiveBufferMut<'_>,
    getlines: bool,
) {
    super::memfile::close_file(buffer, getlines);
}

// --- undo & updates ---
upcall_export!(safe reovim_upcall_l2s_undo_current_changed, () -> bool, super::undo::reovim_undo_current_changed());
upcall_export!(safe reovim_upcall_l2s_undo_sync, (force: bool), super::undo::reovim_undo_sync(force));
upcall_export!(safe reovim_upcall_l2s_undo_reread, (b: LiveBuffer<'_>), super::undo::file::read_for(b));
upcall_export!(safe reovim_upcall_l2s_buf_is_changed, (b: LiveBuffer<'_>) -> bool, super::undo::undo_buffer_changed(b));
upcall_export!(safe reovim_upcall_l2s_u_save, (top: i32, bot: i32) -> i32, super::undo::retired::entry_u_save(top, bot));
upcall_export!(safe reovim_upcall_l2s_u_savesub, (line: i32) -> i32, super::undo::retired::entry_u_savesub(line));
upcall_export!(safe reovim_upcall_l2s_update_unload, (b: &mut LiveBufferMut<'_>, reload: bool), super::updates::unload_live(b, reload));
upcall_export!(safe reovim_upcall_l2s_update_free, (b: &mut LiveBufferMut<'_>), super::updates::free_live(b));
upcall_export!(safe reovim_upcall_l2s_attach_listener, (buf: i32, cb: UpdateCallbacks) -> bool, super::updates::attach_listener(buf, cb));
/// The title or, with `icon`, the icon text that the UIs have.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2s_buffer_last_title(icon: bool) -> Option<std::ffi::CString> {
    super::buffer_retired::last_title(icon)
}
/// Keeps `text` as the title or the icon text; whether it is another one than before.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2s_buffer_change_last_title(
    icon: bool,
    text: Option<&core::ffi::CStr>,
) -> bool {
    super::buffer_retired::change_last_title(icon, text)
}
/// The number of a new buffer, and whether it was the last one.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2s_buffer_take_number() -> (i32, bool) {
    super::buffer_retired::take_buffer_number()
}
/// Puts the count of changes in the variables of `buffer`.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2s_buffer_init_tick(buffer: &LiveBufferMut<'_>) {
    super::buffer::init_changedtick(buffer);
}
/// Writes the swap file of `buffer` before its file is written.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2s_preserve_before_write(buffer: &mut LiveBufferMut<'_>, fsync: bool) {
    super::memline::lifecycle::preserve_before_write(buffer, fsync);
}
