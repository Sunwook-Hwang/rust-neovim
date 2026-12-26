//! Buffer replacement/append and window state preserve live autocmd boundaries.
use super::{EntryKey, List, ListHandle, Stack, properties, render, retired, window_state};
use crate::options::field;
use crate::{
    storage::memline::Lines,
    value::{abi_types::AutoCommandSave, mbyte::Position},
};
use core::{ffi::c_void, ptr};
use reovim_base::buffer_store::BufferNumber;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow};
fn lines(b: *mut c_void) -> *mut Lines {
    field(b, crate::storage::memline::LINES_OFFSET)
}
/// Updates `w:quickfix_title` from the active quickfix list title, if present.
pub(crate) fn reovim_qf_buffer_title(l: *const List) {
    // SAFETY: Caller passes null or a valid `List` on the editor main thread.
    unsafe {
        if let Some(title) = l.as_ref().and_then(|l| l.title()) {
            retired::set_internal_string_var(
                c"w:quickfix_title".as_ptr().cast(),
                title.as_ptr().cast_mut().cast(),
            );
        }
    }
}
/// Moves the cursor in quickfix window `w` to line `n` and schedules a redraw.
pub(crate) fn reovim_qf_buffer_goto(w: *mut c_void, n: i32) {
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
            crate::value::window::host::curwin(),
        );
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
            crate::value::window::host::curwin(),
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
/// Updates the quickfix window cursor position when the active list entry changed.
pub(crate) fn reovim_qf_buffer_position(s: *mut Stack, old: i32) -> bool {
    let n = super::StackHandle::new(s)
        .and_then(|h| h.with(|st| st.current_slot().map(|l| l.index)))
        .unwrap_or(0);
    let Some(live) = properties::find_window_live(s) else {
        return false;
    };
    if live.buffer().is_some_and(|b| n <= b.line_count()) && old != n {
        let w = live.as_ptr();
        // SAFETY: `w` is the live window found above; no other borrow of its fields is held here.
        if let Some(mut win) = unsafe { reovim_state::typed_refs::LiveWindowMut::from_raw(w) } {
            win.write(reovim_state::typed_refs::win::REDRAW_TOP, old.min(n));
            win.write(reovim_state::typed_refs::win::REDRAW_BOT, old.max(n));
        }
        reovim_qf_buffer_goto(w, n);
    }
    true
}
/// Refreshes `w:quickfix_title` across all windows showing `s`.
pub(crate) fn reovim_qf_buffer_titles(s: *mut Stack) {
    // SAFETY: `s` is a valid `Stack` and tabpage/window chains are live on the editor thread.
    unsafe {
        let l = (*s).current_list_ptr();
        // A watcher of `w:` can close windows.
        let shown: Vec<i32> = retired::all_tab_windows()
            .filter(|&w| properties::reovim_qf_is_window(w, s) != 0)
            .map(LiveWindow::handle)
            .collect();
        for handle in shown {
            let w = crate::value::window::reovim_win_id2wp(handle);
            if w.is_null() {
                continue;
            }
            let current = crate::value::window::host::current_win();
            let saved = LiveWindow::from_raw(*current).map_or(0, LiveWindow::handle);
            *current = w;
            reovim_qf_buffer_title(l);
            if *current != w {
                continue;
            }
            // Without the window from before, this one stays the current one.
            let saved = crate::value::window::reovim_win_id2wp(saved);
            if saved.is_null() {
                *crate::value::window::host::current_buf() = LiveWindow::from_raw(w)
                    .and_then(LiveWindow::buffer)
                    .map_or(ptr::null_mut(), LiveBuffer::as_ptr);
            } else {
                *current = saved;
            }
        }
    }
}
/// Populates or appends rendered quickfix entries into buffer `b`.
pub(super) fn reovim_qf_buffer_fill(l: *mut List, b: *mut c_void, old: Option<EntryKey>, win: i32) {
    // SAFETY: Caller passes valid quickfix list and buffer pointers on the editor thread.
    unsafe {
        let key = reovim_base::editor_globals::key_typed();
        if old.is_none() {
            if b != *crate::value::window::host::current_buf() {
                retired::internal_error(c"qf_fill_buffer()");
                return;
            }
            if !(*lines(*crate::value::window::host::current_buf())).has_no_lines() {
                let total = (*lines(*crate::value::window::host::current_buf())).count();
                if crate::storage::memline::reovim_ml_delete_range(
                    *crate::value::window::host::current_buf(),
                    1,
                    total,
                    0,
                ) < total
                {
                    retired::internal_error(c"qf_fill_buffer()");
                    return;
                }
            }
            for w in retired::all_tab_windows() {
                if w.buffer().map(|b| b.as_ptr())
                    == Some(*crate::value::window::host::current_buf())
                {
                    *w.raw().field(reovim_state::typed_refs::win::SKIPCOL) = 0;
                }
            }
            retired::u_clearallandblockfree(*crate::value::window::host::current_buf());
        }
        if let Some(l) = l.as_mut()
            && !l.is_empty()
        {
            let l = ListHandle::new(l);
            let mut directory = [0u8; 4096];
            let mut n = if old.is_none() {
                0
            } else {
                (*lines(b)).count()
            };
            let custom = render::reovim_qf_render_callback(l, win, n + 1);
            // 'quickfixtextfunc' and messages can change the list: it is looked at again.
            let mut at = match old {
                None => Some(0),
                Some(old) => old
                    .is_there()
                    .then(|| old.at + usize::from(l.with(|l| old.at + 1 < l.entries().len()))),
            };
            let mut custom_texts = custom.as_ref().map(|list| list.iter());
            let mut previous = -1;
            let live_buf = reovim_state::typed_refs::LiveBuffer::from_raw(b);
            while let Some(place) = at
                && let Some(live_buf) = live_buf
                && l.with(|l| n < l.count() && place < l.entries().len())
            {
                let mut text = ptr::null();
                if let Some(value) = custom_texts.as_mut().and_then(Iterator::next) {
                    text = retired::tv_get_string_chk(value);
                    if text.is_null() {
                        custom_texts = None;
                    }
                }
                let custom_bytes =
                    (!text.is_null()).then(|| core::ffi::CStr::from_ptr(text.cast()).to_bytes());
                let shown = l.with(|l| {
                    let e = l.entries().get(place)?;
                    let first = previous != e.buffer;
                    let done = render::reovim_qf_render_line(
                        live_buf,
                        n,
                        e,
                        &mut directory,
                        custom_bytes,
                        first,
                    );
                    done.then_some(e.buffer)
                });
                let Some(buffer) = shown else {
                    break;
                };
                previous = buffer;
                n += 1;
                at = Some(place + 1);
            }
            if old.is_none() {
                crate::storage::memline::reovim_ml_delete_current(n + 1, 0);
            }
            render::scratch_clear();
        }
        retired::check_lnums(true);
        if old.is_none() {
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
            retired::reovim_qf_buffer_autocmd(0);
            retired::reovim_qf_buffer_autocmd(1);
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
        reovim_base::editor_globals::set_key_typed(key);
    }
}
/// Re-renders or incrementally updates the quickfix buffer associated with `s`.
/// Only what comes after `old` is added, when that entry is still there.
pub(super) fn reovim_qf_buffer_update(s: *mut Stack, old: Option<EntryKey>) {
    // SAFETY: Caller passes a valid `Stack` and optional previous tail `Entry` on the editor thread.
    unsafe {
        let b = window_state::reovim_qf_find_buffer(s);
        if b.is_null() {
            return;
        }
        let old_count = (*lines(b)).count();
        let buffer = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b).as_live();
        let old_end = crate::storage::memline::buf_line_len(buffer, old_count);
        let old_bytes = retired::get_region_bytecount(buffer, 1, old_count, 0, old_end);
        let mut winid = 0;
        if (*s).kind == 1 {
            let w = crate::value::window::host::curwin_live()
                .filter(|&cur| retired::win_ll(cur) == s)
                .or_else(|| properties::find_file_window_live(s))
                .or_else(|| properties::find_window_live(s));
            let Some(w) = w else {
                return;
            };
            winid = w.handle();
        }
        super::reovim_qf_increment_busy();
        let old = old.filter(|old| old.is_there());
        let mut save = AutoCommandSave::default();
        if old.is_none() {
            crate::autocmd::context::aucmd_prepbuf(&raw mut save, b);
        }
        let number = BufferNumber::of_opt(LiveBuffer::from_raw(b));
        reovim_qf_buffer_titles(s);
        if number.is_live() {
            reovim_qf_buffer_fill((*s).current_list_ptr(), b, old, winid);
        }
        if !number.is_live() {
            if old.is_none() {
                crate::autocmd::context::aucmd_restbuf(&raw mut save);
            }
            super::reovim_qf_decrement_busy();
            return;
        }
        let new_count = (*lines(b)).count();
        let new_end = crate::storage::memline::buf_line_len(buffer, new_count);
        let delta = new_count - old_count;
        if old.is_none() {
            let new_bytes = retired::get_region_bytecount(buffer, 1, new_count, 0, new_end);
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
            let new_bytes = retired::get_region_bytecount(buffer, first, new_count, 0, new_end);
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
        if old.is_none() {
            reovim_qf_buffer_position(s, 0);
            crate::autocmd::context::aucmd_restbuf(&raw mut save);
        }
        let w = properties::reovim_qf_find_window(s);
        if !w.is_null()
            && old_count
                < *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::BOTLINE)
        {
            retired::redraw_buf_later(
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(b).as_live(),
                40,
            );
        }
        super::reovim_qf_decrement_busy();
    }
}
pub(crate) use self::reovim_qf_buffer_position as reovim_qf_buffer_position_native;
pub(crate) use self::reovim_qf_buffer_titles as reovim_qf_buffer_titles_native;
pub(super) use self::reovim_qf_buffer_update as reovim_qf_buffer_update_native;
