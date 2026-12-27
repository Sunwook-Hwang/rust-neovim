//! Changed-range invalidation and diff/spell notifications use Native window caches.
use super::retired;
use super::*;
use reovim_base::typed_refs::LiveWindow;

// `buf_T` / `MarkTree` field offsets and `UPD_VALID`.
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

/// Adds the lines `line` to `end` to the part of `buffer` that is drawn again.
fn redraw_range(buffer: LiveBuffer<'_>, line: i32, mut end: i32, extra: i32) {
    if extra != 0 && buffer.has_extmarks() {
        end += 1 + i32::from(extra < 0 && retired::metadata(buffer, 0) != 0);
    }
    let next = update_mod_region(
        ModRegion {
            set: buffer.read(buf::MOD_SET),
            top: buffer.read(buf::MOD_TOP),
            bot: buffer.read(buf::MOD_BOT),
            xlines: buffer.read(buf::MOD_XLINES),
        },
        line,
        end,
        extra,
    );
    let mut buffer = buffer.to_mut();
    buffer.write(buf::MOD_SET, next.set);
    buffer.write(buf::MOD_TOP, next.top);
    buffer.write(buf::MOD_BOT, next.bot);
    buffer.write(buf::MOD_XLINES, next.xlines);
}

/// # Safety
/// `b` is only looked up; nothing happens when there is no such buffer.
pub unsafe extern "C" fn reovim_change_redraw_range(
    b: *mut c_void,
    line: i32,
    end: i32,
    extra: i32,
) {
    if let Some(buffer) = LiveBuffer::find(b) {
        redraw_range(buffer, line, end, extra);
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
    let cursor = window.read(win::CURSOR);
    if let Some(buf) = window.buffer()
        && ((extra < 0 && window.read(win::WRAP) != 0 && retired::metadata(buf, 1) != 0)
            || (extra != 0 && retired::metadata(buf, 0) != 0))
    {
        end += 1;
    }
    let held = window.with_known_lines(|known| known.text_changed(line, end, extra));
    if cursor.line <= line && held.is_some_and(|first| cursor.line > first) {
        retired::changed_line_abv_curs_win(window);
    }
    if cursor.line > line {
        retired::changed_line_abv_curs_win(window);
    } else if cursor.line == line && cursor.col >= col {
        retired::changed_cline_bef_curs(window);
    }
    if window.read(win::BOTLINE) >= line {
        if extra < 0 {
            retired::invalidate_botline_win(window);
        } else {
            retired::approximate_botline_win(window);
        }
    }
}

/// Marks the lines `line..end` as changed in every window that shows `buffer`.
pub fn invalidate_buffer(buffer: LiveBuffer<'_>, line: i32, col: i32, end: i32, extra: i32) {
    for win in buffer.windows() {
        invalidate_window(win, line, col, end, extra);
    }
}

fn diff_redraw(line: i32, end: i32) {
    // SAFETY: Main-thread window chain is live across diff redraw notifications.
    unsafe {
        for win in reovim_base::live_state::windows() {
            if win.read(win::DIFF) != 0
                && win.as_ptr() != reovim_base::live_state::current_window_ptr()
            {
                retired::redraw_later(win, UPD_VALID);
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

/// Lines `line` to `end` (exclusive) of `buffer` changed from column `col` on, `extra` lines were added.
pub fn lines_changed(
    buffer: LiveBuffer<'_>,
    line: i32,
    col: i32,
    end: i32,
    extra: i32,
    event: bool,
) {
    redraw_range(buffer, line, end, extra);
    let curwin = super::curwin();
    if extra == 0
        && curwin.read(win::DIFF) != 0
        && curwin.read(win::BUFFER) == buffer.as_ptr()
        && retired::diff_internal() == 0
    {
        diff_redraw(line, end);
    }
    common::change_common(buffer, line, col, end, extra);
    if event {
        let lines = i64::from(end + extra - line);
        // SAFETY: the buffer is live, and nothing here is used after its listeners ran.
        unsafe { retired::update_changes(buffer.as_ptr(), line, lines, i64::from(end - line)) };
    }
}

/// # Safety
/// `b` is only looked up; nothing happens when there is no such buffer.
pub unsafe extern "C-unwind" fn reovim_change_lines(
    b: *mut c_void,
    line: i32,
    col: i32,
    end: i32,
    extra: i32,
    event: bool,
) {
    if let Some(buffer) = LiveBuffer::find(b) {
        lines_changed(buffer, line, col, end, extra, event);
    }
}

/// Marks line `line` of the current buffer as changed from column `col` on: windows, diffs, the
/// change list and listeners.
pub fn changed_bytes(line: i32, col: i32) {
    redraw_range(super::curbuf(), line, line + 1, 0);
    common::change_common(super::curbuf(), line, col, line + 1, 0);
    let window = reovim_base::live_state::current_window_ptr();
    // SAFETY: The current window and its buffer are live. The upcalls get nothing else but numbers.
    unsafe {
        if retired::spell_check_window(window)
            && line < super::curbuf().line_count()
            && !reovim_base::option_values::CPOPTIONS.has_flag(b'$')
        {
            retired::window_redraw_line(window, line + 1);
        }
        retired::update_changes(current(), line, 1, 1);
    }
    if super::curwin().read(win::DIFF) != 0 {
        diff_redraw(line, line + 1);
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
}
