//! Text formatting: gq/gw, auto-wrap while typing and 'formatexpr'.
use crate::value::mbyte::Position;
use core::ffi::c_void;
use core::ptr;

#[repr(C)]
pub struct TextFormatHost {
    pub current_buf: *mut *mut c_void,
    pub current_win: *mut *mut c_void,
    pub first_win: *mut *mut c_void,
    pub cmdwin_buf: *mut *mut c_void,
    pub paste: *const i32,
    pub state: *mut i32,
    pub got_int: *const bool,
    pub insstart: *const Position,
    pub replace_offset: *mut i32,
    pub old_indent: *mut i32,
    pub did_ai: *mut bool,
    pub did_si: *mut bool,
    pub can_si: *mut bool,
    pub can_si_back: *mut bool,
    pub saved_cursor: *mut Position,
    pub cmod_flags: *const i32,
    pub showmode: *mut i32,
    pub did_add_space: *mut bool,
    pub sandbox: *mut i32,
    pub current_sctx: *mut u8,
    pub sctx_size: usize,
    pub win_cursor: usize,
    pub win_lbr: usize,
    pub win_view_width: usize,
    pub win_scwidth: usize,
    pub win_nu: usize,
    pub win_rnu: usize,
    pub win_old_cursor_lnum: usize,
    pub win_old_visual_lnum: usize,
    pub win_next: usize,
    pub buf_fo: usize,
    pub buf_ai: usize,
    pub buf_cin: usize,
    pub buf_tw: usize,
    pub buf_wm: usize,
    pub buf_lines: usize,
    pub buf_op_start: usize,
    pub buf_op_end: usize,
    pub buf_lisp: usize,
    pub buf_inde: usize,
    pub buf_fex: usize,
    pub buf_fex_ctx: usize,
    pub op_cursor_start: usize,
    pub op_start: usize,
    pub op_end: usize,
    pub op_visual: usize,
    pub op_line_count: usize,
    pub op_end_adjusted: usize,
    pub gchar: unsafe extern "C-unwind" fn() -> i32,
    pub pchar: unsafe extern "C-unwind" fn(i8),
    pub nolist_virtcol: unsafe extern "C-unwind" fn() -> i32,
    pub char2cells: unsafe extern "C-unwind" fn(i32) -> i32,
    pub cursor_line: unsafe extern "C-unwind" fn() -> *mut u8,
    pub cursor_pos: unsafe extern "C-unwind" fn() -> *mut u8,
    pub cursor_pos_len: unsafe extern "C-unwind" fn() -> i32,
    pub cursor_line_len: unsafe extern "C-unwind" fn() -> i32,
    pub leader: unsafe extern "C-unwind" fn(*mut u8, *mut *mut u8, bool, bool) -> i32,
    pub linecomment: unsafe extern "C-unwind" fn(*const u8) -> i32,
    pub coladvance: unsafe extern "C-unwind" fn(i32),
    pub dec: unsafe extern "C-unwind" fn(),
    pub inc: unsafe extern "C-unwind" fn(),
    pub next_composing: unsafe extern "C-unwind" fn() -> bool,
    pub break_before: unsafe extern "C-unwind" fn(i32) -> bool,
    pub allow_break: unsafe extern "C-unwind" fn(i32, i32) -> bool,
    pub undisplay_dollar: unsafe extern "C-unwind" fn(),
    pub strnsave: unsafe extern "C-unwind" fn(*const u8, usize) -> *mut u8,
    pub free: unsafe extern "C-unwind" fn(*mut c_void),
    pub backspace_until: unsafe extern "C-unwind" fn(i32),
    pub open_line: unsafe extern "C-unwind" fn(i32, i32, *mut bool),
    pub number_indent: unsafe extern "C-unwind" fn(i32) -> i32,
    pub change_indent: unsafe extern "C-unwind" fn(i32),
    pub ins_space: unsafe extern "C-unwind" fn(),
    pub set_indent: unsafe extern "C-unwind" fn(i32),
    pub ins_bytes: unsafe extern "C-unwind" fn(*mut u8),
    pub set_can_cindent: unsafe extern "C-unwind" fn(bool),
    pub line_breakcheck: unsafe extern "C-unwind" fn(),
    pub redraw_valid: unsafe extern "C-unwind" fn(),
    pub redraw_inverted: unsafe extern "C-unwind" fn(),
    pub line: unsafe extern "C-unwind" fn(i32) -> *mut u8,
    pub line_len: unsafe extern "C-unwind" fn(i32) -> i32,
    pub start_ps: unsafe extern "C-unwind" fn(i32) -> bool,
    pub save_cursor: unsafe extern "C-unwind" fn() -> i32,
    pub save: unsafe extern "C-unwind" fn(i32, i32) -> i32,
    pub insertchar: unsafe extern "C-unwind" fn(i32, i32),
    pub check_cursor_col: unsafe extern "C-unwind" fn(),
    pub check_cursor: unsafe extern "C-unwind" fn(),
    pub replace_line: unsafe extern "C-unwind" fn(i32, *mut u8),
    pub del_char: unsafe extern "C-unwind" fn(),
    pub fdccol: unsafe extern "C-unwind" fn() -> i32,
    pub beginline: unsafe extern "C-unwind" fn(),
    pub msgmore: unsafe extern "C-unwind" fn(i32),
    pub insecure: unsafe extern "C-unwind" fn() -> bool,
    pub fex_vars: unsafe extern "C-unwind" fn(i32, core::ffi::c_long, i32),
    pub strdup: unsafe extern "C-unwind" fn(*const u8) -> *mut u8,
    pub eval_number: unsafe extern "C-unwind" fn(*mut u8) -> i64,
    pub clear_char: unsafe extern "C-unwind" fn(),
    pub lisp_indent: unsafe extern "C-unwind" fn() -> i32,
    pub cindent_on: unsafe extern "C-unwind" fn() -> bool,
    pub expr_indent: unsafe extern "C-unwind" fn() -> i32,
    pub c_indent: unsafe extern "C-unwind" fn() -> i32,
    pub indent: unsafe extern "C-unwind" fn() -> i32,
    pub indent_lnum: unsafe extern "C-unwind" fn(i32) -> i32,
    pub cursor_shape: unsafe extern "C-unwind" fn(),
    pub del_bytes: unsafe extern "C-unwind" fn(i32),
    pub col_adjust: unsafe extern "C-unwind" fn(i32, i32),
    pub whitecols: unsafe extern "C-unwind" fn() -> i32,
    pub join: unsafe extern "C-unwind" fn() -> i32,
    pub beep: unsafe extern "C-unwind" fn(),
    pub strchr: unsafe extern "C-unwind" fn(*const u8, i32) -> *mut u8,
}
const _: () = assert!(core::mem::size_of::<TextFormatHost>() == 109 * 8);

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
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty,)*host:*const TextFormatHost) -> $ret {
            unsafe { $kernel(&*host,$($arg),*) }
        }
    };
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { ptr::read(field(p, offset)) }
}
/// The current window's cursor; re-read after every callback that may switch windows.
unsafe fn cursor(h: &TextFormatHost) -> *mut Position {
    unsafe { field(*h.current_win, h.win_cursor) }
}
fn white(c: i32) -> bool {
    c == 32 || c == 9
}
fn space(c: i32) -> bool {
    (9..=13).contains(&c) || c == 32
}
/// A blank that is not followed by a composing character.
unsafe fn whitechar(h: &TextFormatHost, c: i32) -> bool {
    unsafe { white(c) && !(h.next_composing)() }
}

/// Return true if format option 'x' is in effect.
/// Take care of no formatting when 'paste' is set.
unsafe fn has_format_option(h: &TextFormatHost, x: i32) -> bool {
    unsafe {
        if *h.paste != 0 {
            return false;
        }
        !(h.strchr)(load(*h.current_buf, h.buf_fo), x).is_null()
    }
}
export!(reovim_has_format_option,has_format_option,(x:i32) -> bool);
unsafe fn has(h: &TextFormatHost, x: u8) -> bool {
    unsafe { has_format_option(h, i32::from(x)) }
}

/// Format text at the current insert position.
///
/// If the INSCHAR_COM_LIST flag is present, then the value of second_indent
/// will be the comment leader length sent to open_line().
unsafe fn internal_format(
    h: &TextFormatHost,
    textwidth: i32,
    mut second_indent: i32,
    flags: i32,
    format_only: bool,
    c: i32,
) {
    unsafe {
        let mut cc: i32;
        let mut save_char: i32 = 0;
        let mut haveto_redraw = false;
        let fo_ins_blank = has(h, b'b');
        let fo_multibyte = has(h, b'm');
        let fo_rigor_tw = has(h, b']');
        let fo_white_par = has(h, b'w');
        let mut first_line = true;
        let mut leader_len: i32;
        let mut no_leader = false;
        let mut do_comments = flags & INSCHAR_DO_COM != 0;
        let has_lbr = load::<i32>(*h.current_win, h.win_lbr);

        // make sure win_charsize() counts correctly
        *field::<i32>(*h.current_win, h.win_lbr) = 0;

        // When 'ai' is off we don't want a space under the cursor to be
        // deleted.  Replace it with an 'x' temporarily.
        if load::<i32>(*h.current_buf, h.buf_ai) == 0 && *h.state & VREPLACE_FLAG == 0 {
            cc = (h.gchar)();
            if white(cc) {
                save_char = cc;
                (h.pchar)(b'x' as i8);
            }
        }

        // Repeat breaking lines, until the current line is not too long.
        while !*h.got_int {
            let mut startcol: i32; // Cursor column at entry
            let mut foundcol: i32; // column for start of spaces
            let mut end_foundcol: i32 = 0; // column for start of word
            let mut orig_col: i32 = 0;
            let mut saved_text: *mut u8 = ptr::null_mut();
            let mut col: i32;
            let mut did_do_comment = false;

            let virtcol =
                (h.nolist_virtcol)() + (h.char2cells)(if c != 0 { c } else { (h.gchar)() });
            if virtcol <= textwidth {
                break;
            }

            if no_leader {
                do_comments = false;
            } else if flags & INSCHAR_FORMAT == 0 && has(h, b'c') {
                do_comments = true;
            }

            // Don't break until after the comment leader
            if do_comments {
                let line = (h.cursor_line)();
                leader_len = (h.leader)(line, ptr::null_mut(), false, true);
                if leader_len == 0 && load::<i32>(*h.current_buf, h.buf_cin) != 0 {
                    // Check for a line comment after code.
                    let comment_start = (h.linecomment)(line);
                    if comment_start != MAXCOL {
                        leader_len = (h.leader)(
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
            if flags & INSCHAR_FORMAT == 0 && leader_len == 0 && !has(h, b't') {
                break;
            }
            startcol = (*cursor(h)).col;
            if startcol == 0 {
                break;
            }

            // find column of textwidth border
            (h.coladvance)(textwidth);
            let wantcol = (*cursor(h)).col;

            (*cursor(h)).col = startcol;
            foundcol = 0;
            let mut skip_pos = 0;

            // Find position to break at.
            // Stop at first entered white when 'formatoptions' has 'v'
            loop {
                if !((!fo_ins_blank && !has(h, b'v'))
                    || flags & INSCHAR_FORMAT != 0
                    || (*cursor(h)).line != (*h.insstart).line
                    || (*cursor(h)).col >= (*h.insstart).col)
                {
                    break;
                }
                if (*cursor(h)).col == startcol && c != 0 {
                    cc = c;
                } else {
                    cc = (h.gchar)();
                }
                if whitechar(h, cc) {
                    // remember position of blank just before text
                    let end_col = (*cursor(h)).col;

                    // find start of sequence of blanks
                    let mut wcc = 0; // counter for whitespace chars
                    while (*cursor(h)).col > 0 && whitechar(h, cc) {
                        (h.dec)();
                        cc = (h.gchar)();

                        // Increment count of how many whitespace chars in this
                        // group; we only need to know if it's more than one.
                        if wcc < 2 {
                            wcc += 1;
                        }
                    }
                    if (*cursor(h)).col == 0 && whitechar(h, cc) {
                        break; // only spaces in front of text
                    }

                    // Don't break after a period when 'formatoptions' has 'p' and
                    // there are less than two spaces.
                    if has(h, b'p') && cc == i32::from(b'.') && wcc < 2 {
                        continue;
                    }

                    // Don't break until after the comment leader
                    if (*cursor(h)).col < leader_len {
                        break;
                    }

                    if has(h, b'1') {
                        // do not break after one-letter words
                        if (*cursor(h)).col == 0 {
                            break; // one-letter word at begin
                        }
                        // do not break "#a b" when 'tw' is 2
                        if (*cursor(h)).col <= leader_len {
                            break;
                        }
                        col = (*cursor(h)).col;
                        (h.dec)();
                        cc = (h.gchar)();

                        if whitechar(h, cc) {
                            continue; // one-letter, continue
                        }
                        (*cursor(h)).col = col;
                    }

                    (h.inc)();

                    end_foundcol = end_col + 1;
                    foundcol = (*cursor(h)).col;
                    if (*cursor(h)).col <= wantcol {
                        break;
                    }
                } else if (cc >= 0x100 || !(h.break_before)(cc)) && fo_multibyte {
                    let mut ncc: i32;
                    let mut allow_break: bool;

                    // Break after or before a multi-byte character.
                    if (*cursor(h)).col != startcol {
                        // Don't break until after the comment leader
                        if (*cursor(h)).col < leader_len {
                            break;
                        }
                        col = (*cursor(h)).col;
                        (h.inc)();
                        ncc = (h.gchar)();
                        allow_break = (h.allow_break)(cc, ncc);

                        // If we have already checked this position, skip!
                        if (*cursor(h)).col != skip_pos && allow_break {
                            foundcol = (*cursor(h)).col;
                            end_foundcol = foundcol;
                            if (*cursor(h)).col <= wantcol {
                                break;
                            }
                        }
                        (*cursor(h)).col = col;
                    }

                    if (*cursor(h)).col == 0 {
                        break;
                    }

                    ncc = cc;
                    col = (*cursor(h)).col;

                    (h.dec)();
                    cc = (h.gchar)();

                    if whitechar(h, cc) {
                        continue; // break with space
                    }
                    // Don't break until after the comment leader.
                    if (*cursor(h)).col < leader_len {
                        break;
                    }

                    (*cursor(h)).col = col;
                    skip_pos = (*cursor(h)).col;

                    allow_break = (h.allow_break)(cc, ncc);

                    // Must handle this to respect line break prohibition.
                    if allow_break {
                        foundcol = (*cursor(h)).col;
                        end_foundcol = foundcol;
                    }
                    if (*cursor(h)).col <= wantcol {
                        let ncc_allow_break = (h.break_before)(ncc);

                        if allow_break {
                            break;
                        }
                        if !ncc_allow_break && !fo_rigor_tw {
                            // Enable at most 1 punct hang outside of textwidth.
                            if (*cursor(h)).col == startcol {
                                // We are inserting a non-breakable char, postpone
                                // line break check to next insert.
                                foundcol = 0;
                                end_foundcol = 0;
                                break;
                            }

                            // Neither cc nor ncc is NUL if we are here, so
                            // it's safe to inc_cursor.
                            col = (*cursor(h)).col;

                            (h.inc)();
                            cc = ncc;
                            ncc = (h.gchar)();
                            // handle insert
                            ncc = if ncc != 0 { ncc } else { c };

                            allow_break = (h.allow_break)(cc, ncc);

                            if allow_break {
                                // Break only when we are not at end of line.
                                foundcol = if ncc == 0 { 0 } else { (*cursor(h)).col };
                                end_foundcol = foundcol;
                                break;
                            }
                            (*cursor(h)).col = col;
                        }
                    }
                }
                if (*cursor(h)).col == 0 {
                    break;
                }
                (h.dec)();
            }

            if foundcol == 0 {
                // no spaces, cannot break line
                (*cursor(h)).col = startcol;
                break;
            }

            // Going to break the line, remove any "$" now.
            (h.undisplay_dollar)();

            // Offset between cursor position and line break is used by replace
            // stack functions.  MODE_VREPLACE does not use this, and backspaces
            // over the text instead.
            if *h.state & VREPLACE_FLAG != 0 {
                orig_col = startcol; // Will start backspacing from here
            } else {
                *h.replace_offset = startcol - end_foundcol;
            }

            // adjust startcol for spaces that will be deleted and
            // characters that will remain on top line
            (*cursor(h)).col = foundcol;
            loop {
                cc = (h.gchar)();
                if !(whitechar(h, cc) && (!fo_white_par || (*cursor(h)).col < startcol)) {
                    break;
                }
                (h.inc)();
            }
            startcol -= (*cursor(h)).col;
            startcol = startcol.max(0);

            if *h.state & VREPLACE_FLAG != 0 {
                // In MODE_VREPLACE state, we will backspace over the text to be
                // wrapped, so save a copy now to put on the next line.
                saved_text = (h.strnsave)((h.cursor_pos)(), (h.cursor_pos_len)() as usize);
                (*cursor(h)).col = orig_col;
                *saved_text.add(startcol as usize) = 0;

                // Backspace over characters that will move to the next line
                if !fo_white_par {
                    (h.backspace_until)(foundcol);
                }
            } else {
                // put cursor after pos. to break line
                if !fo_white_par {
                    (*cursor(h)).col = foundcol;
                }
            }

            // Split the line just before the margin.
            // Only insert/delete lines, but don't really redraw the window.
            (h.open_line)(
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
                    *h.old_indent
                },
                &raw mut did_do_comment,
            );
            if flags & INSCHAR_COM_LIST == 0 {
                *h.old_indent = 0;
            }

            // If a comment leader was inserted, may also do this on a following
            // line.
            if did_do_comment {
                no_leader = false;
            }

            *h.replace_offset = 0;
            if first_line {
                if flags & INSCHAR_COM_LIST == 0 {
                    // This section is for auto-wrap of numeric lists.  When not
                    // in insert mode (i.e. format_lines()), the INSCHAR_COM_LIST
                    // flag will be set and open_line() will handle it (as seen
                    // above).  The code here (and in get_number_indent()) will
                    // recognize comments if needed...
                    if second_indent < 0 && has(h, b'n') {
                        second_indent = (h.number_indent)((*cursor(h)).line - 1);
                    }
                    if second_indent >= 0 {
                        if *h.state & VREPLACE_FLAG != 0 {
                            (h.change_indent)(second_indent);
                        } else if leader_len > 0 && second_indent - leader_len > 0 {
                            let padding = second_indent - leader_len;

                            // We started at the first_line of a numbered list
                            // that has a comment.  the open_line() function has
                            // inserted the proper comment leader and positioned
                            // the cursor at the end of the split line.  Now we
                            // add the additional whitespace needed after the
                            // comment leader for the numbered list.
                            for _ in 0..padding {
                                (h.ins_space)();
                            }
                        } else {
                            (h.set_indent)(second_indent);
                        }
                    }
                }
                first_line = false;
            }

            if *h.state & VREPLACE_FLAG != 0 {
                // In MODE_VREPLACE state we have backspaced over the text to be
                // moved, now we re-insert it into the new line.
                (h.ins_bytes)(saved_text);
                (h.free)(saved_text.cast());
            } else {
                // Check if cursor is not past the NUL off the line, cindent
                // may have added or removed indent.
                (*cursor(h)).col += startcol;
                let len = (h.cursor_line_len)();
                (*cursor(h)).col = (*cursor(h)).col.min(len);
            }

            haveto_redraw = true;
            (h.set_can_cindent)(true);
            // moved the cursor, don't autoindent or cindent now
            *h.did_ai = false;
            *h.did_si = false;
            *h.can_si = false;
            *h.can_si_back = false;
            (h.line_breakcheck)();
        }

        if save_char != 0 {
            // put back space after cursor
            (h.pchar)(save_char as i8);
        }

        *field::<i32>(*h.current_win, h.win_lbr) = has_lbr;

        if !format_only && haveto_redraw {
            (h.redraw_valid)();
        }
    }
}
export!(reovim_internal_format,internal_format,(textwidth:i32,second_indent:i32,flags:i32,format_only:bool,c:i32) -> ());

/// Blank lines, and lines containing only the comment leader, are left
/// untouched by the formatting.  The function returns true in this
/// case.  It also returns true when a line starts with the end of a comment
/// ('e' in comment flags), so that this line is skipped, and not joined to the
/// previous line.  A new paragraph starts after a blank line, or when the
/// comment leader changes.
unsafe fn fmt_check_par(
    h: &TextFormatHost,
    lnum: i32,
    leader_len: *mut i32,
    leader_flags: *mut *mut u8,
    do_comments: bool,
) -> i32 {
    unsafe {
        let mut flags: *mut u8 = ptr::null_mut();
        let line = (h.line)(lnum);
        if do_comments {
            *leader_len = (h.leader)(line, leader_flags, false, true);
        } else {
            *leader_len = 0;
        }

        if *leader_len > 0 {
            // Search for 'e' flag in comment leader flags.
            flags = *leader_flags;
            while *flags != 0 && *flags != b':' && *flags != COM_END {
                flags = flags.add(1);
            }
        }

        let mut text = line.add(*leader_len as usize);
        while white(i32::from(*text)) {
            text = text.add(1);
        }
        i32::from(*text == 0 || (*leader_len > 0 && *flags == COM_END) || (h.start_ps)(lnum))
    }
}
export!(reovim_fmt_check_par,fmt_check_par,(lnum:i32,leader_len:*mut i32,leader_flags:*mut *mut u8,do_comments:bool) -> i32);

/// Whether line "lnum" ends in a white character.
unsafe fn ends_in_white(h: &TextFormatHost, lnum: i32) -> bool {
    unsafe {
        let s = (h.line)(lnum);
        if *s == 0 {
            return false;
        }
        let l = (h.line_len)(lnum) - 1;
        white(i32::from(*s.offset(l as isize)))
    }
}
export!(reovim_ends_in_white,ends_in_white,(lnum:i32) -> bool);

/// Whether the two comment leaders given are the same.  White-space is
/// ignored in the first line.  The whole of 'leader1' must match
/// 'leader2_len' characters from 'leader2'.
unsafe fn same_leader(
    h: &TextFormatHost,
    lnum: i32,
    leader1_len: i32,
    leader1_flags: *mut u8,
    leader2_len: i32,
    leader2_flags: *mut u8,
) -> bool {
    unsafe {
        if leader1_len == 0 {
            return leader2_len == 0;
        }

        // If first leader has 'f' flag, the lines can be joined only if the
        // second line does not have a leader.
        // If first leader has 'e' flag, the lines can never be joined.
        // If first leader has 's' flag, the lines can only be joined if there is
        // some text after it and the second line has the 'm' flag.
        if !leader1_flags.is_null() {
            let mut p = leader1_flags;
            while *p != 0 && *p != b':' {
                if *p == COM_FIRST {
                    return leader2_len == 0;
                }
                if *p == COM_END {
                    return false;
                }
                if *p == COM_START {
                    let line_len = (h.line_len)(lnum);
                    if line_len <= leader1_len {
                        return false;
                    }
                    if leader2_flags.is_null() || leader2_len == 0 {
                        return false;
                    }
                    p = leader2_flags;
                    while *p != 0 && *p != b':' {
                        if *p == COM_MIDDLE {
                            return true;
                        }
                        p = p.add(1);
                    }
                    return false;
                }
                p = p.add(1);
            }
        }

        // Get current line and next line, compare the leaders.
        // The first line has to be saved, only one line can be locked at a time.
        let line1 = (h.strnsave)((h.line)(lnum), (h.line_len)(lnum) as usize);
        let mut idx1: usize = 0;
        while white(i32::from(*line1.add(idx1))) {
            idx1 += 1;
        }
        let line2 = (h.line)(lnum + 1);
        let mut idx2: i32 = 0;
        while idx2 < leader2_len {
            if !white(i32::from(*line2.add(idx2 as usize))) {
                let left = *line1.add(idx1);
                idx1 += 1;
                if left != *line2.add(idx2 as usize) {
                    break;
                }
            } else {
                while white(i32::from(*line1.add(idx1))) {
                    idx1 += 1;
                }
            }
            idx2 += 1;
        }
        (h.free)(line1.cast());

        idx2 == leader2_len && idx1 as i64 == i64::from(leader1_len)
    }
}
export!(reovim_same_leader,same_leader,(lnum:i32,leader1_len:i32,leader1_flags:*mut u8,leader2_len:i32,leader2_flags:*mut u8) -> bool);

/// Used for auto-formatting: true when a paragraph starts in line "lnum",
/// false when the previous line is in the same paragraph.
unsafe fn paragraph_start(h: &TextFormatHost, lnum: i32) -> bool {
    unsafe {
        let mut leader_len = 0; // leader len of current line
        let mut leader_flags: *mut u8 = ptr::null_mut(); // flags for leader of current line
        let mut next_leader_len = 0; // leader len of next line
        let mut next_leader_flags: *mut u8 = ptr::null_mut(); // flags for leader of next line

        if lnum <= 1 {
            return true; // start of the file
        }
        let p = (h.line)(lnum - 1);
        if *p == 0 {
            return true; // after empty line
        }
        let do_comments = has(h, b'q'); // format comments
        if fmt_check_par(
            h,
            lnum - 1,
            &raw mut leader_len,
            &raw mut leader_flags,
            do_comments,
        ) != 0
        {
            return true; // after non-paragraph line
        }

        if fmt_check_par(
            h,
            lnum,
            &raw mut next_leader_len,
            &raw mut next_leader_flags,
            do_comments,
        ) != 0
        {
            return true; // "lnum" is not a paragraph line
        }

        if has(h, b'w') && !ends_in_white(h, lnum - 1) {
            return true; // missing trailing space in previous line.
        }
        if has(h, b'n') && (h.number_indent)(lnum) > 0 {
            return true; // numbered item starts in "lnum".
        }
        if !same_leader(
            h,
            lnum - 1,
            leader_len,
            leader_flags,
            next_leader_len,
            next_leader_flags,
        ) {
            return true; // change of comment leader.
        }
        false
    }
}
export!(reovim_paragraph_start,paragraph_start,(lnum:i32) -> bool);

/// Called after inserting or deleting text: When 'formatoptions' includes the
/// 'a' flag format from the current line until the end of the paragraph.
/// Keep the cursor at the same position relative to the text.
/// The caller must have saved the cursor line for undo, following ones will be
/// saved here.
unsafe fn auto_format(h: &TextFormatHost, trailblank: bool, prev_line: bool) {
    unsafe {
        if !has(h, b'a') {
            return;
        }

        let pos = *cursor(h);
        let old = (h.cursor_line)();

        // may remove added space
        check_auto_format(h, false);

        // Don't format in Insert mode when the cursor is on a trailing blank, the
        // user might insert normal text next.  Also skip formatting when "1" is
        // in 'formatoptions' and there is a single character before the cursor.
        // Otherwise the line would be broken and when typing another non-white
        // next they are not joined back together.
        let wasatend = pos.col == (h.cursor_line_len)();
        if *old != 0 && !trailblank && wasatend {
            (h.dec)();
            let mut cc = (h.gchar)();
            if !whitechar(h, cc) && (*cursor(h)).col > 0 && has(h, b'1') {
                (h.dec)();
            }
            cc = (h.gchar)();
            if whitechar(h, cc) {
                *cursor(h) = pos;
                return;
            }
            *cursor(h) = pos;
        }

        // Also skip formatting when the user just typed whitespace in the
        // middle of the line.  Reformatting would join all paragraph lines and
        // re-wrap, consuming the space at the line break point via
        // OPENLINE_DELSPACES.  By deferring, the next non-whitespace character
        // will be inserted adjacent to the space, keeping it protected from
        // being consumed at a line break.  auto_format() will then reformat
        // properly on the next keystroke.
        if *old != 0 && !trailblank && !wasatend && pos.col > 0 && *h.state & MODE_INSERT != 0 {
            let line = (h.cursor_line)();
            if whitechar(h, i32::from(*line.add(pos.col as usize - 1) as i8)) {
                *cursor(h) = pos;
                return;
            }
        }

        // With the 'c' flag in 'formatoptions' and 't' missing: only format
        // comments.
        if has(h, b'c') && !has(h, b't') && (h.leader)(old, ptr::null_mut(), false, true) == 0 {
            return;
        }

        // May start formatting in a previous line, so that after "x" a word is
        // moved to the previous line if it fits there now.  Only when this is not
        // the start of a paragraph.
        if prev_line && !paragraph_start(h, (*cursor(h)).line) {
            (*cursor(h)).line -= 1;
            if (h.save_cursor)() == FAIL {
                return;
            }
        }

        // Do the formatting and restore the cursor position.  "saved_cursor" will
        // be adjusted for the text formatting.
        *h.saved_cursor = pos;
        format_lines(h, -1, false);
        *cursor(h) = *h.saved_cursor;
        (*h.saved_cursor).line = 0;

        let lines = load::<i32>(*h.current_buf, h.buf_lines);
        if (*cursor(h)).line > lines {
            // "cannot happen"
            (*cursor(h)).line = lines;
            (h.coladvance)(MAXCOL);
        } else {
            (h.check_cursor_col)();
        }

        // Insert mode: If the cursor is now after the end of the line while it
        // previously wasn't, the line was broken.  Because of the rule above we
        // need to add a space when 'w' is in 'formatoptions' to keep a paragraph
        // formatted.
        if !wasatend && has(h, b'w') {
            let linep = (h.cursor_line)();
            let len = (h.cursor_line_len)();
            if (*cursor(h)).col == len {
                let plinep = (h.strnsave)(linep, len as usize + 2);
                *plinep.add(len as usize) = b' ';
                *plinep.add(len as usize + 1) = 0;
                (h.replace_line)((*cursor(h)).line, plinep);
                // remove the space later
                *h.did_add_space = true;
            } else {
                // may remove added space
                check_auto_format(h, false);
            }
        }

        (h.check_cursor)();
    }
}
export!(reovim_auto_format,auto_format,(trailblank:bool,prev_line:bool) -> ());

/// When an extra space was added to continue a paragraph for auto-formatting,
/// delete it now.  The space must be under the cursor, just after the insert
/// position.
unsafe fn check_auto_format(h: &TextFormatHost, end_insert: bool) {
    unsafe {
        if !*h.did_add_space {
            return;
        }

        let cc = (h.gchar)();
        if !whitechar(h, cc) {
            // Somehow the space was removed already.
            *h.did_add_space = false;
        } else {
            let mut c = i32::from(b' ');
            if !end_insert {
                (h.inc)();
                c = (h.gchar)();
                (h.dec)();
            }
            if c != 0 {
                // The space is no longer at the end of the line, delete it.
                (h.del_char)();
                *h.did_add_space = false;
            }
        }
    }
}
export!(reovim_check_auto_format,check_auto_format,(end_insert:bool) -> ());

/// Find out textwidth to be used for formatting:
///      if 'textwidth' option is set, use it
///      else if 'wrapmargin' option is set, use the window width minus 'wrapmargin'
///      if invalid value, use 0.
///      Set default to window width (maximum 79) for "gq" operator.
unsafe fn comp_textwidth(h: &TextFormatHost, ff: bool) -> i32 {
    unsafe {
        let b = *h.current_buf;
        let w = *h.current_win;
        let mut textwidth = load::<i64>(b, h.buf_tw) as i32;
        let wm = load::<i64>(b, h.buf_wm);
        if textwidth == 0 && wm != 0 {
            // The width is the window width minus 'wrapmargin' minus all the
            // things that add to the margin.
            textwidth = load::<i32>(w, h.win_view_width).wrapping_sub(wm as i32);
            if b == *h.cmdwin_buf {
                textwidth -= 1;
            }
            textwidth -= (h.fdccol)();
            textwidth -= load::<i32>(*h.current_win, h.win_scwidth);

            if load::<i32>(*h.current_win, h.win_nu) != 0
                || load::<i32>(*h.current_win, h.win_rnu) != 0
            {
                textwidth -= 8;
            }
        }
        textwidth = textwidth.max(0);
        if ff && textwidth == 0 {
            textwidth = (load::<i32>(*h.current_win, h.win_view_width) - 1).min(79);
        }
        textwidth
    }
}
export!(reovim_comp_textwidth,comp_textwidth,(ff:bool) -> i32);

/// Implementation of the format operator 'gq'.
unsafe fn op_format(h: &TextFormatHost, oap: *mut c_void, keep_cursor: bool) {
    unsafe {
        let mut old_line_count = load::<i32>(*h.current_buf, h.buf_lines);

        // Place the cursor where the "gq" or "gw" command was given, so that "u"
        // can put it back there.
        *cursor(h) = load(oap, h.op_cursor_start);

        if (h.save)(
            load::<Position>(oap, h.op_start).line - 1,
            load::<Position>(oap, h.op_end).line + 1,
        ) == FAIL
        {
            return;
        }
        *cursor(h) = load(oap, h.op_start);

        if load::<bool>(oap, h.op_visual) {
            // When there is no change: need to remove the Visual selection
            (h.redraw_inverted)();
        }

        if *h.cmod_flags & CMOD_LOCKMARKS == 0 {
            // Set '[ mark at the start of the formatted area
            *field::<Position>(*h.current_buf, h.buf_op_start) = load(oap, h.op_start);
        }

        // For "gw" remember the cursor position and put it back below (adjusted
        // for joined and split lines).
        if keep_cursor {
            *h.saved_cursor = load(oap, h.op_cursor_start);
        }

        format_lines(h, load(oap, h.op_line_count), keep_cursor);

        // Leave the cursor at the first non-blank of the last formatted line.
        // If the cursor was moved one line back (e.g. with "Q}") go to the next
        // line, so "." will do the next lines.
        if load::<bool>(oap, h.op_end_adjusted)
            && (*cursor(h)).line < load::<i32>(*h.current_buf, h.buf_lines)
        {
            (*cursor(h)).line += 1;
        }
        (h.beginline)();
        old_line_count = load::<i32>(*h.current_buf, h.buf_lines) - old_line_count;
        (h.msgmore)(old_line_count);

        if *h.cmod_flags & CMOD_LOCKMARKS == 0 {
            // put '] mark on the end of the formatted area
            *field::<Position>(*h.current_buf, h.buf_op_end) = *cursor(h);
        }

        if keep_cursor {
            *cursor(h) = *h.saved_cursor;
            (*h.saved_cursor).line = 0;

            // formatting may have made the cursor position invalid
            (h.check_cursor)();
        }

        if load::<bool>(oap, h.op_visual) {
            let mut wp = *h.first_win;
            while !wp.is_null() {
                let old_cursor = field::<i32>(wp, h.win_old_cursor_lnum);
                let old_visual = field::<i32>(wp, h.win_old_visual_lnum);
                if *old_cursor != 0 {
                    // When lines have been inserted or deleted, adjust the end of
                    // the Visual area to be redrawn.
                    if *old_cursor > *old_visual {
                        *old_cursor += old_line_count;
                    } else {
                        *old_visual += old_line_count;
                    }
                }
                wp = load(wp, h.win_next);
            }
        }
    }
}
export!(reovim_op_format,op_format,(oap:*mut c_void,keep_cursor:bool) -> ());

/// Implementation of the format operator 'gq' for when using 'formatexpr'.
unsafe fn op_formatexpr(h: &TextFormatHost, oap: *mut c_void) {
    unsafe {
        if load::<bool>(oap, h.op_visual) {
            // When there is no change: need to remove the Visual selection
            (h.redraw_inverted)();
        }

        if fex_format(
            h,
            load::<Position>(oap, h.op_start).line,
            core::ffi::c_long::from(load::<i32>(oap, h.op_line_count)),
            0,
        ) != 0
        {
            // As documented: when 'formatexpr' returns non-zero fall back to
            // internal formatting.
            op_format(h, oap, false);
        }
    }
}
export!(reovim_op_formatexpr,op_formatexpr,(oap:*mut c_void) -> ());

/// Evaluate 'formatexpr' for "count" lines from "lnum"; "c" is the character
/// to be inserted (can be NUL).
unsafe fn fex_format(h: &TextFormatHost, lnum: i32, count: core::ffi::c_long, c: i32) -> i32 {
    unsafe {
        let use_sandbox = (h.insecure)();
        let mut save_sctx = [0u8; 64];
        ptr::copy_nonoverlapping(h.current_sctx, save_sctx.as_mut_ptr(), h.sctx_size);

        // Set v:lnum to the first line number and v:count to the number of lines.
        // Set v:char to the character to be inserted (can be NUL).
        (h.fex_vars)(lnum, count, c);

        // Make a copy, the option could be changed while calling it.
        let fex = (h.strdup)(load(*h.current_buf, h.buf_fex));
        ptr::copy_nonoverlapping(
            field::<u8>(*h.current_buf, h.buf_fex_ctx),
            h.current_sctx,
            h.sctx_size,
        );

        // Evaluate the function.
        if use_sandbox {
            *h.sandbox += 1;
        }
        let r = (h.eval_number)(fex) as i32;
        if use_sandbox {
            *h.sandbox -= 1;
        }

        (h.clear_char)();
        (h.free)(fex.cast());
        ptr::copy_nonoverlapping(save_sctx.as_ptr(), h.current_sctx, h.sctx_size);

        r
    }
}
export!(reovim_fex_format,fex_format,(lnum:i32,count:core::ffi::c_long,c:i32) -> i32);

/// Format "line_count" lines starting at the cursor position; when negative,
/// format until the end of the paragraph.
///
/// Lines after the cursor line are saved for undo, caller must have saved the
/// first line.
unsafe fn format_lines(h: &TextFormatHost, line_count: i32, avoid_fex: bool) {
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
        let first_line = (*cursor(h)).line;
        let mut force_format = false;
        let old_state = *h.state;

        // length of a line to force formatting: 3 * 'tw'
        let max_len = comp_textwidth(h, true).wrapping_mul(3);

        // check for 'q', '2', 'n' and 'w' in 'formatoptions'
        let do_comments = has(h, b'q'); // format comments
        let mut do_comments_list = false; // format comments with 'n' or '2'
        let do_second_indent = has(h, b'2');
        let do_number_indent = has(h, b'n');
        let do_trail_white = has(h, b'w');

        // Get info about the previous and current line.
        if (*cursor(h)).line > 1 {
            is_not_par = fmt_check_par(
                h,
                (*cursor(h)).line - 1,
                &raw mut leader_len,
                &raw mut leader_flags,
                do_comments,
            ) != 0;
        } else {
            is_not_par = true;
        }
        next_is_not_par = fmt_check_par(
            h,
            (*cursor(h)).line,
            &raw mut next_leader_len,
            &raw mut next_leader_flags,
            do_comments,
        ) != 0;
        is_end_par = is_not_par || next_is_not_par;
        if !is_end_par && do_trail_white {
            is_end_par = !ends_in_white(h, (*cursor(h)).line - 1);
        }

        (*cursor(h)).line -= 1;
        let mut count = i64::from(line_count);
        while count != 0 && !*h.got_int {
            let lines = |h: &TextFormatHost| load::<i32>(*h.current_buf, h.buf_lines);
            // Advance to next paragraph.
            if advance {
                (*cursor(h)).line += 1;
                prev_is_end_par = is_end_par;
                is_not_par = next_is_not_par;
                leader_len = next_leader_len;
                leader_flags = next_leader_flags;
            }

            // The last line to be formatted.
            if count == 1 || (*cursor(h)).line == lines(h) {
                next_is_not_par = true;
                next_leader_len = 0;
                next_leader_flags = ptr::null_mut();
            } else {
                next_is_not_par = fmt_check_par(
                    h,
                    (*cursor(h)).line + 1,
                    &raw mut next_leader_len,
                    &raw mut next_leader_flags,
                    do_comments,
                ) != 0;
                if do_number_indent {
                    next_is_start_par = (h.number_indent)((*cursor(h)).line + 1) > 0;
                }
            }
            advance = true;
            is_end_par = is_not_par || next_is_not_par || next_is_start_par;
            if !is_end_par && do_trail_white {
                is_end_par = !ends_in_white(h, (*cursor(h)).line);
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
                    && (*cursor(h)).line < lines(h)
                {
                    if do_second_indent && *(h.line)((*cursor(h)).line + 1) != 0 {
                        if leader_len == 0 && next_leader_len == 0 {
                            // no comment found
                            second_indent = (h.indent_lnum)((*cursor(h)).line + 1);
                        } else {
                            second_indent = next_leader_len;
                            do_comments_list = true;
                        }
                    } else if do_number_indent {
                        // get_number_indent() is "comment aware"
                        second_indent = (h.number_indent)((*cursor(h)).line);
                        if !(leader_len == 0 && next_leader_len == 0) {
                            do_comments_list = true;
                        }
                    }
                }

                // When the comment leader changes, it's the end of the paragraph.
                if (*cursor(h)).line >= lines(h)
                    || !same_leader(
                        h,
                        (*cursor(h)).line,
                        leader_len,
                        leader_flags,
                        next_leader_len,
                        next_leader_flags,
                    )
                {
                    // Special case: If the next line starts with a line comment
                    // and this line has a line comment after some text, the
                    // paragraph doesn't really end.
                    if next_leader_flags.is_null()
                        || !(*next_leader_flags == b':'
                            && *next_leader_flags.add(1) == b'/'
                            && *next_leader_flags.add(2) == b'/')
                        || (h.linecomment)((h.cursor_line)()) == MAXCOL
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
                        let indent = if (*cursor(h)).line == first_line {
                            (h.indent)()
                        } else if load::<i32>(*h.current_buf, h.buf_lisp) != 0 {
                            (h.lisp_indent)()
                        } else if (h.cindent_on)() {
                            if *load::<*const u8>(*h.current_buf, h.buf_inde) != 0 {
                                (h.expr_indent)()
                            } else {
                                (h.c_indent)()
                            }
                        } else {
                            (h.indent)()
                        };
                        (h.set_indent)(indent);
                    }

                    // put cursor on last non-space
                    *h.state = MODE_NORMAL; // don't go past end-of-line
                    (h.coladvance)(MAXCOL);
                    while (*cursor(h)).col != 0 && space((h.gchar)()) {
                        (h.dec)();
                    }

                    // do the formatting, without 'showmode'
                    *h.state = MODE_INSERT; // for open_line()
                    let smd_save = *h.showmode;
                    *h.showmode = 0;

                    (h.insertchar)(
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

                    *h.state = old_state;
                    *h.showmode = smd_save;
                    // Cursor shape may have been updated (e.g. by :normal) in insertchar(),
                    // so it needs to be updated here.
                    (h.cursor_shape)();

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
                    (*cursor(h)).line += 1;
                    (*cursor(h)).col = 0;
                    if line_count < 0 && (h.save_cursor)() == FAIL {
                        break;
                    }
                    if next_leader_len > 0 {
                        (h.del_bytes)(next_leader_len);
                        (h.col_adjust)((*cursor(h)).line, -next_leader_len);
                    } else if second_indent > 0 {
                        // the "leader" for FO_Q_SECOND
                        let indent = (h.whitecols)();

                        if indent > 0 {
                            (h.del_bytes)(indent);
                            (h.col_adjust)((*cursor(h)).line, -indent);
                        }
                    }
                    (*cursor(h)).line -= 1;
                    if (h.join)() == FAIL {
                        (h.beep)();
                        break;
                    }
                    first_par_line = false;
                    // If the line is getting long, format it next time
                    force_format = (h.cursor_line_len)() > max_len;
                }
            }
            (h.line_breakcheck)();
            count -= 1;
        }
    }
}
export!(reovim_format_lines,format_lines,(line_count:i32,avoid_fex:bool) -> ());

pub mod retired;
