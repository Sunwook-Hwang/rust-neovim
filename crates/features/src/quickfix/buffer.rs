//! Buffer replacement/append and window state preserve live autocmd boundaries.
use super::{
    EntryKey, ListHandle, Stack, StackKind, properties, render, retired, stacks, window_state,
};
use crate::storage::undo::extmark::Extent;
use crate::value::{
    NumberBuffer, abi_types::AutoCommandSave, list_walk::ListWalk, mbyte::Position,
};
use core::ffi::CStr;
use reovim_base::arena::WindowId;
use reovim_base::buffer_store::BufferNumber;
use reovim_state::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow, buf, win};
/// Tells the current window the title of the list in `w:quickfix_title`.
pub(super) fn reovim_qf_buffer_title(list: Option<&ListHandle>) {
    // A copy: somebody can watch the variable.
    let title = list.and_then(|list| list.with(|l| l.title().map(CStr::to_owned)));
    if let Some(title) = title {
        retired::set_internal_string_var(c"w:quickfix_title", &title);
    }
}
/// Moves the cursor of the quickfix window `w` to line `line` and has it drawn again.
pub(crate) fn reovim_qf_buffer_goto(w: LiveWindow<'_>, line: i32) {
    use reovim_base::live_state;
    let old = live_state::current_window().and_then(LiveWindow::id);
    live_state::set_current_window(Some(w));
    live_state::set_current_buffer(w.buffer());
    if let Some(mut w) = live_state::current_window_mut() {
        w.set_cursor(Position {
            line,
            col: 0,
            extra: 0,
        });
        w.set_curswant(0);
    }
    crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(w);
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w, 10);
    if let Some(mut w) = live_state::current_window_mut() {
        w.write(win::REDR_STATUS, true);
    }
    let old = old.and_then(WindowId::live);
    live_state::set_current_window(old);
    live_state::set_current_buffer(old.and_then(LiveWindow::buffer));
}
/// Shows the current entry of `s` in its window; false without a window.
pub(crate) fn reovim_qf_buffer_position(s: &Stack, old: i32) -> bool {
    let n = s.with_current(|l| l.index).unwrap_or(0);
    let Some(live) = properties::find_window(s) else {
        return false;
    };
    if live.buffer().is_some_and(|b| n <= b.line_count()) && old != n {
        if let Some(mut w) = live.id().and_then(WindowId::live_mut) {
            w.write(win::REDRAW_TOP, old.min(n));
            w.write(win::REDRAW_BOT, old.max(n));
        }
        reovim_qf_buffer_goto(live, n);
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
/// Changes the current buffer, whichever that is after the autocommands so far.
fn change_current(change: impl FnOnce(&mut LiveBufferMut<'_>)) {
    if let Some(mut buffer) = reovim_base::live_state::current_buffer_mut() {
        change(&mut buffer);
    }
}
/// Writes the entries of `list` into its buffer: all of them into the current buffer `b`, or those
/// after `old` to the end of `b`.
pub(super) fn reovim_qf_buffer_fill(
    list: Option<&ListHandle>,
    b: BufferNumber,
    old: Option<EntryKey>,
    win: i32,
) {
    use reovim_base::live_state;
    let key = reovim_base::editor_globals::key_typed();
    if old.is_none() {
        let Some(current) = live_state::current_buffer().filter(|&current| b.names(Some(current)))
        else {
            retired::internal_error(c"qf_fill_buffer()");
            return;
        };
        if !current.has_no_lines() {
            let total = current.line_count();
            let deleted =
                crate::storage::memline::ml_delete_range_live(&mut current.to_mut(), 1, total, 0);
            if deleted < total {
                retired::internal_error(c"qf_fill_buffer()");
                return;
            }
        }
        for mut w in current.windows_mut() {
            w.write(win::SKIPCOL, 0);
        }
        crate::storage::undo::reovim_undo_clear_and_free(&mut current.to_mut());
    }
    if let Some(l) = list.filter(|list| list.with(|l| !l.is_empty())) {
        let mut directory = [0u8; 4096];
        let mut n = match &old {
            None => 0,
            Some(_) => b.get().map_or(0, LiveBuffer::line_count),
        };
        let custom = render::reovim_qf_render_callback(l, win, n + 1);
        // 'quickfixtextfunc' and messages can change the list, the texts and the buffer: each is
        // looked at again.
        let mut at = match &old {
            None => Some(0),
            Some(old) => old.is_there().then(|| {
                old.mark.at + usize::from(l.with(|l| old.mark.at + 1 < l.entries().len()))
            }),
        };
        let mut texts = custom.and_then(|texts| ListWalk::new(&texts.as_value()));
        let mut previous = -1;
        while let Some(place) = at
            && l.with(|l| n < l.count() && place < l.entries().len())
        {
            let value = texts.as_mut().and_then(|texts| texts.step());
            let mut number = [0; size_of::<NumberBuffer>()];
            let custom = value.as_ref().and_then(|value| value.text(&mut number));
            if value.is_some() && custom.is_none() {
                texts = None;
            }
            let shown = b.get().and_then(|buffer| {
                l.with(|l| {
                    let e = l.entries().get(place)?;
                    let first = previous != e.buffer;
                    let custom = custom.map(CStr::to_bytes);
                    render::reovim_qf_render_line(buffer, n, e, &mut directory, custom, first)
                        .then_some(e.buffer)
                })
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
        change_current(|b| b.update(buf::READ_LOCK, |locks| *locks += 1));
        retired::reovim_qf_buffer_filetype();
        change_current(|b| b.write(buf::MODIFIABLE, 0));
        change_current(|b| b.write(buf::KEEP_FILETYPE, true));
        retired::reovim_qf_buffer_autocmd(0);
        retired::reovim_qf_buffer_autocmd(1);
        change_current(|b| b.write(buf::KEEP_FILETYPE, false));
        change_current(|b| b.update(buf::READ_LOCK, |locks| *locks -= 1));
        retired::redraw_curbuf_later(40);
    }
    reovim_base::editor_globals::set_key_typed(key);
}
/// Byte count of `(start, 0)..(end, end_col)` in `buffer`, via memline's chunk index (O(log n))
/// with exact fallback to `get_region_bytecount`.
fn region_bytecount(buffer: LiveBuffer<'_>, start: i32, end: i32, end_col: i32) -> isize {
    crate::storage::memline::region_line_bytes(buffer, start, end, end_col).map_or_else(
        || retired::get_region_bytecount(buffer, start, end, 0, end_col),
        |bytes| bytes as isize,
    )
}
/// Writes the current list of `s` into the buffer that shows it, if there is one.
/// Only what comes after `old` is added, when that entry is still there.
pub(super) fn reovim_qf_buffer_update(s: &Stack, old: Option<EntryKey>) {
    let Some(buffer) = window_state::reovim_qf_find_buffer(s) else {
        return;
    };
    let number = BufferNumber::of(buffer);
    let old_count = buffer.line_count();
    let old_end = crate::storage::memline::buf_line_len(buffer, old_count);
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
    stacks::enter();
    let old = old.filter(EntryKey::is_there);
    let old_bytes = if old.is_none() {
        region_bytecount(buffer, 1, old_count, old_end)
    } else {
        0
    };
    let mut save = AutoCommandSave::default();
    if old.is_none() {
        crate::autocmd::context::aucmd_prepbuf(&mut save, buffer);
    }
    reovim_qf_buffer_titles(s);
    if number.is_live() {
        reovim_qf_buffer_fill(s.current_place().as_ref(), number, old.clone(), winid);
    }
    let Some(buffer) = number.get() else {
        if old.is_none() {
            crate::autocmd::context::aucmd_restbuf(&mut save);
        }
        stacks::leave();
        return;
    };
    let new_count = buffer.line_count();
    let new_end = crate::storage::memline::buf_line_len(buffer, new_count);
    let delta = new_count - old_count;
    if old.is_none() {
        let new_bytes = region_bytecount(buffer, 1, new_count, new_end);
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
        let end = if old_count > 0 { old_count + 1 } else { 1 };
        tell_changed(number, 1, end, delta);
    } else if delta > 0 {
        let first = old_count + 1;
        let new_bytes = region_bytecount(buffer, first, new_count, new_end);
        let new_text = Extent {
            rows: delta,
            cols: new_end,
            bytes: new_bytes,
        };
        let nothing = Extent::default();
        retired::buffer_splice(number, old_count - 1, old_end, nothing, new_text);
        tell_changed(number, first, first, delta);
    }
    if let Some(mut buffer) = number.get_mut() {
        buffer.write(buf::CHANGED, 0);
    }
    if old.is_none() {
        reovim_qf_buffer_position(s, 0);
        crate::autocmd::context::aucmd_restbuf(&mut save);
    }
    if properties::find_window(s).is_some_and(|w| old_count < w.read(win::BOTLINE))
        && let Some(buffer) = number.get()
    {
        retired::redraw_buf_later(buffer, 40);
    }
    stacks::leave();
}
/// Listeners of the buffer `number` hear that `extra` lines came at the lines `first` to `end`.
fn tell_changed(number: BufferNumber, first: i32, end: i32, extra: i32) {
    if let Some(buffer) = number.get() {
        crate::storage::change::views::lines_changed(buffer, first, 0, end, extra, true);
    }
}
