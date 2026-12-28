//! Retired `buffer.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`top_file_num`, `lasttitle`, `lasticon`), the `reovim_buffer_*`
//! helpers `reovim_window_host` (eval/window.c) still names, the three `static` callbacks of
//! `reovim_storage_buffer_host`, and that host table itself.
//! Every entry point calls the Rust kernel with the host table the C wrapper passed:
//! `reovim_window_host` for the `value::window` kernels, `reovim_storage_buffer_host` for the
//! `storage::buffer` ones. The C helpers `reovim_buffer_init_tick`, `_sort_list`,
//! `_sort_completions` and `_in_use_error` are not ported: nothing names them any more.
#![allow(non_upper_case_globals, non_snake_case)]
use super::buffer::reovim_buffer_highest_number;
use crate::value::window::frame;
use core::{
    cell::RefCell,
    ffi::{CStr, c_void},
    sync::atomic::{AtomicI32, Ordering},
};
use reovim_base::typed_refs::{BufferTypeKind, LiveBuffer};
use std::ffi::CString;

use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_c_set_icon as ui_call_set_icon,
    reovim_upcall_l6u_c_set_title as ui_call_set_title,
};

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

/// `static int top_file_num = 1;` (highest file number)
static top_file_num: AtomicI32 = AtomicI32::new(1);
thread_local! {
    /// The title and the icon text that the UIs have: `lasttitle` and `lasticon`.
    static LAST_TITLES: RefCell<[Option<CString>; 2]> = const { RefCell::new([None, None]) };
}

// Helpers named by `reovim_window_host`.

/// The number of a new buffer, and whether it was the last one: they begin again at 1 then.
pub(crate) fn take_buffer_number() -> (i32, bool) {
    let number = top_file_num.load(Ordering::Relaxed);
    let next = number.wrapping_add(1);
    top_file_num.store(if next < 0 { 1 } else { next }, Ordering::Relaxed);
    (number, next < 0)
}
/// `CHECK_CURBUF`: a no-op unless `ABORT_ON_INTERNAL_ERROR`, which no build of this tree
/// defines.
pub extern "C" fn reovim_buffer_check_current() {}
/// The title or, with `icon`, the icon text that the UIs have.
pub(crate) fn last_title(icon: bool) -> Option<CString> {
    LAST_TITLES.with_borrow(|titles| titles[usize::from(icon)].clone())
}
/// Keeps `text` as the title or the icon text; whether it is another one than before.
pub(crate) fn change_last_title(icon: bool, text: Option<&CStr>) -> bool {
    LAST_TITLES.with_borrow_mut(|titles| {
        let last = &mut titles[usize::from(icon)];
        let differs = last.as_deref() != text;
        if differs {
            *last = text.map(CStr::to_owned);
        }
        differs
    })
}

// The `static` callbacks of `reovim_storage_buffer_host`, ported; `buffer.rs` calls them directly.

/// `ui_call_set_icon(cstr_as_string(text))`
pub(super) fn storage_icon(text: Option<&core::ffi::CStr>) {
    ui_call_set_icon(text);
}
/// `ui_call_set_title(cstr_as_string(text))`
pub(super) fn storage_title(text: Option<&core::ffi::CStr>) {
    ui_call_set_title(text);
}
/// `reovim_storage_no_write_error`: `emsg(_(e_...))` for the four `kind`s.
pub(super) fn storage_no_write_error(kind: i32) {
    let Some(text) = no_write_error_text(kind) else {
        return;
    };
    crate::message::emsg_cstr(text);
}

pub(super) fn top_number_load() -> i32 {
    top_file_num.load(Ordering::Relaxed)
}

// Entry points on `reovim_storage_buffer_host`.

pub extern "C" fn get_highest_fnum() -> i32 {
    reovim_buffer_highest_number()
}
pub use super::buffer::{
    reovim_buffer_alt_position as buflist_altfpos,
    reovim_buffer_current_no_write as no_write_message, reovim_buffer_dispatch as do_buffer,
    reovim_buffer_empty as buf_is_empty, reovim_buffer_find_line as buflist_findlnum,
    reovim_buffer_increment_tick as buf_inc_changedtick, reovim_buffer_otherfile as otherfile,
    reovim_buffer_reset_title as resettitle,
};

macro_rules! buffer_type {
    ($($name:ident = $kind:ident,)*) => {$(
        /// # Safety
        /// `buffer` is NULL or a live `buf_T`.
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C" fn $name(buffer: *mut c_void) -> bool {
            LiveBuffer::find(buffer)
                .is_some_and(|buffer| buffer.has_type(BufferTypeKind::$kind))
        }
    )*};
}
buffer_type! {
    bt_help = Help,
    bt_normal = Normal,
    bt_quickfix = Quickfix,
    bt_terminal = Terminal,
    bt_prompt = Prompt,
    bt_nofile = Nofile,
}
#[cfg(windows)]
pub use frame::reovim_buflist_slash_adjust as buflist_slash_adjust;
pub use frame::{
    bt_dontwrite, bt_dontwrite_msg, bt_nofilename_opt as bt_nofilename, buf_clear_file,
    buf_close_terminal, buf_ensure_loaded, buf_freeall, buf_hide, buf_name_changed,
    buf_open_scratch, buf_spname, buflist_add, buflist_findfmark, buflist_findname,
    buflist_findname_exp, buflist_findpat, buflist_new, close_buffer, do_bufdel, fname_expand,
    get_winopts, no_write_message_buf, open_buffer, reovim_buf_valid as buf_valid,
    reovim_buflist_findnr as buflist_findnr, reovim_buflist_getfile as buflist_getfile,
    reovim_col_print as col_print, reovim_do_autochdir as do_autochdir,
    reovim_do_modelines as do_modelines, reovim_fileinfo as fileinfo,
    reovim_goto_buffer as goto_buffer, reovim_maketitle as maketitle, setaltfname, setfname,
};

#[cfg(test)]
mod tests {
    use super::*;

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
