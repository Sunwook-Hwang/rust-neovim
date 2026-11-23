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
#[repr(C)]
pub struct ViewHost {
    pub change: *const ChangeHost,
    pub updates: *const UpdateHost,
    pub marktree: usize,
    pub tree_keys: usize,
    pub modified: usize,
    pub top: usize,
    pub bottom: usize,
    pub extra: usize,
    pub valid_code: i32,
    pub metadata: unsafe extern "C" fn(*mut c_void, i32) -> u32,
    pub find_entry: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub changed_above: unsafe extern "C" fn(*mut c_void),
    pub changed_before: unsafe extern "C" fn(*mut c_void),
    pub invalidate_bottom: unsafe extern "C" fn(*mut c_void),
    pub approximate_bottom: unsafe extern "C" fn(*mut c_void),
    pub common: unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32, i32),
    pub spell: unsafe extern "C" fn(*mut c_void) -> bool,
    pub redraw: unsafe extern "C" fn(*mut c_void, i32),
    pub diff_line: unsafe extern "C" fn(i32, *mut c_void) -> i32,
    pub diff_internal: unsafe extern "C" fn() -> i32,
}
unsafe fn cached(w: *mut c_void, index: usize, host: &WindowHost) -> *mut CachedLine {
    unsafe { (*field::<*mut CachedLine>(w, host.win_lines)).add(index) }
}
/// # Safety
/// Buffer modification region and marktree counters are initialized; metadata access preserves Native kinds.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_change_redraw_range(
    b: *mut c_void,
    line: i32,
    mut end: i32,
    extra: i32,
    host: *const ViewHost,
) {
    unsafe {
        let h = &*host;
        if extra != 0 && *field::<usize>(b, h.marktree + h.tree_keys) > 0 {
            end += 1 + i32::from(extra < 0 && (h.metadata)(b, 0) != 0);
        }
        if *field::<bool>(b, h.modified) {
            *field::<i32>(b, h.top) = (*field::<i32>(b, h.top)).min(line);
            if line < *field::<i32>(b, h.bottom) {
                *field::<i32>(b, h.bottom) += extra;
                *field::<i32>(b, h.bottom) = (*field::<i32>(b, h.bottom)).max(line);
            }
            *field::<i32>(b, h.bottom) = (*field::<i32>(b, h.bottom)).max(end + extra);
            *field::<i32>(b, h.extra) += extra;
        } else {
            *field::<bool>(b, h.modified) = true;
            *field::<i32>(b, h.top) = line;
            *field::<i32>(b, h.bottom) = end + extra;
            *field::<i32>(b, h.extra) = extra;
        }
    }
}
/// # Safety
/// Window cache owns valid CachedLine entries; cursor/cache callbacks leave the window live.
#[unsafe(no_mangle)]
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
        let w = &*(*h.change).window;
        if (*field::<Position>(win, w.win_cursor)).line <= line {
            let index = (h.find_entry)(win, line);
            if index >= 0
                && (*field::<Position>(win, w.win_cursor)).line
                    > (*cached(win, index as usize, w)).line
            {
                (h.changed_above)(win);
            }
        }
        if (*field::<Position>(win, w.win_cursor)).line > line {
            (h.changed_above)(win);
        } else if (*field::<Position>(win, w.win_cursor)).line == line
            && (*field::<Position>(win, w.win_cursor)).col >= col
        {
            (h.changed_before)(win);
        }
        if *field::<i32>(win, w.win_botline) >= line {
            if extra < 0 {
                (h.invalidate_bottom)(win);
            } else {
                (h.approximate_bottom)(win);
            }
        }
        if (extra < 0
            && *field::<i32>(win, w.win_wrap) != 0
            && (h.metadata)(*field::<*mut c_void>(win, w.win_buffer), 1) != 0)
            || (extra != 0 && (h.metadata)(*field::<*mut c_void>(win, w.win_buffer), 0) != 0)
        {
            end += 1;
        }
        let mut i = 0;
        while i < *field::<i32>(win, w.win_lines_valid) {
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
#[unsafe(no_mangle)]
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
        let w = &*(*h.change).window;
        let mut tab = *w.first_tab;
        while !tab.is_null() {
            let mut win = if tab == *w.current_tab {
                *w.first_win
            } else {
                *field::<*mut c_void>(tab, w.tab_first)
            };
            while !win.is_null() {
                if *field::<*mut c_void>(win, w.win_buffer) == b {
                    reovim_change_invalidate_window(win, line, col, end, extra, h);
                }
                win = *field(win, w.win_next);
            }
            tab = *field(tab, w.tab_next);
        }
    }
}
unsafe fn diff_redraw(line: i32, end: i32, h: &ViewHost) {
    unsafe {
        let w = &*(*h.change).window;
        let mut win = *w.first_win;
        while !win.is_null() {
            if *field::<i32>(win, w.win_diff) != 0 && win != *w.current_win {
                (h.redraw)(win, h.valid_code);
                let translated = (h.diff_line)(line, win);
                if translated > 0 {
                    reovim_change_redraw_range(
                        *field::<*mut c_void>(win, w.win_buffer),
                        translated,
                        end - line + translated,
                        0,
                        h,
                    );
                }
            }
            win = *field(win, w.win_next);
        }
    }
}
/// # Safety
/// Buffer ranges, current diff windows and callbacks obey Native notification ordering.
#[unsafe(no_mangle)]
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
        let w = &*(*h.change).window;
        reovim_change_redraw_range(b, line, end, extra, h);
        if extra == 0
            && *field::<i32>(*w.current_win, w.win_diff) != 0
            && *field::<*mut c_void>(*w.current_win, w.win_buffer) == b
            && (h.diff_internal)() == 0
        {
            diff_redraw(line, end, h);
        }
        (h.common)(b, line, col, end, extra);
        if event {
            updates::reovim_update_changes(
                b,
                line,
                i64::from(end + extra - line),
                i64::from(end - line),
                h.updates,
            );
        }
    }
}
/// # Safety
/// Current buffer/window globals remain live; each callback reentry is followed by fresh global reads.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_bytes(line: i32, col: i32, host: *const ViewHost) {
    unsafe {
        let h = &*host;
        let c = &*h.change;
        let w = &*c.window;
        reovim_change_redraw_range(current(c), line, line + 1, 0, h);
        (h.common)(current(c), line, col, line + 1, 0);
        if (h.spell)(*w.current_win)
            && line < (*lines(current(c), c)).count
            && !CStr::from_ptr((*c.cpo).cast()).to_bytes().contains(&b'$')
        {
            (w.redraw_line)(*w.current_win, line + 1);
        }
        updates::reovim_update_changes(current(c), line, 1, 1, h.updates);
        if *field::<i32>(*w.current_win, w.win_diff) != 0 {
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
