//! Text formatting: gq/gw, auto-wrap while typing and 'formatexpr'.
use crate::value::mbyte::Position;
use core::ffi::c_void;
use core::ptr;
use reovim_state::typed_refs::{
    BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, buf,
    win,
};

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
/// `offsetof(buf_T, b_p_script_ctx[kBufOptFormatexpr])` (`u8` start of `sctx_T`).
const BUF_SCRIPT_CTX_FORMATEXPR: FieldOffset<BufferTag, u8> =
    FieldOffset::new(retired::B_P_SCRIPT_CTX_FORMATEXPR);

#[inline]
fn curwin_live<'a>() -> LiveWindow<'a> {
    crate::value::window::host::curwin_live().expect("live curwin")
}

#[inline]
fn curwin_live_mut<'a>() -> LiveWindowMut<'a> {
    crate::value::window::host::curwin_live_mut().expect("live curwin")
}

#[inline]
fn curbuf_live<'a>() -> LiveBuffer<'a> {
    crate::value::window::host::curbuf_live().expect("live curbuf")
}

#[inline]
fn curbuf_live_mut<'a>() -> LiveBufferMut<'a> {
    crate::value::window::host::curbuf_live_mut().expect("live curbuf")
}

#[inline]
fn cursor_pos() -> Position {
    crate::cursor::cursor_pos(crate::cursor::curwin())
}

#[inline]
fn with_cursor_mut<R>(f: impl FnOnce(&mut Position) -> R) -> R {
    crate::cursor::with_cursor_mut(crate::cursor::curwin(), f)
}

#[inline]
fn set_cursor_pos(pos: Position) {
    with_cursor_mut(|cur| *cur = pos);
}

fn white(c: i32) -> bool {
    c == 32 || c == 9
}
fn space(c: i32) -> bool {
    (9..=13).contains(&c) || c == 32
}
/// A blank that is not followed by a composing character.
fn whitechar(c: i32) -> bool {
    if !white(c) {
        return false;
    }
    let pos = cursor_pos();
    let next_char = crate::cursor::with_buf_line(crate::cursor::curbuf(), pos.line, |line| {
        let next_idx = pos.col.max(0) as usize + 1;
        let tail = line.get(next_idx..).unwrap_or(&[]);
        crate::utf8::decode_with_length_slice(tail).1
    });
    !crate::grapheme::utf_iscomposing_first(next_char)
}

/// Pure Safe Rust check for whether option character `x` appears in `'formatoptions'` bytes.
fn format_option_in_bytes(fo: &[u8], x: i32) -> bool {
    if x <= 0 {
        return false;
    }
    if x < 128 {
        return fo.contains(&(x as u8));
    }
    let mut needle = [0u8; 7];
    let len = crate::unicode::char2bytes_slice(x, &mut needle);
    len > 0 && fo.windows(len).any(|w| w == &needle[..len])
}

/// Return true if format option 'x' is in effect.
/// Take care of no formatting when 'paste' is set.
fn has_format_option(x: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `p_paste` is an initialized global.
    if unsafe { *retired::p_paste() } != 0 {
        return false;
    }
    let fo = curbuf_live().read_cstr_bytes(buf::FORMATOPTIONS);
    format_option_in_bytes(fo, x)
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
    let has_lbr = curwin_live().read(win::LINEBREAK);

    // make sure win_charsize() counts correctly
    curwin_live_mut().write(win::LINEBREAK, 0);

    // SAFETY: Single-threaded editor runtime; current buffer/window, cursor, and insert state are live.
    unsafe {
        // When 'ai' is off we don't want a space under the cursor to be
        // deleted.  Replace it with an 'x' temporarily.
        if curbuf_live().read(buf::AUTOINDENT) == 0 && (*retired::State()) & VREPLACE_FLAG == 0 {
            cc = crate::cursor::reovim_gchar_cursor();
            if white(cc) {
                save_char = cc;
                crate::cursor::reovim_pchar_cursor(b'x');
            }
        }

        // Repeat breaking lines, until the current line is not too long.
        #[allow(clippy::while_immutable_condition)]
        while !(reovim_base::editor_globals::got_int()) {
            let mut startcol: i32; // Cursor column at entry
            let mut foundcol: i32; // column for start of spaces
            let mut end_foundcol: i32 = 0; // column for start of word
            let mut orig_col: i32 = 0;
            let mut col: i32;
            let mut did_do_comment = false;

            let virtcol = crate::input::edit::ui::reovim_get_nolist_virtcol()
                + retired::char2cells(if c != 0 {
                    c
                } else {
                    crate::cursor::reovim_gchar_cursor()
                });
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
                let line = crate::cursor::reovim_get_cursor_line_ptr();
                leader_len = retired::get_leader_len(line, ptr::null_mut(), false, true);
                if leader_len == 0 && curbuf_live().read(buf::CINDENT) != 0 {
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
            startcol = cursor_pos().col;
            if startcol == 0 {
                break;
            }

            // find column of textwidth border
            let _ = crate::cursor::reovim_coladvance(crate::cursor::curwin(), textwidth);
            let wantcol = cursor_pos().col;

            with_cursor_mut(|cur| cur.col = startcol);
            foundcol = 0;
            let mut skip_pos = 0;

            // Find position to break at.
            // Stop at first entered white when 'formatoptions' has 'v'
            loop {
                let cur = cursor_pos();
                if !((!fo_ins_blank && !has(b'v'))
                    || flags & INSCHAR_FORMAT != 0
                    || cur.line != reovim_base::editor_globals::INSSTART.get().line
                    || cur.col >= reovim_base::editor_globals::INSSTART.get().col)
                {
                    break;
                }
                if cur.col == startcol && c != 0 {
                    cc = c;
                } else {
                    cc = crate::cursor::reovim_gchar_cursor();
                }
                if whitechar(cc) {
                    // remember position of blank just before text
                    let end_col = cursor_pos().col;

                    // find start of sequence of blanks
                    let mut wcc = 0; // counter for whitespace chars
                    while cursor_pos().col > 0 && whitechar(cc) {
                        crate::cursor::reovim_dec_cursor();
                        cc = crate::cursor::reovim_gchar_cursor();

                        // Increment count of how many whitespace chars in this
                        // group; we only need to know if it's more than one.
                        if wcc < 2 {
                            wcc += 1;
                        }
                    }
                    if cursor_pos().col == 0 && whitechar(cc) {
                        break; // only spaces in front of text
                    }

                    // Don't break after a period when 'formatoptions' has 'p' and
                    // there are less than two spaces.
                    if has(b'p') && cc == i32::from(b'.') && wcc < 2 {
                        continue;
                    }

                    // Don't break until after the comment leader
                    if cursor_pos().col < leader_len {
                        break;
                    }

                    if has(b'1') {
                        // do not break after one-letter words
                        if cursor_pos().col == 0 {
                            break; // one-letter word at begin
                        }
                        // do not break "#a b" when 'tw' is 2
                        if cursor_pos().col <= leader_len {
                            break;
                        }
                        col = cursor_pos().col;
                        crate::cursor::reovim_dec_cursor();
                        cc = crate::cursor::reovim_gchar_cursor();

                        if whitechar(cc) {
                            continue; // one-letter, continue
                        }
                        with_cursor_mut(|cur| cur.col = col);
                    }

                    crate::cursor::reovim_inc_cursor();

                    let cur_col = cursor_pos().col;
                    end_foundcol = end_col + 1;
                    foundcol = cur_col;
                    if cur_col <= wantcol {
                        break;
                    }
                } else if (cc >= 0x100 || !retired::utf_allow_break_before(cc)) && fo_multibyte {
                    let mut ncc: i32;
                    let mut allow_break: bool;

                    // Break after or before a multi-byte character.
                    if cursor_pos().col != startcol {
                        // Don't break until after the comment leader
                        if cursor_pos().col < leader_len {
                            break;
                        }
                        col = cursor_pos().col;
                        crate::cursor::reovim_inc_cursor();
                        ncc = crate::cursor::reovim_gchar_cursor();
                        allow_break = retired::utf_allow_break(cc, ncc);

                        // If we have already checked this position, skip!
                        let cur_col = cursor_pos().col;
                        if cur_col != skip_pos && allow_break {
                            foundcol = cur_col;
                            end_foundcol = foundcol;
                            if cur_col <= wantcol {
                                break;
                            }
                        }
                        with_cursor_mut(|cur| cur.col = col);
                    }

                    if cursor_pos().col == 0 {
                        break;
                    }

                    ncc = cc;
                    col = cursor_pos().col;

                    crate::cursor::reovim_dec_cursor();
                    cc = crate::cursor::reovim_gchar_cursor();

                    if whitechar(cc) {
                        continue; // break with space
                    }
                    // Don't break until after the comment leader.
                    if cursor_pos().col < leader_len {
                        break;
                    }

                    with_cursor_mut(|cur| cur.col = col);
                    skip_pos = col;

                    allow_break = retired::utf_allow_break(cc, ncc);

                    // Must handle this to respect line break prohibition.
                    if allow_break {
                        foundcol = col;
                        end_foundcol = foundcol;
                    }
                    if col <= wantcol {
                        let ncc_allow_break = retired::utf_allow_break_before(ncc);

                        if allow_break {
                            break;
                        }
                        if !ncc_allow_break && !fo_rigor_tw {
                            // Enable at most 1 punct hang outside of textwidth.
                            if col == startcol {
                                // We are inserting a non-breakable char, postpone
                                // line break check to next insert.
                                foundcol = 0;
                                end_foundcol = 0;
                                break;
                            }

                            // Neither cc nor ncc is NUL if we are here, so
                            // it's safe to inc_cursor.
                            crate::cursor::reovim_inc_cursor();
                            cc = ncc;
                            ncc = crate::cursor::reovim_gchar_cursor();
                            // handle insert
                            ncc = if ncc != 0 { ncc } else { c };

                            allow_break = retired::utf_allow_break(cc, ncc);

                            if allow_break {
                                // Break only when we are not at end of line.
                                foundcol = if ncc == 0 { 0 } else { cursor_pos().col };
                                end_foundcol = foundcol;
                                break;
                            }
                            with_cursor_mut(|cur| cur.col = col);
                        }
                    }
                }
                if cursor_pos().col == 0 {
                    break;
                }
                crate::cursor::reovim_dec_cursor();
            }

            if foundcol == 0 {
                // no spaces, cannot break line
                with_cursor_mut(|cur| cur.col = startcol);
                break;
            }

            // Going to break the line, remove any "$" now.
            crate::input::edit::ui::reovim_undisplay_dollar();

            // Offset between cursor position and line break is used by replace
            // stack functions.  MODE_VREPLACE does not use this, and backspaces
            // over the text instead.
            let is_vreplace = (*retired::State()) & VREPLACE_FLAG != 0;
            if is_vreplace {
                orig_col = startcol; // Will start backspacing from here
            } else {
                reovim_base::editor_globals::set_replace_offset(startcol - end_foundcol);
            }

            // adjust startcol for spaces that will be deleted and
            // characters that will remain on top line
            with_cursor_mut(|cur| cur.col = foundcol);
            loop {
                cc = crate::cursor::reovim_gchar_cursor();
                if !(whitechar(cc) && (!fo_white_par || cursor_pos().col < startcol)) {
                    break;
                }
                crate::cursor::reovim_inc_cursor();
            }
            startcol -= cursor_pos().col;
            startcol = startcol.max(0);

            let mut saved_text = if is_vreplace {
                // In MODE_VREPLACE state, we will backspace over the text to be
                // wrapped, so save a copy now to put on the next line.
                let cur_pos = cursor_pos();
                let mut bytes =
                    crate::cursor::with_buf_line(crate::cursor::curbuf(), cur_pos.line, |line| {
                        let start = (cur_pos.col.max(0) as usize).min(line.len());
                        let take = (startcol.max(0) as usize).min(line.len() - start);
                        line[start..start + take].to_vec()
                    });
                bytes.push(0);
                with_cursor_mut(|cur| cur.col = orig_col);

                // Backspace over characters that will move to the next line
                if !fo_white_par {
                    crate::input::edit::lifecycle::reovim_backspace_until_column(foundcol);
                }
                bytes
            } else {
                // put cursor after pos. to break line
                if !fo_white_par {
                    with_cursor_mut(|cur| cur.col = foundcol);
                }
                Vec::new()
            };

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
                        second_indent =
                            crate::value::indent::reovim_get_number_indent(cursor_pos().line - 1);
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
                            let _ = crate::value::indent::reovim_set_indent(
                                second_indent,
                                retired::SIN_CHANGED,
                            );
                        }
                    }
                }
                first_line = false;
            }

            if (*retired::State()) & VREPLACE_FLAG != 0 {
                // In MODE_VREPLACE state we have backspaced over the text to be
                // moved, now we re-insert it into the new line.
                retired::ins_bytes(saved_text.as_mut_ptr());
            } else {
                // Check if cursor is not past the NUL off the line, cindent
                // may have added or removed indent.
                let len = crate::cursor::reovim_get_cursor_line_len();
                with_cursor_mut(|cur| cur.col = (cur.col + startcol).min(len));
            }

            haveto_redraw = true;
            crate::input::edit::reovim_set_can_cindent(true);
            // moved the cursor, don't autoindent or cindent now
            reovim_base::editor_globals::set_did_ai(false);
            reovim_base::editor_globals::set_did_si(false);
            reovim_base::editor_globals::set_can_si(false);
            reovim_base::editor_globals::set_can_si_back(false);
            crate::input::os::reovim_line_breakcheck();
        }

        if save_char != 0 {
            // put back space after cursor
            crate::cursor::reovim_pchar_cursor(save_char as u8);
        }

        if !format_only && haveto_redraw {
            crate::cursor::viewport::scroll::update_topline_win(crate::cursor::curwin());
            retired::redraw_curbuf_later(retired::UPD_VALID);
        }
    }

    curwin_live_mut().write(win::LINEBREAK, has_lbr);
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

/// Result of inspecting a buffer line for paragraph membership and comment leader info.
struct ParagraphLineInfo {
    is_non_par: bool,
    leader_len: i32,
    leader_flags: Option<Vec<u8>>,
}

fn fmt_check_par(lnum: i32, do_comments: bool) -> ParagraphLineInfo {
    let mut leader_flags: *mut u8 = ptr::null_mut();
    // SAFETY: Single-threaded editor runtime; `lnum` is a valid buffer line and `leader_flags`
    // receives a live NUL-terminated `'comments'` option pointer when non-null.
    let (leader_len, flags_bytes, start_ps) = unsafe {
        let line = retired::ml_get(lnum);
        let leader_len = if do_comments {
            retired::get_leader_len(line, &mut leader_flags, false, true)
        } else {
            0
        };
        let flags_bytes = (!leader_flags.is_null()).then(|| {
            core::ffi::CStr::from_ptr(leader_flags.cast())
                .to_bytes()
                .to_vec()
        });
        let start_ps = retired::startPS(lnum, 0, false);
        (leader_len, flags_bytes, start_ps)
    };

    let has_end_flag = leader_len > 0
        && flags_bytes
            .as_deref()
            .is_some_and(|flags| has_comment_flag(flags, COM_END));
    let only_white = crate::cursor::with_buf_line(crate::cursor::curbuf(), lnum, |line_bytes| {
        let after_leader = &line_bytes[(leader_len.max(0) as usize).min(line_bytes.len())..];
        after_leader.iter().all(|&b| white(i32::from(b)))
    });

    ParagraphLineInfo {
        is_non_par: only_white || has_end_flag || start_ps,
        leader_len,
        leader_flags: flags_bytes,
    }
}

/// Whether line "lnum" ends in a white character.
fn ends_in_white(lnum: i32) -> bool {
    crate::cursor::with_buf_line(crate::cursor::curbuf(), lnum, |line| {
        line.last().is_some_and(|&b| white(i32::from(b)))
    })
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
    let curbuf = crate::cursor::curbuf();
    let line1_len = crate::cursor::buf_line_len(curbuf, lnum).max(0) as usize;
    if let CommentLeaderDecision::Decided(join) = decide_leader_join_by_flags(
        flags1,
        leader1_len as usize,
        line1_len,
        flags2,
        leader2_len as usize,
    ) {
        return join;
    }

    // Save line1 before reading line2 because memline only keeps one line locked at a time.
    let line1 = crate::cursor::with_buf_line(curbuf, lnum, |s| s.to_vec());
    crate::cursor::with_buf_line(curbuf, lnum + 1, |line2| {
        comment_leaders_equal(&line1, leader1_len as usize, line2, leader2_len as usize)
    })
}

/// Used for auto-formatting: true when a paragraph starts in line "lnum",
/// false when the previous line is in the same paragraph.
fn paragraph_start(lnum: i32) -> bool {
    if lnum <= 1 {
        return true; // start of the file
    }
    if crate::cursor::buf_line_len(crate::cursor::curbuf(), lnum - 1) == 0 {
        return true; // after empty line
    }
    let do_comments = has(b'q'); // format comments
    let prev = fmt_check_par(lnum - 1, do_comments);
    if prev.is_non_par {
        return true; // after non-paragraph line
    }

    let next = fmt_check_par(lnum, do_comments);
    if next.is_non_par {
        return true; // "lnum" is not a paragraph line
    }

    if has(b'w') && !ends_in_white(lnum - 1) {
        return true; // missing trailing space in previous line.
    }
    if has(b'n') && crate::value::indent::reovim_get_number_indent(lnum) > 0 {
        return true; // numbered item starts in "lnum".
    }
    if !same_leader(
        lnum - 1,
        prev.leader_len,
        prev.leader_flags.as_deref(),
        next.leader_len,
        next.leader_flags.as_deref(),
    ) {
        return true; // change of comment leader.
    }
    false
}

/// Pure Safe Rust builder appending a single trailing space to `line_num` for `'w'` auto-format.
fn append_trailing_space_line(
    buf: BufferRef,
    line_num: i32,
) -> crate::value::operators::XmallocLineBuf {
    crate::cursor::with_buf_line(buf, line_num, |line| {
        let mut out = crate::value::operators::XmallocLineBuf::with_capacity(line.len() + 1);
        out.push_slice(line);
        out.push_repeat(b' ', 1);
        out
    })
}

/// Called after inserting or deleting text: When 'formatoptions' includes the
/// 'a' flag format from the current line until the end of the paragraph.
/// Keep the cursor at the same position relative to the text.
/// The caller must have saved the cursor line for undo, following ones will be
/// saved here.
fn auto_format(trailblank: bool, prev_line: bool) {
    if !has(b'a') {
        return;
    }

    let pos = cursor_pos();
    let curbuf = crate::cursor::curbuf();
    let old_empty = crate::cursor::buf_line_len(curbuf, pos.line) == 0;

    // may remove added space
    check_auto_format(false);

    // Don't format in Insert mode when the cursor is on a trailing blank, the
    // user might insert normal text next.  Also skip formatting when "1" is
    // in 'formatoptions' and there is a single character before the cursor.
    // Otherwise the line would be broken and when typing another non-white
    // next they are not joined back together.
    let wasatend = pos.col == crate::cursor::reovim_get_cursor_line_len();
    if !old_empty && !trailblank && wasatend {
        crate::cursor::reovim_dec_cursor();
        let mut cc = crate::cursor::reovim_gchar_cursor();
        if !whitechar(cc) && cursor_pos().col > 0 && has(b'1') {
            crate::cursor::reovim_dec_cursor();
        }
        cc = crate::cursor::reovim_gchar_cursor();
        if whitechar(cc) {
            set_cursor_pos(pos);
            return;
        }
        set_cursor_pos(pos);
    }

    // SAFETY: Single-threaded editor runtime; `State`, cursor line, undo state, and `saved_cursor` are live.
    unsafe {
        // Also skip formatting when the user just typed whitespace in the
        // middle of the line.  Reformatting would join all paragraph lines and
        // re-wrap, consuming the space at the line break point via
        // OPENLINE_DELSPACES.  By deferring, the next non-whitespace character
        // will be inserted adjacent to the space, keeping it protected from
        // being consumed at a line break.  auto_format() will then reformat
        // properly on the next keystroke.
        if !old_empty
            && !trailblank
            && !wasatend
            && pos.col > 0
            && (*retired::State()) & MODE_INSERT != 0
        {
            let prev_byte = crate::cursor::with_buf_line(curbuf, pos.line, |line| {
                line.get(pos.col as usize - 1).copied().unwrap_or(0)
            });
            if whitechar(i32::from(prev_byte as i8)) {
                set_cursor_pos(pos);
                return;
            }
        }

        // With the 'c' flag in 'formatoptions' and 't' missing: only format
        // comments.
        if has(b'c')
            && !has(b't')
            && retired::get_leader_len(
                crate::cursor::reovim_get_cursor_line_ptr(),
                ptr::null_mut(),
                false,
                true,
            ) == 0
        {
            return;
        }

        // May start formatting in a previous line, so that after "x" a word is
        // moved to the previous line if it fits there now.  Only when this is not
        // the start of a paragraph.
        if prev_line && !paragraph_start(cursor_pos().line) {
            with_cursor_mut(|cur| cur.line -= 1);
            if retired::u_save_cursor() == FAIL {
                return;
            }
        }

        // Do the formatting and restore the cursor position.  "saved_cursor" will
        // be adjusted for the text formatting.
        (*retired::saved_cursor()) = pos;
    }

    format_lines(-1, false);

    // SAFETY: Single-threaded editor runtime; `saved_cursor` is live.
    unsafe {
        set_cursor_pos(*retired::saved_cursor());
        (*retired::saved_cursor()).line = 0;
    }

    let lines = curbuf_live().line_count();
    let curwin = crate::cursor::curwin();
    if cursor_pos().line > lines {
        // "cannot happen"
        with_cursor_mut(|cur| cur.line = lines);
        let _ = crate::cursor::reovim_coladvance(curwin, MAXCOL);
    } else {
        crate::cursor::check_cursor_col(curwin);
    }

    // Insert mode: If the cursor is now after the end of the line while it
    // previously wasn't, the line was broken.  Because of the rule above we
    // need to add a space when 'w' is in 'formatoptions' to keep a paragraph
    // formatted.
    if !wasatend && has(b'w') {
        let len = crate::cursor::reovim_get_cursor_line_len();
        let line_num = cursor_pos().line;
        if cursor_pos().col == len {
            let newline = append_trailing_space_line(curbuf, line_num);
            // SAFETY: Transfers ownership of `xmalloc`-allocated NUL-terminated `newline` to `ml_replace`.
            unsafe {
                let _ = retired::ml_replace(line_num, newline.into_xmalloc_cstr(), false);
            }
            // remove the space later
            DID_ADD_SPACE.with(|c| c.set(true));
        } else {
            // may remove added space
            check_auto_format(false);
        }
    }

    crate::cursor::check_cursor(curwin);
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
    if !DID_ADD_SPACE.with(core::cell::Cell::get) {
        return;
    }

    let cc = crate::cursor::reovim_gchar_cursor();
    if !whitechar(cc) {
        // Somehow the space was removed already.
        DID_ADD_SPACE.with(|c| c.set(false));
    } else {
        let mut c = i32::from(b' ');
        if !end_insert {
            crate::cursor::reovim_inc_cursor();
            c = crate::cursor::reovim_gchar_cursor();
            crate::cursor::reovim_dec_cursor();
        }
        if c != 0 {
            // The space is no longer at the end of the line, delete it.
            // SAFETY: Single-threaded editor runtime; current buffer and cursor are live.
            unsafe {
                let _ = retired::del_char(false);
            }
            DID_ADD_SPACE.with(|c| c.set(false));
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
    let b = curbuf_live();
    let w = curwin_live();
    let mut textwidth = b.read(reovim_state::typed_refs::buf::TEXTWIDTH) as i32;
    let wm = b.read(reovim_state::typed_refs::buf::WRAPMARGIN);
    if textwidth == 0 && wm != 0 {
        // The width is the window width minus 'wrapmargin' minus all the
        // things that add to the margin.
        textwidth = w
            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            .wrapping_sub(wm as i32);
        if b.as_ptr() == crate::value::window::host::cmdwin_buffer_ptr() {
            textwidth -= 1;
        }
        // SAFETY: `w` is a live `LiveWindow` reference.
        textwidth -= unsafe { crate::value::window::reovim_win_fdccol_count(w.as_ptr()) };
        textwidth -= w.read(reovim_state::typed_refs::win::SIGN_WIDTH);

        if w.read(reovim_state::typed_refs::win::NUMBER) != 0
            || w.read(reovim_state::typed_refs::win::RELATIVENUMBER) != 0
        {
            textwidth -= 8;
        }
    }
    textwidth = textwidth.max(0);
    if ff && textwidth == 0 {
        textwidth = (w.read(reovim_state::typed_refs::win::VIEW_WIDTH) - 1).min(79);
    }
    textwidth
}
export!(safe reovim_comp_textwidth,comp_textwidth,(ff:bool) -> i32);

/// Adjust Visual selection redraw line markers across all windows after formatting changes line count.
fn adjust_visual_windows_after_format(line_delta: i32) {
    let mut wp_opt = crate::value::window::host::firstwin_live_mut();
    while let Some(mut wp) = wp_opt {
        let old_cursor = wp.read(win::OLD_CURSOR_LNUM);
        let old_visual = wp.read(win::OLD_VISUAL_LNUM);
        if old_cursor != 0 {
            // When lines have been inserted or deleted, adjust the end of
            // the Visual area to be redrawn.
            if old_cursor > old_visual {
                wp.write(win::OLD_CURSOR_LNUM, old_cursor + line_delta);
            } else {
                wp.write(win::OLD_VISUAL_LNUM, old_visual + line_delta);
            }
        }
        wp_opt = wp.into_linked_mut(win::NEXT);
    }
}

/// Implementation of the format operator 'gq'.
fn op_format(oap: &mut crate::input::buffer::OperatorArguments, keep_cursor: bool) {
    let mut old_line_count = curbuf_live().line_count();

    // Place the cursor where the "gq" or "gw" command was given, so that "u"
    // can put it back there.
    set_cursor_pos(oap.cursor_start);

    // SAFETY: Single-threaded editor runtime; `curbuf`, `cmdmod`, `saved_cursor`, and redraw queue are live.
    unsafe {
        if retired::u_save(oap.start.line - 1, oap.end.line + 1) == FAIL {
            return;
        }
        set_cursor_pos(oap.start);

        if oap.visual {
            // When there is no change: need to remove the Visual selection
            retired::redraw_curbuf_later(retired::UPD_INVERTED);
        }

        if (*retired::cmdmod()) & CMOD_LOCKMARKS == 0 {
            // Set '[ mark at the start of the formatted area
            curbuf_live_mut().write(buf::OP_START, oap.start);
        }

        // For "gw" remember the cursor position and put it back below (adjusted
        // for joined and split lines).
        if keep_cursor {
            (*retired::saved_cursor()) = oap.cursor_start;
        }
    }

    format_lines(oap.line_count, keep_cursor);

    // Leave the cursor at the first non-blank of the last formatted line.
    // If the cursor was moved one line back (e.g. with "Q}") go to the next
    // line, so "." will do the next lines.
    if oap.end_adjusted && cursor_pos().line < curbuf_live().line_count() {
        with_cursor_mut(|cur| cur.line += 1);
    }
    crate::input::edit::motion::reovim_beginline(retired::BL_WHITE_FIX);
    old_line_count = curbuf_live().line_count() - old_line_count;
    // SAFETY: Single-threaded editor runtime; message subsystem and buffer state are live.
    unsafe { crate::message::reovim_msgmore(old_line_count) };

    // SAFETY: Single-threaded editor runtime; `cmdmod` and `saved_cursor` are live.
    unsafe {
        if (*retired::cmdmod()) & CMOD_LOCKMARKS == 0 {
            // put '] mark on the end of the formatted area
            curbuf_live_mut().write(buf::OP_END, cursor_pos());
        }

        if keep_cursor {
            set_cursor_pos(*retired::saved_cursor());
            (*retired::saved_cursor()).line = 0;

            // formatting may have made the cursor position invalid
            crate::cursor::check_cursor(crate::cursor::curwin());
        }
    }

    if oap.visual {
        adjust_visual_windows_after_format(old_line_count);
    }
}
export!(reovim_op_format,(oap:*mut c_void,keep_cursor:bool) -> () => op_format(&mut *oap.cast(),keep_cursor));

/// Implementation of the format operator 'gq' for when using 'formatexpr'.
fn op_formatexpr(oap: &mut crate::input::buffer::OperatorArguments) {
    if oap.visual {
        // When there is no change: need to remove the Visual selection
        // SAFETY: Single-threaded editor runtime; screen redraw queue is live.
        unsafe {
            retired::redraw_curbuf_later(retired::UPD_INVERTED);
        }
    }

    if fex_format(oap.start.line, core::ffi::c_long::from(oap.line_count), 0) != 0 {
        // As documented: when 'formatexpr' returns non-zero fall back to
        // internal formatting.
        op_format(oap, false);
    }
}
export!(reovim_op_formatexpr,(oap:*mut c_void) -> () => op_formatexpr(&mut *oap.cast()));

/// Evaluate 'formatexpr' for "count" lines from "lnum"; "c" is the character
/// to be inserted (can be NUL).
fn fex_format(lnum: i32, count: core::ffi::c_long, c: i32) -> i32 {
    // Make a copy, the option could be changed while calling it.
    let mut fex = curbuf_live().read_cstr_bytes(buf::FORMATEXPR).to_vec();
    fex.push(0);

    // SAFETY: Single-threaded editor runtime; `curwin`, `curbuf`, `current_sctx`,
    // `sandbox`, and `v:` eval variables are live for the duration of `'formatexpr'`.
    unsafe {
        let use_sandbox = retired::was_set_insecurely(
            *retired::curwin(),
            retired::OPT_FORMATEXPR,
            retired::OPT_LOCAL,
        ) != 0;
        let mut save_sctx = [0u8; 64];
        ptr::copy_nonoverlapping(
            &raw mut (*retired::current_sctx()),
            save_sctx.as_mut_ptr(),
            retired::SCTX_SIZE,
        );

        // Set v:lnum to the first line number and v:count to the number of lines.
        // Set v:char to the character to be inserted (can be NUL).
        retired::set_vim_var_nr(retired::VV_LNUM, i64::from(lnum));
        retired::set_vim_var_nr(retired::VV_COUNT, count);
        retired::set_vim_var_char(c);

        ptr::copy_nonoverlapping(
            curbuf_live().field_ptr(BUF_SCRIPT_CTX_FORMATEXPR),
            &raw mut (*retired::current_sctx()),
            retired::SCTX_SIZE,
        );

        // Evaluate the function.
        if use_sandbox {
            reovim_base::editor_globals::adjust_sandbox(1);
        }
        let r = retired::eval_to_number(fex.as_ptr().cast_mut().cast(), true) as i32;
        if use_sandbox {
            reovim_base::editor_globals::adjust_sandbox(-1);
        }

        retired::set_vim_var_string(retired::VV_CHAR, core::ptr::null(), -1);
        ptr::copy_nonoverlapping(
            save_sctx.as_ptr(),
            &raw mut (*retired::current_sctx()),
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
    let mut is_not_par: bool; // current line not part of parag.
    let mut next_is_not_par: bool; // next line not part of paragraph
    let mut is_end_par: bool; // at end of paragraph
    let mut prev_is_end_par = false; // prev. line not part of parag.
    let mut next_is_start_par = false;
    let mut leader_len: i32; // leader len of current line
    let mut next_leader_len: i32; // leader len of next line
    let mut leader_flags: Option<Vec<u8>>; // flags for leader of current line
    let mut next_leader_flags: Option<Vec<u8>>; // flags for leader of next line
    let mut advance = true;
    let mut second_indent: i32 = -1; // indent for second line (comment aware)
    let mut first_par_line = true;
    let mut need_set_indent = true; // set indent of next paragraph
    let first_line = cursor_pos().line;
    let mut force_format = false;

    // length of a line to force formatting: 3 * 'tw'
    let max_len = comp_textwidth(true).wrapping_mul(3);

    // check for 'q', '2', 'n' and 'w' in 'formatoptions'
    let do_comments = has(b'q'); // format comments
    let mut do_comments_list = false; // format comments with 'n' or '2'
    let do_second_indent = has(b'2');
    let do_number_indent = has(b'n');
    let do_trail_white = has(b'w');

    // Get info about the previous and current line.
    let cur_line = cursor_pos().line;
    if cur_line > 1 {
        let prev_info = fmt_check_par(cur_line - 1, do_comments);
        is_not_par = prev_info.is_non_par;
        leader_len = prev_info.leader_len;
        leader_flags = prev_info.leader_flags;
    } else {
        is_not_par = true;
        leader_len = 0;
        leader_flags = None;
    }
    let cur_info = fmt_check_par(cur_line, do_comments);
    next_is_not_par = cur_info.is_non_par;
    next_leader_len = cur_info.leader_len;
    next_leader_flags = cur_info.leader_flags;
    is_end_par = is_not_par || next_is_not_par;
    if !is_end_par && do_trail_white {
        is_end_par = !ends_in_white(cur_line - 1);
    }

    with_cursor_mut(|cur| cur.line -= 1);
    let mut count = i64::from(line_count);

    // SAFETY: Single-threaded editor runtime; `State`, `got_int`, `p_smd`, undo, and buffer state are live.
    unsafe {
        let old_state = *retired::State();
        while count != 0 && !(reovim_base::editor_globals::got_int()) {
            let lines = || curbuf_live().line_count();
            // Advance to next paragraph.
            if advance {
                with_cursor_mut(|cur| cur.line += 1);
                prev_is_end_par = is_end_par;
                is_not_par = next_is_not_par;
                leader_len = next_leader_len;
                leader_flags = next_leader_flags.take();
            }

            // The last line to be formatted.
            let line_now = cursor_pos().line;
            if count == 1 || line_now == lines() {
                next_is_not_par = true;
                next_leader_len = 0;
                next_leader_flags = None;
            } else {
                let next_info = fmt_check_par(line_now + 1, do_comments);
                next_is_not_par = next_info.is_non_par;
                next_leader_len = next_info.leader_len;
                next_leader_flags = next_info.leader_flags;
                if do_number_indent {
                    next_is_start_par =
                        crate::value::indent::reovim_get_number_indent(line_now + 1) > 0;
                }
            }
            advance = true;
            is_end_par = is_not_par || next_is_not_par || next_is_start_par;
            if !is_end_par && do_trail_white {
                is_end_par = !ends_in_white(line_now);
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
                    && line_now < lines()
                {
                    if do_second_indent
                        && crate::cursor::buf_line_len(crate::cursor::curbuf(), line_now + 1) != 0
                    {
                        if leader_len == 0 && next_leader_len == 0 {
                            // no comment found
                            second_indent =
                                crate::value::indent_options::get_indent_lnum(line_now + 1);
                        } else {
                            second_indent = next_leader_len;
                            do_comments_list = true;
                        }
                    } else if do_number_indent {
                        // get_number_indent() is "comment aware"
                        second_indent = crate::value::indent::reovim_get_number_indent(line_now);
                        if !(leader_len == 0 && next_leader_len == 0) {
                            do_comments_list = true;
                        }
                    }
                }

                // When the comment leader changes, it's the end of the paragraph.
                if line_now >= lines()
                    || !same_leader(
                        line_now,
                        leader_len,
                        leader_flags.as_deref(),
                        next_leader_len,
                        next_leader_flags.as_deref(),
                    )
                {
                    // Special case: If the next line starts with a line comment
                    // and this line has a line comment after some text, the
                    // paragraph doesn't really end.
                    if next_leader_flags
                        .as_deref()
                        .is_none_or(|flags| !flags.starts_with(b"://"))
                        || retired::check_linecomment(crate::cursor::reovim_get_cursor_line_ptr())
                            == MAXCOL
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
                        let indent = if line_now == first_line {
                            crate::value::indent_options::get_indent()
                        } else if curbuf_live().read(buf::LISP) != 0 {
                            retired::get_lisp_indent()
                        } else if crate::value::cindent::reovim_cindent_on() {
                            if !curbuf_live().read_cstr_bytes(buf::INDENTEXPR).is_empty() {
                                crate::value::indent::reovim_get_expr_indent()
                            } else {
                                crate::value::cindent::reovim_get_c_indent()
                            }
                        } else {
                            crate::value::indent_options::get_indent()
                        };
                        let _ =
                            crate::value::indent::reovim_set_indent(indent, retired::SIN_CHANGED);
                    }

                    // put cursor on last non-space
                    (*retired::State()) = MODE_NORMAL; // don't go past end-of-line
                    let _ = crate::cursor::reovim_coladvance(crate::cursor::curwin(), MAXCOL);
                    while cursor_pos().col != 0 && space(crate::cursor::reovim_gchar_cursor()) {
                        crate::cursor::reovim_dec_cursor();
                    }

                    // do the formatting, without 'showmode'
                    (*retired::State()) = MODE_INSERT; // for open_line()
                    let smd_save = *retired::p_smd();
                    (*retired::p_smd()) = 0;

                    crate::input::edit::text::reovim_insertchar(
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
                    with_cursor_mut(|cur| {
                        cur.line += 1;
                        cur.col = 0;
                    });
                    if line_count < 0 && retired::u_save_cursor() == FAIL {
                        break;
                    }
                    if next_leader_len > 0 {
                        let _ = retired::del_bytes(next_leader_len, false, false);
                        crate::value::marks::reovim_mark_col_adjust(
                            cursor_pos().line,
                            0,
                            0,
                            -next_leader_len,
                            0,
                        );
                    } else if second_indent > 0 {
                        // the "leader" for FO_Q_SECOND
                        let indent = retired::getwhitecols_curline() as i32;

                        if indent > 0 {
                            let _ = retired::del_bytes(indent, false, false);
                            crate::value::marks::reovim_mark_col_adjust(
                                cursor_pos().line,
                                0,
                                0,
                                -indent,
                                0,
                            );
                        }
                    }
                    with_cursor_mut(|cur| cur.line -= 1);
                    if crate::value::operators::reovim_do_join(2, true, false, false, false) == FAIL
                    {
                        crate::input::reader::reovim_beep_flush();
                        break;
                    }
                    first_par_line = false;
                    // If the line is getting long, format it next time
                    force_format = crate::cursor::reovim_get_cursor_line_len() > max_len;
                }
            }
            crate::input::os::reovim_line_breakcheck();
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
        decide_leader_join_by_flags, format_option_in_bytes, has_comment_flag,
    };

    #[test]
    fn format_option_in_bytes_matches_ascii_and_multibyte() {
        assert!(format_option_in_bytes(b"tcqj", i32::from(b'q')));
        assert!(!format_option_in_bytes(b"tcqj", i32::from(b'w')));
        assert!(!format_option_in_bytes(b"tcqj", 0));
        assert!(!format_option_in_bytes(b"tcqj", -1));
        assert!(format_option_in_bytes("aあb".as_bytes(), 'あ' as i32));
        assert!(!format_option_in_bytes("aあb".as_bytes(), 'い' as i32));
    }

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
