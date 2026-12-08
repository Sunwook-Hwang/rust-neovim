//! Word, sentence and paragraph motions and all text objects.
use super::textobject_retired as retired;
use crate::value::mbyte::Position;
use core::ffi::c_void;
use core::ptr;

macro_rules! export {
    (safe $symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        pub(crate) fn $symbol($($arg:$ty),*) -> $ret {
            $kernel($($arg),*)
        }
    };
    (@unsafe $symbol:ident,($($arg:ident:$ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        pub(crate) unsafe fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: Caller passes valid editor pointers per the textobject contract.
            unsafe { $body }
        }
    };
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        export!(@unsafe $symbol,($($arg:$ty),*) -> $ret, $kernel($($arg),*));
    };
    ($symbol:ident,($($arg:ident:$ty:ty),*) -> $ret:ty => $body:expr) => {
        export!(@unsafe $symbol,($($arg:$ty),*) -> $ret, $body);
    };
}
// The production `gchar`, `inc_cursor` and `dec_cursor` callbacks are C relays to
// these Rust owners. Word motions run them per character, so they call them directly.
use crate::cursor::reovim_dec_cursor as dec_cursor;
use crate::cursor::reovim_gchar_cursor as gchar_cursor;
use crate::cursor::reovim_inc_cursor as inc_cursor;
use crate::cursor::{field, load};

const FORWARD: i32 = 1;
const BACKWARD: i32 = -1;
const FAIL: i32 = 0;
const OK: i32 = 1;

use crate::value::cindent::{cursor, line_count as lines};
fn white(c: i32) -> bool {
    c == 32 || c == 9
}
/// vim_strchr() on an ASCII-only set: NUL and non-ASCII characters never match.
fn in_set(c: i32, set: &[u8]) -> bool {
    c > 0 && c < 0x80 && set.contains(&(c as u8))
}
fn line_empty(lnum: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` line `lnum` is valid.
    unsafe { *retired::ml_get(lnum) == 0 }
}
fn same(a: Position, b: Position) -> bool {
    a.line == b.line && a.col == b.col && a.extra == b.extra
}

/// Move the cursor "count" sentences in direction "dir".
/// A sentence ends at '.', '!' or '?' followed by the end of the line, a space
/// or a tab (two spaces with 'J' in 'cpoptions'), after any closing ) ] " '.
/// Paragraph and section boundaries are also sentence boundaries.
fn findsent(dir: i32, mut count: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let mut c: i32;
        let mut noskip = false; // do not skip blanks
        let mut pos = *cursor();
        let func = if dir == FORWARD {
            retired::incl
        } else {
            retired::decl
        };

        loop {
            let remaining = count;
            count = count.wrapping_sub(1);
            if remaining == 0 {
                break;
            }
            let prev_pos = pos;

            'found: {
                // if on an empty line, skip up to next non-empty line
                if retired::gchar_pos(&raw mut pos) == 0 {
                    loop {
                        if func(&raw mut pos) == -1 {
                            break;
                        }
                        if retired::gchar_pos(&raw mut pos) != 0 {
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
                    retired::decl(&raw mut pos);
                }

                // go back to the previous non-white non-punctuation character
                let mut found_dot = false;
                loop {
                    c = retired::gchar_pos(&raw mut pos);
                    if !(white(c) || in_set(c, b".!?)]\"'")) {
                        break;
                    }
                    let mut tpos = pos;
                    if retired::decl(&raw mut tpos) == -1
                        || (line_empty(tpos.line) && dir == FORWARD)
                    {
                        break;
                    }
                    if found_dot {
                        break;
                    }
                    if in_set(c, b".!?") {
                        found_dot = true;
                    }
                    if in_set(c, b")]\"'")
                        && !in_set(retired::gchar_pos(&raw mut tpos), b".!?)]\"'")
                    {
                        break;
                    }
                    retired::decl(&raw mut pos);
                }

                // remember the line where the search started
                let startlnum = pos.line;
                let cpo_j = core::ffi::CStr::from_ptr((*retired::p_cpo()).cast())
                    .to_bytes()
                    .contains(&b'J');

                loop {
                    // find end of sentence
                    c = retired::gchar_pos(&raw mut pos);
                    if c == 0 || (pos.col == 0 && start_ps(pos.line, 0, false)) {
                        if dir == BACKWARD && pos.line != startlnum {
                            pos.line += 1;
                        }
                        break;
                    }
                    if c == i32::from(b'.') || c == i32::from(b'!') || c == i32::from(b'?') {
                        let mut tpos = pos;
                        loop {
                            c = retired::inc(&raw mut tpos);
                            if c == -1 {
                                break;
                            }
                            c = retired::gchar_pos(&raw mut tpos);
                            if !in_set(c, b")]\"'") {
                                break;
                            }
                        }
                        if c == -1
                            || (!cpo_j && (c == 32 || c == 9))
                            || c == 0
                            || (cpo_j
                                && (c == 32
                                    && retired::inc(&raw mut tpos) >= 0
                                    && retired::gchar_pos(&raw mut tpos) == 32))
                        {
                            pos = tpos;
                            if retired::gchar_pos(&raw mut pos) == 0 {
                                // skip NUL at EOL
                                retired::inc(&raw mut pos);
                            }
                            break;
                        }
                    }
                    if func(&raw mut pos) == -1 {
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
                    c = retired::gchar_pos(&raw mut pos);
                    if !(c == 32 || c == 9) {
                        break;
                    }
                    if retired::incl(&raw mut pos) == -1 {
                        break;
                    }
                }
            }
            if same(prev_pos, pos) {
                // didn't actually move, forward one char and try again
                if func(&raw mut pos) == -1 {
                    if count != 0 {
                        return FAIL;
                    }
                    break;
                }
                count = count.wrapping_add(1);
            }
        }

        retired::setpcmark();
        *cursor() = pos;
        OK
    }
}
export!(safe reovim_findsent,findsent,(dir:i32,count:i32) -> i32);

/// Find the start of the next paragraph or section in direction "dir".
/// Paragraphs are currently supposed to be separated by empty lines.
/// If "what" is NUL we go to the next paragraph, '{' or '}' the next section.
/// If "both" is true also stop at '}'.
fn findpar(pincl: &mut bool, dir: i32, mut count: i32, what: i32, both: bool) -> bool {
    // SAFETY: Main-thread editor runtime; current window/buffer/cursor are live.
    unsafe {
        let mut fold_first: i32 = 0; // first line of a closed fold
        let mut fold_last: i32 = 0; // last line of a closed fold
        let mut curr = (*cursor()).line;

        loop {
            let remaining = count;
            count = count.wrapping_sub(1);
            if remaining == 0 {
                break;
            }
            let mut did_skip = false; // true after separating lines have been skipped
            let mut first = true; // true on first line
            loop {
                if *retired::ml_get(curr) != 0 {
                    did_skip = true;
                }

                // skip folded lines
                let mut fold_skipped = false;
                if first
                    && retired::hasFolding(
                        *retired::curwin(),
                        curr,
                        &raw mut fold_first,
                        &raw mut fold_last,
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
        retired::setpcmark();
        if both && *retired::ml_get(curr) == b'}' {
            // include line with '}'
            curr += 1;
        }
        (*cursor()).line = curr;
        if curr == lines() && what != i32::from(b'}') && dir == FORWARD {
            let line = retired::ml_get(curr);

            // Put the cursor on the last character in the last line and make the
            // motion inclusive.
            (*cursor()).col = retired::ml_get_len(curr);
            if (*cursor()).col != 0 {
                (*cursor()).col -= 1;
                (*cursor()).col -= retired::utf_head_off(line, line.add((*cursor()).col as usize));
                *pincl = true;
            }
        } else {
            (*cursor()).col = 0;
        }
        true
    }
}
export!(reovim_findpar,(pincl:*mut bool,dir:i32,count:i32,what:i32,both:bool) -> bool => findpar(&mut *pincl,dir,count,what,both));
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
    // SAFETY: Single-threaded editor runtime; `curbuf` line and paragraph/section options are live.
    unsafe {
        let s = retired::ml_get(lnum);
        if i32::from(*s) == para || *s == 0x0c || (both && *s == b'}') {
            return true;
        }
        if *s != b'.' {
            return false;
        }
        let tail = core::ffi::CStr::from_ptr(s.add(1).cast()).to_bytes();
        let sections = core::ffi::CStr::from_ptr((*retired::p_sections()).cast()).to_bytes();
        if inmacro_bytes(sections, tail) {
            return true;
        }
        para == 0 && {
            let para_opt = core::ffi::CStr::from_ptr((*retired::p_para()).cast()).to_bytes();
            inmacro_bytes(para_opt, tail)
        }
    }
}
export!(safe reovim_start_ps,start_ps,(lnum:i32,para:i32,both:bool) -> bool);

std::thread_local! {
    /// True for "W", "B" or "E" (bigword class mode in `cls()`).
    static CLS_BIGWORD: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// Class of the character under the cursor: 0 for blank or NUL, 1 for
/// punctuation, 2 or higher for keyword characters.  With a big word every
/// non-blank is class 1.
fn cls() -> i32 {
    let mut c = gchar_cursor();
    if c == 32 || c == 9 || c == 0 {
        return 0;
    }
    c = retired::utf_class(c);
    // If cls_bigword is true, report all non-blank characters as class 1.
    if c != 0 && CLS_BIGWORD.with(core::cell::Cell::get) {
        return 1;
    }
    c
}

/// Go forward "count" words ("w" and "W").  With "eol" the last word stops
/// at the end of the line (for operators).
fn fwd_word(mut count: i32, bigword: bool, eol: bool) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        (*cursor()).extra = 0;
        CLS_BIGWORD.with(|c| c.set(bigword));
        loop {
            count -= 1;
            if count < 0 {
                break;
            }
            // When inside a range of folded lines, move to the last char of the
            // last line.
            if retired::hasFolding(
                *retired::curwin(),
                (*cursor()).line,
                ptr::null_mut(),
                &raw mut (*cursor()).line,
            ) {
                let _ = retired::coladvance(*retired::curwin(), retired::MAXCOL);
            }
            let sclass = cls(); // starting class

            // We always move at least one character, unless on the last
            // char in the buffer.
            let last_line = (*cursor()).line == lines();
            let mut i = inc_cursor();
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
                while cls() == sclass {
                    i = inc_cursor();
                    if i == -1 || (i >= 1 && eol && count == 0) {
                        return OK;
                    }
                }
            }

            // go to next non-white
            while cls() == 0 {
                // We'll stop if we land on a blank line
                if (*cursor()).col == 0 && *retired::get_cursor_line_ptr() == 0 {
                    break;
                }

                i = inc_cursor();
                if i == -1 || (i >= 1 && eol && count == 0) {
                    return OK;
                }
            }
        }
        OK
    }
}
export!(safe reovim_fwd_word,fwd_word,(count:i32,bigword:bool,eol:bool) -> i32);

/// Go backward "count" words ("b" and "B").  With "stop" stop at the next
/// change of class.
fn bck_word(mut count: i32, bigword: bool, mut stop: bool) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        (*cursor()).extra = 0;
        CLS_BIGWORD.with(|c| c.set(bigword));
        loop {
            count -= 1;
            if count < 0 {
                break;
            }
            // When inside a range of folded lines, move to the first char of the
            // first line.
            if retired::hasFolding(
                *retired::curwin(),
                (*cursor()).line,
                &raw mut (*cursor()).line,
                ptr::null_mut(),
            ) {
                (*cursor()).col = 0;
            }
            let sclass = cls(); // starting class
            if dec_cursor() == -1 {
                // started at start of file
                return FAIL;
            }

            'finished: {
                if !stop || sclass == cls() || sclass == 0 {
                    // Skip white space before the word.
                    // Stop on an empty line.
                    while cls() == 0 {
                        if (*cursor()).col == 0 && line_empty((*cursor()).line) {
                            break 'finished;
                        }
                        if dec_cursor() == -1 {
                            // hit start of file, stop here
                            return OK;
                        }
                    }

                    // Move backward to start of this word.
                    let class = cls();
                    if skip_chars(class, BACKWARD) {
                        return OK;
                    }
                }

                inc_cursor(); // overshot - forward one
            }
            stop = false;
        }
        retired::adjust_skipcol();
        OK
    }
}
export!(safe reovim_bck_word,bck_word,(count:i32,bigword:bool,stop:bool) -> i32);

/// Go to the end of the word ("e" and "E").  With "stop" stop at the next
/// change of class; with "empty" also stop on an empty line.
fn end_word(mut count: i32, bigword: bool, mut stop: bool, empty: bool) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        (*cursor()).extra = 0;
        CLS_BIGWORD.with(|c| c.set(bigword));

        // If adjusted cursor position previously, unadjust it.
        if *(*retired::p_sel()) == b'e'
            && (*retired::VIsual_active())
            && reovim_base::editor_globals::visual_mode() == i32::from(b'v')
            && reovim_base::editor_globals::visual_select_exclu_adj() != 0
        {
            retired::reovim_textobject_native_unadjust_for_sel();
        }

        loop {
            count -= 1;
            if count < 0 {
                break;
            }
            // When inside a range of folded lines, move to the last char of the
            // last line.
            if retired::hasFolding(
                *retired::curwin(),
                (*cursor()).line,
                ptr::null_mut(),
                &raw mut (*cursor()).line,
            ) {
                let _ = retired::coladvance(*retired::curwin(), retired::MAXCOL);
            }
            let sclass = cls(); // starting class
            if inc_cursor() == -1 {
                return FAIL;
            }

            'finished: {
                // If we're in the middle of a word, we just have to move to the end
                // of it.
                if cls() == sclass && sclass != 0 {
                    // Move forward to end of the current word
                    if skip_chars(sclass, FORWARD) {
                        return FAIL;
                    }
                } else if !stop || sclass == 0 {
                    // We'll just have to move to the end of the next word after
                    // the previous word.  Skip white space, stop on an empty line.
                    while cls() == 0 {
                        if empty && (*cursor()).col == 0 && line_empty((*cursor()).line) {
                            break 'finished;
                        }
                        if inc_cursor() == -1 {
                            // hit end of file, stop here
                            return FAIL;
                        }
                    }

                    // Move forward to the end of this word.
                    let class = cls();
                    if skip_chars(class, FORWARD) {
                        return FAIL;
                    }
                }
                dec_cursor(); // overshot - one char backward
            }
            stop = false; // we move only one word less
        }
        OK
    }
}
export!(safe reovim_end_word,end_word,(count:i32,bigword:bool,stop:bool,empty:bool) -> i32);

/// Move back to the end of the word ("ge" and "gE").  With "eol" stop at
/// the end of the line.
fn bckend_word(mut count: i32, bigword: bool, eol: bool) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        (*cursor()).extra = 0;
        CLS_BIGWORD.with(|c| c.set(bigword));
        loop {
            count -= 1;
            if count < 0 {
                break;
            }
            let mut i: i32;
            let sclass = cls(); // starting class
            i = dec_cursor();
            if i == -1 {
                return FAIL;
            }
            if eol && i == 1 {
                return OK;
            }

            // Move backward to before the start of this word.
            if sclass != 0 {
                while cls() == sclass {
                    i = dec_cursor();
                    if i == -1 || (eol && i == 1) {
                        return OK;
                    }
                }
            }

            // Move backward to end of the previous word
            while cls() == 0 {
                if (*cursor()).col == 0 && line_empty((*cursor()).line) {
                    break;
                }
                i = dec_cursor();
                if i == -1 || (eol && i == 1) {
                    return OK;
                }
            }
        }
        retired::adjust_skipcol();
        OK
    }
}
export!(safe reovim_bckend_word,bckend_word,(count:i32,bigword:bool,eol:bool) -> i32);

/// Skip a row of characters of the same class.
/// Return true when end-of-file reached, false otherwise.
fn skip_chars(cclass: i32, dir: i32) -> bool {
    while cls() == cclass {
        let moved = if dir == FORWARD {
            inc_cursor()
        } else {
            dec_cursor()
        };
        if moved == -1 {
            return true;
        }
    }
    false
}

/// Go back to the start of the word or the start of white space.
fn back_in_line() {
    // SAFETY: Single-threaded editor runtime; `curwin->w_cursor` is live.
    unsafe {
        let sclass = cls(); // starting class
        loop {
            if (*cursor()).col == 0 {
                // stop at start of line
                break;
            }
            retired::dec_cursor();
            if cls() != sclass {
                // stop at start of word
                retired::inc_cursor();
                break;
            }
        }
    }
}

fn find_first_blank(posp: &mut Position) {
    // SAFETY: Single-threaded editor runtime; `posp` is a valid position in `curbuf`.
    unsafe {
        while retired::decl(posp) != -1 {
            let c = retired::gchar_pos(posp);
            if !white(c) {
                retired::incl(posp);
                break;
            }
        }
    }
}

/// Skip count/2 sentences and count/2 separating white spaces.
fn findsent_forward(mut count: i32, mut at_start_sent: bool) {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        loop {
            let remaining = count;
            count = count.wrapping_sub(1);
            if remaining == 0 {
                break;
            }
            findsent(FORWARD, 1);
            if at_start_sent {
                find_first_blank(&mut *cursor());
            }
            if count == 0 || at_start_sent {
                retired::decl(cursor());
            }
            at_start_sent = !at_start_sent;
        }
    }
}

const MT_CHAR_WISE: i32 = 0;
fn lt(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}

/// Find word under cursor, cursor at end.
/// Used while an operator is pending, and in Visual mode.
fn current_word(
    oap: &mut crate::input::buffer::OperatorArguments,
    mut count: i32,
    include: bool,
    bigword: bool,
) -> i32 {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let mut start_pos = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        let mut inclusive = true;
        let mut include_white = false;

        CLS_BIGWORD.with(|c| c.set(bigword));

        // Correct cursor when 'selection' is exclusive
        if (*retired::VIsual_active())
            && *(*retired::p_sel()) == b'e'
            && lt(*retired::VIsual(), *cursor())
        {
            retired::dec_cursor();
        }

        // When Visual mode is not active, or when the VIsual area is only one
        // character, select the word and/or white space under the cursor.
        if !(*retired::VIsual_active()) || same(*cursor(), *retired::VIsual()) {
            // Go to start of current word or white space.
            back_in_line();
            start_pos = *cursor();

            // If the start is on white space, and white space should be included
            // ("	word"), or start is not on white space, and white space should
            // not be included ("word"), find end of word.
            if (cls() == 0) == include {
                if end_word(1, bigword, true, true) == FAIL {
                    return FAIL;
                }
            } else {
                // If the start is not on white space, and white space should be
                // included ("word	 "), or start is on white space and white
                // space should not be included ("	 "), find start of word.
                // If we end up in the first column of the next line (single char
                // word) back up to end of the line.
                fwd_word(1, bigword, true);
                if (*cursor()).col == 0 {
                    retired::decl(cursor());
                } else {
                    retired::oneleft();
                }

                if include {
                    include_white = true;
                }
            }

            if *retired::VIsual_active() {
                // should do something when inclusive == false !
                (*retired::VIsual()) = start_pos;
                retired::redraw_curbuf_later(retired::UPD_INVERTED); // update the inversion
            } else {
                *field::<Position>(oap, retired::OA_START) = start_pos;
                *field::<i32>(oap, retired::OA_MOTION_TYPE) = MT_CHAR_WISE;
            }
            count -= 1;
        }

        // When count is still > 0, extend with more objects.
        while count > 0 {
            inclusive = true;
            if (*retired::VIsual_active()) && lt(*cursor(), *retired::VIsual()) {
                // In Visual mode, with cursor at start: move cursor back.
                if retired::decl(cursor()) == -1 {
                    return FAIL;
                }
                if include != (cls() != 0) {
                    if bck_word(1, bigword, true) == FAIL {
                        return FAIL;
                    }
                } else {
                    if bckend_word(1, bigword, true) == FAIL {
                        return FAIL;
                    }
                    retired::incl(cursor());
                }
            } else {
                // Move cursor forward one word and/or white area.
                if retired::incl(cursor()) == -1 {
                    return FAIL;
                }
                if include != (cls() == 0) {
                    if fwd_word(1, bigword, true) == FAIL && count > 1 {
                        return FAIL;
                    }
                    // If end is just past a new-line, we don't want to include
                    // the NL, therefore put_cursor on last char of the line.
                    if retired::oneleft() == FAIL {
                        inclusive = false;
                    }
                } else if end_word(1, bigword, true, true) == FAIL {
                    return FAIL;
                }
            }
            count -= 1;
        }

        if include_white && (cls() != 0 || ((*cursor()).col == 0 && !inclusive)) {
            // If we don't include white space at the end, move the start
            // to include some white space there. This makes "daw" work
            // better on the last word in a sentence (and "2daw" on last-but-one
            // word).  Also when "2daw" deletes "word." at the end of the line
            // (cursor is at start of next line).
            // But don't delete white space at start of line (indent).
            let pos = *cursor(); // save cursor position

            *cursor() = start_pos;
            if retired::oneleft() == OK {
                back_in_line();
                if cls() == 0 && (*cursor()).col > 0 {
                    if *retired::VIsual_active() {
                        (*retired::VIsual()) = *cursor();
                    } else {
                        *field::<Position>(oap, retired::OA_START) = *cursor();
                    }
                }
            }
            *cursor() = pos; // put cursor back at end
        }

        if *retired::VIsual_active() {
            if *(*retired::p_sel()) == b'e' && inclusive && !lt(*cursor(), *retired::VIsual()) {
                retired::inc_cursor();
            }
            if reovim_base::editor_globals::visual_mode() == i32::from(b'V') {
                reovim_base::editor_globals::set_visual_mode(i32::from(b'v'));
                reovim_base::editor_globals::set_redraw_cmdline(true); // show mode later
            }
        } else {
            *field::<bool>(oap, retired::OA_INCLUSIVE) = inclusive;
        }

        OK
    }
}
export!(reovim_current_word,(oap:*mut c_void,count:i32,include:bool,bigword:bool) -> i32 => current_word(&mut *oap.cast(),count,include,bigword));

/// Find sentence(s) under the cursor, cursor at end.
/// When Visual active, extend it by one or more sentences.
fn current_sent(
    oap: &mut crate::input::buffer::OperatorArguments,
    mut count: i32,
    include: bool,
) -> i32 {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let mut c: i32;
        let mut at_start_sent: bool;

        let mut start_pos = *cursor();
        let mut pos = start_pos;
        findsent(FORWARD, 1); // Find start of next sentence.

        // When the Visual area is bigger than one character: Extend it.
        let mut extend = (*retired::VIsual_active()) && !same(start_pos, *retired::VIsual());
        loop {
            if extend {
                if lt(start_pos, *retired::VIsual()) {
                    // Cursor at start of Visual area.
                    // Find out where we are:
                    // - in the white space before a sentence
                    // - in a sentence or just after it
                    // - at the start of a sentence
                    at_start_sent = true;
                    retired::decl(&raw mut pos);
                    while lt(pos, *cursor()) {
                        c = retired::gchar_pos(&raw mut pos);
                        if !white(c) {
                            at_start_sent = false;
                            break;
                        }
                        retired::incl(&raw mut pos);
                    }
                    if !at_start_sent {
                        findsent(BACKWARD, 1);
                        if same(*cursor(), start_pos) {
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
                            find_first_blank(&mut *cursor());
                        }
                        c = retired::gchar_cursor();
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
                    retired::incl(&raw mut pos);
                    at_start_sent = true;
                    if !same(pos, *cursor()) {
                        // not just before a sentence
                        at_start_sent = false;
                        while lt(pos, *cursor()) {
                            c = retired::gchar_pos(&raw mut pos);
                            if !white(c) {
                                at_start_sent = true;
                                break;
                            }
                            retired::incl(&raw mut pos);
                        }
                        if at_start_sent {
                            // in the sentence
                            findsent(BACKWARD, 1);
                        } else {
                            // in/before white before a sentence
                            *cursor() = start_pos;
                        }
                    }

                    if include {
                        // "as" gets twice as much as "is"
                        count = count.wrapping_mul(2);
                    }
                    findsent_forward(count, at_start_sent);
                    if *(*retired::p_sel()) == b'e' {
                        (*cursor()).col += 1;
                    }
                }
                return OK;
            }

            // If the cursor started on a blank, check if it is just before the start
            // of the next sentence.
            loop {
                c = retired::gchar_pos(&raw mut pos);
                if !white(c) {
                    break;
                }
                retired::incl(&raw mut pos);
            }
            let start_blank;
            if same(pos, *cursor()) {
                start_blank = true;
                find_first_blank(&mut start_pos); // go back to first blank
            } else {
                start_blank = false;
                findsent(BACKWARD, 1);
                start_pos = *cursor();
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
                retired::decl(cursor());
            }

            if include {
                // If the blank in front of the sentence is included, exclude the
                // blanks at the end of the sentence, go back to the first blank.
                // If there are no trailing blanks, try to include leading blanks.
                if start_blank {
                    find_first_blank(&mut *cursor());
                    c = retired::gchar_pos(cursor());
                    if white(c) {
                        retired::decl(cursor());
                    }
                } else {
                    c = retired::gchar_cursor();
                    if !white(c) {
                        find_first_blank(&mut start_pos);
                    }
                }
            }

            if *retired::VIsual_active() {
                // Avoid getting stuck with "is" on a single space before a sentence.
                if same(start_pos, *cursor()) {
                    extend = true;
                    continue;
                }
                if *(*retired::p_sel()) == b'e' {
                    (*cursor()).col += 1;
                }
                (*retired::VIsual()) = start_pos;
                reovim_base::editor_globals::set_visual_mode(i32::from(b'v'));
                reovim_base::editor_globals::set_redraw_cmdline(true); // show mode later
                retired::redraw_curbuf_later(retired::UPD_INVERTED); // update the inversion
            } else {
                // include a newline after the sentence, if there is one
                *field::<bool>(oap, retired::OA_INCLUSIVE) = retired::incl(cursor()) == -1;
                *field::<Position>(oap, retired::OA_START) = start_pos;
                *field::<i32>(oap, retired::OA_MOTION_TYPE) = MT_CHAR_WISE;
            }
            return OK;
        }
    }
}
export!(reovim_current_sent,(oap:*mut c_void,count:i32,include:bool) -> i32 => current_sent(&mut *oap.cast(),count,include));

/// Go to the "count"th enclosing block ("what" opens it, "other" closes it).
/// "include" selects the delimiters as well.
fn current_block(
    oap: &mut crate::input::buffer::OperatorArguments,
    mut count: i32,
    include: bool,
    what: i32,
    other: i32,
) -> i32 {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let mut pos: *mut Position;
        let mut start_pos = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        let mut end_pos: *mut Position = ptr::null_mut();
        let mut sol = false; // '{' at start of line

        let old_pos = *cursor();
        let mut old_end = *cursor(); // remember where we started
        let mut old_start = old_end;

        // If we start on '(', '{', ')', '}', etc., use the whole block inclusive.
        if !(*retired::VIsual_active()) || same(*retired::VIsual(), *cursor()) {
            retired::setpcmark();
            if what == i32::from(b'{') {
                // ignore indent
                while retired::inindent(1) {
                    if retired::inc_cursor() != 0 {
                        break;
                    }
                }
            }
            if retired::gchar_cursor() == what {
                // cursor on '(' or '{', move cursor just after it
                (*cursor()).col += 1;
            }
        } else if lt(*retired::VIsual(), *cursor()) {
            old_start = *retired::VIsual();
            *cursor() = *retired::VIsual(); // cursor at low end of Visual
        } else {
            old_end = *retired::VIsual();
        }

        // Search backwards for unclosed '(', '{', etc..
        // Put this position in start_pos.
        // Ignore quotes here.  Keep the "M" flag in 'cpo', as that is what the
        // user wants.
        let cpo = (&raw const (*retired::p_cpo())).cast_mut();
        let save_cpo = *cpo;
        *cpo = if core::ffi::CStr::from_ptr(save_cpo.cast())
            .to_bytes()
            .contains(&b'M')
        {
            c"%M".as_ptr().cast()
        } else {
            c"%".as_ptr().cast()
        };
        pos = retired::findmatch(ptr::null_mut(), what);
        if !pos.is_null() {
            loop {
                let remaining = count;
                count = count.wrapping_sub(1);
                if remaining <= 0 {
                    break;
                }
                pos = retired::findmatch(ptr::null_mut(), what);
                if pos.is_null() {
                    break;
                }
                *cursor() = *pos;
                start_pos = *pos; // the findmatch for end_pos will overwrite *pos
            }
        } else {
            loop {
                let remaining = count;
                count = count.wrapping_sub(1);
                if remaining <= 0 {
                    break;
                }
                pos = retired::findmatchlimit(ptr::null_mut(), what, retired::FM_FORWARD, 0);
                if pos.is_null() {
                    break;
                }
                *cursor() = *pos;
                start_pos = *pos; // the findmatch for end_pos will overwrite *pos
            }
        }
        *cpo = save_cpo;

        // Search for matching ')', '}', etc.
        // Put this position in curwin->w_cursor.
        if !pos.is_null() {
            end_pos = retired::findmatch(ptr::null_mut(), other);
        }
        if pos.is_null() || end_pos.is_null() {
            *cursor() = old_pos;
            return FAIL;
        }
        *cursor() = *end_pos;

        // Try to exclude the '(', '{', ')', '}', etc. when "include" is false.
        // If the ending is right after an indent, the starting delimiter is
        // also excluded.  In Visual mode, when the resulting area is not bigger
        // than what we started with, extend it to the next block, and then
        // exclude again.  Don't try to expand the area if the area is empty.
        #[allow(clippy::while_immutable_condition)]
        while !include {
            retired::incl(&raw mut start_pos);
            sol = (*cursor()).col == 0;
            retired::decl(cursor());
            while retired::inindent(1) {
                sol = true;
                if retired::decl(cursor()) != 0 {
                    break;
                }
            }

            if same(start_pos, *end_pos) && (*retired::VIsual_active()) {
                *cursor() = old_pos;
                return FAIL;
            }

            // In Visual mode, when the resulting area is not bigger than what we
            // started with, extend it to the next block, and then exclude again.
            // Don't try to expand the area if the area is empty.
            if !lt(start_pos, old_start)
                && !lt(old_end, *cursor())
                && !same(start_pos, *cursor())
                && (*retired::VIsual_active())
            {
                *cursor() = old_start;
                retired::decl(cursor());
                pos = retired::findmatch(ptr::null_mut(), what);
                if pos.is_null() {
                    *cursor() = old_pos;
                    return FAIL;
                }
                start_pos = *pos;
                *cursor() = *pos;
                end_pos = retired::findmatch(ptr::null_mut(), other);
                if end_pos.is_null() {
                    *cursor() = old_pos;
                    return FAIL;
                }
                *cursor() = *end_pos;
            } else {
                break;
            }
        }

        if *retired::VIsual_active() {
            if *(*retired::p_sel()) == b'e' {
                retired::inc(cursor());
            }
            if sol && retired::gchar_cursor() != 0 {
                retired::inc(cursor()); // include the line break
            }
            (*retired::VIsual()) = start_pos;
            reovim_base::editor_globals::set_visual_mode(i32::from(b'v'));
            retired::redraw_curbuf_later(retired::UPD_INVERTED); // update the inversion
            retired::reovim_textobject_native_showmode();
        } else {
            *field::<Position>(oap, retired::OA_START) = start_pos;
            *field::<i32>(oap, retired::OA_MOTION_TYPE) = MT_CHAR_WISE;
            *field::<bool>(oap, retired::OA_INCLUSIVE) = false;
            if sol {
                retired::incl(cursor());
            } else if !lt(*cursor(), start_pos) {
                // Include the character under the cursor.
                *field::<bool>(oap, retired::OA_INCLUSIVE) = true;
            } else {
                // End is before the start (no text in between <>, [], etc.): don't
                // operate on any text.
                *cursor() = start_pos;
            }
        }

        OK
    }
}
export!(reovim_current_block,(oap:*mut c_void,count:i32,include:bool,what:i32,other:i32) -> i32 => current_block(&mut *oap.cast(),count,include,what,other));

/// Whether the cursor is on a "<aaa>" tag (or "</aaa>" with "end_tag").
/// Ignores "<aaa/>".
fn in_html_tag(end_tag: bool) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` line and cursor are live.
    unsafe {
        let line = retired::get_cursor_line_ptr();
        let mut lc: i32 = 0;

        // We search forward until the cursor, because searching backwards is
        // very slow for DBCS encodings.
        let mut p = line.add((*cursor()).col as usize);
        while p > line {
            if *p == b'<' {
                // find '<' under/before cursor
                break;
            }
            p = p.sub(retired::utf_head_off(line, p.sub(1)) as usize + 1);
            if *p == b'>' {
                // find '>' before cursor
                break;
            }
        }
        if *p != b'<' {
            return false;
        }

        let mut pos = Position {
            line: (*cursor()).line,
            col: p.offset_from(line) as i32,
            extra: 0,
        };

        p = p.add(retired::utfc_ptr2len(p) as usize);
        if end_tag {
            // check that there is a '/' after the '<'
            return *p == b'/';
        }

        // check that there is no '/' after the '<'
        if *p == b'/' {
            return false;
        }

        // check that the matching '>' is not preceded by '/'
        loop {
            if retired::inc(&raw mut pos) < 0 {
                return false;
            }
            let c = i32::from(*retired::ml_get_pos(&raw mut pos));
            if c == i32::from(b'>') {
                break;
            }
            lc = c;
        }
        lc != i32::from(b'/')
    }
}

/// Find tag block under the cursor, cursor at end.
fn current_tagblock(
    oap: &mut crate::input::buffer::OperatorArguments,
    count_arg: i32,
    include: bool,
) -> i32 {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let mut count = count_arg;
        let mut do_include = include;
        let save_p_ws = *retired::p_ws();
        let mut is_inclusive = true;

        (*retired::p_ws()) = 0;

        let old_pos = *cursor();
        let mut old_end = *cursor(); // remember where we started
        let mut old_start = old_end;
        if !(*retired::VIsual_active()) || *(*retired::p_sel()) == b'e' {
            retired::decl(&raw mut old_end); // old_end is inclusive
        }

        // If we start on "<aaa>" select that block.
        if !(*retired::VIsual_active()) || same(*retired::VIsual(), *cursor()) {
            retired::setpcmark();

            // ignore indent
            while retired::inindent(1) {
                if retired::inc_cursor() != 0 {
                    break;
                }
            }

            if in_html_tag(false) {
                // cursor on start tag, move to its '>'
                while *retired::get_cursor_pos_ptr() != b'>' {
                    if retired::inc_cursor() < 0 {
                        break;
                    }
                }
            } else if in_html_tag(true) {
                // cursor on end tag, move to just before it
                while *retired::get_cursor_pos_ptr() != b'<' {
                    if retired::dec_cursor() < 0 {
                        break;
                    }
                }
                retired::dec_cursor();
                old_end = *cursor();
            }
        } else if lt(*retired::VIsual(), *cursor()) {
            old_start = *retired::VIsual();
            *cursor() = *retired::VIsual(); // cursor at low end of Visual
        } else {
            old_end = *retired::VIsual();
        }

        let retval = 'theend: {
            loop {
                // Search backwards for unclosed "<aaa>".
                // Put this position in start_pos.
                let mut n = 0;
                while n < count {
                    if retired::do_searchpair(
                        c"<[^ \t>/!]\\+\\%(\\_s\\_[^>]\\{-}[^/]>\\|$\\|\\_s\\=>\\)"
                            .as_ptr()
                            .cast(),
                        c"".as_ptr().cast(),
                        c"</[^>]*>".as_ptr().cast(),
                        BACKWARD,
                        ptr::null(),
                        0,
                        ptr::null_mut(),
                        0,
                        0,
                    ) <= 0
                    {
                        *cursor() = old_pos;
                        break 'theend FAIL;
                    }
                    n += 1;
                }
                let mut start_pos = *cursor();

                // Search for matching "</aaa>".  First isolate the "aaa".
                retired::inc_cursor();
                let p = retired::get_cursor_pos_ptr();
                let mut cp = p;
                while *cp != 0 && *cp != b'>' && !white(i32::from(*cp)) {
                    cp = cp.add(retired::utfc_ptr2len(cp) as usize);
                }
                let len = cp.offset_from(p) as usize;
                if len == 0 {
                    *cursor() = old_pos;
                    break 'theend FAIL;
                }
                let name = core::slice::from_raw_parts(p, len);
                let name = &name[..name.iter().position(|b| *b == 0).unwrap_or(len)];
                let mut spat = Vec::with_capacity(len + 39);
                spat.push(b'<');
                spat.extend_from_slice(name);
                spat.extend_from_slice(b"\\>\\%(\\_s\\_[^>]\\{-}\\_[^/]>\\|\\_s\\?>\\)\\c\0");
                let mut epat = Vec::with_capacity(len + 9);
                epat.extend_from_slice(b"</");
                epat.extend_from_slice(name);
                epat.extend_from_slice(b">\\c\0");

                let r = retired::do_searchpair(
                    spat.as_ptr(),
                    c"".as_ptr().cast(),
                    epat.as_ptr(),
                    FORWARD,
                    ptr::null(),
                    0,
                    ptr::null_mut(),
                    0,
                    0,
                );
                drop(spat);
                drop(epat);

                if r < 1 || lt(*cursor(), old_end) {
                    // Can't find other end or it's before the previous end.  Could be a
                    // HTML tag that doesn't have a matching end.  Search backwards for
                    // another starting tag.
                    count = 1;
                    *cursor() = start_pos;
                    continue;
                }

                if do_include {
                    // Include up to the '>'.
                    while *retired::get_cursor_pos_ptr() != b'>' {
                        if retired::inc_cursor() < 0 {
                            break;
                        }
                    }
                } else {
                    let c = retired::get_cursor_pos_ptr();
                    // Exclude the '<' of the end tag.
                    // If the closing tag is on new line, do not decrement cursor, but make
                    // operation exclusive, so that the linefeed will be selected
                    if *c == b'<' && !(*retired::VIsual_active()) && (*cursor()).col == 0 {
                        // do not decrement cursor
                        is_inclusive = false;
                    } else if *c == b'<' {
                        retired::dec_cursor();
                    }
                }
                let end_pos = *cursor();

                if !do_include {
                    // Exclude the start tag,
                    // but skip over '>' if it appears in quotes
                    let mut in_quotes = false;
                    *cursor() = start_pos;
                    while retired::inc_cursor() >= 0 {
                        let p = retired::get_cursor_pos_ptr();
                        if *p == b'>' && !in_quotes {
                            retired::inc_cursor();
                            start_pos = *cursor();
                            break;
                        } else if *p == b'"' || *p == b'\'' {
                            in_quotes = !in_quotes;
                        }
                    }
                    *cursor() = end_pos;

                    // If we are in Visual mode and now have the same text as before set
                    // "do_include" and try again.
                    if (*retired::VIsual_active())
                        && same(start_pos, old_start)
                        && same(end_pos, old_end)
                    {
                        do_include = true;
                        *cursor() = old_start;
                        count = count_arg;
                        continue;
                    }
                }

                if *retired::VIsual_active() {
                    // If the end is before the start there is no text between tags, select
                    // the char under the cursor.
                    if lt(end_pos, start_pos) {
                        *cursor() = start_pos;
                    } else if *(*retired::p_sel()) == b'e' {
                        retired::inc_cursor();
                    }
                    (*retired::VIsual()) = start_pos;
                    reovim_base::editor_globals::set_visual_mode(i32::from(b'v'));
                    retired::redraw_curbuf_later(retired::UPD_INVERTED); // update the inversion
                    retired::reovim_textobject_native_showmode();
                } else {
                    *field::<Position>(oap, retired::OA_START) = start_pos;
                    *field::<i32>(oap, retired::OA_MOTION_TYPE) = MT_CHAR_WISE;
                    if lt(end_pos, start_pos) {
                        // End is before the start: there is no text between tags; operate
                        // on an empty region.
                        *cursor() = start_pos;
                        *field::<bool>(oap, retired::OA_INCLUSIVE) = false;
                    } else {
                        *field::<bool>(oap, retired::OA_INCLUSIVE) = is_inclusive;
                    }
                }
                break 'theend OK;
            }
        };

        (*retired::p_ws()) = save_p_ws;
        retval
    }
}
export!(reovim_current_tagblock,(oap:*mut c_void,count_arg:i32,include:bool) -> i32 => current_tagblock(&mut *oap.cast(),count_arg,include));

const MT_LINE_WISE: i32 = 1;

/// Find paragraph(s) under the cursor, cursor at end.
/// "type" is 'p' for paragraph, 'S' for section (not implemented).
fn current_par(
    oap: &mut crate::input::buffer::OperatorArguments,
    count: i32,
    include: bool,
    kind: i32,
) -> i32 {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let mut retval = OK;
        let mut do_white = false;

        if kind == i32::from(b'S') {
            // not implemented yet
            return FAIL;
        }

        let mut start_lnum = (*cursor()).line;

        // When visual area is more than one line: extend it.
        let mut extend = (*retired::VIsual_active()) && start_lnum != (*retired::VIsual()).line;
        loop {
            if extend {
                let dir = if start_lnum < (*retired::VIsual()).line {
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
                        let start_is_white = retired::linewhite(start_lnum);
                        if prev_start_is_white == i32::from(start_is_white) {
                            start_lnum -= dir;
                            break;
                        }
                        loop {
                            if start_lnum == limit() {
                                break;
                            }
                            if start_is_white != retired::linewhite(start_lnum + dir)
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
                (*cursor()).line = start_lnum;
                (*cursor()).col = 0;
                return retval;
            }

            // First move back to the start_lnum of the paragraph or white lines
            let white_in_front = retired::linewhite(start_lnum);
            while start_lnum > 1 {
                if white_in_front {
                    // stop at first white line
                    if !retired::linewhite(start_lnum - 1) {
                        break;
                    }
                } else if retired::linewhite(start_lnum - 1) || start_ps(start_lnum, 0, false) {
                    // stop at first non-white line of start of paragraph
                    break;
                }
                start_lnum -= 1;
            }

            // Move past the end of any white lines.
            let mut end_lnum = start_lnum;
            while end_lnum <= lines() && retired::linewhite(end_lnum) {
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
                    do_white = retired::linewhite(end_lnum + 1);
                }

                if include || !do_white {
                    end_lnum += 1;
                    // skip to end of paragraph
                    while end_lnum < lines()
                        && !retired::linewhite(end_lnum + 1)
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
                    while end_lnum < lines() && retired::linewhite(end_lnum + 1) {
                        end_lnum += 1;
                    }
                }
            }

            // If there are no empty lines at the end, try to find some empty lines at
            // the start (if we don't already have any).
            if !white_in_front && !retired::linewhite(end_lnum) && include {
                while start_lnum > 1 && retired::linewhite(start_lnum - 1) {
                    start_lnum -= 1;
                }
            }

            if *retired::VIsual_active() {
                // Problem: when doing "Vipipip" crossing two paragraphs is not handled
                // right.  Check for a second line of white space.
                if reovim_base::editor_globals::visual_mode() == i32::from(b'V')
                    && start_lnum == (*cursor()).line
                {
                    extend = true;
                    continue;
                }
                if (*retired::VIsual()).line != start_lnum {
                    (*retired::VIsual()).line = start_lnum;
                    (*retired::VIsual()).col = 0;
                }
                reovim_base::editor_globals::set_visual_mode(i32::from(b'V'));
                retired::redraw_curbuf_later(retired::UPD_INVERTED); // update the inversion
                retired::reovim_textobject_native_showmode();
            } else {
                let start = field::<Position>(oap, retired::OA_START);
                (*start).line = start_lnum;
                (*start).col = 0;
                *field::<i32>(oap, retired::OA_MOTION_TYPE) = MT_LINE_WISE;
            }
            (*cursor()).line = end_lnum;
            (*cursor()).col = 0;

            return OK;
        }
    }
}
export!(reovim_current_par,(oap:*mut c_void,count:i32,include:bool,kind:i32) -> i32 => current_par(&mut *oap.cast(),count,include,kind));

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
fn current_quote(
    oap: &mut crate::input::buffer::OperatorArguments,
    count: i32,
    include: bool,
    quotechar: i32,
) -> bool {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let line = retired::get_cursor_line_ptr();
        let at = |i: i32| i32::from(*line.offset(i as isize));
        let mut col_end: i32 = 0;
        let mut col_start = (*cursor()).col;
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
        if *retired::VIsual_active() {
            // this only works within one line
            if (*retired::VIsual()).line != (*cursor()).line {
                return false;
            }

            vis_bef_curs = lt(*retired::VIsual(), *cursor());
            vis_empty = same(*retired::VIsual(), *cursor());
            if *(*retired::p_sel()) == b'e' {
                if vis_bef_curs {
                    retired::dec_cursor();
                    did_exclusive_adj = true;
                } else if !vis_empty {
                    retired::dec(&raw mut (*retired::VIsual()));
                    did_exclusive_adj = true;
                }
                vis_empty = same(*retired::VIsual(), *cursor());
                if !vis_bef_curs && !vis_empty {
                    // VIsual needs to be start of Visual selection.
                    core::ptr::swap(cursor(), (&raw mut (*retired::VIsual())));
                    vis_bef_curs = true;
                    restore_vis_bef = true;
                }
            }
        }

        let qe = load::<*mut u8>(*retired::curbuf(), retired::B_P_QE);
        let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        let qe_bytes: &[u8] = if qe.is_null() {
            &[]
        } else {
            core::ffi::CStr::from_ptr(qe.cast()).to_bytes()
        };
        let next_quote = |col: i32, escape: &[u8]| -> i32 {
            find_next_quote_bytes(line_bytes, col as usize, quotechar, escape, |rest| {
                retired::utfc_ptr2len(rest.as_ptr().cast_mut()) as usize
            })
            .map_or(-1, |idx| idx as i32)
        };
        let prev_quote = |col: i32, escape: &[u8]| -> i32 {
            find_prev_quote_bytes(line_bytes, col as usize, quotechar, escape, |buf, idx| {
                retired::utf_head_off(buf.as_ptr().cast_mut(), buf.as_ptr().add(idx).cast_mut())
                    as usize
            }) as i32
        };
        let found = 'search: {
            if !vis_empty {
                // Check if the existing selection exactly spans the text inside
                // quotes.
                if vis_bef_curs {
                    inside_quotes = (*retired::VIsual()).col > 0
                        && at((*retired::VIsual()).col - 1) == quotechar
                        && at((*cursor()).col) != 0
                        && at((*cursor()).col + 1) == quotechar;
                    i = (*retired::VIsual()).col;
                    col_end = (*cursor()).col;
                } else {
                    inside_quotes = (*cursor()).col > 0
                        && at((*cursor()).col - 1) == quotechar
                        && at((*retired::VIsual()).col) != 0
                        && at((*retired::VIsual()).col + 1) == quotechar;
                    i = (*cursor()).col;
                    col_end = (*retired::VIsual()).col;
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
                    col_end = next_quote(col_start + 1, qe_bytes);
                    if col_end < 0 {
                        // We were on a starting quote perhaps?
                        col_end = col_start;
                        col_start = (*cursor()).col;
                    }
                } else {
                    col_end = prev_quote(col_start, &[]);
                    if at(col_end) != quotechar {
                        break 'search false;
                    }
                    col_start = prev_quote(col_end, qe_bytes);
                    if at(col_start) != quotechar {
                        // We were on an ending quote perhaps?
                        col_start = col_end;
                        col_end = (*cursor()).col;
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
                    col_end = next_quote(col_start + 1, qe_bytes);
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
                col_start = prev_quote(col_start, qe_bytes);
                if at(col_start) != quotechar {
                    // No quote before the cursor, look after the cursor.
                    col_start = next_quote(col_start, &[]);
                    if col_start < 0 {
                        break 'search false;
                    }
                }

                // Find close quote character.
                col_end = next_quote(col_start + 1, qe_bytes);
                if col_end < 0 {
                    break 'search false;
                }
            }
            true
        };
        if !found {
            if (*retired::VIsual_active()) && *(*retired::p_sel()) == b'e' {
                if did_exclusive_adj {
                    retired::inc_cursor();
                }
                if restore_vis_bef {
                    core::ptr::swap(cursor(), (&raw mut (*retired::VIsual())));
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
        (*cursor()).col = col_start;
        if *retired::VIsual_active() {
            // Set the start of the Visual area when the Visual area was empty, we
            // were just inside quotes or the Visual area didn't start at a quote
            // and didn't include a quote.
            if vis_empty
                || (vis_bef_curs
                    && !selected_quote
                    && (inside_quotes
                        || (at((*retired::VIsual()).col) != quotechar
                            && ((*retired::VIsual()).col == 0
                                || at((*retired::VIsual()).col - 1) != quotechar))))
            {
                (*retired::VIsual()) = *cursor();
                retired::redraw_curbuf_later(retired::UPD_INVERTED);
            }
        } else {
            *field::<Position>(oap, retired::OA_START) = *cursor();
            *field::<i32>(oap, retired::OA_MOTION_TYPE) = MT_CHAR_WISE;
        }

        // Set end position.
        (*cursor()).col = col_end;
        if (include || count > 1 || (!vis_empty && inside_quotes)) && retired::inc_cursor() == 2 {
            // After vi" another i" must include the ".
            inclusive = true;
        }
        if *retired::VIsual_active() {
            if vis_empty || vis_bef_curs {
                // decrement cursor when 'selection' is not exclusive
                if *(*retired::p_sel()) != b'e' {
                    retired::dec_cursor();
                }
            } else {
                // Cursor is at start of Visual area.  Set the end of the Visual
                // area when it was just inside quotes or it didn't end at a
                // quote.
                if inside_quotes
                    || (!selected_quote
                        && at((*retired::VIsual()).col) != quotechar
                        && (at((*retired::VIsual()).col) == 0
                            || at((*retired::VIsual()).col + 1) != quotechar))
                {
                    retired::dec_cursor();
                    (*retired::VIsual()) = *cursor();
                }
                (*cursor()).col = col_start;
            }
            if reovim_base::editor_globals::visual_mode() == i32::from(b'V') {
                reovim_base::editor_globals::set_visual_mode(i32::from(b'v'));
                reovim_base::editor_globals::set_redraw_cmdline(true); // show mode later
            }
        } else {
            // Set inclusive and other oap's flags.
            *field::<bool>(oap, retired::OA_INCLUSIVE) = inclusive;
        }

        true
    }
}
export!(reovim_current_quote,(oap:*mut c_void,count:i32,include:bool,quotechar:i32) -> bool => current_quote(&mut *oap.cast(),count,include,quotechar));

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
