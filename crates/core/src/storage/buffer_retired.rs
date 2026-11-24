//! Retired `buffer.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`top_file_num`, `buf_free_count`, `lasttitle`, `lasticon`), the `reovim_buffer_*`
//! helpers `reovim_window_host` (eval/window.c) still names, the three `static` callbacks of
//! `reovim_storage_buffer_host`, and that host table itself.
//! Every entry point calls the Rust kernel with the host table the C wrapper passed:
//! `reovim_window_host` for the `value::window` kernels, `reovim_storage_buffer_host` for the
//! `storage::buffer` ones. The C helpers `reovim_buffer_init_tick`, `_sort_list`,
//! `_sort_completions` and `_in_use_error` are not ported: nothing names them any more.
//! `tests/storage_retired_buffer_verify.py` checks the table and the helpers against the
//! original C definitions.
#![allow(non_upper_case_globals, non_snake_case)]
use super::buffer::{
    Host, Reference, reovim_buffer_alt_position, reovim_buffer_current_no_write,
    reovim_buffer_dispatch, reovim_buffer_empty, reovim_buffer_find_line,
    reovim_buffer_highest_number, reovim_buffer_increment_tick, reovim_buffer_no_write,
    reovim_buffer_otherfile, reovim_buffer_reference, reovim_buffer_reset_title,
    reovim_buffer_type,
};
use super::memline::native::REOVIM_MEMLINE_HOST;
use crate::host_tables::window as window_host;
use crate::value::window::{BufferRef, frame, reovim_window_host};
use core::{ffi::c_void, ptr};

unsafe extern "C" {
    fn ui_call_set_icon(icon: NativeString);
    fn ui_call_set_title(title: NativeString);
}

/// API `String` (`{ char *data; size_t size; }`), passed by value to the `ui_call_*` events.
#[repr(C)]
struct NativeString {
    data: *const u8,
    size: usize,
}
/// `cstr_as_string()`
unsafe fn cstr_as_string(text: *const u8) -> NativeString {
    NativeString {
        data: text,
        size: if text.is_null() {
            0
        } else {
            unsafe { core::ffi::CStr::from_ptr(text.cast()).count_bytes() }
        },
    }
}

fn storage() -> *const Host {
    &raw const reovim_storage_buffer_host.0
}

// File-scope state of the retired file.

/// `static int buf_free_count = 0;` (number of times free_buffer() was called)
static mut buf_free_count: i32 = 0;
/// `static int top_file_num = 1;` (highest file number)
static mut top_file_num: i32 = 1;
/// `static char *lasttitle = NULL;`, `static char *lasticon = NULL;`
static mut lasttitle: *mut u8 = ptr::null_mut();
static mut lasticon: *mut u8 = ptr::null_mut();

// Helpers named by `reovim_window_host`.

/// `pmap_put(int)(&buffer_handles, number, buffer)`.
///
/// # Safety
/// `buffer` is a live `buf_T`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_buffer_register(buffer: *mut c_void, number: i32) {
    unsafe {
        let empty: *mut c_void = ptr::null_mut();
        let slot = crate::maps::reovim_map_put_ref(
            crate::api::helpers::reovim_api_helpers_host.buffer_handles,
            (&raw const number).cast(),
            size_of::<i32>(),
            0, // REOVIM_KIND_int
            size_of::<*mut c_void>(),
            (&raw const empty).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            crate::garray::array_host(),
        );
        *slot.cast::<*mut c_void>() = buffer;
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_buffer_free_count() -> *mut i32 {
    &raw mut buf_free_count
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_buffer_next_number() -> *mut i32 {
    &raw mut top_file_num
}
/// `CHECK_CURBUF`: a no-op unless `ABORT_ON_INTERNAL_ERROR`, which no build of this tree
/// defines.
#[unsafe(no_mangle)]
pub extern "C" fn reovim_buffer_check_current() {}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_buffer_last_title_value(icon: bool) -> *mut *mut u8 {
    if icon {
        &raw mut lasticon
    } else {
        &raw mut lasttitle
    }
}

// The `static` callbacks of `reovim_storage_buffer_host`, ported.

/// `ui_call_set_icon(cstr_as_string(text))`
unsafe extern "C" fn storage_icon(text: *const u8) {
    unsafe { ui_call_set_icon(cstr_as_string(text)) }
}
/// `ui_call_set_title(cstr_as_string(text))`
unsafe extern "C" fn storage_title(text: *const u8) {
    unsafe { ui_call_set_title(cstr_as_string(text)) }
}
/// `reovim_storage_no_write_error`: `emsg(_(e_...))` for the four `kind`s.
unsafe extern "C-unwind" fn storage_no_write_error(kind: i32) {
    let text: &core::ffi::CStr = match kind {
        0 => c"E948: Job still running (add ! to end the job)",
        1 => c"E37: No write since last change (add ! to override)",
        2 => c"E948: Job still running",
        3 => c"E37: No write since last change",
        _ => return,
    };
    unsafe {
        crate::message::emsg(text.as_ptr().cast());
    }
}

#[repr(transparent)]
pub struct StorageBufferHost(Host);
// SAFETY: the table is never written; it only holds addresses of immutable tables, the
// state above and functions.
unsafe impl Sync for StorageBufferHost {}

#[unsafe(export_name = "reovim_storage_buffer_host")]
pub static reovim_storage_buffer_host: StorageBufferHost = StorageBufferHost(Host {
    window: &raw const reovim_window_host,
    memline: &raw const REOVIM_MEMLINE_HOST.0,
    // &reovim_allocation_host, as the memline table names it.
    allocation: REOVIM_MEMLINE_HOST.0.allocation,
    top_number: &raw const top_file_num,
    free_count: &raw const buf_free_count,
    // offsetof(buf_T, changedtick_di), offsetof(buf_T, b_p_channel)
    changedtick: 216,
    channel: 10176,
    force: 1, // DOBUF_FORCEIT
    job_running: crate::event::channel::reovim_channel_job_running_native,
    error: storage_no_write_error,
    icon: storage_icon,
    title: storage_title,
});

// Entry points on `reovim_storage_buffer_host`.

#[unsafe(export_name = "get_highest_fnum")]
pub extern "C" fn get_highest_fnum() -> i32 {
    unsafe { reovim_buffer_highest_number(storage()) }
}
/// # Safety
/// Pinned C contract of `set_bufref`.
#[unsafe(export_name = "set_bufref")]
pub unsafe extern "C" fn set_bufref(reference: *mut Reference, buffer: *mut c_void) {
    unsafe { reovim_buffer_reference(reference, buffer, storage()) }
}
/// # Safety
/// Pinned C contract of `do_buffer`.
#[unsafe(export_name = "do_buffer")]
pub unsafe extern "C" fn do_buffer(
    action: i32,
    start: i32,
    direction: i32,
    count: i32,
    force: i32,
) -> i32 {
    unsafe { reovim_buffer_dispatch(action, start, direction, count, force, storage()) }
}
/// # Safety
/// Pinned C contract of `no_write_message`.
#[unsafe(export_name = "no_write_message")]
pub unsafe extern "C-unwind" fn no_write_message() {
    unsafe { reovim_buffer_current_no_write(storage()) }
}
/// # Safety
/// Pinned C contract of `no_write_message_nobang`.
#[unsafe(export_name = "no_write_message_nobang")]
pub unsafe extern "C-unwind" fn no_write_message_nobang(buffer: *mut c_void) {
    unsafe { reovim_buffer_no_write(buffer, false, storage()) }
}
/// # Safety
/// Pinned C contract of `buflist_findlnum`.
#[unsafe(export_name = "buflist_findlnum")]
pub unsafe extern "C" fn buflist_findlnum(buffer: *mut c_void) -> i32 {
    unsafe { reovim_buffer_find_line(buffer, storage()) }
}
/// # Safety
/// Pinned C contract of `buflist_altfpos`.
#[unsafe(export_name = "buflist_altfpos")]
pub unsafe extern "C" fn buflist_altfpos(win: *mut c_void) {
    unsafe { reovim_buffer_alt_position(win, storage()) }
}
/// # Safety
/// Pinned C contract of `otherfile`.
#[unsafe(export_name = "otherfile")]
pub unsafe extern "C" fn otherfile(name: *mut u8) -> bool {
    unsafe { reovim_buffer_otherfile(name, storage()) }
}
/// # Safety
/// Pinned C contract of `resettitle`.
#[unsafe(export_name = "resettitle")]
pub unsafe extern "C" fn resettitle() {
    unsafe { reovim_buffer_reset_title(storage()) }
}
/// `#if defined(EXITFREE)` in C.
///
/// # Safety
/// Pinned C contract of `free_titles`.
#[cfg(feature = "exitfree")]
#[unsafe(export_name = "free_titles")]
pub unsafe extern "C" fn free_titles() {
    unsafe { super::buffer::reovim_buffer_free_titles(storage()) }
}
macro_rules! buffer_type {
    ($($name:ident = $kind:literal,)*) => {$(
        /// # Safety
        /// `buffer` is NULL or a live `buf_T`.
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C" fn $name(buffer: *mut c_void) -> bool {
            unsafe { reovim_buffer_type(buffer, $kind, storage()) }
        }
    )*};
}
buffer_type! {
    bt_help = 0,
    bt_normal = 1,
    bt_quickfix = 2,
    bt_terminal = 3,
    bt_prompt = 4,
    bt_nofile = 5,
}
/// # Safety
/// Pinned C contract of `buf_is_empty`.
#[unsafe(export_name = "buf_is_empty")]
pub unsafe extern "C-unwind" fn buf_is_empty(buffer: *mut c_void) -> bool {
    unsafe { reovim_buffer_empty(buffer, storage()) }
}
/// # Safety
/// Pinned C contract of `buf_inc_changedtick`.
#[unsafe(export_name = "buf_inc_changedtick")]
pub unsafe extern "C" fn buf_inc_changedtick(buffer: *mut c_void) {
    unsafe { reovim_buffer_increment_tick(buffer, storage()) }
}

// Entry points on `reovim_window_host`.
/// # Safety
/// Pinned C contract of `calc_percentage`.
#[unsafe(export_name = "calc_percentage")]
pub unsafe extern "C" fn calc_percentage(part: i64, whole: i64) -> i32 {
    unsafe { frame::reovim_calc_percentage(part, whole, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_ensure_loaded`.
#[unsafe(export_name = "buf_ensure_loaded")]
pub unsafe extern "C" fn buf_ensure_loaded(buffer: *mut c_void) -> bool {
    unsafe { frame::reovim_buf_ensure_loaded(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `open_buffer`.
#[unsafe(export_name = "open_buffer")]
pub unsafe extern "C" fn open_buffer(stdin: bool, args: *mut c_void, flags: i32) -> i32 {
    unsafe { frame::reovim_open_buffer(stdin, args, flags, window_host()) }
}
/// # Safety
/// Pinned C contract of `bufref_valid`.
#[unsafe(export_name = "bufref_valid")]
pub unsafe extern "C" fn bufref_valid(reference: *mut BufferRef) -> bool {
    unsafe { frame::reovim_bufref_valid(reference, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_valid`.
#[unsafe(export_name = "buf_valid")]
pub unsafe extern "C" fn buf_valid(buffer: *mut c_void) -> bool {
    unsafe { frame::reovim_buf_valid(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_close_terminal`.
#[unsafe(export_name = "buf_close_terminal")]
pub unsafe extern "C" fn buf_close_terminal(buffer: *mut c_void) {
    unsafe { frame::reovim_buf_close_terminal(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `close_buffer`.
#[unsafe(export_name = "close_buffer")]
pub unsafe extern "C" fn close_buffer(
    window: *mut c_void,
    buffer: *mut c_void,
    action: i32,
    abort_if_last: bool,
    ignore_abort: bool,
) -> bool {
    unsafe {
        frame::reovim_close_buffer(
            window,
            buffer,
            action,
            abort_if_last,
            ignore_abort,
            window_host(),
        )
    }
}
/// # Safety
/// Pinned C contract of `buf_clear_file`.
#[unsafe(export_name = "buf_clear_file")]
pub unsafe extern "C" fn buf_clear_file(buffer: *mut c_void) {
    unsafe { frame::reovim_buf_clear_file(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_clear`.
#[unsafe(export_name = "buf_clear")]
pub unsafe extern "C" fn buf_clear() {
    unsafe { frame::reovim_buf_clear(window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_freeall`.
#[unsafe(export_name = "buf_freeall")]
pub unsafe extern "C" fn buf_freeall(buffer: *mut c_void, flags: i32) {
    unsafe { frame::reovim_buf_freeall(buffer, flags, window_host()) }
}
/// # Safety
/// Pinned C contract of `goto_buffer`.
#[unsafe(export_name = "goto_buffer")]
pub unsafe extern "C" fn goto_buffer(args: *mut c_void, start: i32, direction: i32, count: i32) {
    unsafe { frame::reovim_goto_buffer(args, start, direction, count, window_host()) }
}
/// # Safety
/// Pinned C contract of `handle_swap_exists`.
#[unsafe(export_name = "handle_swap_exists")]
pub unsafe extern "C" fn handle_swap_exists(old_buffer: *mut BufferRef) {
    unsafe { frame::reovim_handle_swap_exists(old_buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `do_bufdel`.
#[unsafe(export_name = "do_bufdel")]
pub unsafe extern "C" fn do_bufdel(
    command: i32,
    argument: *mut u8,
    address_count: i32,
    first_number: i32,
    last_number: i32,
    force: i32,
) -> *mut u8 {
    unsafe {
        frame::reovim_do_bufdel(
            command,
            argument,
            address_count,
            first_number,
            last_number,
            force,
            window_host(),
        )
    }
}
/// # Safety
/// Pinned C contract of `set_curbuf`.
#[unsafe(export_name = "set_curbuf")]
pub unsafe extern "C" fn set_curbuf(buffer: *mut c_void, action: i32, update_jumplist: bool) {
    unsafe { frame::reovim_set_curbuf(buffer, action, update_jumplist, window_host()) }
}
/// # Safety
/// Pinned C contract of `do_autochdir`.
#[unsafe(export_name = "do_autochdir")]
pub unsafe extern "C" fn do_autochdir() {
    unsafe { frame::reovim_do_autochdir(window_host()) }
}
/// # Safety
/// Pinned C contract of `no_write_message_buf`.
#[unsafe(export_name = "no_write_message_buf")]
pub unsafe extern "C" fn no_write_message_buf(buffer: *mut c_void) {
    unsafe { frame::reovim_no_write_message_buf(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `buflist_new`.
#[unsafe(export_name = "buflist_new")]
pub unsafe extern "C" fn buflist_new(
    full: *mut u8,
    short: *mut u8,
    line: i32,
    flags: i32,
) -> *mut c_void {
    unsafe { frame::reovim_buflist_new(full, short, line, flags, window_host()) }
}
/// # Safety
/// Pinned C contract of `curbuf_reusable`.
#[unsafe(export_name = "curbuf_reusable")]
pub unsafe extern "C" fn curbuf_reusable() -> bool {
    unsafe { frame::reovim_curbuf_reusable(window_host()) }
}
/// # Safety
/// Pinned C contract of `free_buf_options`.
#[unsafe(export_name = "free_buf_options")]
pub unsafe extern "C" fn free_buf_options(buffer: *mut c_void, free_file: bool) {
    unsafe { frame::reovim_free_buf_options(buffer, free_file, window_host()) }
}
/// # Safety
/// Pinned C contract of `buflist_getfile`.
#[unsafe(export_name = "buflist_getfile")]
pub unsafe extern "C" fn buflist_getfile(number: i32, line: i32, options: i32, force: i32) -> i32 {
    unsafe { frame::reovim_buflist_getfile(number, line, options, force, window_host()) }
}
/// # Safety
/// Pinned C contract of `buflist_findname_exp`.
#[unsafe(export_name = "buflist_findname_exp")]
pub unsafe extern "C" fn buflist_findname_exp(filename: *mut u8) -> *mut c_void {
    unsafe { frame::reovim_buflist_findname_exp(filename, window_host()) }
}
/// # Safety
/// Pinned C contract of `buflist_findname`.
#[unsafe(export_name = "buflist_findname")]
pub unsafe extern "C" fn buflist_findname(filename: *mut u8) -> *mut c_void {
    unsafe { frame::reovim_buflist_findname(filename, window_host()) }
}
/// # Safety
/// Pinned C contract of `buflist_findpat`.
#[unsafe(export_name = "buflist_findpat")]
pub unsafe extern "C" fn buflist_findpat(
    pattern: *const u8,
    pattern_end: *const u8,
    unlisted: bool,
    diffmode: bool,
    current_tab_only: bool,
) -> i32 {
    unsafe {
        frame::reovim_buflist_findpat(
            pattern,
            pattern_end,
            unlisted,
            diffmode,
            current_tab_only,
            window_host(),
        )
    }
}
/// # Safety
/// Pinned C contract of `ExpandBufnames`.
#[unsafe(export_name = "ExpandBufnames")]
pub unsafe extern "C" fn ExpandBufnames(
    pattern: *mut u8,
    count_out: *mut i32,
    files: *mut *mut *mut u8,
    options: i32,
) -> i32 {
    unsafe { frame::reovim_ExpandBufnames(pattern, count_out, files, options, window_host()) }
}
/// # Safety
/// Pinned C contract of `buflist_findnr`.
#[unsafe(export_name = "buflist_findnr")]
pub unsafe extern "C" fn buflist_findnr(number: i32) -> *mut c_void {
    unsafe { frame::reovim_buflist_findnr(number, window_host()) }
}
#[unsafe(export_name = "buflist_nr2name")]
pub unsafe extern "C" fn buflist_nr2name(number: i32, full: i32, help: i32) -> *mut u8 {
    unsafe { frame::reovim_buflist_nr2name(number, full, help, window_host()) }
}
/// # Safety
/// Pinned C contract of `buflist_setfpos`.
#[unsafe(export_name = "buflist_setfpos")]
pub unsafe extern "C" fn buflist_setfpos(
    buffer: *mut c_void,
    window: *mut c_void,
    line: i32,
    col: i32,
    copy_options: bool,
) {
    unsafe { frame::reovim_buflist_setfpos(buffer, window, line, col, copy_options, window_host()) }
}
/// # Safety
/// Pinned C contract of `get_winopts`.
#[unsafe(export_name = "get_winopts")]
pub unsafe extern "C" fn get_winopts(buffer: *mut c_void) {
    unsafe { frame::reovim_get_winopts(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `buflist_findfmark`.
#[unsafe(export_name = "buflist_findfmark")]
pub unsafe extern "C" fn buflist_findfmark(buffer: *mut c_void) -> *mut c_void {
    unsafe { frame::reovim_buflist_findfmark(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `buflist_list`.
#[unsafe(export_name = "buflist_list")]
pub unsafe extern "C" fn buflist_list(args: *mut c_void) {
    unsafe { frame::reovim_buflist_list(args, window_host()) }
}
/// # Safety
/// Pinned C contract of `buflist_name_nr`.
#[unsafe(export_name = "buflist_name_nr")]
pub unsafe extern "C" fn buflist_name_nr(number: i32, name: *mut *mut u8, line: *mut i32) -> i32 {
    unsafe { frame::reovim_buflist_name_nr(number, name, line, window_host()) }
}
/// # Safety
/// Pinned C contract of `setfname`.
#[unsafe(export_name = "setfname")]
pub unsafe extern "C" fn setfname(
    buffer: *mut c_void,
    full: *mut u8,
    short: *mut u8,
    message: bool,
) -> i32 {
    unsafe { frame::reovim_setfname(buffer, full, short, message, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_set_name`.
#[unsafe(export_name = "buf_set_name")]
pub unsafe extern "C" fn buf_set_name(number: i32, name: *mut u8) {
    unsafe { frame::reovim_buf_set_name(number, name, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_name_changed`.
#[unsafe(export_name = "buf_name_changed")]
pub unsafe extern "C" fn buf_name_changed(buffer: *mut c_void) {
    unsafe { frame::reovim_buf_name_changed(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `setaltfname`.
#[unsafe(export_name = "setaltfname")]
pub unsafe extern "C" fn setaltfname(full: *mut u8, short: *mut u8, line: i32) -> *mut c_void {
    unsafe { frame::reovim_setaltfname(full, short, line, window_host()) }
}
/// # Safety
/// Pinned C contract of `getaltfname`.
#[unsafe(export_name = "getaltfname")]
pub unsafe extern "C" fn getaltfname(message: bool) -> *mut u8 {
    unsafe { frame::reovim_getaltfname(message, window_host()) }
}
/// # Safety
/// Pinned C contract of `buflist_add`.
#[unsafe(export_name = "buflist_add")]
pub unsafe extern "C" fn buflist_add(filename: *mut u8, flags: i32) -> i32 {
    unsafe { frame::reovim_buflist_add(filename, flags, window_host()) }
}
/// `#if defined(BACKSLASH_IN_FILENAME)` (MSWIN) in C.
#[cfg(windows)]
/// # Safety
/// Pinned C contract of `buflist_slash_adjust`.
#[unsafe(export_name = "buflist_slash_adjust")]
pub unsafe extern "C" fn buflist_slash_adjust() {
    unsafe { frame::reovim_buflist_slash_adjust(window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_set_file_id`.
#[unsafe(export_name = "buf_set_file_id")]
pub unsafe extern "C" fn buf_set_file_id(buffer: *mut c_void) {
    unsafe { frame::reovim_buf_set_file_id(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `fileinfo`.
#[unsafe(export_name = "fileinfo")]
pub unsafe extern "C" fn fileinfo(full: i32, short_help: i32, dont_truncate: bool) {
    unsafe { frame::reovim_fileinfo(full, short_help, dont_truncate, window_host()) }
}
/// # Safety
/// Pinned C contract of `col_print`.
#[unsafe(export_name = "col_print")]
pub unsafe extern "C" fn col_print(
    buffer: *mut u8,
    capacity: usize,
    col: i32,
    virtual_col: i32,
) -> i32 {
    unsafe { frame::reovim_col_print(buffer, capacity, col, virtual_col, window_host()) }
}
/// # Safety
/// Pinned C contract of `maketitle`.
#[unsafe(export_name = "maketitle")]
pub unsafe extern "C" fn maketitle() {
    unsafe { frame::reovim_maketitle(window_host()) }
}
/// # Safety
/// Pinned C contract of `get_rel_pos`.
#[unsafe(export_name = "get_rel_pos")]
pub unsafe extern "C" fn get_rel_pos(window: *mut c_void, buffer: *mut u8, capacity: i32) -> i32 {
    unsafe { frame::reovim_get_rel_pos(window, buffer, capacity, window_host()) }
}
/// # Safety
/// Pinned C contract of `append_arg_number`.
#[unsafe(export_name = "append_arg_number")]
pub unsafe extern "C" fn append_arg_number(
    window: *mut c_void,
    buffer: *mut u8,
    capacity: usize,
) -> i32 {
    unsafe { frame::reovim_append_arg_number(window, buffer, capacity, window_host()) }
}
/// # Safety
/// Pinned C contract of `fname_expand`.
#[unsafe(export_name = "fname_expand")]
pub unsafe extern "C" fn fname_expand(
    buffer: *mut c_void,
    full: *mut *mut u8,
    short: *mut *mut u8,
) {
    unsafe { frame::reovim_fname_expand(buffer, full, short, window_host()) }
}
/// # Safety
/// Pinned C contract of `ex_buffer_all`.
#[unsafe(export_name = "ex_buffer_all")]
pub unsafe extern "C" fn ex_buffer_all(args: *mut c_void) {
    unsafe { frame::reovim_ex_buffer_all(args, window_host()) }
}
/// # Safety
/// Pinned C contract of `do_modelines`.
#[unsafe(export_name = "do_modelines")]
pub unsafe extern "C" fn do_modelines(flags: i32) {
    unsafe { frame::reovim_do_modelines(flags, window_host()) }
}
/// # Safety
/// Pinned C contract of `bt_nofilename`.
#[unsafe(export_name = "bt_nofilename")]
pub unsafe extern "C" fn bt_nofilename(buffer: *mut c_void) -> bool {
    unsafe { frame::reovim_bt_nofilename(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `bt_dontwrite`.
#[unsafe(export_name = "bt_dontwrite")]
pub unsafe extern "C" fn bt_dontwrite(buffer: *mut c_void) -> bool {
    unsafe { frame::reovim_bt_dontwrite(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `bt_dontwrite_msg`.
#[unsafe(export_name = "bt_dontwrite_msg")]
pub unsafe extern "C" fn bt_dontwrite_msg(buffer: *mut c_void) -> bool {
    unsafe { frame::reovim_bt_dontwrite_msg(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_hide`.
#[unsafe(export_name = "buf_hide")]
pub unsafe extern "C" fn buf_hide(buffer: *mut c_void) -> bool {
    unsafe { frame::reovim_buf_hide(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_spname`.
#[unsafe(export_name = "buf_spname")]
pub unsafe extern "C" fn buf_spname(buffer: *mut c_void) -> *mut u8 {
    unsafe { frame::reovim_buf_spname(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_get_fname`.
#[unsafe(export_name = "buf_get_fname")]
pub unsafe extern "C" fn buf_get_fname(buffer: *mut c_void) -> *const u8 {
    unsafe { frame::reovim_buf_get_fname(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `set_buflisted`.
#[unsafe(export_name = "set_buflisted")]
pub unsafe extern "C" fn set_buflisted(on: i32) {
    unsafe { frame::reovim_set_buflisted(on, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_contents_changed`.
#[unsafe(export_name = "buf_contents_changed")]
pub unsafe extern "C" fn buf_contents_changed(buffer: *mut c_void) -> bool {
    unsafe { frame::reovim_buf_contents_changed(buffer, window_host()) }
}
/// # Safety
/// Pinned C contract of `wipe_buffer`.
#[unsafe(export_name = "wipe_buffer")]
pub unsafe extern "C" fn wipe_buffer(buffer: *mut c_void, autocommands: bool) {
    unsafe { frame::reovim_wipe_buffer(buffer, autocommands, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_open_scratch`.
#[unsafe(export_name = "buf_open_scratch")]
pub unsafe extern "C" fn buf_open_scratch(number: i32, name: *mut u8) -> i32 {
    unsafe { frame::reovim_buf_open_scratch(number, name, window_host()) }
}
/// # Safety
/// Pinned C contract of `buf_set_changedtick`.
#[unsafe(export_name = "buf_set_changedtick")]
pub unsafe extern "C" fn buf_set_changedtick(buffer: *mut c_void, tick: i64) {
    unsafe { frame::reovim_buf_set_changedtick(buffer, tick, window_host()) }
}
/// # Safety
/// Pinned C contract of `read_buffer_into`.
#[unsafe(export_name = "read_buffer_into")]
pub unsafe extern "C" fn read_buffer_into(
    buffer: *mut c_void,
    start: i32,
    end: i32,
    builder: *mut c_void,
) {
    unsafe { frame::reovim_read_buffer_into(buffer, start, end, builder, window_host()) }
}
