//! Changed-range invalidation and diff/spell notifications use Native window caches.
use super::*;
mod updates {
    use core::ffi::c_void;
    pub unsafe fn reovim_update_changes(buf: *mut c_void, lnum: i32, added: i64, removed: i64) {
        unsafe { crate::upcalls::reovim_upcall_l2_chg_update_changes(buf, lnum, added, removed) }
    }
}
#[repr(C)]
pub struct CachedLine {
    pub line: i32,
    pub size: u16,
    pub valid: bool,
    pub folded: bool,
    pub fold_end: i32,
    pub last: i32,
}
// `buf_T` / `MarkTree` field offsets and `UPD_VALID`.
pub const B_MARKTREE: usize = buf::MARKTREE.offset();
const TREE_KEYS: usize = 32;
pub(super) const UPD_VALID: i32 = 10;

unsafe fn cached(w: WindowRef, index: usize) -> *mut CachedLine {
    unsafe { w.read(win::LINES).cast::<CachedLine>().add(index) }
}
/// # Safety
/// Buffer modification region and marktree counters are initialized; metadata access preserves Native kinds.
pub unsafe extern "C" fn reovim_change_redraw_range(
    b: *mut c_void,
    line: i32,
    mut end: i32,
    extra: i32,
) {
    unsafe {
        let buf_ref = BufferRef::from_raw_unchecked(b);
        if extra != 0
            && *buf_ref
                .field(buf::MARKTREE)
                .cast::<u8>()
                .add(TREE_KEYS)
                .cast::<usize>()
                > 0
        {
            end += 1 + i32::from(extra < 0 && super::retired::metadata(b, 0) != 0);
        }
        if buf_ref.read(buf::MOD_SET) {
            let top = buf_ref.field(buf::MOD_TOP);
            *top = (*top).min(line);
            let bot = buf_ref.field(buf::MOD_BOT);
            if line < *bot {
                *bot += extra;
                *bot = (*bot).max(line);
            }
            *bot = (*bot).max(end + extra);
            *buf_ref.field(buf::MOD_XLINES) += extra;
        } else {
            buf_ref.write(buf::MOD_SET, true);
            buf_ref.write(buf::MOD_TOP, line);
            buf_ref.write(buf::MOD_BOT, end + extra);
            buf_ref.write(buf::MOD_XLINES, extra);
        }
    }
}
/// # Safety
/// Window cache owns valid CachedLine entries; cursor/cache callbacks leave the window live.
pub unsafe extern "C" fn reovim_change_invalidate_window(
    win: *mut c_void,
    line: i32,
    col: i32,
    mut end: i32,
    extra: i32,
) {
    unsafe {
        let win_ref = WindowRef::from_raw_unchecked(win);
        if win_ref.read(win::CURSOR).line <= line {
            let index = super::retired::find_wl_entry(win, line);
            if index >= 0
                && win_ref.read(win::CURSOR).line > (*cached(win_ref, index as usize)).line
            {
                super::retired::changed_line_abv_curs_win(win);
            }
        }
        if win_ref.read(win::CURSOR).line > line {
            super::retired::changed_line_abv_curs_win(win);
        } else if win_ref.read(win::CURSOR).line == line && win_ref.read(win::CURSOR).col >= col {
            super::retired::changed_cline_bef_curs(win);
        }
        if win_ref.read(win::BOTLINE) >= line {
            if extra < 0 {
                super::retired::invalidate_botline_win(win);
            } else {
                super::retired::approximate_botline_win(win);
            }
        }
        if (extra < 0
            && win_ref.read(win::WRAP) != 0
            && super::retired::metadata(win_ref.read(win::BUFFER), 1) != 0)
            || (extra != 0 && super::retired::metadata(win_ref.read(win::BUFFER), 0) != 0)
        {
            end += 1;
        }
        let mut i = 0;
        while i < win_ref.read(win::LINES_VALID) {
            let entry = cached(win_ref, i as usize);
            if (*entry).valid {
                if (*entry).line >= line {
                    if i == 0 || (*entry).line < end {
                        (*entry).valid = false;
                    } else if extra != 0 {
                        (*entry).line += extra;
                        (*entry).fold_end += extra;
                        (*entry).last += extra;
                    }
                } else if (*entry).last >= line {
                    (*entry).valid = false;
                }
            }
            i += 1;
        }
    }
}
/// # Safety
/// Native tab/window chains remain live and next links are read after each cache invalidation callback.
pub unsafe extern "C" fn reovim_change_invalidate_buffer(
    b: *mut c_void,
    line: i32,
    col: i32,
    end: i32,
    extra: i32,
) {
    unsafe {
        for tab in TabpageIter::from_raw(*window::first_tab()) {
            for win in tab.windows(*window::current_tab(), *window::first_win()) {
                if win.read(win::BUFFER) == b {
                    reovim_change_invalidate_window(win.as_ptr(), line, col, end, extra);
                }
            }
        }
    }
}
unsafe fn diff_redraw(line: i32, end: i32) {
    unsafe {
        for win in WindowIter::from_raw(*window::first_win()) {
            if win.read(win::DIFF) != 0 && win.as_ptr() != *window::current_win() {
                super::retired::redraw_later(win.as_ptr(), UPD_VALID);
                let translated = super::retired::diff_lnum_win(line, win.as_ptr());
                if translated > 0 {
                    reovim_change_redraw_range(
                        win.read(win::BUFFER),
                        translated,
                        end - line + translated,
                        0,
                    );
                }
            }
        }
    }
}
/// # Safety
/// Buffer ranges, current diff windows and callbacks obey Native notification ordering.
pub unsafe extern "C-unwind" fn reovim_change_lines(
    b: *mut c_void,
    line: i32,
    col: i32,
    end: i32,
    extra: i32,
    event: bool,
) {
    unsafe {
        reovim_change_redraw_range(b, line, end, extra);
        let curwin = WindowRef::from_raw_unchecked(*window::current_win());
        if extra == 0
            && curwin.read(win::DIFF) != 0
            && curwin.read(win::BUFFER) == b
            && super::retired::diff_internal() == 0
        {
            diff_redraw(line, end);
        }
        super::retired::changed_common(b, line, col, end, extra);
        if event {
            updates::reovim_update_changes(
                b,
                line,
                i64::from(end + extra - line),
                i64::from(end - line),
            );
        }
    }
}
/// # Safety
/// Current buffer/window globals remain live; each callback reentry is followed by fresh global reads.
pub unsafe extern "C-unwind" fn reovim_change_bytes(line: i32, col: i32) {
    unsafe {
        reovim_change_redraw_range(current(), line, line + 1, 0);
        super::retired::changed_common(current(), line, col, line + 1, 0);
        if super::retired::spell_check_window(*window::current_win())
            && line < (*lines(current())).count
            && !CStr::from_ptr((*super::cpo()).cast())
                .to_bytes()
                .contains(&b'$')
        {
            crate::upcalls::reovim_upcall_l2_chg_window_redraw_line(
                *window::current_win(),
                line + 1,
            );
        }
        updates::reovim_update_changes(current(), line, 1, 1);
        if WindowRef::from_raw_unchecked(*window::current_win()).read(win::DIFF) != 0 {
            diff_redraw(line, line + 1);
        }
    }
}

pub unsafe fn changed_lines(
    b: *mut c_void,
    line: i32,
    col: i32,
    end: i32,
    extra: i32,
    do_buf_event: bool,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_change_lines(b, line, col, end, extra, do_buf_event) }
}
