//! Text formatting: gq/gw, auto-wrap while typing and 'formatexpr'.
use crate::value::mbyte::Position;
use core::ffi::{c_char, c_void};
use core::ptr;

const INSCHAR_FORMAT: i32 = 1;
const INSCHAR_DO_COM: i32 = 2;
const INSCHAR_NO_FEX: i32 = 8;
const INSCHAR_COM_LIST: i32 = 16;
const OPENLINE_DELSPACES: i32 = 0x01;
const OPENLINE_DO_COM: i32 = 0x02;
const OPENLINE_KEEPTRAIL: i32 = 0x04;
const OPENLINE_MARKFIX: i32 = 0x08;
const OPENLINE_COM_LIST: i32 = 0x10;
const OPENLINE_FORMAT: i32 = 0x20;
const VREPLACE_FLAG: i32 = 0x200;
const MODE_INSERT: i32 = 0x10;
const MODE_NORMAL: i32 = 0x01;
const CMOD_LOCKMARKS: i32 = 0x0800;
const MAXCOL: i32 = 0x7fff_ffff;
const FAIL: i32 = 0;
const COM_START: u8 = b's';
const COM_MIDDLE: u8 = b'm';
const COM_END: u8 = b'e';
const COM_FIRST: u8 = b'f';

macro_rules! export {
    (safe $symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        pub(super) fn $symbol($($arg:$ty),*) -> $ret {
            $kernel($($arg),*)
        }
    };
    (@unsafe $symbol:ident,($($arg:ident:$ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        pub(super) unsafe fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: Caller passes valid editor pointers per the textformat contract.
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
use crate::cursor::field;
use crate::cursor::load;
/// The current window's cursor; re-read after every callback that may switch windows.
use crate::value::cindent::cursor;
fn white(c: i32) -> bool {
    c == 32 || c == 9
}
fn space(c: i32) -> bool {
    (9..=13).contains(&c) || c == 32
}
/// A blank that is not followed by a composing character.
fn whitechar(c: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; cursor line pointer is live.
    unsafe {
        white(c)
            && !retired::utf_iscomposing_first(retired::utf_ptr2char(
                retired::get_cursor_pos_ptr().add(1),
            ))
    }
}

/// Return true if format option 'x' is in effect.
/// Take care of no formatting when 'paste' is set.
fn has_format_option(x: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `p_paste` and `curbuf` are live.
    unsafe {
        if (*retired::p_paste()) != 0 {
            return false;
        }
        !retired::vim_strchr(load(*retired::curbuf(), retired::B_P_FO), x).is_null()
    }
}
export!(safe reovim_has_format_option,has_format_option,(x:i32) -> bool);
fn has(x: u8) -> bool {
    has_format_option(i32::from(x))
}

/// Format text at the current insert position.
///
/// If the INSCHAR_COM_LIST flag is present, then the value of second_indent
/// will be the comment leader length sent to open_line().
fn internal_format(textwidth: i32, mut second_indent: i32, flags: i32, format_only: bool, c: i32) {
    // SAFETY: Single-threaded editor runtime; current buffer/window and cursor are live.
    unsafe {
        let mut cc: i32;
        let mut save_char: i32 = 0;
        let mut haveto_redraw = false;
        let fo_ins_blank = has(b'b');
        let fo_multibyte = has(b'm');
        let fo_rigor_tw = has(b']');
        let fo_white_par = has(b'w');
        let mut first_line = true;
        let mut leader_len: i32;
        let mut no_leader = false;
        let mut do_comments = flags & INSCHAR_DO_COM != 0;
        let has_lbr = reovim_state::typed_refs::WindowRef::from_raw_unchecked(*retired::curwin())
            .read(reovim_state::typed_refs::win::LINEBREAK);

        // make sure win_charsize() counts correctly
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*retired::curwin())
            .field(reovim_state::typed_refs::win::LINEBREAK) = 0;

        // When 'ai' is off we don't want a space under the cursor to be
        // deleted.  Replace it with an 'x' temporarily.
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
            .read(reovim_state::typed_refs::buf::AUTOINDENT)
            == 0
            && (*retired::State()) & VREPLACE_FLAG == 0
        {
            cc = retired::gchar_cursor();
            if white(cc) {
                save_char = cc;
                retired::pchar_cursor(b'x' as c_char);
            }
        }

        // Repeat breaking lines, until the current line is not too long.
        #[allow(clippy::while_immutable_condition)]
        while !(*retired::got_int()) {
            let mut startcol: i32; // Cursor column at entry
            let mut foundcol: i32; // column for start of spaces
            let mut end_foundcol: i32 = 0; // column for start of word
            let mut orig_col: i32 = 0;
            let mut saved_text: *mut u8 = ptr::null_mut();
            let mut col: i32;
            let mut did_do_comment = false;

            let virtcol = retired::get_nolist_virtcol()
                + retired::char2cells(if c != 0 { c } else { retired::gchar_cursor() });
            if virtcol <= textwidth {
                break;
            }

            if no_leader {
                do_comments = false;
            } else if flags & INSCHAR_FORMAT == 0 && has(b'c') {
                do_comments = true;
            }

            // Don't break until after the comment leader
            if do_comments {
                let line = retired::get_cursor_line_ptr();
                leader_len = retired::get_leader_len(line, ptr::null_mut(), false, true);
                if leader_len == 0
                    && reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                        .read(reovim_state::typed_refs::buf::CINDENT)
                        != 0
                {
                    // Check for a line comment after code.
                    let comment_start = retired::check_linecomment(line);
                    if comment_start != MAXCOL {
                        leader_len = retired::get_leader_len(
                            line.add(comment_start as usize),
                            ptr::null_mut(),
                            false,
                            true,
                        );
                        if leader_len != 0 {
                            leader_len += comment_start;
                        }
                    }
                }
            } else {
                leader_len = 0;
            }

            // If the line doesn't start with a comment leader, then don't
            // start one in a following broken line.  Avoids that a %word
            // moved to the start of the next line causes all following lines
            // to start with %.
            if leader_len == 0 {
                no_leader = true;
            }
            if flags & INSCHAR_FORMAT == 0 && leader_len == 0 && !has(b't') {
                break;
            }
            startcol = (*cursor()).col;
            if startcol == 0 {
                break;
            }

            // find column of textwidth border
            let _ = retired::coladvance(*retired::curwin(), textwidth);
            let wantcol = (*cursor()).col;

            (*cursor()).col = startcol;
            foundcol = 0;
            let mut skip_pos = 0;

            // Find position to break at.
            // Stop at first entered white when 'formatoptions' has 'v'
            loop {
                if !((!fo_ins_blank && !has(b'v'))
                    || flags & INSCHAR_FORMAT != 0
                    || (*cursor()).line != (*retired::Insstart()).line
                    || (*cursor()).col >= (*retired::Insstart()).col)
                {
                    break;
                }
                if (*cursor()).col == startcol && c != 0 {
                    cc = c;
                } else {
                    cc = retired::gchar_cursor();
                }
                if whitechar(cc) {
                    // remember position of blank just before text
                    let end_col = (*cursor()).col;

                    // find start of sequence of blanks
                    let mut wcc = 0; // counter for whitespace chars
                    while (*cursor()).col > 0 && whitechar(cc) {
                        retired::dec_cursor();
                        cc = retired::gchar_cursor();

                        // Increment count of how many whitespace chars in this
                        // group; we only need to know if it's more than one.
                        if wcc < 2 {
                            wcc += 1;
                        }
                    }
                    if (*cursor()).col == 0 && whitechar(cc) {
                        break; // only spaces in front of text
                    }

                    // Don't break after a period when 'formatoptions' has 'p' and
                    // there are less than two spaces.
                    if has(b'p') && cc == i32::from(b'.') && wcc < 2 {
                        continue;
                    }

                    // Don't break until after the comment leader
                    if (*cursor()).col < leader_len {
                        break;
                    }

                    if has(b'1') {
                        // do not break after one-letter words
                        if (*cursor()).col == 0 {
                            break; // one-letter word at begin
                        }
                        // do not break "#a b" when 'tw' is 2
                        if (*cursor()).col <= leader_len {
                            break;
                        }
                        col = (*cursor()).col;
                        retired::dec_cursor();
                        cc = retired::gchar_cursor();

                        if whitechar(cc) {
                            continue; // one-letter, continue
                        }
                        (*cursor()).col = col;
                    }

                    retired::inc_cursor();

                    end_foundcol = end_col + 1;
                    foundcol = (*cursor()).col;
                    if (*cursor()).col <= wantcol {
                        break;
                    }
                } else if (cc >= 0x100 || !retired::utf_allow_break_before(cc)) && fo_multibyte {
                    let mut ncc: i32;
                    let mut allow_break: bool;

                    // Break after or before a multi-byte character.
                    if (*cursor()).col != startcol {
                        // Don't break until after the comment leader
                        if (*cursor()).col < leader_len {
                            break;
                        }
                        col = (*cursor()).col;
                        retired::inc_cursor();
                        ncc = retired::gchar_cursor();
                        allow_break = retired::utf_allow_break(cc, ncc);

                        // If we have already checked this position, skip!
                        if (*cursor()).col != skip_pos && allow_break {
                            foundcol = (*cursor()).col;
                            end_foundcol = foundcol;
                            if (*cursor()).col <= wantcol {
                                break;
                            }
                        }
                        (*cursor()).col = col;
                    }

                    if (*cursor()).col == 0 {
                        break;
                    }

                    ncc = cc;
                    col = (*cursor()).col;

                    retired::dec_cursor();
                    cc = retired::gchar_cursor();

                    if whitechar(cc) {
                        continue; // break with space
                    }
                    // Don't break until after the comment leader.
                    if (*cursor()).col < leader_len {
                        break;
                    }

                    (*cursor()).col = col;
                    skip_pos = (*cursor()).col;

                    allow_break = retired::utf_allow_break(cc, ncc);

                    // Must handle this to respect line break prohibition.
                    if allow_break {
                        foundcol = (*cursor()).col;
                        end_foundcol = foundcol;
                    }
                    if (*cursor()).col <= wantcol {
                        let ncc_allow_break = retired::utf_allow_break_before(ncc);

                        if allow_break {
                            break;
                        }
                        if !ncc_allow_break && !fo_rigor_tw {
                            // Enable at most 1 punct hang outside of textwidth.
                            if (*cursor()).col == startcol {
                                // We are inserting a non-breakable char, postpone
                                // line break check to next insert.
                                foundcol = 0;
                                end_foundcol = 0;
                                break;
                            }

                            // Neither cc nor ncc is NUL if we are here, so
                            // it's safe to inc_cursor.
                            col = (*cursor()).col;

                            retired::inc_cursor();
                            cc = ncc;
                            ncc = retired::gchar_cursor();
                            // handle insert
                            ncc = if ncc != 0 { ncc } else { c };

                            allow_break = retired::utf_allow_break(cc, ncc);

                            if allow_break {
                                // Break only when we are not at end of line.
                                foundcol = if ncc == 0 { 0 } else { (*cursor()).col };
                                end_foundcol = foundcol;
                                break;
                            }
                            (*cursor()).col = col;
                        }
                    }
                }
                if (*cursor()).col == 0 {
                    break;
                }
                retired::dec_cursor();
            }

            if foundcol == 0 {
                // no spaces, cannot break line
                (*cursor()).col = startcol;
                break;
            }

            // Going to break the line, remove any "$" now.
            retired::undisplay_dollar();

            // Offset between cursor position and line break is used by replace
            // stack functions.  MODE_VREPLACE does not use this, and backspaces
            // over the text instead.
            if (*retired::State()) & VREPLACE_FLAG != 0 {
                orig_col = startcol; // Will start backspacing from here
            } else {
                reovim_base::editor_globals::set_replace_offset(startcol - end_foundcol);
            }

            // adjust startcol for spaces that will be deleted and
            // characters that will remain on top line
            (*cursor()).col = foundcol;
            loop {
                cc = retired::gchar_cursor();
                if !(whitechar(cc) && (!fo_white_par || (*cursor()).col < startcol)) {
                    break;
                }
                retired::inc_cursor();
            }
            startcol -= (*cursor()).col;
            startcol = startcol.max(0);

            if (*retired::State()) & VREPLACE_FLAG != 0 {
                // In MODE_VREPLACE state, we will backspace over the text to be
                // wrapped, so save a copy now to put on the next line.
                saved_text = retired::xstrnsave(
                    retired::get_cursor_pos_ptr(),
                    retired::get_cursor_pos_len() as usize,
                );
                (*cursor()).col = orig_col;
                *saved_text.add(startcol as usize) = 0;

                // Backspace over characters that will move to the next line
                if !fo_white_par {
                    retired::backspace_until_column(foundcol);
                }
            } else {
                // put cursor after pos. to break line
                if !fo_white_par {
                    (*cursor()).col = foundcol;
                }
            }

            // Split the line just before the margin.
            // Only insert/delete lines, but don't really redraw the window.
            let _ = retired::open_line(
                retired::FORWARD,
                OPENLINE_DELSPACES
                    + OPENLINE_MARKFIX
                    + if fo_white_par { OPENLINE_KEEPTRAIL } else { 0 }
                    + if do_comments { OPENLINE_DO_COM } else { 0 }
                    + OPENLINE_FORMAT
                    + if flags & INSCHAR_COM_LIST != 0 {
                        OPENLINE_COM_LIST
                    } else {
                        0
                    },
                if flags & INSCHAR_COM_LIST != 0 {
                    second_indent
                } else {
                    reovim_base::editor_globals::old_indent()
                },
                &raw mut did_do_comment,
            );
            if flags & INSCHAR_COM_LIST == 0 {
                reovim_base::editor_globals::set_old_indent(0);
            }

            // If a comment leader was inserted, may also do this on a following
            // line.
            if did_do_comment {
                no_leader = false;
            }

            reovim_base::editor_globals::set_replace_offset(0);
            if first_line {
                if flags & INSCHAR_COM_LIST == 0 {
                    // This section is for auto-wrap of numeric lists.  When not
                    // in insert mode (i.e. format_lines()), the INSCHAR_COM_LIST
                    // flag will be set and open_line() will handle it (as seen
                    // above).  The code here (and in get_number_indent()) will
                    // recognize comments if needed...
                    if second_indent < 0 && has(b'n') {
                        second_indent = retired::get_number_indent((*cursor()).line - 1);
                    }
                    if second_indent >= 0 {
                        if (*retired::State()) & VREPLACE_FLAG != 0 {
                            retired::change_indent(retired::INDENT_SET, second_indent, 0, true);
                        } else if leader_len > 0 && second_indent - leader_len > 0 {
                            let padding = second_indent - leader_len;

                            // We started at the first_line of a numbered list
                            // that has a comment.  the open_line() function has
                            // inserted the proper comment leader and positioned
                            // the cursor at the end of the split line.  Now we
                            // add the additional whitespace needed after the
                            // comment leader for the numbered list.
                            for _ in 0..padding {
                                retired::ins_str(c" ".as_ptr().cast_mut().cast(), 1);
                            }
                        } else {
                            let _ = retired::set_indent(second_indent, retired::SIN_CHANGED);
                        }
                    }
                }
                first_line = false;
            }

            if (*retired::State()) & VREPLACE_FLAG != 0 {
                // In MODE_VREPLACE state we have backspaced over the text to be
                // moved, now we re-insert it into the new line.
                retired::ins_bytes(saved_text);
                retired::xfree(saved_text.cast());
            } else {
                // Check if cursor is not past the NUL off the line, cindent
                // may have added or removed indent.
                (*cursor()).col += startcol;
                let len = retired::get_cursor_line_len();
                (*cursor()).col = (*cursor()).col.min(len);
            }

            haveto_redraw = true;
            retired::set_can_cindent(true);
            // moved the cursor, don't autoindent or cindent now
            reovim_base::editor_globals::set_did_ai(false);
            reovim_base::editor_globals::set_did_si(false);
            reovim_base::editor_globals::set_can_si(false);
            reovim_base::editor_globals::set_can_si_back(false);
            retired::line_breakcheck();
        }

        if save_char != 0 {
            // put back space after cursor
            retired::pchar_cursor(save_char as c_char);
        }

        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*retired::curwin())
            .field(reovim_state::typed_refs::win::LINEBREAK) = has_lbr;

        if !format_only && haveto_redraw {
            {
                retired::update_topline(*retired::curwin());
                retired::redraw_curbuf_later(retired::UPD_VALID);
            }
        }
    }
}
export!(safe reovim_internal_format,internal_format,(textwidth:i32,second_indent:i32,flags:i32,format_only:bool,c:i32) -> ());

/// Blank lines, and lines containing only the comment leader, are left
/// untouched by the formatting.  The function returns true in this
/// case.  It also returns true when a line starts with the end of a comment
/// ('e' in comment flags), so that this line is skipped, and not joined to the
/// previous line.  A new paragraph starts after a blank line, or when the
/// comment leader changes.
/// Outcome of inspecting comment leader flags (`'comments'`) for joining two lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommentLeaderDecision {
    /// Flags alone decide whether the two lines have the same leader.
    Decided(bool),
    /// Flags are not decisive; compare the leader text of both lines.
    CompareLeaders,
}

/// Returns `true` if `flag` appears in a `'comments'` flag prefix (before `:` or end).
pub(crate) fn has_comment_flag(flags: &[u8], flag: u8) -> bool {
    flags.iter().take_while(|&&b| b != b':').any(|&b| b == flag)
}

/// Inspect `'comments'` flags on two adjacent lines to determine whether they can be joined.
pub(crate) fn decide_leader_join_by_flags(
    flags1: Option<&[u8]>,
    leader1_len: usize,
    line1_len: usize,
    flags2: Option<&[u8]>,
    leader2_len: usize,
) -> CommentLeaderDecision {
    let Some(f1) = flags1 else {
        return CommentLeaderDecision::CompareLeaders;
    };
    for &b in f1.iter().take_while(|&&b| b != b':') {
        if b == COM_FIRST {
            return CommentLeaderDecision::Decided(leader2_len == 0);
        }
        if b == COM_END {
            return CommentLeaderDecision::Decided(false);
        }
        if b == COM_START {
            if line1_len <= leader1_len || leader2_len == 0 {
                return CommentLeaderDecision::Decided(false);
            }
            let has_mid = flags2.is_some_and(|f2| has_comment_flag(f2, COM_MIDDLE));
            return CommentLeaderDecision::Decided(has_mid);
        }
    }
    CommentLeaderDecision::CompareLeaders
}

/// Compare two comment leaders ignoring whitespace differences in `line1`.
/// The whole of `leader1` (`leader1_len` bytes) must match `leader2_len` bytes of `line2`.
pub(crate) fn comment_leaders_equal(
    line1: &[u8],
    leader1_len: usize,
    line2: &[u8],
    leader2_len: usize,
) -> bool {
    let mut idx1: usize = 0;
    while idx1 < line1.len() && white(i32::from(line1[idx1])) {
        idx1 += 1;
    }
    let mut idx2: usize = 0;
    while idx2 < leader2_len {
        let b2 = line2.get(idx2).copied().unwrap_or(0);
        if !white(i32::from(b2)) {
            let b1 = line1.get(idx1).copied().unwrap_or(0);
            idx1 += 1;
            if b1 != b2 {
                break;
            }
        } else {
            while idx1 < line1.len() && white(i32::from(line1[idx1])) {
                idx1 += 1;
            }
        }
        idx2 += 1;
    }
    idx2 == leader2_len && idx1 == leader1_len
}

fn fmt_check_par(
    lnum: i32,
    leader_len: &mut i32,
    leader_flags: &mut *mut u8,
    do_comments: bool,
) -> i32 {
    // SAFETY: Single-threaded editor runtime; `lnum` is a valid buffer line and `leader_len`/`leader_flags` are valid mutable refs.
    unsafe {
        let line = retired::ml_get(lnum);
        if do_comments {
            *leader_len = retired::get_leader_len(line, leader_flags, false, true);
        } else {
            *leader_len = 0;
        }

        let has_end_flag = *leader_len > 0
            && !(*leader_flags).is_null()
            && has_comment_flag(
                core::ffi::CStr::from_ptr((*leader_flags).cast()).to_bytes(),
                COM_END,
            );

        let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        let after_leader = &line_bytes[(*leader_len as usize).min(line_bytes.len())..];
        let only_white = after_leader.iter().all(|&b| white(i32::from(b)));

        i32::from(only_white || has_end_flag || retired::startPS(lnum, 0, false))
    }
}

/// Whether line "lnum" ends in a white character.
fn ends_in_white(lnum: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` line `lnum` is valid.
    unsafe {
        let s = retired::ml_get(lnum);
        if *s == 0 {
            return false;
        }
        let l = retired::ml_get_len(lnum) - 1;
        white(i32::from(*s.offset(l as isize)))
    }
}

/// Whether the two comment leaders given are the same.  White-space is
/// ignored in the first line.  The whole of 'leader1' must match
/// 'leader2_len' characters from 'leader2'.
fn same_leader(
    lnum: i32,
    leader1_len: i32,
    flags1: Option<&[u8]>,
    leader2_len: i32,
    flags2: Option<&[u8]>,
) -> bool {
    if leader1_len == 0 {
        return leader2_len == 0;
    }
    // SAFETY: Single-threaded editor runtime; `lnum` and `lnum + 1` are valid buffer lines.
    unsafe {
        let line1_len = retired::ml_get_len(lnum) as usize;
        if let CommentLeaderDecision::Decided(join) = decide_leader_join_by_flags(
            flags1,
            leader1_len as usize,
            line1_len,
            flags2,
            leader2_len as usize,
        ) {
            return join;
        }

        // Get current line and next line, compare the leaders.
        // The first line has to be saved, only one line can be locked at a time.
        let line1 = core::slice::from_raw_parts(retired::ml_get(lnum), line1_len).to_vec();
        let line2_len = retired::ml_get_len(lnum + 1) as usize;
        let line2 = core::slice::from_raw_parts(retired::ml_get(lnum + 1), line2_len);
        comment_leaders_equal(&line1, leader1_len as usize, line2, leader2_len as usize)
    }
}

/// Used for auto-formatting: true when a paragraph starts in line "lnum",
/// false when the previous line is in the same paragraph.
fn paragraph_start(lnum: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` line `lnum` is valid.
    unsafe {
        let mut leader_len = 0; // leader len of current line
        let mut leader_flags: *mut u8 = ptr::null_mut(); // flags for leader of current line
        let mut next_leader_len = 0; // leader len of next line
        let mut next_leader_flags: *mut u8 = ptr::null_mut(); // flags for leader of next line

        if lnum <= 1 {
            return true; // start of the file
        }
        let p = retired::ml_get(lnum - 1);
        if *p == 0 {
            return true; // after empty line
        }
        let do_comments = has(b'q'); // format comments
        if fmt_check_par(lnum - 1, &mut leader_len, &mut leader_flags, do_comments) != 0 {
            return true; // after non-paragraph line
        }

        if fmt_check_par(
            lnum,
            &mut next_leader_len,
            &mut next_leader_flags,
            do_comments,
        ) != 0
        {
            return true; // "lnum" is not a paragraph line
        }

        if has(b'w') && !ends_in_white(lnum - 1) {
            return true; // missing trailing space in previous line.
        }
        if has(b'n') && retired::get_number_indent(lnum) > 0 {
            return true; // numbered item starts in "lnum".
        }
        let f1 = (!leader_flags.is_null())
            .then(|| core::ffi::CStr::from_ptr(leader_flags.cast()).to_bytes());
        let f2 = (!next_leader_flags.is_null())
            .then(|| core::ffi::CStr::from_ptr(next_leader_flags.cast()).to_bytes());
        if !same_leader(lnum - 1, leader_len, f1, next_leader_len, f2) {
            return true; // change of comment leader.
        }
        false
    }
}

/// Called after inserting or deleting text: When 'formatoptions' includes the
/// 'a' flag format from the current line until the end of the paragraph.
/// Keep the cursor at the same position relative to the text.
/// The caller must have saved the cursor line for undo, following ones will be
/// saved here.
fn auto_format(trailblank: bool, prev_line: bool) {
    // SAFETY: Single-threaded editor runtime; current buffer/window and insert state are live.
    unsafe {
        if !has(b'a') {
            return;
        }

        let pos = *cursor();
        let old = retired::get_cursor_line_ptr();

        // may remove added space
        check_auto_format(false);

        // Don't format in Insert mode when the cursor is on a trailing blank, the
        // user might insert normal text next.  Also skip formatting when "1" is
        // in 'formatoptions' and there is a single character before the cursor.
        // Otherwise the line would be broken and when typing another non-white
        // next they are not joined back together.
        let wasatend = pos.col == retired::get_cursor_line_len();
        if *old != 0 && !trailblank && wasatend {
            retired::dec_cursor();
            let mut cc = retired::gchar_cursor();
            if !whitechar(cc) && (*cursor()).col > 0 && has(b'1') {
                retired::dec_cursor();
            }
            cc = retired::gchar_cursor();
            if whitechar(cc) {
                *cursor() = pos;
                return;
            }
            *cursor() = pos;
        }

        // Also skip formatting when the user just typed whitespace in the
        // middle of the line.  Reformatting would join all paragraph lines and
        // re-wrap, consuming the space at the line break point via
        // OPENLINE_DELSPACES.  By deferring, the next non-whitespace character
        // will be inserted adjacent to the space, keeping it protected from
        // being consumed at a line break.  auto_format() will then reformat
        // properly on the next keystroke.
        if *old != 0
            && !trailblank
            && !wasatend
            && pos.col > 0
            && (*retired::State()) & MODE_INSERT != 0
        {
            let line = retired::get_cursor_line_ptr();
            if whitechar(i32::from(*line.add(pos.col as usize - 1) as i8)) {
                *cursor() = pos;
                return;
            }
        }

        // With the 'c' flag in 'formatoptions' and 't' missing: only format
        // comments.
        if has(b'c')
            && !has(b't')
            && retired::get_leader_len(old, ptr::null_mut(), false, true) == 0
        {
            return;
        }

        // May start formatting in a previous line, so that after "x" a word is
        // moved to the previous line if it fits there now.  Only when this is not
        // the start of a paragraph.
        if prev_line && !paragraph_start((*cursor()).line) {
            (*cursor()).line -= 1;
            if retired::u_save_cursor() == FAIL {
                return;
            }
        }

        // Do the formatting and restore the cursor position.  "saved_cursor" will
        // be adjusted for the text formatting.
        (*retired::saved_cursor()) = pos;
        format_lines(-1, false);
        *cursor() = *retired::saved_cursor();
        (*retired::saved_cursor()).line = 0;

        let lines = reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
            .read(reovim_state::typed_refs::buf::LINES);
        if (*cursor()).line > lines {
            // "cannot happen"
            (*cursor()).line = lines;
            let _ = retired::coladvance(*retired::curwin(), MAXCOL);
        } else {
            retired::check_cursor_col(*retired::curwin());
        }

        // Insert mode: If the cursor is now after the end of the line while it
        // previously wasn't, the line was broken.  Because of the rule above we
        // need to add a space when 'w' is in 'formatoptions' to keep a paragraph
        // formatted.
        if !wasatend && has(b'w') {
            let linep = retired::get_cursor_line_ptr();
            let len = retired::get_cursor_line_len();
            if (*cursor()).col == len {
                let plinep = retired::xstrnsave(linep, len as usize + 2);
                *plinep.add(len as usize) = b' ';
                *plinep.add(len as usize + 1) = 0;
                let _ = retired::ml_replace((*cursor()).line, plinep, false);
                // remove the space later
                DID_ADD_SPACE.with(|c| c.set(true));
            } else {
                // may remove added space
                check_auto_format(false);
            }
        }

        retired::check_cursor(*retired::curwin());
    }
}
export!(safe reovim_auto_format,auto_format,(trailblank:bool,prev_line:bool) -> ());

std::thread_local! {
    /// `auto_format()` added an extra space under the cursor.
    static DID_ADD_SPACE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// When an extra space was added to continue a paragraph for auto-formatting,
/// delete it now.  The space must be under the cursor, just after the insert
/// position.
fn check_auto_format(end_insert: bool) {
    // SAFETY: Single-threaded editor runtime; current buffer/window and undo state are live.
    unsafe {
        if !DID_ADD_SPACE.with(core::cell::Cell::get) {
            return;
        }

        let cc = retired::gchar_cursor();
        if !whitechar(cc) {
            // Somehow the space was removed already.
            DID_ADD_SPACE.with(|c| c.set(false));
        } else {
            let mut c = i32::from(b' ');
            if !end_insert {
                retired::inc_cursor();
                c = retired::gchar_cursor();
                retired::dec_cursor();
            }
            if c != 0 {
                // The space is no longer at the end of the line, delete it.
                let _ = retired::del_char(false);
                DID_ADD_SPACE.with(|c| c.set(false));
            }
        }
    }
}
export!(safe reovim_check_auto_format,check_auto_format,(end_insert:bool) -> ());

/// Find out textwidth to be used for formatting:
///      if 'textwidth' option is set, use it
///      else if 'wrapmargin' option is set, use the window width minus 'wrapmargin'
///      if invalid value, use 0.
///      Set default to window width (maximum 79) for "gq" operator.
fn comp_textwidth(ff: bool) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `curwin` options are live.
    unsafe {
        let b = *retired::curbuf();
        let w = *retired::curwin();
        let mut textwidth = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::TEXTWIDTH) as i32;
        let wm = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::WRAPMARGIN);
        if textwidth == 0 && wm != 0 {
            // The width is the window width minus 'wrapmargin' minus all the
            // things that add to the margin.
            textwidth = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                .wrapping_sub(wm as i32);
            if b == (*retired::cmdwin_buf()) {
                textwidth -= 1;
            }
            textwidth -= retired::win_fdccol_count(*retired::curwin());
            textwidth -=
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(*retired::curwin())
                    .read(reovim_state::typed_refs::win::SIGN_WIDTH);

            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(*retired::curwin())
                .read(reovim_state::typed_refs::win::NUMBER)
                != 0
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(*retired::curwin())
                    .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                    != 0
            {
                textwidth -= 8;
            }
        }
        textwidth = textwidth.max(0);
        if ff && textwidth == 0 {
            textwidth =
                (reovim_state::typed_refs::WindowRef::from_raw_unchecked(*retired::curwin())
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - 1)
                .min(79);
        }
        textwidth
    }
}
export!(safe reovim_comp_textwidth,comp_textwidth,(ff:bool) -> i32);

/// Implementation of the format operator 'gq'.
fn op_format(oap: &mut crate::input::buffer::OperatorArguments, keep_cursor: bool) {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let mut old_line_count =
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .read(reovim_state::typed_refs::buf::LINES);

        // Place the cursor where the "gq" or "gw" command was given, so that "u"
        // can put it back there.
        *cursor() = load(oap, retired::OA_CURSOR_START);

        if retired::u_save(
            load::<Position>(oap, retired::OA_START).line - 1,
            load::<Position>(oap, retired::OA_END).line + 1,
        ) == FAIL
        {
            return;
        }
        *cursor() = load(oap, retired::OA_START);

        if load::<bool>(oap, retired::OA_IS_VISUAL) {
            // When there is no change: need to remove the Visual selection
            retired::redraw_curbuf_later(retired::UPD_INVERTED);
        }

        if (*retired::cmdmod()) & CMOD_LOCKMARKS == 0 {
            // Set '[ mark at the start of the formatted area
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .field(reovim_state::typed_refs::buf::OPERATION_START)
                .cast::<Position>() = load(oap, retired::OA_START);
        }

        // For "gw" remember the cursor position and put it back below (adjusted
        // for joined and split lines).
        if keep_cursor {
            (*retired::saved_cursor()) = load(oap, retired::OA_CURSOR_START);
        }

        format_lines(load(oap, retired::OA_LINE_COUNT), keep_cursor);

        // Leave the cursor at the first non-blank of the last formatted line.
        // If the cursor was moved one line back (e.g. with "Q}") go to the next
        // line, so "." will do the next lines.
        if load::<bool>(oap, retired::OA_END_ADJUSTED)
            && (*cursor()).line
                < reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                    .read(reovim_state::typed_refs::buf::LINES)
        {
            (*cursor()).line += 1;
        }
        retired::beginline(retired::BL_WHITE_FIX);
        old_line_count = reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
            .read(reovim_state::typed_refs::buf::LINES) - old_line_count;
        retired::msgmore(old_line_count);

        if (*retired::cmdmod()) & CMOD_LOCKMARKS == 0 {
            // put '] mark on the end of the formatted area
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .field(reovim_state::typed_refs::buf::OPERATION_END)
                .cast::<Position>() = *cursor();
        }

        if keep_cursor {
            *cursor() = *retired::saved_cursor();
            (*retired::saved_cursor()).line = 0;

            // formatting may have made the cursor position invalid
            retired::check_cursor(*retired::curwin());
        }

        if load::<bool>(oap, retired::OA_IS_VISUAL) {
            let mut wp = *retired::firstwin();
            while !wp.is_null() {
                let old_cursor = reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .field(reovim_state::typed_refs::win::OLD_CURSOR_LNUM);
                let old_visual = reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .field(reovim_state::typed_refs::win::OLD_VISUAL_LNUM);
                if *old_cursor != 0 {
                    // When lines have been inserted or deleted, adjust the end of
                    // the Visual area to be redrawn.
                    if *old_cursor > *old_visual {
                        *old_cursor += old_line_count;
                    } else {
                        *old_visual += old_line_count;
                    }
                }
                wp = reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
        }
    }
}
export!(reovim_op_format,(oap:*mut c_void,keep_cursor:bool) -> () => op_format(&mut *oap.cast(),keep_cursor));

/// Implementation of the format operator 'gq' for when using 'formatexpr'.
fn op_formatexpr(oap: &mut crate::input::buffer::OperatorArguments) {
    let oap_raw = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf` are live.
    unsafe {
        if load::<bool>(oap_raw, retired::OA_IS_VISUAL) {
            // When there is no change: need to remove the Visual selection
            retired::redraw_curbuf_later(retired::UPD_INVERTED);
        }

        if fex_format(
            load::<Position>(oap_raw, retired::OA_START).line,
            core::ffi::c_long::from(load::<i32>(oap_raw, retired::OA_LINE_COUNT)),
            0,
        ) != 0
        {
            // As documented: when 'formatexpr' returns non-zero fall back to
            // internal formatting.
            op_format(oap, false);
        }
    }
}
export!(reovim_op_formatexpr,(oap:*mut c_void) -> () => op_formatexpr(&mut *oap.cast()));

/// Evaluate 'formatexpr' for "count" lines from "lnum"; "c" is the character
/// to be inserted (can be NUL).
fn fex_format(lnum: i32, count: core::ffi::c_long, c: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `formatexpr` eval state are live.
    unsafe {
        let use_sandbox = retired::was_set_insecurely(
            *retired::curwin(),
            retired::OPT_FORMATEXPR,
            retired::OPT_LOCAL,
        ) != 0;
        let mut save_sctx = [0u8; 64];
        ptr::copy_nonoverlapping(
            (&raw mut (*retired::current_sctx())),
            save_sctx.as_mut_ptr(),
            retired::SCTX_SIZE,
        );

        // Set v:lnum to the first line number and v:count to the number of lines.
        // Set v:char to the character to be inserted (can be NUL).
        {
            retired::set_vim_var_nr(retired::VV_LNUM, i64::from(lnum));
            retired::set_vim_var_nr(retired::VV_COUNT, count);
            retired::set_vim_var_char(c);
        }

        // Make a copy, the option could be changed while calling it.
        let fex = retired::xstrdup(load(*retired::curbuf(), retired::B_P_FEX));
        ptr::copy_nonoverlapping(
            field::<u8>(*retired::curbuf(), retired::B_P_SCRIPT_CTX_FORMATEXPR),
            (&raw mut (*retired::current_sctx())),
            retired::SCTX_SIZE,
        );

        // Evaluate the function.
        if use_sandbox {
            (*retired::sandbox()) += 1;
        }
        let r = retired::eval_to_number(fex.cast(), true) as i32;
        if use_sandbox {
            (*retired::sandbox()) -= 1;
        }

        retired::set_vim_var_string(retired::VV_CHAR, core::ptr::null(), -1);
        retired::xfree(fex.cast());
        ptr::copy_nonoverlapping(
            save_sctx.as_ptr(),
            (&raw mut (*retired::current_sctx())),
            retired::SCTX_SIZE,
        );

        r
    }
}
export!(safe reovim_fex_format,fex_format,(lnum:i32,count:core::ffi::c_long,c:i32) -> i32);

/// Format "line_count" lines starting at the cursor position; when negative,
/// format until the end of the paragraph.
///
/// Lines after the cursor line are saved for undo, caller must have saved the
/// first line.
fn format_lines(line_count: i32, avoid_fex: bool) {
    // SAFETY: Single-threaded editor runtime; current buffer/window and undo state are live.
    unsafe {
        let mut is_not_par: bool; // current line not part of parag.
        let mut next_is_not_par: bool; // next line not part of paragraph
        let mut is_end_par: bool; // at end of paragraph
        let mut prev_is_end_par = false; // prev. line not part of parag.
        let mut next_is_start_par = false;
        let mut leader_len: i32 = 0; // leader len of current line
        let mut next_leader_len: i32 = 0; // leader len of next line
        let mut leader_flags: *mut u8 = ptr::null_mut(); // flags for leader of current line
        let mut next_leader_flags: *mut u8 = ptr::null_mut(); // flags for leader of next line
        let mut advance = true;
        let mut second_indent: i32 = -1; // indent for second line (comment aware)
        let mut first_par_line = true;
        let mut need_set_indent = true; // set indent of next paragraph
        let first_line = (*cursor()).line;
        let mut force_format = false;
        let old_state = *retired::State();

        // length of a line to force formatting: 3 * 'tw'
        let max_len = comp_textwidth(true).wrapping_mul(3);

        // check for 'q', '2', 'n' and 'w' in 'formatoptions'
        let do_comments = has(b'q'); // format comments
        let mut do_comments_list = false; // format comments with 'n' or '2'
        let do_second_indent = has(b'2');
        let do_number_indent = has(b'n');
        let do_trail_white = has(b'w');

        // Get info about the previous and current line.
        if (*cursor()).line > 1 {
            is_not_par = fmt_check_par(
                (*cursor()).line - 1,
                &mut leader_len,
                &mut leader_flags,
                do_comments,
            ) != 0;
        } else {
            is_not_par = true;
        }
        next_is_not_par = fmt_check_par(
            (*cursor()).line,
            &mut next_leader_len,
            &mut next_leader_flags,
            do_comments,
        ) != 0;
        is_end_par = is_not_par || next_is_not_par;
        if !is_end_par && do_trail_white {
            is_end_par = !ends_in_white((*cursor()).line - 1);
        }

        (*cursor()).line -= 1;
        let mut count = i64::from(line_count);
        while count != 0 && !(*retired::got_int()) {
            let lines = || {
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                    .read(reovim_state::typed_refs::buf::LINES)
            };
            // Advance to next paragraph.
            if advance {
                (*cursor()).line += 1;
                prev_is_end_par = is_end_par;
                is_not_par = next_is_not_par;
                leader_len = next_leader_len;
                leader_flags = next_leader_flags;
            }

            // The last line to be formatted.
            if count == 1 || (*cursor()).line == lines() {
                next_is_not_par = true;
                next_leader_len = 0;
                next_leader_flags = ptr::null_mut();
            } else {
                next_is_not_par = fmt_check_par(
                    (*cursor()).line + 1,
                    &mut next_leader_len,
                    &mut next_leader_flags,
                    do_comments,
                ) != 0;
                if do_number_indent {
                    next_is_start_par = retired::get_number_indent((*cursor()).line + 1) > 0;
                }
            }
            advance = true;
            is_end_par = is_not_par || next_is_not_par || next_is_start_par;
            if !is_end_par && do_trail_white {
                is_end_par = !ends_in_white((*cursor()).line);
            }

            // Skip lines that are not in a paragraph.
            if is_not_par {
                if line_count < 0 {
                    break;
                }
            } else {
                // For the first line of a paragraph, check indent of second line.
                // Don't do this for comments and empty lines.
                if first_par_line
                    && (do_second_indent || do_number_indent)
                    && prev_is_end_par
                    && (*cursor()).line < lines()
                {
                    if do_second_indent && *retired::ml_get((*cursor()).line + 1) != 0 {
                        if leader_len == 0 && next_leader_len == 0 {
                            // no comment found
                            second_indent = retired::get_indent_lnum((*cursor()).line + 1);
                        } else {
                            second_indent = next_leader_len;
                            do_comments_list = true;
                        }
                    } else if do_number_indent {
                        // get_number_indent() is "comment aware"
                        second_indent = retired::get_number_indent((*cursor()).line);
                        if !(leader_len == 0 && next_leader_len == 0) {
                            do_comments_list = true;
                        }
                    }
                }

                // When the comment leader changes, it's the end of the paragraph.
                let f1 = (!leader_flags.is_null())
                    .then(|| core::ffi::CStr::from_ptr(leader_flags.cast()).to_bytes());
                let f2 = (!next_leader_flags.is_null())
                    .then(|| core::ffi::CStr::from_ptr(next_leader_flags.cast()).to_bytes());
                if (*cursor()).line >= lines()
                    || !same_leader((*cursor()).line, leader_len, f1, next_leader_len, f2)
                {
                    // Special case: If the next line starts with a line comment
                    // and this line has a line comment after some text, the
                    // paragraph doesn't really end.
                    if next_leader_flags.is_null()
                        || !(*next_leader_flags == b':'
                            && *next_leader_flags.add(1) == b'/'
                            && *next_leader_flags.add(2) == b'/')
                        || retired::check_linecomment(retired::get_cursor_line_ptr()) == MAXCOL
                    {
                        is_end_par = true;
                    }
                }

                // If we have got to the end of a paragraph, or the line is
                // getting long, format it.
                if is_end_par || force_format {
                    if need_set_indent {
                        // Replace indent in first line of a paragraph with minimal
                        // number of tabs and spaces, according to current options.
                        // For the very first formatted line keep the current
                        // indent.
                        let indent = if (*cursor()).line == first_line {
                            retired::get_indent()
                        } else if reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                            *retired::curbuf(),
                        )
                        .read(reovim_state::typed_refs::buf::LISP)
                            != 0
                        {
                            retired::get_lisp_indent()
                        } else if retired::cindent_on() {
                            if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                *retired::curbuf(),
                            )
                            .read(reovim_state::typed_refs::buf::INDENTEXPR)
                            .cast_const()
                                != 0
                            {
                                retired::get_expr_indent()
                            } else {
                                retired::get_c_indent()
                            }
                        } else {
                            retired::get_indent()
                        };
                        let _ = retired::set_indent(indent, retired::SIN_CHANGED);
                    }

                    // put cursor on last non-space
                    (*retired::State()) = MODE_NORMAL; // don't go past end-of-line
                    let _ = retired::coladvance(*retired::curwin(), MAXCOL);
                    while (*cursor()).col != 0 && space(retired::gchar_cursor()) {
                        retired::dec_cursor();
                    }

                    // do the formatting, without 'showmode'
                    (*retired::State()) = MODE_INSERT; // for open_line()
                    let smd_save = *retired::p_smd();
                    (*retired::p_smd()) = 0;

                    retired::insertchar(
                        0,
                        INSCHAR_FORMAT
                            + if do_comments { INSCHAR_DO_COM } else { 0 }
                            + if do_comments && do_comments_list {
                                INSCHAR_COM_LIST
                            } else {
                                0
                            }
                            + if avoid_fex { INSCHAR_NO_FEX } else { 0 },
                        second_indent,
                    );

                    (*retired::State()) = old_state;
                    (*retired::p_smd()) = smd_save;
                    // Cursor shape may have been updated (e.g. by :normal) in insertchar(),
                    // so it needs to be updated here.
                    retired::ui_cursor_shape();

                    second_indent = -1;
                    // at end of par.: need to set indent of next par.
                    need_set_indent = is_end_par;
                    if is_end_par {
                        // When called with a negative line count, break at the
                        // end of the paragraph.
                        if line_count < 0 {
                            break;
                        }
                        first_par_line = true;
                    }
                    force_format = false;
                }

                // When still in same paragraph, join the lines together.  But
                // first delete the leader from the second line.
                if !is_end_par {
                    advance = false;
                    (*cursor()).line += 1;
                    (*cursor()).col = 0;
                    if line_count < 0 && retired::u_save_cursor() == FAIL {
                        break;
                    }
                    if next_leader_len > 0 {
                        let _ = retired::del_bytes(next_leader_len, false, false);
                        retired::mark_col_adjust((*cursor()).line, 0, 0, -next_leader_len, 0);
                    } else if second_indent > 0 {
                        // the "leader" for FO_Q_SECOND
                        let indent = retired::getwhitecols_curline() as i32;

                        if indent > 0 {
                            let _ = retired::del_bytes(indent, false, false);
                            retired::mark_col_adjust((*cursor()).line, 0, 0, -indent, 0);
                        }
                    }
                    (*cursor()).line -= 1;
                    if retired::do_join(2, true, false, false, false) == FAIL {
                        retired::beep_flush();
                        break;
                    }
                    first_par_line = false;
                    // If the line is getting long, format it next time
                    force_format = retired::get_cursor_line_len() > max_len;
                }
            }
            retired::line_breakcheck();
            count -= 1;
        }
    }
}
export!(safe reovim_format_lines,format_lines,(line_count:i32,avoid_fex:bool) -> ());

pub mod retired;

#[cfg(test)]
mod textformat_safe_tests {
    use super::{
        COM_END, COM_MIDDLE, CommentLeaderDecision, comment_leaders_equal,
        decide_leader_join_by_flags, has_comment_flag,
    };

    #[test]
    fn has_comment_flag_stops_at_colon() {
        assert!(has_comment_flag(b"ex:*/", COM_END));
        assert!(!has_comment_flag(b"b:e", COM_END));
        assert!(has_comment_flag(b"mb:*", COM_MIDDLE));
        assert!(!has_comment_flag(b"", COM_END));
    }

    #[test]
    fn decide_leader_join_handles_first_end_start_and_default() {
        assert_eq!(
            decide_leader_join_by_flags(Some(b"f:-"), 2, 10, None, 0),
            CommentLeaderDecision::Decided(true)
        );
        assert_eq!(
            decide_leader_join_by_flags(Some(b"f:-"), 2, 10, Some(b"f:-"), 2),
            CommentLeaderDecision::Decided(false)
        );
        assert_eq!(
            decide_leader_join_by_flags(Some(b"ex:*/"), 2, 10, None, 0),
            CommentLeaderDecision::Decided(false)
        );
        assert_eq!(
            decide_leader_join_by_flags(Some(b"s1:/*"), 3, 10, Some(b"mb:*"), 2),
            CommentLeaderDecision::Decided(true)
        );
        assert_eq!(
            decide_leader_join_by_flags(Some(b"s1:/*"), 3, 3, Some(b"mb:*"), 2),
            CommentLeaderDecision::Decided(false)
        );
        assert_eq!(
            decide_leader_join_by_flags(Some(b"s1:/*"), 3, 10, Some(b"b://"), 2),
            CommentLeaderDecision::Decided(false)
        );
        assert_eq!(
            decide_leader_join_by_flags(Some(b"b://"), 3, 10, Some(b"b://"), 3),
            CommentLeaderDecision::CompareLeaders
        );
        assert_eq!(
            decide_leader_join_by_flags(None, 3, 10, None, 3),
            CommentLeaderDecision::CompareLeaders
        );
    }

    #[test]
    fn comment_leaders_equal_ignores_whitespace_differences() {
        assert!(comment_leaders_equal(b"  // foo", 5, b"// bar", 3));
        assert!(comment_leaders_equal(b"//  foo", 4, b"  // bar", 5));
        assert!(!comment_leaders_equal(b"// foo", 3, b"/* bar", 3));
        assert!(!comment_leaders_equal(b"// foo", 3, b"/// bar", 4));
    }
}
