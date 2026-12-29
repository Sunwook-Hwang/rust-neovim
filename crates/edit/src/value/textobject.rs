//! Word, sentence and paragraph motions and all text objects.
use super::textobject_retired as retired;
use crate::value::mbyte::Position;
use core::ffi::{CStr, c_void};
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use reovim_base::live_state::CurrentView;
use reovim_base::typed_refs::buf;
use reovim_base::window_cursor::{
    cursor, set_cursor, set_cursor_col, set_cursor_line, update_cursor,
};
use reovim_state::typed_refs::{Field, LiveBuffer, LiveWindow, WindowRef};

macro_rules! export {
    (safe $symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        pub(crate) fn $symbol($($arg:$ty),*) -> $ret {
            $kernel($($arg),*)
        }
    };
    ($symbol:ident,($($arg:ident:$ty:ty),*) -> $ret:ty => $body:expr) => {
        pub(crate) fn $symbol($($arg:$ty),*) -> $ret {
            $body
        }
    };
}
// The production `gchar`, `inc_cursor` and `dec_cursor` callbacks are C relays to
// these Rust owners. Word motions run them per character, so they call them directly.
use crate::cursor::has_folding;
use crate::cursor::reovim_dec_cursor as dec_cursor;
use crate::cursor::reovim_gchar_cursor as gchar_cursor;
use crate::cursor::reovim_inc_cursor as inc_cursor;
use crate::cursor::{byte_at_cursor, byte_at_pos};
use crate::cursor::{dec_cursor_in, gchar_cursor_in, inc_cursor_in, with_cursor_mut};

const FORWARD: i32 = 1;
const BACKWARD: i32 = -1;
const FAIL: i32 = 0;
const OK: i32 = 1;

#[inline]
fn curbuf_live<'a>() -> LiveBuffer<'a> {
    crate::value::window::host::curbuf_live().expect("live curbuf")
}

#[inline]
fn lines() -> i32 {
    crate::cursor::buf_line_count(crate::cursor::curbuf())
}

#[inline]
fn visual_pos() -> Position {
    reovim_base::editor_globals::VISUAL.get()
}

#[inline]
fn set_visual_pos(pos: Position) {
    reovim_base::editor_globals::VISUAL.set(pos);
}

#[inline]
fn swap_cursor_and_visual() {
    let old_vis = visual_pos();
    let old_cur = update_cursor(|cur| core::mem::replace(cur, old_vis));
    set_visual_pos(old_cur);
}

use crate::value::operators::{cpo, cpo_has};

#[inline]
fn selection_first_byte() -> u8 {
    reovim_base::option_values::SELECTION.first_byte()
}

#[inline]
fn redraw_curbuf_later(kind: i32) {
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(kind);
}

#[inline]
fn showmode() {
    {
        let _ = crate::upcalls_l6_screen::reovim_upcall_l6s_showmode();
    }
}

#[inline]
fn findmatch_pos(what: i32, flags: Option<i32>) -> Option<Position> {
    crate::search::patterns::find_match_limit(None, what, flags.unwrap_or(0), 0)
}

#[inline]
fn search_pair(start_pat: &CStr, end_pat: &CStr, dir: i32) -> i32 {
    crate::value::expression::evaluator::search_builtins::reovim_search_pair(
        start_pat, c"", end_pat, dir, None, 0, None, 0, 0,
    )
}

fn cluster_len_in_slice(line: &[u8], col: usize, arabic_shaping: bool) -> usize {
    let tail = line.get(col..).unwrap_or(&[]);
    let Some(&b0) = tail.first() else {
        return 0;
    };
    if b0 == 0 {
        return 0;
    }
    if b0 < 0x80 && tail.get(1).copied().unwrap_or(0) < 0x80 {
        return 1;
    }
    crate::grapheme::cluster_len_slice::<false>(tail, arabic_shaping, |c1, c2, state| {
        crate::utf8proc::grapheme_break_stateful(c1, c2, Some(state))
    })
}

fn gchar_at_pos(pos: Position) -> i32 {
    if pos.col == i32::MAX {
        return 0;
    }
    let Ok(col) = usize::try_from(pos.col) else {
        return 0;
    };
    crate::storage::memline::with_stored_line(crate::cursor::curbuf(), pos.line, |line| {
        if col >= line.len() {
            0
        } else {
            crate::utf8::decode_with_length_slice(&line[col..]).1
        }
    })
}

fn ml_inc(pos: &mut Position) -> i32 {
    let line_count = lines();
    let arabic = crate::value::mbyte::arabic_shaping();
    crate::storage::memline::with_stored_line(crate::cursor::curbuf(), pos.line, |line| {
        if pos.col != i32::MAX
            && let Ok(col) = usize::try_from(pos.col)
            && col < line.len()
            && line[col] != 0
        {
            let len = cluster_len_in_slice(line, col, arabic);
            pos.col += len as i32;
            return if col + len < line.len() && line[col + len] != 0 {
                0
            } else {
                2
            };
        }
        if pos.line != line_count {
            pos.col = 0;
            pos.line += 1;
            pos.extra = 0;
            1
        } else {
            -1
        }
    })
}

fn ml_incl(pos: &mut Position) -> i32 {
    let r = ml_inc(pos);
    if r >= 1 && pos.col != 0 {
        ml_inc(pos)
    } else {
        r
    }
}

fn ml_dec(pos: &mut Position) -> i32 {
    pos.extra = 0;
    let step = if pos.col == i32::MAX {
        0
    } else if pos.col > 0 {
        pos.col -= 1;
        0
    } else if pos.line > 1 {
        pos.line -= 1;
        1
    } else {
        return -1;
    };
    crate::storage::memline::with_stored_line(crate::cursor::curbuf(), pos.line, |line| {
        if pos.col == i32::MAX || step == 1 {
            pos.col = line.len() as i32;
        }
        if let Ok(col_idx) = usize::try_from(pos.col) {
            pos.col -= crate::value::mbyte::utf_head_off_slice(line, col_idx) as i32;
        }
        step
    })
}

fn ml_decl(pos: &mut Position) -> i32 {
    let r = ml_dec(pos);
    if r == 1 && pos.col != 0 {
        ml_dec(pos)
    } else {
        r
    }
}

fn white(c: i32) -> bool {
    c == 32 || c == 9
}
/// vim_strchr() on an ASCII-only set: NUL and non-ASCII characters never match.
fn in_set(c: i32, set: &[u8]) -> bool {
    c > 0 && c < 0x80 && set.contains(&(c as u8))
}
fn line_empty(buffer: LiveBuffer<'_>, lnum: i32) -> bool {
    crate::cursor::with_buf_line(buffer, lnum, <[u8]>::is_empty)
}
fn same(a: Position, b: Position) -> bool {
    a.line == b.line && a.col == b.col && a.extra == b.extra
}

/// Move the cursor "count" sentences in direction "dir".
/// A sentence ends at '.', '!' or '?' followed by the end of the line, a space
/// or a tab (two spaces with 'J' in 'cpoptions'), after any closing ) ] " '.
/// Paragraph and section boundaries are also sentence boundaries.
fn findsent(dir: i32, mut count: i32) -> i32 {
    let mut c: i32;
    let mut noskip = false; // do not skip blanks
    let mut pos = cursor();
    let step_pos = if dir == FORWARD { ml_incl } else { ml_decl };

    loop {
        let remaining = count;
        count = count.wrapping_sub(1);
        if remaining == 0 {
            break;
        }
        let prev_pos = pos;

        'found: {
            // if on an empty line, skip up to next non-empty line
            if gchar_at_pos(pos) == 0 {
                loop {
                    if step_pos(&mut pos) == -1 {
                        break;
                    }
                    if gchar_at_pos(pos) != 0 {
                        break;
                    }
                }
                if dir == FORWARD {
                    break 'found;
                }
            } else if dir == FORWARD && pos.col == 0 && start_ps(pos.line, 0, false) {
                // if on the start of a paragraph or a section and searching forward,
                // go to the next line
                if pos.line == lines() {
                    return FAIL;
                }
                pos.line += 1;
                break 'found;
            } else if dir == BACKWARD {
                ml_decl(&mut pos);
            }

            // go back to the previous non-white non-punctuation character
            let mut found_dot = false;
            loop {
                c = gchar_at_pos(pos);
                if !(white(c) || in_set(c, b".!?)]\"'")) {
                    break;
                }
                let mut tpos = pos;
                if ml_decl(&mut tpos) == -1
                    || (line_empty(crate::cursor::curbuf(), tpos.line) && dir == FORWARD)
                {
                    break;
                }
                if found_dot {
                    break;
                }
                if in_set(c, b".!?") {
                    found_dot = true;
                }
                if in_set(c, b")]\"'") && !in_set(gchar_at_pos(tpos), b".!?)]\"'") {
                    break;
                }
                ml_decl(&mut pos);
            }

            // remember the line where the search started
            let startlnum = pos.line;
            let cpo_j = cpo_has(cpo::SENTENCE_JOIN);

            loop {
                // find end of sentence
                c = gchar_at_pos(pos);
                if c == 0 || (pos.col == 0 && start_ps(pos.line, 0, false)) {
                    if dir == BACKWARD && pos.line != startlnum {
                        pos.line += 1;
                    }
                    break;
                }
                if c == i32::from(b'.') || c == i32::from(b'!') || c == i32::from(b'?') {
                    let mut tpos = pos;
                    loop {
                        c = ml_inc(&mut tpos);
                        if c == -1 {
                            break;
                        }
                        c = gchar_at_pos(tpos);
                        if !in_set(c, b")]\"'") {
                            break;
                        }
                    }
                    if c == -1
                        || (!cpo_j && (c == 32 || c == 9))
                        || c == 0
                        || (cpo_j
                            && (c == 32 && ml_inc(&mut tpos) >= 0 && gchar_at_pos(tpos) == 32))
                    {
                        pos = tpos;
                        if gchar_at_pos(pos) == 0 {
                            // skip NUL at EOL
                            ml_inc(&mut pos);
                        }
                        break;
                    }
                }
                if step_pos(&mut pos) == -1 {
                    if count != 0 {
                        return FAIL;
                    }
                    noskip = true;
                    break;
                }
            }
        }
        // skip white space
        if !noskip {
            loop {
                c = gchar_at_pos(pos);
                if !(c == 32 || c == 9) {
                    break;
                }
                if ml_incl(&mut pos) == -1 {
                    break;
                }
            }
        }
        if same(prev_pos, pos) {
            // didn't actually move, forward one char and try again
            if step_pos(&mut pos) == -1 {
                if count != 0 {
                    return FAIL;
                }
                break;
            }
            count = count.wrapping_add(1);
        }
    }

    crate::value::marks::reovim_setpcmark();
    set_cursor(pos);
    OK
}
export!(safe reovim_findsent,findsent,(dir:i32,count:i32) -> i32);

/// Find the start of the next paragraph or section in direction "dir".
/// Paragraphs are currently supposed to be separated by empty lines.
/// If "what" is NUL we go to the next paragraph, '{' or '}' the next section.
/// If "both" is true also stop at '}'.
pub(crate) fn findpar(pincl: &mut bool, dir: i32, mut count: i32, what: i32, both: bool) -> bool {
    let mut fold_first: i32 = 0; // first line of a closed fold
    let mut fold_last: i32 = 0; // last line of a closed fold
    let mut curr = cursor().line;

    loop {
        let remaining = count;
        count = count.wrapping_sub(1);
        if remaining == 0 {
            break;
        }
        let mut did_skip = false; // true after separating lines have been skipped
        let mut first = true; // true on first line
        loop {
            if !line_empty(crate::cursor::curbuf(), curr) {
                did_skip = true;
            }

            // skip folded lines
            let mut fold_skipped = false;
            if first
                && has_folding(
                    crate::cursor::curwin(),
                    curr,
                    Some(&mut fold_first),
                    Some(&mut fold_last),
                )
            {
                curr = (if dir > 0 { fold_last } else { fold_first }) + dir;
                fold_skipped = true;
            }

            if !first && did_skip && start_ps(curr, what, both) {
                break;
            }

            if fold_skipped {
                curr -= dir;
            }
            curr += dir;
            if curr < 1 || curr > lines() {
                if count != 0 {
                    return false;
                }
                curr -= dir;
                break;
            }
            first = false;
        }
    }
    crate::value::marks::reovim_setpcmark();
    if both
        && crate::cursor::with_buf_line(crate::cursor::curbuf(), curr, |s| {
            s.first().copied() == Some(b'}')
        })
    {
        // include line with '}'
        curr += 1;
    }
    set_cursor_line(curr);
    if curr == lines() && what != i32::from(b'}') && dir == FORWARD {
        let last_col =
            crate::storage::memline::with_stored_line(crate::cursor::curbuf(), curr, |line| {
                if line.is_empty() {
                    None
                } else {
                    // Put the cursor on the last character in the last line and make the
                    // motion inclusive.
                    let last = line.len() - 1;
                    let off = crate::value::mbyte::utf_head_off_slice(line, last);
                    Some((last - off) as i32)
                }
            });
        if let Some(col) = last_col {
            set_cursor_col(col);
            *pincl = true;
        } else {
            set_cursor_col(0);
        }
    } else {
        set_cursor_col(0);
    }
    true
}
export!(reovim_findpar,(pincl:&mut bool,dir:i32,count:i32,what:i32,both:bool) -> bool => findpar(pincl,dir,count,what,both));
export!(safe find_paragraph,findpar,(pincl:&mut bool,dir:i32,count:i32,what:i32,both:bool) -> bool);

/// Pure Safe Rust nroff macro matcher for `'sections'` / `'paragraphs'` option pairs.
/// Each 2-byte pair in `opt` matches the first two bytes of `line`; a space in `opt`
/// matches either a space or end-of-line in `line` (and an odd trailing byte in `opt`
/// has an implicit NUL second byte that also matches space or end-of-line).
pub(crate) fn inmacro_bytes(opt: &[u8], line: &[u8]) -> bool {
    let s0 = line.first().copied().unwrap_or(0);
    let s1 = if s0 == 0 {
        0
    } else {
        line.get(1).copied().unwrap_or(0)
    };
    for pair in opt.chunks(2) {
        let m0 = pair[0];
        let m1 = pair.get(1).copied().unwrap_or(0);
        let first_matches = m0 == s0 || (m0 == b' ' && (s0 == 0 || s0 == b' '));
        let second_matches =
            m1 == s1 || ((m1 == 0 || m1 == b' ') && (s0 == 0 || s1 == 0 || s1 == b' '));
        if first_matches && second_matches {
            return true;
        }
    }
    false
}

/// Whether line "lnum" starts a section or paragraph.
/// If "para" is '{' or '}' only check for sections.
/// If "both" is true also stop at '}'.
fn start_ps(lnum: i32, para: i32, both: bool) -> bool {
    crate::cursor::with_buf_line(crate::cursor::curbuf(), lnum, |s| {
        let first = s.first().copied().unwrap_or(0);
        if i32::from(first) == para || first == 0x0c || (both && first == b'}') {
            return true;
        }
        if first != b'.' {
            return false;
        }
        let tail = &s[1..];
        if inmacro_bytes(reovim_base::option_values::SECTIONS.read().to_bytes(), tail) {
            return true;
        }
        para == 0
            && inmacro_bytes(
                reovim_base::option_values::PARAGRAPHS.read().to_bytes(),
                tail,
            )
    })
}
export!(safe reovim_start_ps,start_ps,(lnum:i32,para:i32,both:bool) -> bool);

static CLS_BIGWORD: AtomicBool = AtomicBool::new(false);

/// Class of the character under the cursor: 0 for blank or NUL, 1 for
/// punctuation, 2 or higher for keyword characters.  With a big word every
/// non-blank is class 1.
fn cls(view: CurrentView<'_>) -> i32 {
    let c = gchar_cursor_in(view);
    if c == 32 || c == 9 || c == 0 {
        return 0;
    }
    let c = retired::utf_class_in(view.buffer, c);
    // If cls_bigword is true, report all non-blank characters as class 1.
    if c != 0 && CLS_BIGWORD.load(Relaxed) {
        return 1;
    }
    c
}

/// Go forward "count" words ("w" and "W").  With "eol" the last word stops
/// at the end of the line (for operators).
fn fwd_word(mut view: CurrentView<'_>, mut count: i32, bigword: bool, eol: bool) -> i32 {
    with_cursor_mut(view.window, |cur| cur.extra = 0);
    CLS_BIGWORD.store(bigword, Relaxed);
    loop {
        count -= 1;
        if count < 0 {
            break;
        }
        // When inside a range of folded lines, move to the last char of the
        // last line.
        let mut fold_last = view.window.cursor().line;
        let folded = has_folding(view.window, fold_last, None, Some(&mut fold_last));
        // An expression can tell where the folds are.
        view = view.again();
        if folded {
            with_cursor_mut(view.window, |cur| cur.line = fold_last);
            let _ = crate::cursor::reovim_coladvance(view.window, retired::MAXCOL);
        }
        let sclass = cls(view); // starting class

        // We always move at least one character, unless on the last
        // char in the buffer.
        let last_line = view.window.cursor().line == view.buffer.line_count();
        let mut i = inc_cursor_in(view);
        if i == -1 || (i >= 1 && last_line) {
            // started at last char in file
            return FAIL;
        }
        if i >= 1 && eol && count == 0 {
            // started at last char in line
            return OK;
        }

        // Go one char past end of current word (if any)
        if sclass != 0 {
            pass_ascii_of_class(view, sclass, FORWARD);
            while cls(view) == sclass {
                i = inc_cursor_in(view);
                if i == -1 || (i >= 1 && eol && count == 0) {
                    return OK;
                }
            }
        }

        // go to next non-white
        pass_ascii_of_class(view, 0, FORWARD);
        while cls(view) == 0 {
            // We'll stop if we land on a blank line
            let cur = view.window.cursor();
            if cur.col == 0 && line_empty(view.buffer, cur.line) {
                break;
            }

            i = inc_cursor_in(view);
            if i == -1 || (i >= 1 && eol && count == 0) {
                return OK;
            }
            pass_ascii_of_class(view, 0, FORWARD);
        }
    }
    OK
}
export!(reovim_fwd_word,(count:i32,bigword:bool,eol:bool) -> i32 => {
    fwd_word(CurrentView::get(),count, bigword,eol)
});

/// Go backward "count" words ("b" and "B").  With "stop" stop at the next
/// change of class.
fn bck_word(mut view: CurrentView<'_>, mut count: i32, bigword: bool, mut stop: bool) -> i32 {
    with_cursor_mut(view.window, |cur| cur.extra = 0);
    CLS_BIGWORD.store(bigword, Relaxed);
    loop {
        count -= 1;
        if count < 0 {
            break;
        }
        // When inside a range of folded lines, move to the first char of the
        // first line.
        let mut fold_first = view.window.cursor().line;
        let folded = has_folding(view.window, fold_first, Some(&mut fold_first), None);
        // An expression can tell where the folds are.
        view = view.again();
        if folded {
            with_cursor_mut(view.window, |cur| {
                cur.line = fold_first;
                cur.col = 0;
            });
        }
        let sclass = cls(view); // starting class
        if dec_cursor_in(view) == -1 {
            // started at start of file
            return FAIL;
        }

        'finished: {
            if !stop || sclass == cls(view) || sclass == 0 {
                // Skip white space before the word.
                // Stop on an empty line.
                while cls(view) == 0 {
                    let cur = view.window.cursor();
                    if cur.col == 0 && line_empty(view.buffer, cur.line) {
                        break 'finished;
                    }
                    if dec_cursor_in(view) == -1 {
                        // hit start of file, stop here
                        return OK;
                    }
                }

                // Move backward to start of this word.
                let class = cls(view);
                if skip_chars(view, class, BACKWARD) {
                    return OK;
                }
            }

            inc_cursor_in(view); // overshot - forward one
        }
        stop = false;
    }
    crate::cursor::viewport::adjust_skip(view.window);
    OK
}
export!(reovim_bck_word,(count:i32,bigword:bool,stop:bool) -> i32 => {
    bck_word(CurrentView::get(),count, bigword,stop)
});

/// Go to the end of the word ("e" and "E").  With "stop" stop at the next
/// change of class; with "empty" also stop on an empty line.
fn end_word(
    mut view: CurrentView<'_>,
    mut count: i32,
    bigword: bool,
    mut stop: bool,
    empty: bool,
) -> i32 {
    with_cursor_mut(view.window, |cur| cur.extra = 0);
    CLS_BIGWORD.store(bigword, Relaxed);

    // If adjusted cursor position previously, unadjust it.
    if selection_first_byte() == b'e'
        && reovim_base::editor_globals::visual_active()
        && reovim_base::editor_globals::visual_mode() == i32::from(b'v')
        && reovim_base::editor_globals::visual_select_exclu_adj() != 0
    {
        crate::value::normal_mode::reovim_unadjust_for_sel();
    }

    loop {
        count -= 1;
        if count < 0 {
            break;
        }
        // When inside a range of folded lines, move to the last char of the
        // last line.
        let mut fold_last = view.window.cursor().line;
        let folded = has_folding(view.window, fold_last, None, Some(&mut fold_last));
        // An expression can tell where the folds are.
        view = view.again();
        if folded {
            with_cursor_mut(view.window, |cur| cur.line = fold_last);
            let _ = crate::cursor::reovim_coladvance(view.window, retired::MAXCOL);
        }
        let sclass = cls(view); // starting class
        if inc_cursor_in(view) == -1 {
            return FAIL;
        }

        'finished: {
            // If we're in the middle of a word, we just have to move to the end
            // of it.
            if cls(view) == sclass && sclass != 0 {
                // Move forward to end of the current word
                if skip_chars(view, sclass, FORWARD) {
                    return FAIL;
                }
            } else if !stop || sclass == 0 {
                // We'll just have to move to the end of the next word after
                // the previous word.  Skip white space, stop on an empty line.
                while cls(view) == 0 {
                    let cur = view.window.cursor();
                    if empty && cur.col == 0 && line_empty(view.buffer, cur.line) {
                        break 'finished;
                    }
                    if inc_cursor_in(view) == -1 {
                        // hit end of file, stop here
                        return FAIL;
                    }
                }

                // Move forward to the end of this word.
                let class = cls(view);
                if skip_chars(view, class, FORWARD) {
                    return FAIL;
                }
            }
            dec_cursor_in(view); // overshot - one char backward
        }
        stop = false; // we move only one word less
    }
    OK
}
export!(reovim_end_word,(count:i32,bigword:bool,stop:bool,empty:bool) -> i32 => {
    end_word(CurrentView::get(),count, bigword,stop,empty)
});

/// Move back to the end of the word ("ge" and "gE").  With "eol" stop at
/// the end of the line.
fn bckend_word(view: CurrentView<'_>, mut count: i32, bigword: bool, eol: bool) -> i32 {
    with_cursor_mut(view.window, |cur| cur.extra = 0);
    CLS_BIGWORD.store(bigword, Relaxed);
    loop {
        count -= 1;
        if count < 0 {
            break;
        }
        let mut i: i32;
        let sclass = cls(view); // starting class
        i = dec_cursor_in(view);
        if i == -1 {
            return FAIL;
        }
        if eol && i == 1 {
            return OK;
        }

        // Move backward to before the start of this word.
        if sclass != 0 {
            while cls(view) == sclass {
                i = dec_cursor_in(view);
                if i == -1 || (eol && i == 1) {
                    return OK;
                }
            }
        }

        // Move backward to end of the previous word
        while cls(view) == 0 {
            let cur = view.window.cursor();
            if cur.col == 0 && line_empty(view.buffer, cur.line) {
                break;
            }
            i = dec_cursor_in(view);
            if i == -1 || (eol && i == 1) {
                return OK;
            }
        }
    }
    crate::cursor::viewport::adjust_skip(view.window);
    OK
}
export!(reovim_bckend_word,(count:i32,bigword:bool,eol:bool) -> i32 => {
    bckend_word(CurrentView::get(),count, bigword,eol)
});

/// Moves the cursor over the ASCII characters of class `cclass` that follow it (`FORWARD`), or that
/// are before it, within its line. The one where the class can change, where the line ends or where
/// a character that is not ASCII comes near is left to `cls()` and the cursor motions.
fn pass_ascii_of_class(view: CurrentView<'_>, cclass: i32, dir: i32) {
    let buffer = view.buffer;
    let chartab = buffer.read(buf::CHARTAB);
    let bigword = CLS_BIGWORD.load(Relaxed);
    let same_class = |byte: u8| {
        let class = reovim_base::unicode::utf_class_with(i32::from(byte), &chartab, |_| 0);
        byte.is_ascii() && (if bigword { class.min(1) } else { class }) == cclass
    };
    with_cursor_mut(view.window, |cur| {
        let Ok(from) = usize::try_from(cur.col) else {
            return;
        };
        crate::cursor::with_buf_line(buffer, cur.line, |line| {
            let line = reovim_base::text::stored_text(line);
            if dir == FORWARD {
                let rest = line.get(from..).unwrap_or_default();
                let run = rest.iter().take_while(|&&byte| same_class(byte)).count();
                // `inc_cursor()` says when it comes to the end of the line, and a character that is
                // not ASCII can compose with the last one.
                let to_last = rest.get(run).is_none_or(|byte| !byte.is_ascii());
                cur.col += run.saturating_sub(usize::from(to_last)) as i32;
            } else if let Some(before) = line.get(..from) {
                let run = before.iter().rev().take_while(|&&byte| same_class(byte));
                let run = run.count() as i32;
                if run > 0 {
                    cur.col -= run;
                    cur.extra = 0;
                }
            }
        });
    });
}

/// Skip a row of characters of the same class.
/// Return true when end-of-file reached, false otherwise.
fn skip_chars(view: CurrentView<'_>, cclass: i32, dir: i32) -> bool {
    pass_ascii_of_class(view, cclass, dir);
    while cls(view) == cclass {
        let moved = if dir == FORWARD {
            inc_cursor_in(view)
        } else {
            dec_cursor_in(view)
        };
        if moved == -1 {
            return true;
        }
    }
    false
}

/// Go back to the start of the word or the start of white space.
fn back_in_line(view: CurrentView<'_>) {
    let sclass = cls(view); // starting class
    pass_ascii_of_class(view, sclass, BACKWARD);
    loop {
        if view.window.cursor().col == 0 {
            // stop at start of line
            break;
        }
        dec_cursor_in(view);
        if cls(view) != sclass {
            // stop at start of word
            inc_cursor_in(view);
            break;
        }
    }
}

fn find_first_blank(posp: &mut Position) {
    while ml_decl(posp) != -1 {
        let c = gchar_at_pos(*posp);
        if !white(c) {
            ml_incl(posp);
            break;
        }
    }
}

/// Skip count/2 sentences and count/2 separating white spaces.
fn findsent_forward(mut count: i32, mut at_start_sent: bool) {
    loop {
        let remaining = count;
        count = count.wrapping_sub(1);
        if remaining == 0 {
            break;
        }
        findsent(FORWARD, 1);
        if at_start_sent {
            update_cursor(find_first_blank);
        }
        if count == 0 || at_start_sent {
            update_cursor(|cur| {
                ml_decl(cur);
            });
        }
        at_start_sent = !at_start_sent;
    }
}

const MT_CHAR_WISE: i32 = 0;
fn lt(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}

/// Find word under cursor, cursor at end.
/// Used while an operator is pending, and in Visual mode.
pub(crate) fn current_word(
    mut view: CurrentView<'_>,
    oap: &mut crate::input::buffer::OperatorArguments,
    mut count: i32,
    include: bool,
    bigword: bool,
) -> i32 {
    let mut start_pos = Position {
        line: 0,
        col: 0,
        extra: 0,
    };
    let mut inclusive = true;
    let mut include_white = false;

    CLS_BIGWORD.store(bigword, Relaxed);

    // Correct cursor when 'selection' is exclusive
    if reovim_base::editor_globals::visual_active()
        && selection_first_byte() == b'e'
        && lt(visual_pos(), view.window.cursor())
    {
        dec_cursor_in(view);
    }

    // When Visual mode is not active, or when the VIsual area is only one
    // character, select the word and/or white space under the cursor.
    if !reovim_base::editor_globals::visual_active() || same(view.window.cursor(), visual_pos()) {
        // Go to start of current word or white space.
        back_in_line(view);
        start_pos = view.window.cursor();

        // If the start is on white space, and white space should be included
        // ("	word"), or start is not on white space, and white space should
        // not be included ("word"), find end of word.
        if (cls(view) == 0) == include {
            if end_word(view, 1, bigword, true, true) == FAIL {
                return FAIL;
            }
            view = view.again();
        } else {
            // If the start is not on white space, and white space should be
            // included ("word	 "), or start is on white space and white
            // space should not be included ("	 "), find start of word.
            // If we end up in the first column of the next line (single char
            // word) back up to end of the line.
            fwd_word(view, 1, bigword, true);
            view = view.again();
            if view.window.cursor().col == 0 {
                with_cursor_mut(view.window, ml_decl);
            } else {
                crate::input::edit::motion::oneleft(view);
            }

            if include {
                include_white = true;
            }
        }

        if reovim_base::editor_globals::visual_active() {
            // should do something when inclusive == false !
            set_visual_pos(start_pos);
            redraw_curbuf_later(retired::UPD_INVERTED); // update the inversion
        } else {
            oap.start = start_pos;
            oap.motion = MT_CHAR_WISE;
        }
        count -= 1;
    }

    // When count is still > 0, extend with more objects.
    while count > 0 {
        // The motions of the round before can have asked an expression where the folds are.
        view = view.again();
        inclusive = true;
        if reovim_base::editor_globals::visual_active() && lt(view.window.cursor(), visual_pos()) {
            // In Visual mode, with cursor at start: move cursor back.
            if with_cursor_mut(view.window, ml_decl) == -1 {
                return FAIL;
            }
            if include != (cls(view) != 0) {
                if bck_word(view, 1, bigword, true) == FAIL {
                    return FAIL;
                }
            } else {
                if bckend_word(view, 1, bigword, true) == FAIL {
                    return FAIL;
                }
                with_cursor_mut(view.window, ml_incl);
            }
        } else {
            // Move cursor forward one word and/or white area.
            if with_cursor_mut(view.window, ml_incl) == -1 {
                return FAIL;
            }
            if include != (cls(view) == 0) {
                if fwd_word(view, 1, bigword, true) == FAIL && count > 1 {
                    return FAIL;
                }
                view = view.again();
                // If end is just past a new-line, we don't want to include
                // the NL, therefore put_cursor on last char of the line.
                if !crate::input::edit::motion::oneleft(view) {
                    inclusive = false;
                }
            } else if end_word(view, 1, bigword, true, true) == FAIL {
                return FAIL;
            }
        }
        count -= 1;
    }
    view = view.again();

    if include_white && (cls(view) != 0 || (view.window.cursor().col == 0 && !inclusive)) {
        // If we don't include white space at the end, move the start
        // to include some white space there. This makes "daw" work
        // better on the last word in a sentence (and "2daw" on last-but-one
        // word).  Also when "2daw" deletes "word." at the end of the line
        // (cursor is at start of next line).
        // But don't delete white space at start of line (indent).
        let pos = view.window.cursor(); // save cursor position

        view.window.to_mut().set_cursor(start_pos);
        if crate::input::edit::motion::oneleft(view) {
            back_in_line(view);
            if cls(view) == 0 && view.window.cursor().col > 0 {
                if reovim_base::editor_globals::visual_active() {
                    set_visual_pos(view.window.cursor());
                } else {
                    oap.start = view.window.cursor();
                }
            }
        }
        view.window.to_mut().set_cursor(pos); // put cursor back at end
    }

    if reovim_base::editor_globals::visual_active() {
        if selection_first_byte() == b'e' && inclusive && !lt(view.window.cursor(), visual_pos()) {
            inc_cursor_in(view);
        }
        if reovim_base::editor_globals::visual_mode() == i32::from(b'V') {
            reovim_base::editor_globals::set_visual_mode(i32::from(b'v'));
            reovim_base::editor_globals::set_redraw_cmdline(true); // show mode later
        }
    } else {
        oap.inclusive = inclusive;
    }

    OK
}
export!(reovim_current_word,(oap:&mut crate::input::buffer::OperatorArguments,count:i32,include:bool,bigword:bool) -> i32 => current_word(CurrentView::get(), oap, count, include, bigword));

/// Find sentence(s) under the cursor, cursor at end.
/// When Visual active, extend it by one or more sentences.
pub(crate) fn current_sent(
    oap: &mut crate::input::buffer::OperatorArguments,
    mut count: i32,
    include: bool,
) -> i32 {
    let mut c: i32;
    let mut at_start_sent: bool;

    let mut start_pos = cursor();
    let mut pos = start_pos;
    findsent(FORWARD, 1); // Find start of next sentence.

    // When the Visual area is bigger than one character: Extend it.
    let mut extend = reovim_base::editor_globals::visual_active() && !same(start_pos, visual_pos());
    loop {
        if extend {
            if lt(start_pos, visual_pos()) {
                // Cursor at start of Visual area.
                // Find out where we are:
                // - in the white space before a sentence
                // - in a sentence or just after it
                // - at the start of a sentence
                at_start_sent = true;
                ml_decl(&mut pos);
                while lt(pos, cursor()) {
                    c = gchar_at_pos(pos);
                    if !white(c) {
                        at_start_sent = false;
                        break;
                    }
                    ml_incl(&mut pos);
                }
                if !at_start_sent {
                    findsent(BACKWARD, 1);
                    if same(cursor(), start_pos) {
                        at_start_sent = true; // exactly at start of sentence
                    } else {
                        // inside a sentence, go to its end (start of next)
                        findsent(FORWARD, 1);
                    }
                }
                if include {
                    // "as" gets twice as much as "is"
                    count = count.wrapping_mul(2);
                }
                loop {
                    let remaining = count;
                    count = count.wrapping_sub(1);
                    if remaining == 0 {
                        break;
                    }
                    if at_start_sent {
                        update_cursor(find_first_blank);
                    }
                    c = gchar_cursor();
                    if !at_start_sent || (!include && !white(c)) {
                        findsent(BACKWARD, 1);
                    }
                    at_start_sent = !at_start_sent;
                }
            } else {
                // Cursor at end of Visual area.
                // Find out where we are:
                // - just before a sentence
                // - just before or in the white space before a sentence
                // - in a sentence
                ml_incl(&mut pos);
                at_start_sent = true;
                if !same(pos, cursor()) {
                    // not just before a sentence
                    at_start_sent = false;
                    while lt(pos, cursor()) {
                        c = gchar_at_pos(pos);
                        if !white(c) {
                            at_start_sent = true;
                            break;
                        }
                        ml_incl(&mut pos);
                    }
                    if at_start_sent {
                        // in the sentence
                        findsent(BACKWARD, 1);
                    } else {
                        // in/before white before a sentence
                        set_cursor(start_pos);
                    }
                }

                if include {
                    // "as" gets twice as much as "is"
                    count = count.wrapping_mul(2);
                }
                findsent_forward(count, at_start_sent);
                if selection_first_byte() == b'e' {
                    update_cursor(|cur| cur.col += 1);
                }
            }
            return OK;
        }

        // If the cursor started on a blank, check if it is just before the start
        // of the next sentence.
        loop {
            c = gchar_at_pos(pos);
            if !white(c) {
                break;
            }
            ml_incl(&mut pos);
        }
        let start_blank;
        if same(pos, cursor()) {
            start_blank = true;
            find_first_blank(&mut start_pos); // go back to first blank
        } else {
            start_blank = false;
            findsent(BACKWARD, 1);
            start_pos = cursor();
        }
        let ncount = if include {
            count.wrapping_mul(2)
        } else if start_blank {
            count - 1
        } else {
            count
        };
        if ncount > 0 {
            findsent_forward(ncount, true);
        } else {
            update_cursor(ml_decl);
        }

        if include {
            // If the blank in front of the sentence is included, exclude the
            // blanks at the end of the sentence, go back to the first blank.
            // If there are no trailing blanks, try to include leading blanks.
            if start_blank {
                update_cursor(find_first_blank);
                c = gchar_cursor();
                if white(c) {
                    update_cursor(ml_decl);
                }
            } else {
                c = gchar_cursor();
                if !white(c) {
                    find_first_blank(&mut start_pos);
                }
            }
        }

        if reovim_base::editor_globals::visual_active() {
            // Avoid getting stuck with "is" on a single space before a sentence.
            if same(start_pos, cursor()) {
                extend = true;
                continue;
            }
            if selection_first_byte() == b'e' {
                update_cursor(|cur| cur.col += 1);
            }
            set_visual_pos(start_pos);
            reovim_base::editor_globals::set_visual_mode(i32::from(b'v'));
            reovim_base::editor_globals::set_redraw_cmdline(true); // show mode later
            redraw_curbuf_later(retired::UPD_INVERTED); // update the inversion
        } else {
            // include a newline after the sentence, if there is one
            oap.inclusive = update_cursor(ml_incl) == -1;
            oap.start = start_pos;
            oap.motion = MT_CHAR_WISE;
        }
        return OK;
    }
}
export!(reovim_current_sent,(oap:&mut crate::input::buffer::OperatorArguments,count:i32,include:bool) -> i32 => current_sent(oap,count,include));

/// Go to the "count"th enclosing block ("what" opens it, "other" closes it).
/// "include" selects the delimiters as well.
pub(crate) fn current_block(
    oap: &mut crate::input::buffer::OperatorArguments,
    mut count: i32,
    include: bool,
    what: i32,
    other: i32,
) -> i32 {
    let mut start_pos = Position {
        line: 0,
        col: 0,
        extra: 0,
    };
    let mut end_pos: Option<Position> = None;
    let mut sol = false; // '{' at start of line

    let old_pos = cursor();
    let mut old_end = old_pos; // remember where we started
    let mut old_start = old_end;

    // If we start on '(', '{', ')', '}', etc., use the whole block inclusive.
    if !reovim_base::editor_globals::visual_active() || same(visual_pos(), cursor()) {
        crate::value::marks::reovim_setpcmark();
        if what == i32::from(b'{') {
            // ignore indent
            while crate::value::indent::reovim_inindent(1) {
                if inc_cursor() != 0 {
                    break;
                }
            }
        }
        if gchar_cursor() == what {
            // cursor on '(' or '{', move cursor just after it
            update_cursor(|cur| cur.col += 1);
        }
    } else if lt(visual_pos(), cursor()) {
        old_start = visual_pos();
        set_cursor(visual_pos()); // cursor at low end of Visual
    } else {
        old_end = visual_pos();
    }

    // Search backwards for unclosed '(', '{', etc..
    // Put this position in start_pos.
    // Ignore quotes here.  Keep the "M" flag in 'cpo', as that is what the
    // user wants.
    let percent_cpo = reovim_base::option_values::CPOPTIONS.override_with(
        reovim_base::option_values::OptionText::copy_of(if cpo_has(cpo::MATCHBSL) {
            b"%M"
        } else {
            b"%"
        }),
    );
    let mut pos = findmatch_pos(what, None);
    if pos.is_some() {
        loop {
            let remaining = count;
            count = count.wrapping_sub(1);
            if remaining <= 0 {
                break;
            }
            pos = findmatch_pos(what, None);
            let Some(found) = pos else {
                break;
            };
            set_cursor(found);
            start_pos = found; // the findmatch for end_pos will overwrite *pos
        }
    } else {
        loop {
            let remaining = count;
            count = count.wrapping_sub(1);
            if remaining <= 0 {
                break;
            }
            pos = findmatch_pos(what, Some(retired::FM_FORWARD));
            let Some(found) = pos else {
                break;
            };
            set_cursor(found);
            start_pos = found; // the findmatch for end_pos will overwrite *pos
        }
    }
    drop(percent_cpo);

    // Search for matching ')', '}', etc.
    // Put this position in curwin->w_cursor.
    if pos.is_some() {
        end_pos = findmatch_pos(other, None);
    }
    let Some(mut end_pos) = end_pos else {
        set_cursor(old_pos);
        return FAIL;
    };
    set_cursor(end_pos);

    // Try to exclude the '(', '{', ')', '}', etc. when "include" is false.
    // If the ending is right after an indent, the starting delimiter is
    // also excluded.  In Visual mode, when the resulting area is not bigger
    // than what we started with, extend it to the next block, and then
    // exclude again.  Don't try to expand the area if the area is empty.
    #[allow(clippy::while_immutable_condition)]
    while !include {
        ml_incl(&mut start_pos);
        sol = cursor().col == 0;
        update_cursor(ml_decl);
        while crate::value::indent::reovim_inindent(1) {
            sol = true;
            if update_cursor(ml_decl) != 0 {
                break;
            }
        }

        if same(start_pos, end_pos) && reovim_base::editor_globals::visual_active() {
            set_cursor(old_pos);
            return FAIL;
        }

        // In Visual mode, when the resulting area is not bigger than what we
        // started with, extend it to the next block, and then exclude again.
        // Don't try to expand the area if the area is empty.
        if !lt(start_pos, old_start)
            && !lt(old_end, cursor())
            && !same(start_pos, cursor())
            && reovim_base::editor_globals::visual_active()
        {
            set_cursor(old_start);
            update_cursor(ml_decl);
            let Some(next_start) = findmatch_pos(what, None) else {
                set_cursor(old_pos);
                return FAIL;
            };
            start_pos = next_start;
            set_cursor(next_start);
            let Some(next_end) = findmatch_pos(other, None) else {
                set_cursor(old_pos);
                return FAIL;
            };
            end_pos = next_end;
            set_cursor(next_end);
        } else {
            break;
        }
    }

    if reovim_base::editor_globals::visual_active() {
        if selection_first_byte() == b'e' {
            update_cursor(ml_inc);
        }
        if sol && gchar_cursor() != 0 {
            update_cursor(ml_inc); // include the line break
        }
        set_visual_pos(start_pos);
        reovim_base::editor_globals::set_visual_mode(i32::from(b'v'));
        redraw_curbuf_later(retired::UPD_INVERTED); // update the inversion
        showmode();
    } else {
        oap.start = start_pos;
        oap.motion = MT_CHAR_WISE;
        oap.inclusive = false;
        if sol {
            update_cursor(ml_incl);
        } else if !lt(cursor(), start_pos) {
            // Include the character under the cursor.
            oap.inclusive = true;
        } else {
            // End is before the start (no text in between <>, [], etc.): don't
            // operate on any text.
            set_cursor(start_pos);
        }
    }

    OK
}
export!(reovim_current_block,(oap:&mut crate::input::buffer::OperatorArguments,count:i32,include:bool,what:i32,other:i32) -> i32 => current_block(oap,count,include,what,other));

/// Whether the cursor is on a "<aaa>" tag (or "</aaa>" with "end_tag").
/// Ignores "<aaa/>".
fn in_html_tag(end_tag: bool) -> bool {
    let cur = cursor();
    let arabic = crate::value::mbyte::arabic_shaping();
    let tag_start_col = crate::cursor::with_buf_line(crate::cursor::curbuf(), cur.line, |line| {
        // We search forward until the cursor, because searching backwards is
        // very slow for DBCS encodings.
        let mut idx = (cur.col.max(0) as usize).min(line.len());
        while idx > 0 {
            if line.get(idx).copied() == Some(b'<') {
                // find '<' under/before cursor
                break;
            }
            idx -= crate::value::mbyte::utf_head_off_slice(line, idx - 1) + 1;
            if line.get(idx).copied() == Some(b'>') {
                // find '>' before cursor
                break;
            }
        }
        if line.get(idx).copied() != Some(b'<') {
            return None;
        }
        let next_idx = idx + cluster_len_in_slice(line, idx, arabic);
        let next_byte = line.get(next_idx).copied().unwrap_or(0);
        if end_tag {
            // check that there is a '/' after the '<'
            return Some((idx, next_byte == b'/'));
        }
        // check that there is no '/' after the '<'
        if next_byte == b'/' {
            return Some((idx, false));
        }
        Some((idx, true))
    });
    let Some((start_col, cont)) = tag_start_col else {
        return false;
    };
    if end_tag || !cont {
        return cont;
    }

    // check that the matching '>' is not preceded by '/'
    let mut pos = Position {
        line: cur.line,
        col: start_col as i32,
        extra: 0,
    };
    let mut lc: u8 = 0;
    loop {
        if ml_inc(&mut pos) < 0 {
            return false;
        }
        let c = byte_at_pos(pos);
        if c == b'>' {
            break;
        }
        lc = c;
    }
    lc != b'/'
}

/// Find tag block under the cursor, cursor at end.
pub(crate) fn current_tagblock(
    oap: &mut crate::input::buffer::OperatorArguments,
    count_arg: i32,
    include: bool,
) -> i32 {
    let mut count = count_arg;
    let mut do_include = include;
    let save_p_ws = reovim_base::option_values::WRAPSCAN.replace(false);
    let mut is_inclusive = true;

    let old_pos = cursor();
    let mut old_end = old_pos; // remember where we started
    let mut old_start = old_end;
    if !reovim_base::editor_globals::visual_active() || selection_first_byte() == b'e' {
        ml_decl(&mut old_end); // old_end is inclusive
    }

    // If we start on "<aaa>" select that block.
    if !reovim_base::editor_globals::visual_active() || same(visual_pos(), cursor()) {
        crate::value::marks::reovim_setpcmark();

        // ignore indent
        while crate::value::indent::reovim_inindent(1) {
            if inc_cursor() != 0 {
                break;
            }
        }

        if in_html_tag(false) {
            // cursor on start tag, move to its '>'
            while byte_at_cursor() != b'>' {
                if inc_cursor() < 0 {
                    break;
                }
            }
        } else if in_html_tag(true) {
            // cursor on end tag, move to just before it
            while byte_at_cursor() != b'<' {
                if dec_cursor() < 0 {
                    break;
                }
            }
            dec_cursor();
            old_end = cursor();
        }
    } else if lt(visual_pos(), cursor()) {
        old_start = visual_pos();
        set_cursor(visual_pos()); // cursor at low end of Visual
    } else {
        old_end = visual_pos();
    }

    let arabic = crate::value::mbyte::arabic_shaping();
    let retval = 'theend: {
        loop {
            // Search backwards for unclosed "<aaa>".
            // Put this position in start_pos.
            let mut n = 0;
            while n < count {
                if search_pair(
                    c"<[^ \t>/!]\\+\\%(\\_s\\_[^>]\\{-}[^/]>\\|$\\|\\_s\\=>\\)",
                    c"</[^>]*>",
                    BACKWARD,
                ) <= 0
                {
                    set_cursor(old_pos);
                    break 'theend FAIL;
                }
                n += 1;
            }
            let mut start_pos = cursor();

            // Search for matching "</aaa>".  First isolate the "aaa".
            inc_cursor();
            let cur = cursor();
            let name = crate::cursor::with_buf_line(crate::cursor::curbuf(), cur.line, |line| {
                let start = (cur.col.max(0) as usize).min(line.len());
                let mut end = start;
                while end < line.len() {
                    let b = line[end];
                    if b == 0 || b == b'>' || white(i32::from(b)) {
                        break;
                    }
                    end += cluster_len_in_slice(line, end, arabic).max(1);
                }
                let slice = &line[start..end];
                let nul_trimmed =
                    &slice[..slice.iter().position(|b| *b == 0).unwrap_or(slice.len())];
                nul_trimmed.to_vec()
            });
            if name.is_empty() {
                set_cursor(old_pos);
                break 'theend FAIL;
            }
            let len = name.len();
            let mut spat = Vec::with_capacity(len + 39);
            spat.push(b'<');
            spat.extend_from_slice(&name);
            spat.extend_from_slice(b"\\>\\%(\\_s\\_[^>]\\{-}\\_[^/]>\\|\\_s\\?>\\)\\c\0");
            let mut epat = Vec::with_capacity(len + 9);
            epat.extend_from_slice(b"</");
            epat.extend_from_slice(&name);
            epat.extend_from_slice(b">\\c\0");

            let spat_cstr = CStr::from_bytes_with_nul(&spat).expect("NUL-terminated spat");
            let epat_cstr = CStr::from_bytes_with_nul(&epat).expect("NUL-terminated epat");
            let r = search_pair(spat_cstr, epat_cstr, FORWARD);
            drop(spat);
            drop(epat);

            if r < 1 || lt(cursor(), old_end) {
                // Can't find other end or it's before the previous end.  Could be a
                // HTML tag that doesn't have a matching end.  Search backwards for
                // another starting tag.
                count = 1;
                set_cursor(start_pos);
                continue;
            }

            if do_include {
                // Include up to the '>'.
                while byte_at_cursor() != b'>' {
                    if inc_cursor() < 0 {
                        break;
                    }
                }
            } else {
                let c = byte_at_cursor();
                // Exclude the '<' of the end tag.
                // If the closing tag is on new line, do not decrement cursor, but make
                // operation exclusive, so that the linefeed will be selected
                if c == b'<' && !reovim_base::editor_globals::visual_active() && cursor().col == 0 {
                    // do not decrement cursor
                    is_inclusive = false;
                } else if c == b'<' {
                    dec_cursor();
                }
            }
            let end_pos = cursor();

            if !do_include {
                // Exclude the start tag,
                // but skip over '>' if it appears in quotes
                let mut in_quotes = false;
                set_cursor(start_pos);
                while inc_cursor() >= 0 {
                    let ch = byte_at_cursor();
                    if ch == b'>' && !in_quotes {
                        inc_cursor();
                        start_pos = cursor();
                        break;
                    } else if ch == b'"' || ch == b'\'' {
                        in_quotes = !in_quotes;
                    }
                }
                set_cursor(end_pos);

                // If we are in Visual mode and now have the same text as before set
                // "do_include" and try again.
                if reovim_base::editor_globals::visual_active()
                    && same(start_pos, old_start)
                    && same(end_pos, old_end)
                {
                    do_include = true;
                    set_cursor(old_start);
                    count = count_arg;
                    continue;
                }
            }

            if reovim_base::editor_globals::visual_active() {
                // If the end is before the start there is no text between tags, select
                // the char under the cursor.
                if lt(end_pos, start_pos) {
                    set_cursor(start_pos);
                } else if selection_first_byte() == b'e' {
                    inc_cursor();
                }
                set_visual_pos(start_pos);
                reovim_base::editor_globals::set_visual_mode(i32::from(b'v'));
                redraw_curbuf_later(retired::UPD_INVERTED); // update the inversion
                showmode();
            } else {
                oap.start = start_pos;
                oap.motion = MT_CHAR_WISE;
                if lt(end_pos, start_pos) {
                    // End is before the start: there is no text between tags; operate
                    // on an empty region.
                    set_cursor(start_pos);
                    oap.inclusive = false;
                } else {
                    oap.inclusive = is_inclusive;
                }
            }
            break 'theend OK;
        }
    };

    reovim_base::option_values::WRAPSCAN.set(save_p_ws);
    retval
}
export!(reovim_current_tagblock,(oap:&mut crate::input::buffer::OperatorArguments,count_arg:i32,include:bool) -> i32 => current_tagblock(oap,count_arg,include));

const MT_LINE_WISE: i32 = 1;

/// Find paragraph(s) under the cursor, cursor at end.
/// "type" is 'p' for paragraph, 'S' for section (not implemented).
pub(crate) fn current_par(
    oap: &mut crate::input::buffer::OperatorArguments,
    count: i32,
    include: bool,
    kind: i32,
) -> i32 {
    let mut retval = OK;
    let mut do_white = false;

    if kind == i32::from(b'S') {
        // not implemented yet
        return FAIL;
    }

    let mut start_lnum = cursor().line;

    // When visual area is more than one line: extend it.
    let mut extend =
        reovim_base::editor_globals::visual_active() && start_lnum != visual_pos().line;
    loop {
        if extend {
            let dir = if start_lnum < visual_pos().line {
                BACKWARD
            } else {
                FORWARD
            };
            let limit = || if dir == BACKWARD { 1 } else { lines() };
            let mut i = count;
            loop {
                i -= 1;
                if i < 0 {
                    break;
                }
                if start_lnum == limit() {
                    retval = FAIL;
                    break;
                }

                let mut prev_start_is_white: i32 = -1;
                for _ in 0..2 {
                    start_lnum += dir;
                    let start_is_white =
                        crate::search::patterns::state::reovim_search_line_white(start_lnum);
                    if prev_start_is_white == i32::from(start_is_white) {
                        start_lnum -= dir;
                        break;
                    }
                    loop {
                        if start_lnum == limit() {
                            break;
                        }
                        if start_is_white
                            != crate::search::patterns::state::reovim_search_line_white(
                                start_lnum + dir,
                            )
                            || (!start_is_white
                                && start_ps(start_lnum + i32::from(dir > 0), 0, false))
                        {
                            break;
                        }
                        start_lnum += dir;
                    }
                    if !include {
                        break;
                    }
                    if start_lnum == limit() {
                        break;
                    }
                    prev_start_is_white = i32::from(start_is_white);
                }
            }
            update_cursor(|cur| {
                cur.line = start_lnum;
                cur.col = 0;
            });
            return retval;
        }

        // First move back to the start_lnum of the paragraph or white lines
        let white_in_front = crate::search::patterns::state::reovim_search_line_white(start_lnum);
        while start_lnum > 1 {
            if white_in_front {
                // stop at first white line
                if !crate::search::patterns::state::reovim_search_line_white(start_lnum - 1) {
                    break;
                }
            } else if crate::search::patterns::state::reovim_search_line_white(start_lnum - 1)
                || start_ps(start_lnum, 0, false)
            {
                // stop at first non-white line of start of paragraph
                break;
            }
            start_lnum -= 1;
        }

        // Move past the end of any white lines.
        let mut end_lnum = start_lnum;
        while end_lnum <= lines()
            && crate::search::patterns::state::reovim_search_line_white(end_lnum)
        {
            end_lnum += 1;
        }

        end_lnum -= 1;
        let mut i = count;
        if !include && white_in_front {
            i -= 1;
        }
        loop {
            let remaining = i;
            i = i.wrapping_sub(1);
            if remaining == 0 {
                break;
            }
            if end_lnum == lines() {
                return FAIL;
            }

            if !include {
                do_white = crate::search::patterns::state::reovim_search_line_white(end_lnum + 1);
            }

            if include || !do_white {
                end_lnum += 1;
                // skip to end of paragraph
                while end_lnum < lines()
                    && !crate::search::patterns::state::reovim_search_line_white(end_lnum + 1)
                    && !start_ps(end_lnum + 1, 0, false)
                {
                    end_lnum += 1;
                }
            }

            if i == 0 && white_in_front && include {
                break;
            }

            // skip to end of white lines after paragraph
            if include || do_white {
                while end_lnum < lines()
                    && crate::search::patterns::state::reovim_search_line_white(end_lnum + 1)
                {
                    end_lnum += 1;
                }
            }
        }

        // If there are no empty lines at the end, try to find some empty lines at
        // the start (if we don't already have any).
        if !white_in_front
            && !crate::search::patterns::state::reovim_search_line_white(end_lnum)
            && include
        {
            while start_lnum > 1
                && crate::search::patterns::state::reovim_search_line_white(start_lnum - 1)
            {
                start_lnum -= 1;
            }
        }

        if reovim_base::editor_globals::visual_active() {
            // Problem: when doing "Vipipip" crossing two paragraphs is not handled
            // right.  Check for a second line of white space.
            if reovim_base::editor_globals::visual_mode() == i32::from(b'V')
                && start_lnum == cursor().line
            {
                extend = true;
                continue;
            }
            let mut vis = visual_pos();
            if vis.line != start_lnum {
                vis.line = start_lnum;
                vis.col = 0;
                set_visual_pos(vis);
            }
            reovim_base::editor_globals::set_visual_mode(i32::from(b'V'));
            redraw_curbuf_later(retired::UPD_INVERTED); // update the inversion
            showmode();
        } else {
            oap.start.line = start_lnum;
            oap.start.col = 0;
            oap.motion = MT_LINE_WISE;
        }
        update_cursor(|cur| {
            cur.line = end_lnum;
            cur.col = 0;
        });

        return OK;
    }
}
export!(reovim_current_par,(oap:&mut crate::input::buffer::OperatorArguments,count:i32,include:bool,kind:i32) -> i32 => current_par(oap,count,include,kind));

/// Returns whether `escape` (a `'quoteescape'` UTF-8 option string) contains `byte`,
/// matching `vim_strchr(escape, byte as i32)` semantics without C pointer scans.
fn escape_contains_byte(escape: &[u8], byte: u8) -> bool {
    if escape.is_empty() {
        return false;
    }
    if byte < 0x80 {
        escape.contains(&byte)
    } else {
        let needle = [0xc0 | (byte >> 6), 0x80 | (byte & 0x3f)];
        escape.windows(2).any(|w| w == needle)
    }
}

/// Search forward for `quotechar` in `line[col..]`, skipping characters escaped by `escape`.
/// Returns `Some(col)` when found, or `None` when not found.
fn find_next_quote_bytes(
    line: &[u8],
    mut col: usize,
    quotechar: i32,
    escape: &[u8],
    char_len: impl Fn(&[u8]) -> usize,
) -> Option<usize> {
    while col < line.len() {
        let c = line[col];
        if escape_contains_byte(escape, c) {
            col += 1;
            if col >= line.len() {
                return None;
            }
        } else if i32::from(c) == quotechar {
            return Some(col);
        }
        col += char_len(&line[col..]).max(1);
    }
    None
}

/// Search backward in `line[..col_start]` for an unescaped `quotechar`.
/// Returns the byte offset of the found quote, or `0` when not found.
fn find_prev_quote_bytes(
    line: &[u8],
    col_start: usize,
    quotechar: i32,
    escape: &[u8],
    head_off: impl Fn(&[u8], usize) -> usize,
) -> usize {
    let mut col = col_start.min(line.len());
    while col > 0 {
        col -= 1;
        col -= head_off(line, col);
        let mut n = 0usize;
        if !escape.is_empty() {
            while col > n && escape_contains_byte(escape, line[col - n - 1]) {
                n += 1;
            }
        }
        if n & 1 != 0 {
            col -= n; // uneven number of escape chars, skip it
        } else if i32::from(line[col]) == quotechar {
            break;
        }
    }
    col
}

/// Find quote under the cursor, cursor at end.
/// Returns true if found, else false.
pub(crate) fn current_quote(
    oap: &mut crate::input::buffer::OperatorArguments,
    count: i32,
    include: bool,
    quotechar: i32,
) -> bool {
    let mut col_end: i32 = 0;
    let mut col_start = cursor().col;
    let mut inclusive = false;
    let mut vis_empty = true; // Visual selection <= 1 char
    let mut vis_bef_curs = false; // Visual starts before cursor
    let mut did_exclusive_adj = false; // adjusted pos for 'selection'
    let mut inside_quotes = false; // Looks like "i'" done before
    let mut selected_quote = false; // Has quote inside selection
    let mut i: i32;
    let mut restore_vis_bef = false; // restore (*VIsual()) on abort

    // When 'selection' is "exclusive" move the cursor to where it would be
    // with 'selection' "inclusive", so that the logic is the same for both.
    // The cursor then is moved forward after adjusting the area.
    if reovim_base::editor_globals::visual_active() {
        // this only works within one line
        if visual_pos().line != cursor().line {
            return false;
        }

        vis_bef_curs = lt(visual_pos(), cursor());
        vis_empty = same(visual_pos(), cursor());
        if selection_first_byte() == b'e' {
            if vis_bef_curs {
                dec_cursor();
                did_exclusive_adj = true;
            } else if !vis_empty {
                let mut vis = visual_pos();
                ml_dec(&mut vis);
                set_visual_pos(vis);
                did_exclusive_adj = true;
            }
            vis_empty = same(visual_pos(), cursor());
            if !vis_bef_curs && !vis_empty {
                // VIsual needs to be start of Visual selection.
                swap_cursor_and_visual();
                vis_bef_curs = true;
                restore_vis_bef = true;
            }
        }
    }

    let qe_bytes = curbuf_live().read_cstr_bytes(buf::QUOTEESCAPE).to_vec();
    let line_bytes =
        crate::cursor::with_buf_line(crate::cursor::curbuf(), cursor().line, |s| s.to_vec());
    let at = |idx: i32| -> i32 {
        usize::try_from(idx)
            .ok()
            .and_then(|pos| line_bytes.get(pos))
            .copied()
            .map_or(0, i32::from)
    };
    let arabic = crate::value::mbyte::arabic_shaping();
    let next_quote = |col: i32, escape: &[u8]| -> i32 {
        let Ok(start) = usize::try_from(col) else {
            return -1;
        };
        find_next_quote_bytes(&line_bytes, start, quotechar, escape, |rest| {
            cluster_len_in_slice(rest, 0, arabic)
        })
        .map_or(-1, |idx| idx as i32)
    };
    let prev_quote = |col: i32, escape: &[u8]| -> i32 {
        let start = col.max(0) as usize;
        find_prev_quote_bytes(&line_bytes, start, quotechar, escape, |buf, idx| {
            crate::value::mbyte::utf_head_off_slice(buf, idx)
        }) as i32
    };
    let found = 'search: {
        if !vis_empty {
            // Check if the existing selection exactly spans the text inside
            // quotes.
            if vis_bef_curs {
                inside_quotes = visual_pos().col > 0
                    && at(visual_pos().col - 1) == quotechar
                    && at(cursor().col) != 0
                    && at(cursor().col + 1) == quotechar;
                i = visual_pos().col;
                col_end = cursor().col;
            } else {
                inside_quotes = cursor().col > 0
                    && at(cursor().col - 1) == quotechar
                    && at(visual_pos().col) != 0
                    && at(visual_pos().col + 1) == quotechar;
                i = cursor().col;
                col_end = visual_pos().col;
            }

            // Find out if we have a quote in the selection.
            while i <= col_end {
                // check for going over the end of the line, which can happen if
                // the line was changed after the Visual area was selected.
                if at(i) == 0 {
                    break;
                }
                let c = at(i);
                i += 1;
                if c == quotechar {
                    selected_quote = true;
                    break;
                }
            }
        }

        if !vis_empty && at(col_start) == quotechar {
            // Already selecting something and on a quote character.  Find the
            // next quoted string.
            if vis_bef_curs {
                // Assume we are on a closing quote: move to after the next
                // opening quote.
                col_start = next_quote(col_start + 1, &[]);
                if col_start < 0 {
                    break 'search false;
                }
                col_end = next_quote(col_start + 1, &qe_bytes);
                if col_end < 0 {
                    // We were on a starting quote perhaps?
                    col_end = col_start;
                    col_start = cursor().col;
                }
            } else {
                col_end = prev_quote(col_start, &[]);
                if at(col_end) != quotechar {
                    break 'search false;
                }
                col_start = prev_quote(col_end, &qe_bytes);
                if at(col_start) != quotechar {
                    // We were on an ending quote perhaps?
                    col_start = col_end;
                    col_end = cursor().col;
                }
            }
        } else if at(col_start) == quotechar || !vis_empty {
            let mut first_col = col_start;

            if !vis_empty {
                if vis_bef_curs {
                    first_col = next_quote(col_start, &[]);
                } else {
                    first_col = prev_quote(col_start, &[]);
                }
            }
            // The cursor is on a quote, we don't know if it's the opening or
            // closing quote.  Search from the start of the line to find out.
            // Also do this when there is a Visual area, a' may leave the cursor
            // in between two strings.
            col_start = 0;
            loop {
                // Find open quote character.
                col_start = next_quote(col_start, &[]);
                if col_start < 0 || col_start > first_col {
                    break 'search false;
                }
                // Find close quote character.
                col_end = next_quote(col_start + 1, &qe_bytes);
                if col_end < 0 {
                    break 'search false;
                }
                // If is cursor between start and end quote character, it is
                // target text object.
                if col_start <= first_col && first_col <= col_end {
                    break;
                }
                col_start = col_end + 1;
            }
        } else {
            // Search backward for a starting quote.
            col_start = prev_quote(col_start, &qe_bytes);
            if at(col_start) != quotechar {
                // No quote before the cursor, look after the cursor.
                col_start = next_quote(col_start, &[]);
                if col_start < 0 {
                    break 'search false;
                }
            }

            // Find close quote character.
            col_end = next_quote(col_start + 1, &qe_bytes);
            if col_end < 0 {
                break 'search false;
            }
        }
        true
    };
    if !found {
        if reovim_base::editor_globals::visual_active() && selection_first_byte() == b'e' {
            if did_exclusive_adj {
                inc_cursor();
            }
            if restore_vis_bef {
                swap_cursor_and_visual();
            }
        }
        return false;
    }

    // When "include" is true, include spaces after closing quote or before
    // the starting quote.
    if include {
        if white(at(col_end + 1)) {
            while white(at(col_end + 1)) {
                col_end += 1;
            }
        } else {
            while col_start > 0 && white(at(col_start - 1)) {
                col_start -= 1;
            }
        }
    }

    // Set start position.  After vi" another i" must include the ".
    // For v2i" include the quotes.
    if !include && count < 2 && (vis_empty || !inside_quotes) {
        col_start += 1;
    }
    set_cursor_col(col_start);
    if reovim_base::editor_globals::visual_active() {
        // Set the start of the Visual area when the Visual area was empty, we
        // were just inside quotes or the Visual area didn't start at a quote
        // and didn't include a quote.
        if vis_empty
            || (vis_bef_curs
                && !selected_quote
                && (inside_quotes
                    || (at(visual_pos().col) != quotechar
                        && (visual_pos().col == 0 || at(visual_pos().col - 1) != quotechar))))
        {
            set_visual_pos(cursor());
            redraw_curbuf_later(retired::UPD_INVERTED);
        }
    } else {
        oap.start = cursor();
        oap.motion = MT_CHAR_WISE;
    }

    // Set end position.
    set_cursor_col(col_end);
    if (include || count > 1 || (!vis_empty && inside_quotes)) && update_cursor(ml_inc) == 2 {
        // After vi" another i" must include the ".
        inclusive = true;
    }
    if reovim_base::editor_globals::visual_active() {
        if vis_empty || vis_bef_curs {
            // decrement cursor when 'selection' is not exclusive
            if selection_first_byte() != b'e' {
                dec_cursor();
            }
        } else {
            // Cursor is at start of Visual area.  Set the end of the Visual
            // area when it was just inside quotes or it didn't end at a
            // quote.
            if inside_quotes
                || (!selected_quote
                    && at(visual_pos().col) != quotechar
                    && (at(visual_pos().col) == 0 || at(visual_pos().col + 1) != quotechar))
            {
                dec_cursor();
                set_visual_pos(cursor());
            }
            set_cursor_col(col_start);
        }
        if reovim_base::editor_globals::visual_mode() == i32::from(b'V') {
            reovim_base::editor_globals::set_visual_mode(i32::from(b'v'));
            reovim_base::editor_globals::set_redraw_cmdline(true); // show mode later
        }
    } else {
        // Set inclusive and other oap's flags.
        oap.inclusive = inclusive;
    }

    true
}
export!(reovim_current_quote,(oap:&mut crate::input::buffer::OperatorArguments,count:i32,include:bool,quotechar:i32) -> bool => current_quote(oap,count,include,quotechar));

#[cfg(test)]
mod inmacro_safe_tests {
    use super::inmacro_bytes;

    #[test]
    fn matches_standard_two_byte_pairs() {
        let opt = b"IPLPPPQPP TPHPLIPpLpItpplpipbp";
        assert!(inmacro_bytes(opt, b"IP foo"));
        assert!(inmacro_bytes(opt, b"LP"));
        assert!(inmacro_bytes(opt, b"bp"));
        assert!(!inmacro_bytes(opt, b"ZZ"));
        assert!(!inmacro_bytes(opt, b""));
    }

    #[test]
    fn space_in_option_matches_space_or_eol() {
        assert!(inmacro_bytes(b"P ", b"P"));
        assert!(inmacro_bytes(b"P ", b"P hello"));
        assert!(!inmacro_bytes(b"P ", b"PP"));
        assert!(inmacro_bytes(b"  ", b""));
        assert!(inmacro_bytes(b"  ", b" "));
        assert!(inmacro_bytes(b"  ", b"  x"));
        assert!(!inmacro_bytes(b" x", b""));
    }

    #[test]
    fn odd_length_option_trailing_byte() {
        assert!(inmacro_bytes(b"ABC", b"C"));
        assert!(inmacro_bytes(b"ABC", b"C rest"));
        assert!(!inmacro_bytes(b"ABC", b"CD"));
        assert!(!inmacro_bytes(b"ABC", b"ZZ"));
    }

    #[test]
    fn preserves_non_utf8_bytes() {
        assert!(inmacro_bytes(b"\x80\xff", b"\x80\xfftail"));
        assert!(!inmacro_bytes(b"\x80\xff", b"\x80\xfe"));
    }

    #[test]
    fn escape_contains_byte_handles_ascii_and_latin1_utf8() {
        use super::escape_contains_byte;
        assert!(!escape_contains_byte(b"", b'\\'));
        assert!(escape_contains_byte(b"\\/", b'\\'));
        assert!(!escape_contains_byte(b"\\/", b'"'));
        // U+00A5 ('¥') is encoded as [0xC2, 0xA5] in UTF-8
        assert!(escape_contains_byte("¥".as_bytes(), 0xA5));
        assert!(!escape_contains_byte("¥".as_bytes(), 0xA4));
    }

    #[test]
    fn find_next_quote_bytes_skips_escaped_and_trailing_escape() {
        use super::find_next_quote_bytes;
        let step = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or(1, char::len_utf8)
        };
        assert_eq!(
            find_next_quote_bytes(br#"a "b\"c" d"#, 0, i32::from(b'"'), b"\\", step),
            Some(2)
        );
        assert_eq!(
            find_next_quote_bytes(br#"a "b\"c" d"#, 3, i32::from(b'"'), b"\\", step),
            Some(7)
        );
        assert_eq!(
            find_next_quote_bytes(br#"a "b\\" d"#, 3, i32::from(b'"'), b"\\", step),
            Some(6)
        );
        assert_eq!(
            find_next_quote_bytes(br#"abc\"#, 0, i32::from(b'"'), b"\\", step),
            None
        );
        assert_eq!(
            find_next_quote_bytes(br#"abc"#, 0, i32::from(b'"'), b"", step),
            None
        );
        assert_eq!(
            find_next_quote_bytes("한\"글\"".as_bytes(), 0, i32::from(b'"'), b"\\", step),
            Some(3)
        );
    }

    #[test]
    fn find_prev_quote_bytes_handles_even_odd_escapes_and_utf8() {
        use super::find_prev_quote_bytes;
        let head = |buf: &[u8], idx: usize| {
            let mut off = 0;
            while idx > off && (buf[idx - off] & 0xc0) == 0x80 {
                off += 1;
            }
            off
        };
        assert_eq!(
            find_prev_quote_bytes(br#"a "b" c"#, 6, i32::from(b'"'), b"\\", head),
            4
        );
        assert_eq!(
            find_prev_quote_bytes(br#"a \"b"#, 4, i32::from(b'"'), b"\\", head),
            0
        );
        assert_eq!(
            find_prev_quote_bytes(br#"a \\"b"#, 5, i32::from(b'"'), b"\\", head),
            4
        );
        assert_eq!(
            find_prev_quote_bytes(br#"no quote"#, 5, i32::from(b'"'), b"\\", head),
            0
        );
        assert_eq!(
            find_prev_quote_bytes(
                "한\"글".as_bytes(),
                "한\"글".len(),
                i32::from(b'"'),
                b"\\",
                head
            ),
            3
        );
    }
}
