//! Cursor motion owns byte/line decisions; folding and viewport services retain their owner.
use super::{Position, cursor};
use crate::cursor::{cluster_len_in_cstr, curbuf, ptr2cells_slice, with_buf_line, with_cursor_mut};
use crate::fold::closed_fold;
use reovim_base::live_state::CurrentView;
use reovim_base::window_cursor::{
    current, current_mut, set_cursor, set_cursor_col, set_cursor_line, update_cursor,
};
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut};
/// `kOptVeFlagOnemore`.
pub(crate) const ONEMORE: u32 = 8;
/// `kOptFdoFlagAll`.
pub(crate) const ALL_FOLDS: u32 = 1;
/// `BL_WHITE`: to the first character that is not a blank.
const BL_WHITE: i32 = 1;
/// `BL_SOL`: like `BL_WHITE`, but only when 'startofline' is set.
const BL_SOL: i32 = 2;
/// `BL_FIX`: not on the NUL when the line has only blanks.
const BL_FIX: i32 = 4;
const TAB: u8 = 9;

pub(crate) fn window() -> *mut u8 {
    current().as_ptr().cast()
}

/// The bytes of line `pos.line` of `buffer` from `pos` on; empty when the cursor is past the end.
fn with_text_at<R>(buffer: LiveBuffer<'_>, pos: Position, f: impl FnOnce(&[u8]) -> R) -> R {
    with_buf_line(buffer, pos.line, |text| {
        f(usize::try_from(pos.col)
            .ok()
            .and_then(|col| text.get(col..))
            .unwrap_or_default())
    })
}

/// Bytes from `pos` to the next character, composing characters included. A position inside the
/// bytes of a character is left for the next byte, not for the end of that character.
pub(super) fn character_len(pos: Position) -> i32 {
    let arabic = reovim_base::live_state::arabic_shaping();
    with_text_at(curbuf(), pos, |text| {
        cluster_len_in_cstr(text, 0, arabic) as i32
    })
}

/// Cells of the character that `text` starts with; a tab and an unprintable character count as one.
fn character_cells(text: &[u8]) -> i32 {
    let Some(&first) = text.first() else {
        return 1;
    };
    let (_, character) = crate::utf8::decode_with_length_slice(text);
    if first != TAB && crate::value::mbyte::isprintc_direct(character) {
        ptr2cells_slice(text)
    } else {
        1
    }
}

/// Column of the first character of `text` that is not a blank. With `on_text` a line of only
/// blanks gives its last blank and not the end.
fn first_nonblank(text: &[u8], on_text: bool) -> i32 {
    let blanks = text
        .iter()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    if on_text && blanks == text.len() {
        blanks.saturating_sub(1) as i32
    } else {
        blanks as i32
    }
}

/// Moves the cursor to the start of its line, or as `flags` (`BL_*`) say.
pub fn reovim_beginline(flags: i32) {
    if flags & BL_SOL != 0 && !reovim_base::option_values::STARTOFLINE.get() {
        super::lifecycle::advance(current(), current().curswant());
    } else {
        let mut pos = cursor();
        pos.extra = 0;
        pos.col = if flags & (BL_WHITE | BL_SOL) != 0 {
            with_buf_line(curbuf(), pos.line, |text| {
                first_nonblank(text, flags & BL_FIX != 0)
            })
        } else {
            0
        };
        set_cursor(pos);
        current_mut().set_curswant_outdated(true);
    }
    adjust_skip(current());
}

/// Moves the cursor one character to the right. False when it is on the last one already.
#[inline]
pub fn reovim_oneright() -> bool {
    oneright(CurrentView::get())
}
pub(crate) fn oneright(view: CurrentView<'_>) -> bool {
    let win = view.window;
    let old = win.cursor();
    if super::lifecycle::virtual_active(win) {
        let width = with_text_at(view.buffer, old, character_cells);
        super::lifecycle::advance(win, super::lifecycle::visual_column() + width);
        win.to_mut().set_curswant_outdated(true);
        let new = win.cursor();
        return (old.col, old.extra) != (new.col, new.extra);
    }
    let (length, last) = with_text_at(view.buffer, old, |text| match text {
        [] => (0, true),
        [_] => (1, true),
        // Two ASCII characters: the common case needs no look at composing characters.
        [0..=0x7f, 0..=0x7f, ..] => (1, false),
        _ => {
            let arabic = reovim_base::live_state::arabic_shaping();
            let length = cluster_len_in_cstr(text, 0, arabic);
            (length, length >= text.len())
        }
    });
    if length == 0 || (last && win.virtual_edit_flags() & ONEMORE == 0) {
        return false;
    }
    win.to_mut().set_cursor(Position {
        col: old.col + length as i32,
        ..old
    });
    win.to_mut().set_curswant_outdated(true);
    adjust_skip(win);
    true
}

/// Moves the cursor one character to the left. False when it is in the first column already.
#[inline]
pub fn reovim_oneleft() -> bool {
    oneleft(CurrentView::get())
}
pub(crate) fn oneleft(view: CurrentView<'_>) -> bool {
    let win = view.window;
    if super::lifecycle::virtual_active(win) {
        let old = super::lifecycle::visual_column();
        if old == 0 {
            return false;
        }
        // One step may stay on 'showbreak': go on until the column changes.
        let mut width = 1;
        loop {
            super::lifecycle::advance(win, old - width);
            if super::lifecycle::visual_column() < old {
                break;
            }
            width += 1;
        }
        let pos = win.cursor();
        if pos.extra == 1 && with_text_at(view.buffer, pos, character_cells) > 1 {
            with_cursor_mut(win, |pos| pos.extra = 0);
        }
        win.to_mut().set_curswant_outdated(true);
    } else {
        let mut pos = win.cursor();
        if pos.col == 0 {
            return false;
        }
        win.to_mut().set_curswant_outdated(true);
        pos.col -= 1;
        // The column is on the last byte of the character now: go to its first one.
        if pos.col > 0 || pos.extra > 1 {
            crate::value::marks::adjust_mb_pos(view.buffer, &mut pos);
        }
        win.to_mut().set_cursor(pos);
    }
    adjust_skip(win);
    true
}

/// The line `count` lines above `line` in `window`. A closed fold counts as one line, and with
/// `skip_conceal` a concealed line does not count.
pub(crate) fn line_above(
    window: LiveWindow<'_>,
    mut line: i32,
    count: i32,
    skip_conceal: bool,
) -> i32 {
    if count >= line {
        return 1;
    }
    if !lines_concealed(window) {
        return line - count;
    }
    let fold_start = |line| closed_fold(window, line).map_or(line, |(first, _)| first);
    // A fold opens in a moment in Insert mode and when 'foldopen' has "all".
    let opens = reovim_base::live_state::mode_state() & 16 != 0
        || reovim_base::editor_globals::FDO_FLAGS.get() & ALL_FOLDS != 0;
    line = fold_start(line);
    let mut left = count;
    while left != 0 {
        left -= 1;
        line -= 1;
        if line <= 1 {
            break;
        }
        left += i32::from(skip_conceal && conceal_line(window, line - 1, true));
        if left > 0 || !opens {
            line = fold_start(line);
        }
    }
    line.max(1)
}

/// Like `line_above`, for the lines below.
pub(crate) fn line_below(
    window: LiveWindow<'_>,
    mut line: i32,
    count: i32,
    skip_conceal: bool,
) -> i32 {
    let line_count = window.buffer().expect("live w_buffer").line_count();
    if line + count >= line_count {
        return line_count;
    }
    if !lines_concealed(window) {
        return line + count;
    }
    let mut left = count;
    while left != 0 {
        left -= 1;
        line = closed_fold(window, line).map_or(line, |(_, last)| last) + 1;
        if line >= line_count {
            break;
        }
        left += i32::from(skip_conceal && conceal_line(window, line - 1, true));
    }
    line.min(line_count)
}

/// Moves the cursor of `window` up; the column stays as it is.
pub(crate) fn move_up(window: &mut LiveWindowMut<'_>, count: i32, skip_conceal: bool) {
    let pos = window.as_ref().cursor();
    let line = line_above(window.as_ref(), pos.line, count, skip_conceal);
    window.set_cursor(Position { line, ..pos });
}

/// Moves the cursor of `window` down; the column stays as it is.
pub(crate) fn move_down(window: &mut LiveWindowMut<'_>, count: i32, skip_conceal: bool) {
    let pos = window.as_ref().cursor();
    let line = line_below(window.as_ref(), pos.line, count, skip_conceal);
    window.set_cursor(Position { line, ..pos });
}

/// Puts the cursor on `line`, in the column it wants to be in.
fn go_to_line(win: LiveWindow<'_>, line: i32, update_topline: bool) {
    // A fold or a concealed line on the way can have run a script.
    let win = win.or_current();
    with_cursor_mut(win, |pos| pos.line = line);
    super::lifecycle::advance(win, win.curswant());
    if update_topline {
        crate::cursor::viewport::scroll::update_topline(win);
    }
}

/// Moves the cursor `count` lines up. False when it is on the first line already.
pub fn reovim_cursor_up(count: i32, update_topline: bool) -> bool {
    let win = current();
    let line = win.cursor().line;
    if count > 0 && line <= 1 {
        return false;
    }
    go_to_line(win, line_above(win, line, count, false), update_topline);
    true
}

/// Moves the cursor `count` lines down. False when it is on the last line already.
pub fn reovim_cursor_down(count: i32, update_topline: bool) -> bool {
    let mut win = current();
    let line = win.cursor().line;
    if count > 0 {
        let last = closed_fold(win, line).map_or(line, |(_, last)| last);
        // 'foldexpr' can have gone to another window.
        win = win.or_current();
        if last >= win.buffer().expect("live w_buffer").line_count() {
            return false;
        }
    }
    go_to_line(win, line_below(win, line, count, false), update_topline);
    true
}

pub(crate) use crate::cursor::viewport::adjust_skip;
use reovim_display::decoration::conceal_line;
use reovim_display::decoration_lifecycle::lines_concealed;
