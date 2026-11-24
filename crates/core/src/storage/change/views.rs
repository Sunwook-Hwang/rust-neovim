//! Changed-range invalidation and diff/spell notifications use Native window caches.
use super::*;
use crate::storage::updates::{self, UpdateHost};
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
pub(super) const B_MARKTREE: usize = 12504;
const TREE_KEYS: usize = 32;
const B_MOD_SET: usize = 273;
const B_MOD_TOP: usize = 276;
const B_MOD_BOT: usize = 280;
const B_MOD_XLABLE: usize = 284;
pub(super) const UPD_VALID: i32 = 10;

#[repr(C)]
pub struct ViewHost(pub u8);

impl ViewHost {
    #[inline(always)]
    pub(crate) fn change(&self) -> *const ChangeHost {
        &raw const super::retired::reovim_storage_change_host
    }
    #[inline(always)]
    pub(crate) fn updates(&self) -> *const UpdateHost {
        (&raw const super::retired::reovim_storage_update_host).cast()
    }
}
unsafe fn cached(w: *mut c_void, index: usize, _host: &WindowHost) -> *mut CachedLine {
    unsafe { (*field::<*mut CachedLine>(w, crate::value::window::WIN_LINES)).add(index) }
}
/// # Safety
/// Buffer modification region and marktree counters are initialized; metadata access preserves Native kinds.
pub unsafe extern "C" fn reovim_change_redraw_range(
    b: *mut c_void,
    line: i32,
    mut end: i32,
    extra: i32,
    host: *const ViewHost,
) {
    unsafe {
        let _h = &*host;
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
    host: *const ViewHost,
) {
    unsafe {
        let h = &*host;
        let w = &*(*h.change()).window();
        if (*field::<Position>(win, w.win_cursor())).line <= line {
            let index = super::retired::find_wl_entry(win, line);
            if index >= 0
                && (*field::<Position>(win, w.win_cursor())).line
                    > (*cached(win, index as usize, w)).line
            {
                super::retired::changed_line_abv_curs_win(win);
            }
        }
        if (*field::<Position>(win, w.win_cursor())).line > line {
            super::retired::changed_line_abv_curs_win(win);
        } else if (*field::<Position>(win, w.win_cursor())).line == line
            && (*field::<Position>(win, w.win_cursor())).col >= col
        {
            super::retired::changed_cline_bef_curs(win);
        }
        if *field::<i32>(win, crate::value::window::WIN_BOTLINE) >= line {
            if extra < 0 {
                super::retired::invalidate_botline_win(win);
            } else {
                super::retired::approximate_botline_win(win);
            }
        }
        if (extra < 0
            && *field::<i32>(win, crate::value::window::WIN_WRAP) != 0
            && super::retired::metadata(
                *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER),
                1,
            ) != 0)
            || (extra != 0
                && super::retired::metadata(
                    *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER),
                    0,
                ) != 0)
        {
            end += 1;
        }
        let mut i = 0;
        while i < *field::<i32>(win, crate::value::window::WIN_LINES_VALID) {
            let entry = cached(win, i as usize, w);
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
    host: *const ViewHost,
) {
    unsafe {
        let h = &*host;
        let w = &*(*h.change()).window();
        let mut tab = *w.first_tab();
        while !tab.is_null() {
            let mut win = if tab == *w.current_tab() {
                *w.first_win()
            } else {
                *field::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
            };
            while !win.is_null() {
                if *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER) == b {
                    reovim_change_invalidate_window(win, line, col, end, extra, h);
                }
                win = *field(win, crate::value::window::WIN_NEXT);
            }
            tab = *field(tab, crate::value::window::TAB_NEXT);
        }
    }
}
unsafe fn diff_redraw(line: i32, end: i32, h: &ViewHost) {
    unsafe {
        let w = &*(*h.change()).window();
        let mut win = *w.first_win();
        while !win.is_null() {
            if *field::<i32>(win, crate::value::window::WIN_DIFF) != 0 && win != *w.current_win() {
                super::retired::redraw_later(win, UPD_VALID);
                let translated = super::retired::diff_lnum_win(line, win);
                if translated > 0 {
                    reovim_change_redraw_range(
                        *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER),
                        translated,
                        end - line + translated,
                        0,
                        h,
                    );
                }
            }
            win = *field(win, crate::value::window::WIN_NEXT);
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
    host: *const ViewHost,
) {
    unsafe {
        let h = &*host;
        let w = &*(*h.change()).window();
        reovim_change_redraw_range(b, line, end, extra, h);
        if extra == 0
            && *field::<i32>(*w.current_win(), crate::value::window::WIN_DIFF) != 0
            && *field::<*mut c_void>(*w.current_win(), crate::value::window::WIN_BUFFER) == b
            && super::retired::diff_internal() == 0
        {
            diff_redraw(line, end, h);
        }
        super::retired::changed_common(b, line, col, end, extra);
        if event {
            updates::reovim_update_changes(
                b,
                line,
                i64::from(end + extra - line),
                i64::from(end - line),
                h.updates(),
            );
        }
    }
}
/// # Safety
/// Current buffer/window globals remain live; each callback reentry is followed by fresh global reads.
pub unsafe extern "C-unwind" fn reovim_change_bytes(line: i32, col: i32, host: *const ViewHost) {
    unsafe {
        let h = &*host;
        let c = &*h.change();
        let w = &*c.window();
        reovim_change_redraw_range(current(c), line, line + 1, 0, h);
        super::retired::changed_common(current(c), line, col, line + 1, 0);
        if super::retired::spell_check_window(*w.current_win())
            && line < (*lines(current(c), c)).count
            && !CStr::from_ptr((*c.cpo()).cast()).to_bytes().contains(&b'$')
        {
            crate::value::window::eval_retired::reovim_window_redraw_line(
                *w.current_win(),
                line + 1,
            );
        }
        updates::reovim_update_changes(current(c), line, 1, 1, h.updates());
        if *field::<i32>(*w.current_win(), crate::value::window::WIN_DIFF) != 0 {
            diff_redraw(line, line + 1, h);
        }
    }
}

pub(crate) unsafe fn changed_lines(
    b: *mut c_void,
    line: i32,
    col: i32,
    end: i32,
    extra: i32,
    do_buf_event: bool,
) {
    unsafe {
        reovim_change_lines(
            b,
            line,
            col,
            end,
            extra,
            do_buf_event,
            crate::host_tables::storage_view(),
        )
    }
}
