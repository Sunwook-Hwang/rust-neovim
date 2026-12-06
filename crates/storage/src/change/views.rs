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
pub const B_MARKTREE: usize = 12504;
const TREE_KEYS: usize = 32;
const B_MOD_SET: usize = 273;
const B_MOD_TOP: usize = 276;
const B_MOD_BOT: usize = 280;
const B_MOD_XLABLE: usize = 284;
pub(super) const UPD_VALID: i32 = 10;

unsafe fn cached(w: *mut c_void, index: usize) -> *mut CachedLine {
    unsafe { (*field::<*mut CachedLine>(w, window::WIN_LINES)).add(index) }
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
        if extra != 0 && *field::<usize>(b, B_MARKTREE + TREE_KEYS) > 0 {
            end += 1 + i32::from(extra < 0 && super::retired::metadata(b, 0) != 0);
        }
        if *field::<bool>(b, B_MOD_SET) {
            *field::<i32>(b, B_MOD_TOP) = (*field::<i32>(b, B_MOD_TOP)).min(line);
            if line < *field::<i32>(b, B_MOD_BOT) {
                *field::<i32>(b, B_MOD_BOT) += extra;
                *field::<i32>(b, B_MOD_BOT) = (*field::<i32>(b, B_MOD_BOT)).max(line);
            }
            *field::<i32>(b, B_MOD_BOT) = (*field::<i32>(b, B_MOD_BOT)).max(end + extra);
            *field::<i32>(b, B_MOD_XLABLE) += extra;
        } else {
            *field::<bool>(b, B_MOD_SET) = true;
            *field::<i32>(b, B_MOD_TOP) = line;
            *field::<i32>(b, B_MOD_BOT) = end + extra;
            *field::<i32>(b, B_MOD_XLABLE) = extra;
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
        if (*field::<Position>(win, window::win_cursor())).line <= line {
            let index = super::retired::find_wl_entry(win, line);
            if index >= 0
                && (*field::<Position>(win, window::win_cursor())).line
                    > (*cached(win, index as usize)).line
            {
                super::retired::changed_line_abv_curs_win(win);
            }
        }
        if (*field::<Position>(win, window::win_cursor())).line > line {
            super::retired::changed_line_abv_curs_win(win);
        } else if (*field::<Position>(win, window::win_cursor())).line == line
            && (*field::<Position>(win, window::win_cursor())).col >= col
        {
            super::retired::changed_cline_bef_curs(win);
        }
        if *field::<i32>(win, window::WIN_BOTLINE) >= line {
            if extra < 0 {
                super::retired::invalidate_botline_win(win);
            } else {
                super::retired::approximate_botline_win(win);
            }
        }
        if (extra < 0
            && *field::<i32>(win, window::WIN_WRAP) != 0
            && super::retired::metadata(*field::<*mut c_void>(win, window::WIN_BUFFER), 1) != 0)
            || (extra != 0
                && super::retired::metadata(*field::<*mut c_void>(win, window::WIN_BUFFER), 0) != 0)
        {
            end += 1;
        }
        let mut i = 0;
        while i < *field::<i32>(win, window::WIN_LINES_VALID) {
            let entry = cached(win, i as usize);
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
        let mut tab = *window::first_tab();
        while !tab.is_null() {
            let mut win = if tab == *window::current_tab() {
                *window::first_win()
            } else {
                *field::<*mut c_void>(tab, window::TAB_FIRST)
            };
            while !win.is_null() {
                if *field::<*mut c_void>(win, window::WIN_BUFFER) == b {
                    reovim_change_invalidate_window(win, line, col, end, extra);
                }
                win = *field(win, window::WIN_NEXT);
            }
            tab = *field(tab, window::TAB_NEXT);
        }
    }
}
unsafe fn diff_redraw(line: i32, end: i32) {
    unsafe {
        let mut win = *window::first_win();
        while !win.is_null() {
            if *field::<i32>(win, window::WIN_DIFF) != 0 && win != *window::current_win() {
                super::retired::redraw_later(win, UPD_VALID);
                let translated = super::retired::diff_lnum_win(line, win);
                if translated > 0 {
                    reovim_change_redraw_range(
                        *field::<*mut c_void>(win, window::WIN_BUFFER),
                        translated,
                        end - line + translated,
                        0,
                    );
                }
            }
            win = *field(win, window::WIN_NEXT);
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
        if extra == 0
            && *field::<i32>(*window::current_win(), window::WIN_DIFF) != 0
            && *field::<*mut c_void>(*window::current_win(), window::WIN_BUFFER) == b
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
        if *field::<i32>(*window::current_win(), window::WIN_DIFF) != 0 {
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
