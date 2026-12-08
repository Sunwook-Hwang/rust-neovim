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
use super::buffer::{reovim_buffer_highest_number, reovim_buffer_no_write, reovim_buffer_type};
use crate::value::window::frame;
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicI32, AtomicPtr, Ordering},
};
use reovim_base::typed_refs::BufferRef as TypedBufferRef;

use crate::decoration::ApiString;
use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_c_set_icon as ui_call_set_icon,
    reovim_upcall_l6u_c_set_title as ui_call_set_title,
};

#[inline]
fn bytes_as_api_string(bytes: &[u8]) -> ApiString {
    ApiString {
        data: bytes.as_ptr().cast_mut(),
        size: bytes.len(),
    }
}

/// `cstr_as_string()`
fn cstr_as_string(text: Option<&core::ffi::CStr>) -> ApiString {
    match text {
        None => ApiString {
            data: ptr::null_mut(),
            size: 0,
        },
        Some(cstr) => bytes_as_api_string(cstr.to_bytes()),
    }
}

#[inline]
fn no_write_error_text(kind: i32) -> Option<&'static core::ffi::CStr> {
    match kind {
        0 => Some(c"E948: Job still running (add ! to end the job)"),
        1 => Some(c"E37: No write since last change (add ! to override)"),
        2 => Some(c"E948: Job still running"),
        3 => Some(c"E37: No write since last change"),
        _ => None,
    }
}

// File-scope state of the retired file.

/// `static int buf_free_count = 0;` (number of times free_buffer() was called)
static buf_free_count: AtomicI32 = AtomicI32::new(0);
/// `static int top_file_num = 1;` (highest file number)
static top_file_num: AtomicI32 = AtomicI32::new(1);
/// `static char *lasttitle = NULL;`, `static char *lasticon = NULL;`
static lasttitle: AtomicPtr<u8> = AtomicPtr::new(ptr::null_mut());
static lasticon: AtomicPtr<u8> = AtomicPtr::new(ptr::null_mut());

// Helpers named by `reovim_window_host`.

/// `pmap_put(int)(&buffer_handles, number, buffer)`.
///
/// # Safety
/// `buffer` is a live `buf_T`.
pub unsafe extern "C" fn reovim_buffer_register(buffer: *mut c_void, number: i32) {
    let raw = TypedBufferRef::from_raw(buffer).map_or(ptr::null_mut(), TypedBufferRef::as_ptr);
    // SAFETY: `buffer_handles` is the main-thread global int->ptr map; `slot` points to a valid `*mut c_void` entry.
    unsafe {
        let empty: *mut c_void = ptr::null_mut();
        let slot = crate::maps::reovim_map_put_ref(
            crate::startup::globals_retired::buffer_handles
                .get()
                .cast::<crate::maps::Map>(),
            (&raw const number).cast(),
            size_of::<i32>(),
            0, // REOVIM_KIND_int
            size_of::<*mut c_void>(),
            (&raw const empty).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
        );
        *slot.cast::<*mut c_void>() = raw;
    }
}
pub extern "C" fn reovim_buffer_free_count() -> *mut i32 {
    buf_free_count.as_ptr()
}
pub extern "C" fn reovim_buffer_next_number() -> *mut i32 {
    top_file_num.as_ptr()
}
/// `CHECK_CURBUF`: a no-op unless `ABORT_ON_INTERNAL_ERROR`, which no build of this tree
/// defines.
pub extern "C" fn reovim_buffer_check_current() {}
pub extern "C" fn reovim_buffer_last_title_value(icon: bool) -> *mut *mut u8 {
    if icon {
        lasticon.as_ptr()
    } else {
        lasttitle.as_ptr()
    }
}

// The `static` callbacks of `reovim_storage_buffer_host`, ported; `buffer.rs` calls them directly.

/// `ui_call_set_icon(cstr_as_string(text))`
pub(super) unsafe extern "C" fn storage_icon(text: *const u8) {
    // SAFETY: Caller passes a valid NUL-terminated C string (or NULL) on the main thread.
    unsafe {
        let cstr = (!text.is_null()).then(|| core::ffi::CStr::from_ptr(text.cast()));
        ui_call_set_icon(cstr_as_string(cstr));
    }
}
/// `ui_call_set_title(cstr_as_string(text))`
pub(super) unsafe extern "C" fn storage_title(text: *const u8) {
    // SAFETY: Caller passes a valid NUL-terminated C string (or NULL) on the main thread.
    unsafe {
        let cstr = (!text.is_null()).then(|| core::ffi::CStr::from_ptr(text.cast()));
        ui_call_set_title(cstr_as_string(cstr));
    }
}
/// `reovim_storage_no_write_error`: `emsg(_(e_...))` for the four `kind`s.
pub(super) unsafe extern "C-unwind" fn storage_no_write_error(kind: i32) {
    let Some(text) = no_write_error_text(kind) else {
        return;
    };
    // SAFETY: `text` is a static NUL-terminated error message string.
    unsafe {
        crate::message::emsg(text.as_ptr().cast());
    }
}

pub(super) fn top_number_load() -> i32 {
    top_file_num.load(Ordering::Relaxed)
}
pub(super) fn free_count_load() -> i32 {
    buf_free_count.load(Ordering::Relaxed)
}

// Entry points on `reovim_storage_buffer_host`.

pub extern "C" fn get_highest_fnum() -> i32 {
    reovim_buffer_highest_number()
}
#[cfg(feature = "exitfree")]
pub use super::buffer::reovim_buffer_free_titles as free_titles;
pub use super::buffer::{
    reovim_buffer_alt_position as buflist_altfpos,
    reovim_buffer_current_no_write as no_write_message, reovim_buffer_dispatch as do_buffer,
    reovim_buffer_empty as buf_is_empty, reovim_buffer_find_line as buflist_findlnum,
    reovim_buffer_increment_tick as buf_inc_changedtick, reovim_buffer_otherfile as otherfile,
    reovim_buffer_reference as set_bufref, reovim_buffer_reset_title as resettitle,
};

/// # Safety
/// Pinned C contract of `no_write_message_nobang`.
pub unsafe extern "C-unwind" fn no_write_message_nobang(buffer: *mut c_void) {
    // SAFETY: Caller passes a valid `buf_T*` (or NULL, handled by `reovim_buffer_no_write`).
    unsafe { reovim_buffer_no_write(buffer, false) }
}
macro_rules! buffer_type {
    ($($name:ident = $kind:literal,)*) => {$(
        /// # Safety
        /// `buffer` is NULL or a live `buf_T`.
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C" fn $name(buffer: *mut c_void) -> bool {
            // SAFETY: Caller passes NULL or a live `buf_T*`; `$kind` is a valid buffer type discriminant.
            unsafe { reovim_buffer_type(buffer, $kind) }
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
#[cfg(windows)]
pub use frame::reovim_buflist_slash_adjust as buflist_slash_adjust;
pub use frame::{
    reovim_bt_dontwrite as bt_dontwrite, reovim_bt_dontwrite_msg as bt_dontwrite_msg,
    reovim_bt_nofilename as bt_nofilename, reovim_buf_clear_file as buf_clear_file,
    reovim_buf_close_terminal as buf_close_terminal, reovim_buf_ensure_loaded as buf_ensure_loaded,
    reovim_buf_freeall as buf_freeall, reovim_buf_hide as buf_hide,
    reovim_buf_name_changed as buf_name_changed, reovim_buf_open_scratch as buf_open_scratch,
    reovim_buf_spname as buf_spname, reovim_buf_valid as buf_valid,
    reovim_buflist_add as buflist_add, reovim_buflist_findfmark as buflist_findfmark,
    reovim_buflist_findname as buflist_findname,
    reovim_buflist_findname_exp as buflist_findname_exp, reovim_buflist_findnr as buflist_findnr,
    reovim_buflist_findpat as buflist_findpat, reovim_buflist_getfile as buflist_getfile,
    reovim_buflist_new as buflist_new, reovim_bufref_valid as bufref_valid,
    reovim_close_buffer as close_buffer, reovim_col_print as col_print,
    reovim_do_autochdir as do_autochdir, reovim_do_bufdel as do_bufdel,
    reovim_do_modelines as do_modelines, reovim_fileinfo as fileinfo,
    reovim_fname_expand as fname_expand, reovim_get_winopts as get_winopts,
    reovim_goto_buffer as goto_buffer, reovim_maketitle as maketitle,
    reovim_no_write_message_buf as no_write_message_buf, reovim_open_buffer as open_buffer,
    reovim_setaltfname as setaltfname, reovim_setfname as setfname,
};

/// Ex command handler discovered by `build_codegen/ex_cmds.rs`.
///
/// # Safety
/// Pinned C contract of `buflist_list`.
pub unsafe extern "C" fn buflist_list(args: *mut c_void) {
    // SAFETY: Caller passes a valid `exarg_T*` on the main thread.
    unsafe { frame::reovim_buflist_list(args) }
}

/// Ex command handler discovered by `build_codegen/ex_cmds.rs`.
///
/// # Safety
/// Pinned C contract of `ex_buffer_all`.
pub unsafe extern "C" fn ex_buffer_all(args: *mut c_void) {
    // SAFETY: Caller passes a valid `exarg_T*` on the main thread.
    unsafe { frame::reovim_ex_buffer_all(args) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_as_api_string_preserves_slice_ptr_and_len() {
        let empty = bytes_as_api_string(b"");
        assert_eq!(empty.size, 0);

        let title = b"rvim - notes.md";
        let api = bytes_as_api_string(title);
        assert_eq!(api.size, title.len());
        assert_eq!(api.data, title.as_ptr().cast_mut());
    }

    #[test]
    fn no_write_error_text_covers_all_four_kinds_and_rejects_unknown() {
        assert_eq!(
            no_write_error_text(0),
            Some(c"E948: Job still running (add ! to end the job)")
        );
        assert_eq!(
            no_write_error_text(1),
            Some(c"E37: No write since last change (add ! to override)")
        );
        assert_eq!(no_write_error_text(2), Some(c"E948: Job still running"));
        assert_eq!(
            no_write_error_text(3),
            Some(c"E37: No write since last change")
        );
        assert_eq!(no_write_error_text(-1), None);
        assert_eq!(no_write_error_text(4), None);
    }
}
