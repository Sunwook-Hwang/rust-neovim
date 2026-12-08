//! Changed-range invalidation and diff/spell notifications use Native window caches.
use super::retired::{self, glob};
use super::*;
use reovim_base::typed_refs::LiveWindow;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ModRegion {
    set: bool,
    top: i32,
    bot: i32,
    xlines: i32,
}

fn update_mod_region(region: ModRegion, line: i32, end: i32, extra: i32) -> ModRegion {
    if region.set {
        let top = region.top.min(line);
        let mut bot = region.bot;
        if line < bot {
            bot = (bot + extra).max(line);
        }
        bot = bot.max(end + extra);
        ModRegion {
            set: true,
            top,
            bot,
            xlines: region.xlines + extra,
        }
    } else {
        ModRegion {
            set: true,
            top: line,
            bot: end + extra,
            xlines: extra,
        }
    }
}

fn invalidate_cached_lines(lines: &mut [CachedLine], line: i32, end: i32, extra: i32) {
    for (i, entry) in lines.iter_mut().enumerate() {
        if !entry.valid {
            continue;
        }
        if entry.line >= line {
            if i == 0 || entry.line < end {
                entry.valid = false;
            } else if extra != 0 {
                entry.line += extra;
                entry.fold_end += extra;
                entry.last += extra;
            }
        } else if entry.last >= line {
            entry.valid = false;
        }
    }
}

/// # Safety
/// Buffer modification region and marktree counters are initialized; metadata access preserves Native kinds.
pub unsafe extern "C" fn reovim_change_redraw_range(
    b: *mut c_void,
    line: i32,
    mut end: i32,
    extra: i32,
) {
    // SAFETY: Caller guarantees `b` is a live `buf_T` with initialized modification region and marktree.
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
            end += 1 + i32::from(extra < 0 && retired::metadata(buf_ref.as_live(), 0) != 0);
        }
        let next = update_mod_region(
            ModRegion {
                set: buf_ref.read(buf::MOD_SET),
                top: buf_ref.read(buf::MOD_TOP),
                bot: buf_ref.read(buf::MOD_BOT),
                xlines: buf_ref.read(buf::MOD_XLINES),
            },
            line,
            end,
            extra,
        );
        buf_ref.write(buf::MOD_SET, next.set);
        buf_ref.write(buf::MOD_TOP, next.top);
        buf_ref.write(buf::MOD_BOT, next.bot);
        buf_ref.write(buf::MOD_XLINES, next.xlines);
    }
}

/// Invalidates `window`'s cursor, botline and cached-line state for a change of
/// `line..end` that shifts later lines by `extra`.
pub(crate) fn invalidate_window(
    window: LiveWindow<'_>,
    line: i32,
    col: i32,
    mut end: i32,
    extra: i32,
) {
    let win = window.as_ptr();
    let cursor = window.read(win::CURSOR);
    let valid_count = window.read(win::LINES_VALID).max(0) as usize;
    let lines_ptr = window.read(win::LINES).cast::<CachedLine>();
    // SAFETY: `window` is a live `win_T`, so `w_lines` holds `w_lines_valid` entries,
    // `w_buffer` is a live buffer, and the Native cursor/botline callbacks accept it.
    unsafe {
        if cursor.line <= line {
            let index = retired::find_wl_entry(win, line);
            if index >= 0
                && !lines_ptr.is_null()
                && cursor.line > (*lines_ptr.add(index as usize)).line
            {
                retired::changed_line_abv_curs_win(win);
            }
        }
        if cursor.line > line {
            retired::changed_line_abv_curs_win(win);
        } else if cursor.line == line && cursor.col >= col {
            retired::changed_cline_bef_curs(win);
        }
        if window.read(win::BOTLINE) >= line {
            if extra < 0 {
                retired::invalidate_botline_win(win);
            } else {
                retired::approximate_botline_win(win);
            }
        }
        if (extra < 0
            && window.read(win::WRAP) != 0
            && retired::metadata(
                BufferRef::from_raw_unchecked(window.read(win::BUFFER)).as_live(),
                1,
            ) != 0)
            || (extra != 0
                && retired::metadata(
                    BufferRef::from_raw_unchecked(window.read(win::BUFFER)).as_live(),
                    0,
                ) != 0)
        {
            end += 1;
        }
        if valid_count > 0 && !lines_ptr.is_null() {
            let cached_lines = core::slice::from_raw_parts_mut(lines_ptr, valid_count);
            invalidate_cached_lines(cached_lines, line, end, extra);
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
    // SAFETY: Caller guarantees tab/window chains and `b` remain live on the main thread.
    unsafe {
        for tab in TabpageIter::from_raw(*glob::FIRST_TAB.ptr()) {
            for win in tab.windows(*glob::CURRENT_TAB.ptr(), *window::first_win()) {
                if win.read(win::BUFFER) == b {
                    invalidate_window(win.as_live(), line, col, end, extra);
                }
            }
        }
    }
}

unsafe fn diff_redraw(line: i32, end: i32) {
    // SAFETY: Main-thread window chain is live across diff redraw notifications.
    unsafe {
        for win in WindowIter::from_raw(*window::first_win()) {
            if win.read(win::DIFF) != 0 && win.as_ptr() != *window::current_win() {
                retired::redraw_later(win.as_ptr(), UPD_VALID);
                let translated = retired::diff_lnum_win(line, win.as_ptr());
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
    // SAFETY: Caller guarantees `b` and current window/tab chains obey Native notification contracts.
    unsafe {
        reovim_change_redraw_range(b, line, end, extra);
        let curwin = WindowRef::from_raw_unchecked(*window::current_win());
        if extra == 0
            && curwin.read(win::DIFF) != 0
            && curwin.read(win::BUFFER) == b
            && retired::diff_internal() == 0
        {
            diff_redraw(line, end);
        }
        common::change_common(
            BufferRef::from_raw_unchecked(b).as_live(),
            line,
            col,
            end,
            extra,
        );
        if event {
            retired::update_changes(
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
    // SAFETY: Main-thread current buffer and window globals are live across notification callbacks.
    unsafe {
        reovim_change_redraw_range(current(), line, line + 1, 0);
        common::change_common(
            BufferRef::from_raw_unchecked(current()).as_live(),
            line,
            col,
            line + 1,
            0,
        );
        if retired::spell_check_window(*window::current_win())
            && line < (*lines(BufferRef::from_raw_unchecked(current()).as_live())).count
            && !CStr::from_ptr((*glob::CPO.ptr()).cast())
                .to_bytes()
                .contains(&b'$')
        {
            retired::window_redraw_line(*window::current_win(), line + 1);
        }
        retired::update_changes(current(), line, 1, 1);
        if WindowRef::from_raw_unchecked(*window::current_win()).read(win::DIFF) != 0 {
            diff_redraw(line, line + 1);
        }
    }
}

pub use reovim_change_lines as changed_lines;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_mod_region_merges_and_initializes() {
        let initial = ModRegion {
            set: false,
            top: 0,
            bot: 0,
            xlines: 0,
        };
        let first = update_mod_region(initial, 5, 8, 2);
        assert_eq!(
            first,
            ModRegion {
                set: true,
                top: 5,
                bot: 10,
                xlines: 2,
            }
        );
        let merged = update_mod_region(first, 3, 4, -1);
        assert_eq!(
            merged,
            ModRegion {
                set: true,
                top: 3,
                bot: 9,
                xlines: 1,
            }
        );
    }

    #[test]
    fn invalidate_cached_lines_shifts_and_invalidates() {
        let mut entries = [
            CachedLine {
                line: 5,
                size: 1,
                valid: true,
                folded: false,
                fold_end: 5,
                last: 5,
            },
            CachedLine {
                line: 6,
                size: 1,
                valid: true,
                folded: false,
                fold_end: 6,
                last: 6,
            },
            CachedLine {
                line: 10,
                size: 1,
                valid: true,
                folded: false,
                fold_end: 11,
                last: 11,
            },
        ];
        invalidate_cached_lines(&mut entries, 5, 8, 3);
        assert!(!entries[0].valid);
        assert!(!entries[1].valid);
        assert!(entries[2].valid);
        assert_eq!(entries[2].line, 13);
        assert_eq!(entries[2].fold_end, 14);
        assert_eq!(entries[2].last, 14);
    }
}
