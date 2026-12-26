//! Buffer replacement/append and window state preserve live autocmd boundaries.
use super::{
    EntryKey, ListHandle, Stack, StackKind, properties, render, retired, stacks, window_state,
};
use crate::options::field;
use crate::storage::undo::extmark::Extent;
use crate::{
    storage::memline::Lines,
    value::{abi_types::AutoCommandSave, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::arena::WindowId;
use reovim_base::buffer_store::BufferNumber;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow};
fn lines(b: *mut c_void) -> *mut Lines {
    field(b, crate::storage::memline::LINES_OFFSET)
}
/// Tells the current window the title of the list in `w:quickfix_title`.
pub(super) fn reovim_qf_buffer_title(list: Option<&ListHandle>) {
    // A copy: somebody can watch the variable.
    let title = list.and_then(|list| list.with(|l| l.title().map(CStr::to_owned)));
    if let Some(title) = title {
        // SAFETY: both texts end in a NUL and live until the call returns, which copies them.
        unsafe {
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
        let old = reovim_base::live_state::current_window_ptr();
        reovim_base::live_state::set_current_window(reovim_base::typed_refs::LiveWindow::from_raw(
            w,
        ));
        reovim_base::live_state::set_current_buffer(reovim_base::typed_refs::LiveBuffer::from_raw(
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BUFFER)
                .cast(),
        ));
        let pos = field::<Position>(
            reovim_base::live_state::current_window_ptr(),
            crate::value::window::host::win_cursor(),
        );
        (*pos).line = n;
        (*pos).col = 0;
        (*pos).extra = 0;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            reovim_base::live_state::current_window_ptr(),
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
            reovim_base::live_state::current_window_ptr(),
        )
        .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
        reovim_base::live_state::set_current_window(reovim_base::typed_refs::LiveWindow::from_raw(
            old,
        ));
        reovim_base::live_state::set_current_buffer(reovim_base::typed_refs::LiveBuffer::from_raw(
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                reovim_base::live_state::current_window_ptr(),
            )
            .field(reovim_state::typed_refs::win::BUFFER)
            .cast(),
        ));
    }
}
/// Shows the current entry of `s` in its window; false without a window.
pub(crate) fn reovim_qf_buffer_position(s: &Stack, old: i32) -> bool {
    let n = s.with_current(|l| l.index).unwrap_or(0);
    let Some(live) = properties::find_window(s) else {
        return false;
    };
    if live.buffer().is_some_and(|b| n <= b.line_count()) && old != n {
        if let Some(mut win) = live.id().and_then(WindowId::live_mut) {
            win.write(reovim_state::typed_refs::win::REDRAW_TOP, old.min(n));
            win.write(reovim_state::typed_refs::win::REDRAW_BOT, old.max(n));
        }
        reovim_qf_buffer_goto(live.as_ptr(), n);
    }
    true
}
/// Gives each window that shows `s` the title of its current list.
pub(crate) fn reovim_qf_buffer_titles(s: &Stack) {
    use reovim_base::live_state;
    let list = s.current_place();
    let shown: Vec<WindowId> = retired::all_tab_windows()
        .filter(|&w| properties::reovim_qf_is_window(w, s))
        .filter_map(LiveWindow::id)
        .collect();
    for window in shown {
        let Some(w) = window.live() else {
            continue;
        };
        let saved = live_state::current_window().and_then(LiveWindow::id);
        live_state::set_current_window(Some(w));
        reovim_qf_buffer_title(list.as_ref());
        if live_state::current_window().and_then(LiveWindow::id) != Some(window) {
            continue;
        }
        if let Some(saved) = saved.and_then(WindowId::live) {
            live_state::set_current_window(Some(saved));
        } else {
            let buffer = window.live().and_then(LiveWindow::buffer);
            live_state::set_current_buffer(buffer);
        }
    }
}
/// Populates or appends rendered quickfix entries into buffer `b`.
pub(super) fn reovim_qf_buffer_fill(
    list: Option<&ListHandle>,
    b: *mut c_void,
    old: Option<EntryKey>,
    win: i32,
) {
    // SAFETY: Caller passes valid quickfix list and buffer pointers on the editor thread.
    unsafe {
        let key = reovim_base::editor_globals::key_typed();
        if old.is_none() {
            if b != reovim_base::live_state::current_buffer_ptr() {
                retired::internal_error(c"qf_fill_buffer()");
                return;
            }
            if !(*lines(reovim_base::live_state::current_buffer_ptr())).has_no_lines() {
                let total = (*lines(reovim_base::live_state::current_buffer_ptr())).count();
                if crate::storage::memline::reovim_ml_delete_range(
                    reovim_base::live_state::current_buffer_ptr(),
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
                    == Some(reovim_base::live_state::current_buffer_ptr())
                {
                    *w.raw().field(reovim_state::typed_refs::win::SKIPCOL) = 0;
                }
            }
            crate::storage::undo::reovim_undo_clear_and_free(
                &mut crate::value::window::host::curbuf_live_mut().expect("live curbuf"),
            );
        }
        if let Some(l) = list.filter(|list| list.with(|l| !l.is_empty())) {
            let mut directory = [0u8; 4096];
            let mut n = if old.is_none() {
                0
            } else {
                (*lines(b)).count()
            };
            let custom = render::reovim_qf_render_callback(l, win, n + 1);
            // 'quickfixtextfunc' and messages can change the list: it is looked at again.
            let mut at = match &old {
                None => Some(0),
                Some(old) => old.is_there().then(|| {
                    old.mark.at + usize::from(l.with(|l| old.mark.at + 1 < l.entries().len()))
                }),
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
                reovim_base::live_state::current_buffer_ptr(),
            )
            .field(reovim_state::typed_refs::buf::READ_LOCK) += 1;
            retired::reovim_qf_buffer_filetype();
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                reovim_base::live_state::current_buffer_ptr(),
            )
            .field(reovim_state::typed_refs::buf::MODIFIABLE) = 0;
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                reovim_base::live_state::current_buffer_ptr(),
            )
            .field(reovim_state::typed_refs::buf::KEEP_FILETYPE) = true;
            retired::reovim_qf_buffer_autocmd(0);
            retired::reovim_qf_buffer_autocmd(1);
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                reovim_base::live_state::current_buffer_ptr(),
            )
            .field(reovim_state::typed_refs::buf::KEEP_FILETYPE) = false;
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                reovim_base::live_state::current_buffer_ptr(),
            )
            .field(reovim_state::typed_refs::buf::READ_LOCK) -= 1;
            retired::redraw_curbuf_later(40);
        }
        reovim_base::editor_globals::set_key_typed(key);
    }
}
/// Re-renders or incrementally updates the quickfix buffer associated with `s`.
/// Only what comes after `old` is added, when that entry is still there.
pub(super) fn reovim_qf_buffer_update(s: &Stack, old: Option<EntryKey>) {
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
        if s.kind == StackKind::Location {
            let w = crate::value::window::host::curwin_live()
                .filter(|&cur| stacks::of_window(cur) == s.number)
                .or_else(|| properties::find_file_window(s))
                .or_else(|| properties::find_window(s));
            let Some(w) = w else {
                return;
            };
            winid = w.handle();
        }
        super::stacks::enter();
        let old = old.filter(EntryKey::is_there);
        let mut save = AutoCommandSave::default();
        if old.is_none() {
            crate::autocmd::context::aucmd_prepbuf(
                &mut save,
                LiveBuffer::from_raw(b).expect("the buffer of the list"),
            );
        }
        let number = BufferNumber::of_opt(LiveBuffer::from_raw(b));
        reovim_qf_buffer_titles(s);
        if number.is_live() {
            reovim_qf_buffer_fill(s.current_place().as_ref(), b, old.clone(), winid);
        }
        if !number.is_live() {
            if old.is_none() {
                crate::autocmd::context::aucmd_restbuf(&mut save);
            }
            super::stacks::leave();
            return;
        }
        let new_count = (*lines(b)).count();
        let new_end = crate::storage::memline::buf_line_len(buffer, new_count);
        let delta = new_count - old_count;
        if old.is_none() {
            let new_bytes = retired::get_region_bytecount(buffer, 1, new_count, 0, new_end);
            let old_text = Extent {
                rows: old_count - 1,
                cols: 0,
                bytes: old_bytes,
            };
            let new_text = Extent {
                rows: new_count - 1,
                cols: new_end,
                bytes: new_bytes,
            };
            retired::buffer_splice(number, 0, 0, old_text, new_text);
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
            let new_text = Extent {
                rows: delta,
                cols: new_end,
                bytes: new_bytes,
            };
            let nothing = Extent::default();
            retired::buffer_splice(number, old_count - 1, old_end, nothing, new_text);
            crate::storage::change::views::changed_lines(b, first, 0, first, delta, true);
        }
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .field(reovim_state::typed_refs::buf::CHANGED) = 0;
        if old.is_none() {
            reovim_qf_buffer_position(s, 0);
            crate::autocmd::context::aucmd_restbuf(&mut save);
        }
        if properties::find_window(s)
            .is_some_and(|w| old_count < w.read(reovim_state::typed_refs::win::BOTLINE))
        {
            retired::redraw_buf_later(
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(b).as_live(),
                40,
            );
        }
        super::stacks::leave();
    }
}
pub(super) use self::reovim_qf_buffer_update as reovim_qf_buffer_update_native;
