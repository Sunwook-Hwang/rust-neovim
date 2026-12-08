//! Buffer replacement/append and window state preserve live autocmd boundaries.
use super::{Entry, List, Stack, properties, render, retired, window_state};
use crate::options::field;
use crate::{
    storage::memline::Lines,
    value::{ListItem, abi_types::AutoCommandSave, mbyte::Position},
};
use core::{ffi::c_void, ptr};
fn lines(b: *mut c_void) -> *mut Lines {
    // SAFETY: `b` is a live `buf_T*` on the editor main thread.
    unsafe { field(b, crate::storage::memline::LINES_OFFSET) }
}
/// # Safety
/// `l` is null or a live quickfix `List` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_buffer_title(l: *const List) {
    // SAFETY: Caller passes null or a valid `List` on the editor main thread.
    unsafe {
        if !l.is_null() && !(*l).title.is_null() {
            retired::set_internal_string_var(c"w:quickfix_title".as_ptr().cast(), (*l).title);
        }
    }
}
/// # Safety
/// `w` is a live quickfix `win_T*` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_buffer_goto(w: *mut c_void, n: i32) {
    // SAFETY: Caller passes a valid `win_T*` and restores `curwin`/`curbuf` before returning.
    unsafe {
        let old = *crate::value::window::host::current_win();
        *crate::value::window::host::current_win() = w;
        *crate::value::window::host::current_buf() =
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BUFFER)
                .cast();
        let pos = field::<Position>(
            *crate::value::window::host::current_win(),
            crate::value::window::host::win_cursor(),
        );
        (*pos).line = n;
        (*pos).col = 0;
        (*pos).extra = 0;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .field(reovim_state::typed_refs::win::CURSWANT) = 0;
        crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(
            *crate::value::window::host::current_win(),
        );
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
            *crate::value::window::host::current_win(),
            10,
        );
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
        *crate::value::window::host::current_win() = old;
        *crate::value::window::host::current_buf() =
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::current_win(),
            )
            .field(reovim_state::typed_refs::win::BUFFER)
            .cast();
    }
}
/// # Safety
/// `s` is a live quickfix/loclist `Stack` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_buffer_position(s: *mut Stack, old: i32) -> bool {
    // SAFETY: `s` is a valid `Stack` and `curwin`/`firstwin` are live on the editor thread.
    unsafe {
        let n = (*s).current_slot().map_or(0, |l| l.index);
        let w = properties::reovim_qf_find_window(s);
        if !w.is_null()
            && n <= (*lines(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
            ))
            .count
            && old != n
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::REDRAW_TOP) = old.min(n);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::REDRAW_BOT) = old.max(n);
            reovim_qf_buffer_goto(w, n);
        }
        !w.is_null()
    }
}
/// # Safety
/// `s` is a live quickfix/loclist `Stack` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_buffer_titles(s: *mut Stack) {
    // SAFETY: `s` is a valid `Stack` and tabpage/window chains are live on the editor thread.
    unsafe {
        let l = (*s).current_list_ptr();
        let saved = *crate::value::window::host::current_win();
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            let mut w = if tab == *crate::value::window::host::current_tab() {
                *crate::value::window::host::first_win()
            } else {
                *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                    .field(reovim_state::typed_refs::tab::FIRST)
                    .cast()
            };
            while !w.is_null() {
                if properties::reovim_qf_is_window(w, s) != 0 {
                    *crate::value::window::host::current_win() = w;
                    reovim_qf_buffer_title(l);
                }
                w = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            tab = *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .field(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
        *crate::value::window::host::current_win() = saved;
    }
}
/// # Safety
/// `l` is null or a live `List`, `b` is a live `buf_T*`, and `old` is null or an `Entry` in `l`.
pub unsafe extern "C" fn reovim_qf_buffer_fill(
    l: *mut List,
    b: *mut c_void,
    old: *mut Entry,
    win: i32,
) {
    // SAFETY: Caller passes valid quickfix list and buffer pointers on the editor thread.
    unsafe {
        let key = *retired::key_typed_ptr();
        if old.is_null() {
            if b != *crate::value::window::host::current_buf() {
                retired::internal_error(c"qf_fill_buffer()".as_ptr().cast());
                return;
            }
            if (*lines(*crate::value::window::host::current_buf())).flags & 1 == 0 {
                let total = (*lines(*crate::value::window::host::current_buf())).count;
                if crate::storage::memline::reovim_ml_delete_range(
                    *crate::value::window::host::current_buf(),
                    1,
                    total,
                    0,
                ) < total
                {
                    retired::internal_error(c"qf_fill_buffer()".as_ptr().cast());
                    return;
                }
            }
            let mut tab = *crate::value::window::host::first_tab();
            while !tab.is_null() {
                let mut w = if tab == *crate::value::window::host::current_tab() {
                    *crate::value::window::host::first_win()
                } else {
                    *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                        .field(reovim_state::typed_refs::tab::FIRST)
                        .cast()
                };
                while !w.is_null() {
                    if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::BUFFER)
                        == *crate::value::window::host::current_buf()
                    {
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::SKIPCOL) = 0;
                    }
                    w = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::NEXT)
                        .cast();
                }
                tab = *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                    .field(reovim_state::typed_refs::tab::NEXT)
                    .cast();
            }
            retired::u_clearallandblockfree(*crate::value::window::host::current_buf());
        }
        if !l.is_null() && !(*l).first.is_null() {
            let mut directory = [0u8; 4096];
            let (mut e, mut n) = if old.is_null() {
                ((*l).first, 0)
            } else {
                (
                    if (*old).next.is_null() {
                        old
                    } else {
                        (*old).next
                    },
                    (*lines(b)).count,
                )
            };
            let custom = render::reovim_qf_render_callback(l, win, n + 1, (*l).count);
            let mut item: *mut ListItem = if custom.is_null() {
                ptr::null_mut()
            } else {
                (*custom).first
            };
            let mut previous = -1;
            let mut invalid = false;
            while n < (*l).count {
                let mut text = ptr::null();
                if !item.is_null() && !invalid {
                    text = retired::tv_get_string_chk(&raw const (*item).value);
                    if text.is_null() {
                        invalid = true;
                    }
                }
                if render::reovim_qf_render_line(
                    l,
                    b,
                    n,
                    e,
                    directory.as_mut_ptr(),
                    text,
                    previous != (*e).buffer,
                ) == 0
                {
                    break;
                }
                previous = (*e).buffer;
                n += 1;
                e = (*e).next;
                if e.is_null() {
                    break;
                }
                if !item.is_null() {
                    item = (*item).next;
                }
            }
            if old.is_null() {
                crate::storage::memline::reovim_ml_delete_current(n + 1, 0);
            }
            render::scratch_clear();
        }
        retired::check_lnums(true);
        if old.is_null() {
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .field(reovim_state::typed_refs::buf::READ_LOCK) += 1;
            retired::reovim_qf_buffer_filetype();
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .field(reovim_state::typed_refs::buf::MODIFIABLE) = 0;
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .field(reovim_state::typed_refs::buf::KEEP_FILETYPE) = true;
            retired::reovim_qf_buffer_autocmd(0, *crate::value::window::host::current_buf());
            retired::reovim_qf_buffer_autocmd(1, *crate::value::window::host::current_buf());
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .field(reovim_state::typed_refs::buf::KEEP_FILETYPE) = false;
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .field(reovim_state::typed_refs::buf::READ_LOCK) -= 1;
            retired::redraw_curbuf_later(40);
        }
        *retired::key_typed_ptr() = key;
    }
}
/// # Safety
/// `s` is a live quickfix/loclist `Stack` and `old` is null or an `Entry` in the current list.
pub unsafe extern "C" fn reovim_qf_buffer_update(s: *mut Stack, old: *mut Entry) {
    // SAFETY: Caller passes a valid `Stack` and optional previous tail `Entry` on the editor thread.
    unsafe {
        let b = window_state::reovim_qf_find_buffer(s);
        if b.is_null() {
            return;
        }
        let old_count = (*lines(b)).count;
        let old_end = crate::storage::memline::reovim_ml_get_length(b, old_count);
        let old_bytes = retired::get_region_bytecount(b, 1, old_count, 0, old_end);
        let mut winid = 0;
        if (*s).kind == 1 {
            let w = if *field::<*mut Stack>(
                *crate::value::window::host::current_win(),
                crate::quickfix::OFF_WIN_LL,
            ) == s
            {
                *crate::value::window::host::current_win()
            } else {
                let mut w = properties::reovim_qf_find_file_window(s);
                if w.is_null() {
                    w = properties::reovim_qf_find_window(s);
                }
                if w.is_null() {
                    return;
                }
                w
            };
            winid = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::HANDLE);
        }
        super::reovim_qf_increment_busy();
        let mut save = retired::empty_autocmd_save();
        if old.is_null() {
            crate::autocmd::context::aucmd_prepbuf(&raw mut save, b);
        }
        reovim_qf_buffer_titles(s);
        reovim_qf_buffer_fill((*s).current_list_ptr(), b, old, winid);
        let new_count = (*lines(b)).count;
        let new_end = crate::storage::memline::reovim_ml_get_length(b, new_count);
        let delta = new_count - old_count;
        if old.is_null() {
            let new_bytes = retired::get_region_bytecount(b, 1, new_count, 0, new_end);
            retired::reovim_qf_buffer_splice(
                b,
                0,
                0,
                old_count - 1,
                0,
                old_bytes,
                new_count - 1,
                new_end,
                new_bytes,
            );
            crate::storage::change::views::changed_lines(
                b,
                1,
                0,
                if old_count > 0 { old_count + 1 } else { 1 },
                delta,
                true,
            );
        } else if delta > 0 {
            let first = old_count + 1;
            let new_bytes = retired::get_region_bytecount(b, first, new_count, 0, new_end);
            retired::reovim_qf_buffer_splice(
                b,
                old_count - 1,
                old_end,
                0,
                0,
                0,
                delta,
                new_end,
                new_bytes,
            );
            crate::storage::change::views::changed_lines(b, first, 0, first, delta, true);
        }
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .field(reovim_state::typed_refs::buf::CHANGED) = 0;
        if old.is_null() {
            reovim_qf_buffer_position(s, 0);
            crate::autocmd::context::aucmd_restbuf(&raw mut save);
        }
        let w = properties::reovim_qf_find_window(s);
        if !w.is_null()
            && old_count
                < *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::BOTLINE)
        {
            retired::redraw_buf_later(b, 40);
        }
        super::reovim_qf_decrement_busy();
    }
}
pub use self::reovim_qf_buffer_position as reovim_qf_buffer_position_native;
pub use self::reovim_qf_buffer_titles as reovim_qf_buffer_titles_native;
pub use self::reovim_qf_buffer_update as reovim_qf_buffer_update_native;
