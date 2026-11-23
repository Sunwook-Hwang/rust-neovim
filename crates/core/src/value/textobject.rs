//! Word, sentence and paragraph motions and all text objects.
use crate::value::mbyte::Position;
use core::ffi::c_void;
use core::ptr;

#[repr(C)]
pub struct TextObjectHost {
    pub current_buf: *mut *mut c_void,
    pub current_win: *mut *mut c_void,
    pub cls_bigword: *mut bool,
    pub cpo: *const *const u8,
    pub sections: *const *const u8,
    pub para: *const *const u8,
    pub sel: *const *const u8,
    pub visual_active: *const bool,
    pub visual_mode: *mut i32,
    pub visual_exclu_adj: *const bool,
    pub win_cursor: usize,
    pub buf_lines: usize,
    pub incl: unsafe extern "C-unwind" fn(*mut Position) -> i32,
    pub decl: unsafe extern "C-unwind" fn(*mut Position) -> i32,
    pub inc: unsafe extern "C-unwind" fn(*mut Position) -> i32,
    pub gchar_pos: unsafe extern "C-unwind" fn(*mut Position) -> i32,
    pub line: unsafe extern "C-unwind" fn(i32) -> *mut u8,
    pub line_len: unsafe extern "C-unwind" fn(i32) -> i32,
    pub setpcmark: unsafe extern "C-unwind" fn(),
    pub has_folding: unsafe extern "C-unwind" fn(i32, *mut i32, *mut i32) -> bool,
    pub head_off: unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32,
    pub gchar: unsafe extern "C-unwind" fn() -> i32,
    pub utf_class: unsafe extern "C-unwind" fn(i32) -> i32,
    pub coladvance_max: unsafe extern "C-unwind" fn(),
    pub inc_cursor: unsafe extern "C-unwind" fn() -> i32,
    pub dec_cursor: unsafe extern "C-unwind" fn() -> i32,
    pub cursor_line: unsafe extern "C-unwind" fn() -> *mut u8,
    pub adjust_skipcol: unsafe extern "C-unwind" fn(),
    pub unadjust_for_sel: unsafe extern "C-unwind" fn(),
    pub visual: *mut Position,
    pub redraw_cmdline: *mut bool,
    pub op_start: usize,
    pub op_motion_type: usize,
    pub op_inclusive: usize,
    pub oneleft: unsafe extern "C-unwind" fn() -> i32,
    pub redraw_inverted: unsafe extern "C-unwind" fn(),
    pub wrapscan: *mut i32,
    pub inindent: unsafe extern "C-unwind" fn(i32) -> bool,
    pub findmatch: unsafe extern "C-unwind" fn(i32) -> *mut Position,
    pub findmatch_forward: unsafe extern "C-unwind" fn(i32) -> *mut Position,
    pub showmode: unsafe extern "C-unwind" fn(),
    pub ptr2len: unsafe extern "C-unwind" fn(*const u8) -> i32,
    pub pos_ptr: unsafe extern "C-unwind" fn(*mut Position) -> *mut u8,
    pub cursor_pos: unsafe extern "C-unwind" fn() -> *mut u8,
    pub linewhite: unsafe extern "C-unwind" fn(i32) -> bool,
    pub buf_qe: usize,
    pub dec: unsafe extern "C-unwind" fn(*mut Position) -> i32,
    pub strchr: unsafe extern "C-unwind" fn(*const u8, i32) -> *mut u8,
    pub searchpair: unsafe extern "C-unwind" fn(*const u8, *const u8, i32) -> i32,
}
const _: () = assert!(core::mem::size_of::<TextObjectHost>() == 49 * 8);
macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty,)*host:*const TextObjectHost) -> $ret {
            unsafe { $kernel(&*host,$($arg),*) }
        }
    };
}
unsafe extern "C" {
    static reovim_cursor_host: crate::cursor::CursorHost;
}
// The production `gchar`, `inc_cursor` and `dec_cursor` callbacks are C relays to
// these Rust owners. Word motions run them per character, so they call them directly.
unsafe fn gchar_cursor() -> i32 {
    unsafe { crate::cursor::reovim_gchar_cursor(&raw const reovim_cursor_host) }
}
unsafe fn inc_cursor() -> i32 {
    unsafe { crate::cursor::reovim_inc_cursor(&raw const reovim_cursor_host) }
}
unsafe fn dec_cursor() -> i32 {
    unsafe { crate::cursor::reovim_dec_cursor(&raw const reovim_cursor_host) }
}
#[allow(dead_code)]
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
#[allow(dead_code)]
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { ptr::read(field(p, offset)) }
}

const FORWARD: i32 = 1;
const BACKWARD: i32 = -1;
const FAIL: i32 = 0;
const OK: i32 = 1;

unsafe fn cursor(h: &TextObjectHost) -> *mut Position {
    unsafe { field(*h.current_win, h.win_cursor) }
}
unsafe fn lines(h: &TextObjectHost) -> i32 {
    unsafe { load(*h.current_buf, h.buf_lines) }
}
fn white(c: i32) -> bool {
    c == 32 || c == 9
}
/// vim_strchr() on an ASCII-only set: NUL and non-ASCII characters never match.
fn in_set(c: i32, set: &[u8]) -> bool {
    c > 0 && c < 0x80 && set.contains(&(c as u8))
}
unsafe fn line_empty(h: &TextObjectHost, lnum: i32) -> bool {
    unsafe { *(h.line)(lnum) == 0 }
}
fn same(a: Position, b: Position) -> bool {
    a.line == b.line && a.col == b.col && a.extra == b.extra
}

/// Move the cursor "count" sentences in direction "dir".
/// A sentence ends at '.', '!' or '?' followed by the end of the line, a space
/// or a tab (two spaces with 'J' in 'cpoptions'), after any closing ) ] " '.
/// Paragraph and section boundaries are also sentence boundaries.
unsafe fn findsent(h: &TextObjectHost, dir: i32, mut count: i32) -> i32 {
    unsafe {
        let mut c: i32;
        let mut noskip = false; // do not skip blanks
        let mut pos = *cursor(h);
        let func = if dir == FORWARD { h.incl } else { h.decl };

        loop {
            let remaining = count;
            count = count.wrapping_sub(1);
            if remaining == 0 {
                break;
            }
            let prev_pos = pos;

            'found: {
                // if on an empty line, skip up to next non-empty line
                if (h.gchar_pos)(&raw mut pos) == 0 {
                    loop {
                        if func(&raw mut pos) == -1 {
                            break;
                        }
                        if (h.gchar_pos)(&raw mut pos) != 0 {
                            break;
                        }
                    }
                    if dir == FORWARD {
                        break 'found;
                    }
                } else if dir == FORWARD && pos.col == 0 && start_ps(h, pos.line, 0, false) {
                    // if on the start of a paragraph or a section and searching forward,
                    // go to the next line
                    if pos.line == lines(h) {
                        return FAIL;
                    }
                    pos.line += 1;
                    break 'found;
                } else if dir == BACKWARD {
                    (h.decl)(&raw mut pos);
                }

                // go back to the previous non-white non-punctuation character
                let mut found_dot = false;
                loop {
                    c = (h.gchar_pos)(&raw mut pos);
                    if !(white(c) || in_set(c, b".!?)]\"'")) {
                        break;
                    }
                    let mut tpos = pos;
                    if (h.decl)(&raw mut tpos) == -1 || (line_empty(h, tpos.line) && dir == FORWARD)
                    {
                        break;
                    }
                    if found_dot {
                        break;
                    }
                    if in_set(c, b".!?") {
                        found_dot = true;
                    }
                    if in_set(c, b")]\"'") && !in_set((h.gchar_pos)(&raw mut tpos), b".!?)]\"'") {
                        break;
                    }
                    (h.decl)(&raw mut pos);
                }

                // remember the line where the search started
                let startlnum = pos.line;
                let mut cpo = *h.cpo;
                let mut cpo_j = false;
                while *cpo != 0 {
                    if *cpo == b'J' {
                        cpo_j = true;
                        break;
                    }
                    cpo = cpo.add(1);
                }

                loop {
                    // find end of sentence
                    c = (h.gchar_pos)(&raw mut pos);
                    if c == 0 || (pos.col == 0 && start_ps(h, pos.line, 0, false)) {
                        if dir == BACKWARD && pos.line != startlnum {
                            pos.line += 1;
                        }
                        break;
                    }
                    if c == i32::from(b'.') || c == i32::from(b'!') || c == i32::from(b'?') {
                        let mut tpos = pos;
                        loop {
                            c = (h.inc)(&raw mut tpos);
                            if c == -1 {
                                break;
                            }
                            c = (h.gchar_pos)(&raw mut tpos);
                            if !in_set(c, b")]\"'") {
                                break;
                            }
                        }
                        if c == -1
                            || (!cpo_j && (c == 32 || c == 9))
                            || c == 0
                            || (cpo_j
                                && (c == 32
                                    && (h.inc)(&raw mut tpos) >= 0
                                    && (h.gchar_pos)(&raw mut tpos) == 32))
                        {
                            pos = tpos;
                            if (h.gchar_pos)(&raw mut pos) == 0 {
                                // skip NUL at EOL
                                (h.inc)(&raw mut pos);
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
                    c = (h.gchar_pos)(&raw mut pos);
                    if !(c == 32 || c == 9) {
                        break;
                    }
                    if (h.incl)(&raw mut pos) == -1 {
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

        (h.setpcmark)();
        *cursor(h) = pos;
        OK
    }
}
export!(reovim_findsent,findsent,(dir:i32,count:i32) -> i32);

/// Find the start of the next paragraph or section in direction "dir".
/// Paragraphs are currently supposed to be separated by empty lines.
/// If "what" is NUL we go to the next paragraph, '{' or '}' the next section.
/// If "both" is true also stop at '}'.
unsafe fn findpar(
    h: &TextObjectHost,
    pincl: *mut bool,
    dir: i32,
    mut count: i32,
    what: i32,
    both: bool,
) -> bool {
    unsafe {
        let mut fold_first: i32 = 0; // first line of a closed fold
        let mut fold_last: i32 = 0; // last line of a closed fold
        let mut curr = (*cursor(h)).line;

        loop {
            let remaining = count;
            count = count.wrapping_sub(1);
            if remaining == 0 {
                break;
            }
            let mut did_skip = false; // true after separating lines have been skipped
            let mut first = true; // true on first line
            loop {
                if *(h.line)(curr) != 0 {
                    did_skip = true;
                }

                // skip folded lines
                let mut fold_skipped = false;
                if first && (h.has_folding)(curr, &raw mut fold_first, &raw mut fold_last) {
                    curr = (if dir > 0 { fold_last } else { fold_first }) + dir;
                    fold_skipped = true;
                }

                if !first && did_skip && start_ps(h, curr, what, both) {
                    break;
                }

                if fold_skipped {
                    curr -= dir;
                }
                curr += dir;
                if curr < 1 || curr > lines(h) {
                    if count != 0 {
                        return false;
                    }
                    curr -= dir;
                    break;
                }
                first = false;
            }
        }
        (h.setpcmark)();
        if both && *(h.line)(curr) == b'}' {
            // include line with '}'
            curr += 1;
        }
        (*cursor(h)).line = curr;
        if curr == lines(h) && what != i32::from(b'}') && dir == FORWARD {
            let line = (h.line)(curr);

            // Put the cursor on the last character in the last line and make the
            // motion inclusive.
            (*cursor(h)).col = (h.line_len)(curr);
            if (*cursor(h)).col != 0 {
                (*cursor(h)).col -= 1;
                (*cursor(h)).col -= (h.head_off)(line, line.add((*cursor(h)).col as usize));
                *pincl = true;
            }
        } else {
            (*cursor(h)).col = 0;
        }
        true
    }
}
export!(reovim_findpar,findpar,(pincl:*mut bool,dir:i32,count:i32,what:i32,both:bool) -> bool);

/// Check if the string 's' is a nroff macro that is in option 'opt'.
unsafe fn inmacro(opt: *const u8, s: *const u8) -> bool {
    unsafe {
        let mut m = opt;
        while *m != 0 {
            // Accept two characters in the option being equal to two characters
            // in the line.  A space in the option matches with a space in the
            // line or the line having ended.
            if (*m == *s || (*m == b' ' && (*s == 0 || *s == b' ')))
                && (*m.add(1) == *s.add(1)
                    || ((*m.add(1) == 0 || *m.add(1) == b' ')
                        && (*s == 0 || *s.add(1) == 0 || *s.add(1) == b' ')))
            {
                break;
            }
            m = m.add(1);
            if *m == 0 {
                break;
            }
            m = m.add(1);
        }
        *m != 0
    }
}
/// # Safety
/// Both arguments are NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_inmacro(
    opt: *const u8,
    s: *const u8,
    _host: *const TextObjectHost,
) -> bool {
    unsafe { inmacro(opt, s) }
}

/// Whether line "lnum" starts a section or paragraph.
/// If "para" is '{' or '}' only check for sections.
/// If "both" is true also stop at '}'.
unsafe fn start_ps(h: &TextObjectHost, lnum: i32, para: i32, both: bool) -> bool {
    unsafe {
        let s = (h.line)(lnum);
        if i32::from(*s) == para || *s == 0x0c || (both && *s == b'}') {
            return true;
        }
        *s == b'.' && (inmacro(*h.sections, s.add(1)) || (para == 0 && inmacro(*h.para, s.add(1))))
    }
}
export!(reovim_startPS,start_ps,(lnum:i32,para:i32,both:bool) -> bool);

/// Class of the character under the cursor: 0 for blank or NUL, 1 for
/// punctuation, 2 or higher for keyword characters.  With a big word every
/// non-blank is class 1.
unsafe fn cls(h: &TextObjectHost) -> i32 {
    unsafe {
        let mut c = gchar_cursor();
        if c == 32 || c == 9 || c == 0 {
            return 0;
        }
        c = (h.utf_class)(c);
        // If cls_bigword is true, report all non-blank characters as class 1.
        if c != 0 && *h.cls_bigword {
            return 1;
        }
        c
    }
}
export!(reovim_cls,cls,() -> i32);

/// Go forward "count" words ("w" and "W").  With "eol" the last word stops
/// at the end of the line (for operators).
unsafe fn fwd_word(h: &TextObjectHost, mut count: i32, bigword: bool, eol: bool) -> i32 {
    unsafe {
        (*cursor(h)).extra = 0;
        *h.cls_bigword = bigword;
        loop {
            count -= 1;
            if count < 0 {
                break;
            }
            // When inside a range of folded lines, move to the last char of the
            // last line.
            if (h.has_folding)(
                (*cursor(h)).line,
                ptr::null_mut(),
                &raw mut (*cursor(h)).line,
            ) {
                (h.coladvance_max)();
            }
            let sclass = cls(h); // starting class

            // We always move at least one character, unless on the last
            // char in the buffer.
            let last_line = (*cursor(h)).line == lines(h);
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
                while cls(h) == sclass {
                    i = inc_cursor();
                    if i == -1 || (i >= 1 && eol && count == 0) {
                        return OK;
                    }
                }
            }

            // go to next non-white
            while cls(h) == 0 {
                // We'll stop if we land on a blank line
                if (*cursor(h)).col == 0 && *(h.cursor_line)() == 0 {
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
export!(reovim_fwd_word,fwd_word,(count:i32,bigword:bool,eol:bool) -> i32);

/// Go backward "count" words ("b" and "B").  With "stop" stop at the next
/// change of class.
unsafe fn bck_word(h: &TextObjectHost, mut count: i32, bigword: bool, mut stop: bool) -> i32 {
    unsafe {
        (*cursor(h)).extra = 0;
        *h.cls_bigword = bigword;
        loop {
            count -= 1;
            if count < 0 {
                break;
            }
            // When inside a range of folded lines, move to the first char of the
            // first line.
            if (h.has_folding)(
                (*cursor(h)).line,
                &raw mut (*cursor(h)).line,
                ptr::null_mut(),
            ) {
                (*cursor(h)).col = 0;
            }
            let sclass = cls(h); // starting class
            if dec_cursor() == -1 {
                // started at start of file
                return FAIL;
            }

            'finished: {
                if !stop || sclass == cls(h) || sclass == 0 {
                    // Skip white space before the word.
                    // Stop on an empty line.
                    while cls(h) == 0 {
                        if (*cursor(h)).col == 0 && line_empty(h, (*cursor(h)).line) {
                            break 'finished;
                        }
                        if dec_cursor() == -1 {
                            // hit start of file, stop here
                            return OK;
                        }
                    }

                    // Move backward to start of this word.
                    let class = cls(h);
                    if skip_chars(h, class, BACKWARD) {
                        return OK;
                    }
                }

                inc_cursor(); // overshot - forward one
            }
            stop = false;
        }
        (h.adjust_skipcol)();
        OK
    }
}
export!(reovim_bck_word,bck_word,(count:i32,bigword:bool,stop:bool) -> i32);

/// Go to the end of the word ("e" and "E").  With "stop" stop at the next
/// change of class; with "empty" also stop on an empty line.
unsafe fn end_word(
    h: &TextObjectHost,
    mut count: i32,
    bigword: bool,
    mut stop: bool,
    empty: bool,
) -> i32 {
    unsafe {
        (*cursor(h)).extra = 0;
        *h.cls_bigword = bigword;

        // If adjusted cursor position previously, unadjust it.
        if **h.sel == b'e'
            && *h.visual_active
            && *h.visual_mode == i32::from(b'v')
            && *h.visual_exclu_adj
        {
            (h.unadjust_for_sel)();
        }

        loop {
            count -= 1;
            if count < 0 {
                break;
            }
            // When inside a range of folded lines, move to the last char of the
            // last line.
            if (h.has_folding)(
                (*cursor(h)).line,
                ptr::null_mut(),
                &raw mut (*cursor(h)).line,
            ) {
                (h.coladvance_max)();
            }
            let sclass = cls(h); // starting class
            if inc_cursor() == -1 {
                return FAIL;
            }

            'finished: {
                // If we're in the middle of a word, we just have to move to the end
                // of it.
                if cls(h) == sclass && sclass != 0 {
                    // Move forward to end of the current word
                    if skip_chars(h, sclass, FORWARD) {
                        return FAIL;
                    }
                } else if !stop || sclass == 0 {
                    // We'll just have to move to the end of the next word after
                    // the previous word.  Skip white space, stop on an empty line.
                    while cls(h) == 0 {
                        if empty && (*cursor(h)).col == 0 && line_empty(h, (*cursor(h)).line) {
                            break 'finished;
                        }
                        if inc_cursor() == -1 {
                            // hit end of file, stop here
                            return FAIL;
                        }
                    }

                    // Move forward to the end of this word.
                    let class = cls(h);
                    if skip_chars(h, class, FORWARD) {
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
export!(reovim_end_word,end_word,(count:i32,bigword:bool,stop:bool,empty:bool) -> i32);

/// Move back to the end of the word ("ge" and "gE").  With "eol" stop at
/// the end of the line.
unsafe fn bckend_word(h: &TextObjectHost, mut count: i32, bigword: bool, eol: bool) -> i32 {
    unsafe {
        (*cursor(h)).extra = 0;
        *h.cls_bigword = bigword;
        loop {
            count -= 1;
            if count < 0 {
                break;
            }
            let mut i: i32;
            let sclass = cls(h); // starting class
            i = dec_cursor();
            if i == -1 {
                return FAIL;
            }
            if eol && i == 1 {
                return OK;
            }

            // Move backward to before the start of this word.
            if sclass != 0 {
                while cls(h) == sclass {
                    i = dec_cursor();
                    if i == -1 || (eol && i == 1) {
                        return OK;
                    }
                }
            }

            // Move backward to end of the previous word
            while cls(h) == 0 {
                if (*cursor(h)).col == 0 && line_empty(h, (*cursor(h)).line) {
                    break;
                }
                i = dec_cursor();
                if i == -1 || (eol && i == 1) {
                    return OK;
                }
            }
        }
        (h.adjust_skipcol)();
        OK
    }
}
export!(reovim_bckend_word,bckend_word,(count:i32,bigword:bool,eol:bool) -> i32);

/// Skip a row of characters of the same class.
/// Return true when end-of-file reached, false otherwise.
unsafe fn skip_chars(h: &TextObjectHost, cclass: i32, dir: i32) -> bool {
    unsafe {
        while cls(h) == cclass {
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
}
export!(reovim_skip_chars,skip_chars,(cclass:i32,dir:i32) -> bool);

/// Go back to the start of the word or the start of white space.
unsafe fn back_in_line(h: &TextObjectHost) {
    unsafe {
        let sclass = cls(h); // starting class
        loop {
            if (*cursor(h)).col == 0 {
                // stop at start of line
                break;
            }
            (h.dec_cursor)();
            if cls(h) != sclass {
                // stop at start of word
                (h.inc_cursor)();
                break;
            }
        }
    }
}
export!(reovim_back_in_line,back_in_line,() -> ());

unsafe fn find_first_blank(h: &TextObjectHost, posp: *mut Position) {
    unsafe {
        while (h.decl)(posp) != -1 {
            let c = (h.gchar_pos)(posp);
            if !white(c) {
                (h.incl)(posp);
                break;
            }
        }
    }
}
export!(reovim_find_first_blank,find_first_blank,(posp:*mut Position) -> ());

/// Skip count/2 sentences and count/2 separating white spaces.
unsafe fn findsent_forward(h: &TextObjectHost, mut count: i32, mut at_start_sent: bool) {
    unsafe {
        loop {
            let remaining = count;
            count = count.wrapping_sub(1);
            if remaining == 0 {
                break;
            }
            findsent(h, FORWARD, 1);
            if at_start_sent {
                find_first_blank(h, cursor(h));
            }
            if count == 0 || at_start_sent {
                (h.decl)(cursor(h));
            }
            at_start_sent = !at_start_sent;
        }
    }
}
export!(reovim_findsent_forward,findsent_forward,(count:i32,at_start_sent:bool) -> ());

const MT_CHAR_WISE: i32 = 0;
fn lt(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}

/// Find word under cursor, cursor at end.
/// Used while an operator is pending, and in Visual mode.
unsafe fn current_word(
    h: &TextObjectHost,
    oap: *mut c_void,
    mut count: i32,
    include: bool,
    bigword: bool,
) -> i32 {
    unsafe {
        let mut start_pos = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        let mut inclusive = true;
        let mut include_white = false;

        *h.cls_bigword = bigword;

        // Correct cursor when 'selection' is exclusive
        if *h.visual_active && **h.sel == b'e' && lt(*h.visual, *cursor(h)) {
            (h.dec_cursor)();
        }

        // When Visual mode is not active, or when the VIsual area is only one
        // character, select the word and/or white space under the cursor.
        if !*h.visual_active || same(*cursor(h), *h.visual) {
            // Go to start of current word or white space.
            back_in_line(h);
            start_pos = *cursor(h);

            // If the start is on white space, and white space should be included
            // ("	word"), or start is not on white space, and white space should
            // not be included ("word"), find end of word.
            if (cls(h) == 0) == include {
                if end_word(h, 1, bigword, true, true) == FAIL {
                    return FAIL;
                }
            } else {
                // If the start is not on white space, and white space should be
                // included ("word	 "), or start is on white space and white
                // space should not be included ("	 "), find start of word.
                // If we end up in the first column of the next line (single char
                // word) back up to end of the line.
                fwd_word(h, 1, bigword, true);
                if (*cursor(h)).col == 0 {
                    (h.decl)(cursor(h));
                } else {
                    (h.oneleft)();
                }

                if include {
                    include_white = true;
                }
            }

            if *h.visual_active {
                // should do something when inclusive == false !
                *h.visual = start_pos;
                (h.redraw_inverted)(); // update the inversion
            } else {
                *field::<Position>(oap, h.op_start) = start_pos;
                *field::<i32>(oap, h.op_motion_type) = MT_CHAR_WISE;
            }
            count -= 1;
        }

        // When count is still > 0, extend with more objects.
        while count > 0 {
            inclusive = true;
            if *h.visual_active && lt(*cursor(h), *h.visual) {
                // In Visual mode, with cursor at start: move cursor back.
                if (h.decl)(cursor(h)) == -1 {
                    return FAIL;
                }
                if include != (cls(h) != 0) {
                    if bck_word(h, 1, bigword, true) == FAIL {
                        return FAIL;
                    }
                } else {
                    if bckend_word(h, 1, bigword, true) == FAIL {
                        return FAIL;
                    }
                    (h.incl)(cursor(h));
                }
            } else {
                // Move cursor forward one word and/or white area.
                if (h.incl)(cursor(h)) == -1 {
                    return FAIL;
                }
                if include != (cls(h) == 0) {
                    if fwd_word(h, 1, bigword, true) == FAIL && count > 1 {
                        return FAIL;
                    }
                    // If end is just past a new-line, we don't want to include
                    // the NL, therefore put_cursor on last char of the line.
                    if (h.oneleft)() == FAIL {
                        inclusive = false;
                    }
                } else if end_word(h, 1, bigword, true, true) == FAIL {
                    return FAIL;
                }
            }
            count -= 1;
        }

        if include_white && (cls(h) != 0 || ((*cursor(h)).col == 0 && !inclusive)) {
            // If we don't include white space at the end, move the start
            // to include some white space there. This makes "daw" work
            // better on the last word in a sentence (and "2daw" on last-but-one
            // word).  Also when "2daw" deletes "word." at the end of the line
            // (cursor is at start of next line).
            // But don't delete white space at start of line (indent).
            let pos = *cursor(h); // save cursor position

            *cursor(h) = start_pos;
            if (h.oneleft)() == OK {
                back_in_line(h);
                if cls(h) == 0 && (*cursor(h)).col > 0 {
                    if *h.visual_active {
                        *h.visual = *cursor(h);
                    } else {
                        *field::<Position>(oap, h.op_start) = *cursor(h);
                    }
                }
            }
            *cursor(h) = pos; // put cursor back at end
        }

        if *h.visual_active {
            if **h.sel == b'e' && inclusive && !lt(*cursor(h), *h.visual) {
                (h.inc_cursor)();
            }
            if *h.visual_mode == i32::from(b'V') {
                *h.visual_mode = i32::from(b'v');
                *h.redraw_cmdline = true; // show mode later
            }
        } else {
            *field::<bool>(oap, h.op_inclusive) = inclusive;
        }

        OK
    }
}
export!(reovim_current_word,current_word,(oap:*mut c_void,count:i32,include:bool,bigword:bool) -> i32);

/// Find sentence(s) under the cursor, cursor at end.
/// When Visual active, extend it by one or more sentences.
unsafe fn current_sent(h: &TextObjectHost, oap: *mut c_void, mut count: i32, include: bool) -> i32 {
    unsafe {
        let mut c: i32;
        let mut at_start_sent: bool;

        let mut start_pos = *cursor(h);
        let mut pos = start_pos;
        findsent(h, FORWARD, 1); // Find start of next sentence.

        // When the Visual area is bigger than one character: Extend it.
        let mut extend = *h.visual_active && !same(start_pos, *h.visual);
        loop {
            if extend {
                if lt(start_pos, *h.visual) {
                    // Cursor at start of Visual area.
                    // Find out where we are:
                    // - in the white space before a sentence
                    // - in a sentence or just after it
                    // - at the start of a sentence
                    at_start_sent = true;
                    (h.decl)(&raw mut pos);
                    while lt(pos, *cursor(h)) {
                        c = (h.gchar_pos)(&raw mut pos);
                        if !white(c) {
                            at_start_sent = false;
                            break;
                        }
                        (h.incl)(&raw mut pos);
                    }
                    if !at_start_sent {
                        findsent(h, BACKWARD, 1);
                        if same(*cursor(h), start_pos) {
                            at_start_sent = true; // exactly at start of sentence
                        } else {
                            // inside a sentence, go to its end (start of next)
                            findsent(h, FORWARD, 1);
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
                            find_first_blank(h, cursor(h));
                        }
                        c = (h.gchar)();
                        if !at_start_sent || (!include && !white(c)) {
                            findsent(h, BACKWARD, 1);
                        }
                        at_start_sent = !at_start_sent;
                    }
                } else {
                    // Cursor at end of Visual area.
                    // Find out where we are:
                    // - just before a sentence
                    // - just before or in the white space before a sentence
                    // - in a sentence
                    (h.incl)(&raw mut pos);
                    at_start_sent = true;
                    if !same(pos, *cursor(h)) {
                        // not just before a sentence
                        at_start_sent = false;
                        while lt(pos, *cursor(h)) {
                            c = (h.gchar_pos)(&raw mut pos);
                            if !white(c) {
                                at_start_sent = true;
                                break;
                            }
                            (h.incl)(&raw mut pos);
                        }
                        if at_start_sent {
                            // in the sentence
                            findsent(h, BACKWARD, 1);
                        } else {
                            // in/before white before a sentence
                            *cursor(h) = start_pos;
                        }
                    }

                    if include {
                        // "as" gets twice as much as "is"
                        count = count.wrapping_mul(2);
                    }
                    findsent_forward(h, count, at_start_sent);
                    if **h.sel == b'e' {
                        (*cursor(h)).col += 1;
                    }
                }
                return OK;
            }

            // If the cursor started on a blank, check if it is just before the start
            // of the next sentence.
            loop {
                c = (h.gchar_pos)(&raw mut pos);
                if !white(c) {
                    break;
                }
                (h.incl)(&raw mut pos);
            }
            let start_blank;
            if same(pos, *cursor(h)) {
                start_blank = true;
                find_first_blank(h, &raw mut start_pos); // go back to first blank
            } else {
                start_blank = false;
                findsent(h, BACKWARD, 1);
                start_pos = *cursor(h);
            }
            let ncount = if include {
                count.wrapping_mul(2)
            } else if start_blank {
                count - 1
            } else {
                count
            };
            if ncount > 0 {
                findsent_forward(h, ncount, true);
            } else {
                (h.decl)(cursor(h));
            }

            if include {
                // If the blank in front of the sentence is included, exclude the
                // blanks at the end of the sentence, go back to the first blank.
                // If there are no trailing blanks, try to include leading blanks.
                if start_blank {
                    find_first_blank(h, cursor(h));
                    c = (h.gchar_pos)(cursor(h));
                    if white(c) {
                        (h.decl)(cursor(h));
                    }
                } else {
                    c = (h.gchar)();
                    if !white(c) {
                        find_first_blank(h, &raw mut start_pos);
                    }
                }
            }

            if *h.visual_active {
                // Avoid getting stuck with "is" on a single space before a sentence.
                if same(start_pos, *cursor(h)) {
                    extend = true;
                    continue;
                }
                if **h.sel == b'e' {
                    (*cursor(h)).col += 1;
                }
                *h.visual = start_pos;
                *h.visual_mode = i32::from(b'v');
                *h.redraw_cmdline = true; // show mode later
                (h.redraw_inverted)(); // update the inversion
            } else {
                // include a newline after the sentence, if there is one
                *field::<bool>(oap, h.op_inclusive) = (h.incl)(cursor(h)) == -1;
                *field::<Position>(oap, h.op_start) = start_pos;
                *field::<i32>(oap, h.op_motion_type) = MT_CHAR_WISE;
            }
            return OK;
        }
    }
}
export!(reovim_current_sent,current_sent,(oap:*mut c_void,count:i32,include:bool) -> i32);

unsafe fn option_has(mut p: *const u8, flag: u8) -> bool {
    unsafe {
        while *p != 0 {
            if *p == flag {
                return true;
            }
            p = p.add(1);
        }
        false
    }
}

/// Go to the "count"th enclosing block ("what" opens it, "other" closes it).
/// "include" selects the delimiters as well.
unsafe fn current_block(
    h: &TextObjectHost,
    oap: *mut c_void,
    mut count: i32,
    include: bool,
    what: i32,
    other: i32,
) -> i32 {
    unsafe {
        let mut pos: *mut Position;
        let mut start_pos = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        let mut end_pos: *mut Position = ptr::null_mut();
        let mut sol = false; // '{' at start of line

        let old_pos = *cursor(h);
        let mut old_end = *cursor(h); // remember where we started
        let mut old_start = old_end;

        // If we start on '(', '{', ')', '}', etc., use the whole block inclusive.
        if !*h.visual_active || same(*h.visual, *cursor(h)) {
            (h.setpcmark)();
            if what == i32::from(b'{') {
                // ignore indent
                while (h.inindent)(1) {
                    if (h.inc_cursor)() != 0 {
                        break;
                    }
                }
            }
            if (h.gchar)() == what {
                // cursor on '(' or '{', move cursor just after it
                (*cursor(h)).col += 1;
            }
        } else if lt(*h.visual, *cursor(h)) {
            old_start = *h.visual;
            *cursor(h) = *h.visual; // cursor at low end of Visual
        } else {
            old_end = *h.visual;
        }

        // Search backwards for unclosed '(', '{', etc..
        // Put this position in start_pos.
        // Ignore quotes here.  Keep the "M" flag in 'cpo', as that is what the
        // user wants.
        let cpo = h.cpo.cast_mut();
        let save_cpo = *cpo;
        *cpo = if option_has(save_cpo, b'M') {
            c"%M".as_ptr().cast()
        } else {
            c"%".as_ptr().cast()
        };
        pos = (h.findmatch)(what);
        if !pos.is_null() {
            loop {
                let remaining = count;
                count = count.wrapping_sub(1);
                if remaining <= 0 {
                    break;
                }
                pos = (h.findmatch)(what);
                if pos.is_null() {
                    break;
                }
                *cursor(h) = *pos;
                start_pos = *pos; // the findmatch for end_pos will overwrite *pos
            }
        } else {
            loop {
                let remaining = count;
                count = count.wrapping_sub(1);
                if remaining <= 0 {
                    break;
                }
                pos = (h.findmatch_forward)(what);
                if pos.is_null() {
                    break;
                }
                *cursor(h) = *pos;
                start_pos = *pos; // the findmatch for end_pos will overwrite *pos
            }
        }
        *cpo = save_cpo;

        // Search for matching ')', '}', etc.
        // Put this position in curwin->w_cursor.
        if !pos.is_null() {
            end_pos = (h.findmatch)(other);
        }
        if pos.is_null() || end_pos.is_null() {
            *cursor(h) = old_pos;
            return FAIL;
        }
        *cursor(h) = *end_pos;

        // Try to exclude the '(', '{', ')', '}', etc. when "include" is false.
        // If the ending is right after an indent, the starting delimiter is
        // also excluded.  In Visual mode, when the resulting area is not bigger
        // than what we started with, extend it to the next block, and then
        // exclude again.  Don't try to expand the area if the area is empty.
        #[allow(clippy::while_immutable_condition)]
        while !include {
            (h.incl)(&raw mut start_pos);
            sol = (*cursor(h)).col == 0;
            (h.decl)(cursor(h));
            while (h.inindent)(1) {
                sol = true;
                if (h.decl)(cursor(h)) != 0 {
                    break;
                }
            }

            if same(start_pos, *end_pos) && *h.visual_active {
                *cursor(h) = old_pos;
                return FAIL;
            }

            // In Visual mode, when the resulting area is not bigger than what we
            // started with, extend it to the next block, and then exclude again.
            // Don't try to expand the area if the area is empty.
            if !lt(start_pos, old_start)
                && !lt(old_end, *cursor(h))
                && !same(start_pos, *cursor(h))
                && *h.visual_active
            {
                *cursor(h) = old_start;
                (h.decl)(cursor(h));
                pos = (h.findmatch)(what);
                if pos.is_null() {
                    *cursor(h) = old_pos;
                    return FAIL;
                }
                start_pos = *pos;
                *cursor(h) = *pos;
                end_pos = (h.findmatch)(other);
                if end_pos.is_null() {
                    *cursor(h) = old_pos;
                    return FAIL;
                }
                *cursor(h) = *end_pos;
            } else {
                break;
            }
        }

        if *h.visual_active {
            if **h.sel == b'e' {
                (h.inc)(cursor(h));
            }
            if sol && (h.gchar)() != 0 {
                (h.inc)(cursor(h)); // include the line break
            }
            *h.visual = start_pos;
            *h.visual_mode = i32::from(b'v');
            (h.redraw_inverted)(); // update the inversion
            (h.showmode)();
        } else {
            *field::<Position>(oap, h.op_start) = start_pos;
            *field::<i32>(oap, h.op_motion_type) = MT_CHAR_WISE;
            *field::<bool>(oap, h.op_inclusive) = false;
            if sol {
                (h.incl)(cursor(h));
            } else if !lt(*cursor(h), start_pos) {
                // Include the character under the cursor.
                *field::<bool>(oap, h.op_inclusive) = true;
            } else {
                // End is before the start (no text in between <>, [], etc.): don't
                // operate on any text.
                *cursor(h) = start_pos;
            }
        }

        OK
    }
}
export!(reovim_current_block,current_block,(oap:*mut c_void,count:i32,include:bool,what:i32,other:i32) -> i32);

/// Whether the cursor is on a "<aaa>" tag (or "</aaa>" with "end_tag").
/// Ignores "<aaa/>".
unsafe fn in_html_tag(h: &TextObjectHost, end_tag: bool) -> bool {
    unsafe {
        let line = (h.cursor_line)();
        let mut lc: i32 = 0;

        // We search forward until the cursor, because searching backwards is
        // very slow for DBCS encodings.
        let mut p = line.add((*cursor(h)).col as usize);
        while p > line {
            if *p == b'<' {
                // find '<' under/before cursor
                break;
            }
            p = p.sub((h.head_off)(line, p.sub(1)) as usize + 1);
            if *p == b'>' {
                // find '>' before cursor
                break;
            }
        }
        if *p != b'<' {
            return false;
        }

        let mut pos = Position {
            line: (*cursor(h)).line,
            col: p.offset_from(line) as i32,
            extra: 0,
        };

        p = p.add((h.ptr2len)(p) as usize);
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
            if (h.inc)(&raw mut pos) < 0 {
                return false;
            }
            let c = i32::from(*(h.pos_ptr)(&raw mut pos));
            if c == i32::from(b'>') {
                break;
            }
            lc = c;
        }
        lc != i32::from(b'/')
    }
}
export!(reovim_in_html_tag,in_html_tag,(end_tag:bool) -> bool);

/// Find tag block under the cursor, cursor at end.
unsafe fn current_tagblock(
    h: &TextObjectHost,
    oap: *mut c_void,
    count_arg: i32,
    include: bool,
) -> i32 {
    unsafe {
        let mut count = count_arg;
        let mut do_include = include;
        let save_p_ws = *h.wrapscan;
        let mut is_inclusive = true;

        *h.wrapscan = 0;

        let old_pos = *cursor(h);
        let mut old_end = *cursor(h); // remember where we started
        let mut old_start = old_end;
        if !*h.visual_active || **h.sel == b'e' {
            (h.decl)(&raw mut old_end); // old_end is inclusive
        }

        // If we start on "<aaa>" select that block.
        if !*h.visual_active || same(*h.visual, *cursor(h)) {
            (h.setpcmark)();

            // ignore indent
            while (h.inindent)(1) {
                if (h.inc_cursor)() != 0 {
                    break;
                }
            }

            if in_html_tag(h, false) {
                // cursor on start tag, move to its '>'
                while *(h.cursor_pos)() != b'>' {
                    if (h.inc_cursor)() < 0 {
                        break;
                    }
                }
            } else if in_html_tag(h, true) {
                // cursor on end tag, move to just before it
                while *(h.cursor_pos)() != b'<' {
                    if (h.dec_cursor)() < 0 {
                        break;
                    }
                }
                (h.dec_cursor)();
                old_end = *cursor(h);
            }
        } else if lt(*h.visual, *cursor(h)) {
            old_start = *h.visual;
            *cursor(h) = *h.visual; // cursor at low end of Visual
        } else {
            old_end = *h.visual;
        }

        let retval = 'theend: {
            loop {
                // Search backwards for unclosed "<aaa>".
                // Put this position in start_pos.
                let mut n = 0;
                while n < count {
                    if (h.searchpair)(
                        c"<[^ \t>/!]\\+\\%(\\_s\\_[^>]\\{-}[^/]>\\|$\\|\\_s\\=>\\)"
                            .as_ptr()
                            .cast(),
                        c"</[^>]*>".as_ptr().cast(),
                        BACKWARD,
                    ) <= 0
                    {
                        *cursor(h) = old_pos;
                        break 'theend FAIL;
                    }
                    n += 1;
                }
                let mut start_pos = *cursor(h);

                // Search for matching "</aaa>".  First isolate the "aaa".
                (h.inc_cursor)();
                let p = (h.cursor_pos)();
                let mut cp = p;
                while *cp != 0 && *cp != b'>' && !white(i32::from(*cp)) {
                    cp = cp.add((h.ptr2len)(cp) as usize);
                }
                let len = cp.offset_from(p) as usize;
                if len == 0 {
                    *cursor(h) = old_pos;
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

                let r = (h.searchpair)(spat.as_ptr(), epat.as_ptr(), FORWARD);
                drop(spat);
                drop(epat);

                if r < 1 || lt(*cursor(h), old_end) {
                    // Can't find other end or it's before the previous end.  Could be a
                    // HTML tag that doesn't have a matching end.  Search backwards for
                    // another starting tag.
                    count = 1;
                    *cursor(h) = start_pos;
                    continue;
                }

                if do_include {
                    // Include up to the '>'.
                    while *(h.cursor_pos)() != b'>' {
                        if (h.inc_cursor)() < 0 {
                            break;
                        }
                    }
                } else {
                    let c = (h.cursor_pos)();
                    // Exclude the '<' of the end tag.
                    // If the closing tag is on new line, do not decrement cursor, but make
                    // operation exclusive, so that the linefeed will be selected
                    if *c == b'<' && !*h.visual_active && (*cursor(h)).col == 0 {
                        // do not decrement cursor
                        is_inclusive = false;
                    } else if *c == b'<' {
                        (h.dec_cursor)();
                    }
                }
                let end_pos = *cursor(h);

                if !do_include {
                    // Exclude the start tag,
                    // but skip over '>' if it appears in quotes
                    let mut in_quotes = false;
                    *cursor(h) = start_pos;
                    while (h.inc_cursor)() >= 0 {
                        let p = (h.cursor_pos)();
                        if *p == b'>' && !in_quotes {
                            (h.inc_cursor)();
                            start_pos = *cursor(h);
                            break;
                        } else if *p == b'"' || *p == b'\'' {
                            in_quotes = !in_quotes;
                        }
                    }
                    *cursor(h) = end_pos;

                    // If we are in Visual mode and now have the same text as before set
                    // "do_include" and try again.
                    if *h.visual_active && same(start_pos, old_start) && same(end_pos, old_end) {
                        do_include = true;
                        *cursor(h) = old_start;
                        count = count_arg;
                        continue;
                    }
                }

                if *h.visual_active {
                    // If the end is before the start there is no text between tags, select
                    // the char under the cursor.
                    if lt(end_pos, start_pos) {
                        *cursor(h) = start_pos;
                    } else if **h.sel == b'e' {
                        (h.inc_cursor)();
                    }
                    *h.visual = start_pos;
                    *h.visual_mode = i32::from(b'v');
                    (h.redraw_inverted)(); // update the inversion
                    (h.showmode)();
                } else {
                    *field::<Position>(oap, h.op_start) = start_pos;
                    *field::<i32>(oap, h.op_motion_type) = MT_CHAR_WISE;
                    if lt(end_pos, start_pos) {
                        // End is before the start: there is no text between tags; operate
                        // on an empty region.
                        *cursor(h) = start_pos;
                        *field::<bool>(oap, h.op_inclusive) = false;
                    } else {
                        *field::<bool>(oap, h.op_inclusive) = is_inclusive;
                    }
                }
                break 'theend OK;
            }
        };

        *h.wrapscan = save_p_ws;
        retval
    }
}
export!(reovim_current_tagblock,current_tagblock,(oap:*mut c_void,count_arg:i32,include:bool) -> i32);

const MT_LINE_WISE: i32 = 1;

/// Find paragraph(s) under the cursor, cursor at end.
/// "type" is 'p' for paragraph, 'S' for section (not implemented).
unsafe fn current_par(
    h: &TextObjectHost,
    oap: *mut c_void,
    count: i32,
    include: bool,
    kind: i32,
) -> i32 {
    unsafe {
        let mut retval = OK;
        let mut do_white = false;

        if kind == i32::from(b'S') {
            // not implemented yet
            return FAIL;
        }

        let mut start_lnum = (*cursor(h)).line;

        // When visual area is more than one line: extend it.
        let mut extend = *h.visual_active && start_lnum != (*h.visual).line;
        loop {
            if extend {
                let dir = if start_lnum < (*h.visual).line {
                    BACKWARD
                } else {
                    FORWARD
                };
                let limit = |h: &TextObjectHost| if dir == BACKWARD { 1 } else { lines(h) };
                let mut i = count;
                loop {
                    i -= 1;
                    if i < 0 {
                        break;
                    }
                    if start_lnum == limit(h) {
                        retval = FAIL;
                        break;
                    }

                    let mut prev_start_is_white: i32 = -1;
                    for _ in 0..2 {
                        start_lnum += dir;
                        let start_is_white = (h.linewhite)(start_lnum);
                        if prev_start_is_white == i32::from(start_is_white) {
                            start_lnum -= dir;
                            break;
                        }
                        loop {
                            if start_lnum == limit(h) {
                                break;
                            }
                            if start_is_white != (h.linewhite)(start_lnum + dir)
                                || (!start_is_white
                                    && start_ps(h, start_lnum + i32::from(dir > 0), 0, false))
                            {
                                break;
                            }
                            start_lnum += dir;
                        }
                        if !include {
                            break;
                        }
                        if start_lnum == limit(h) {
                            break;
                        }
                        prev_start_is_white = i32::from(start_is_white);
                    }
                }
                (*cursor(h)).line = start_lnum;
                (*cursor(h)).col = 0;
                return retval;
            }

            // First move back to the start_lnum of the paragraph or white lines
            let white_in_front = (h.linewhite)(start_lnum);
            while start_lnum > 1 {
                if white_in_front {
                    // stop at first white line
                    if !(h.linewhite)(start_lnum - 1) {
                        break;
                    }
                } else if (h.linewhite)(start_lnum - 1) || start_ps(h, start_lnum, 0, false) {
                    // stop at first non-white line of start of paragraph
                    break;
                }
                start_lnum -= 1;
            }

            // Move past the end of any white lines.
            let mut end_lnum = start_lnum;
            while end_lnum <= lines(h) && (h.linewhite)(end_lnum) {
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
                if end_lnum == lines(h) {
                    return FAIL;
                }

                if !include {
                    do_white = (h.linewhite)(end_lnum + 1);
                }

                if include || !do_white {
                    end_lnum += 1;
                    // skip to end of paragraph
                    while end_lnum < lines(h)
                        && !(h.linewhite)(end_lnum + 1)
                        && !start_ps(h, end_lnum + 1, 0, false)
                    {
                        end_lnum += 1;
                    }
                }

                if i == 0 && white_in_front && include {
                    break;
                }

                // skip to end of white lines after paragraph
                if include || do_white {
                    while end_lnum < lines(h) && (h.linewhite)(end_lnum + 1) {
                        end_lnum += 1;
                    }
                }
            }

            // If there are no empty lines at the end, try to find some empty lines at
            // the start (if we don't already have any).
            if !white_in_front && !(h.linewhite)(end_lnum) && include {
                while start_lnum > 1 && (h.linewhite)(start_lnum - 1) {
                    start_lnum -= 1;
                }
            }

            if *h.visual_active {
                // Problem: when doing "Vipipip" crossing two paragraphs is not handled
                // right.  Check for a second line of white space.
                if *h.visual_mode == i32::from(b'V') && start_lnum == (*cursor(h)).line {
                    extend = true;
                    continue;
                }
                if (*h.visual).line != start_lnum {
                    (*h.visual).line = start_lnum;
                    (*h.visual).col = 0;
                }
                *h.visual_mode = i32::from(b'V');
                (h.redraw_inverted)(); // update the inversion
                (h.showmode)();
            } else {
                let start = field::<Position>(oap, h.op_start);
                (*start).line = start_lnum;
                (*start).col = 0;
                *field::<i32>(oap, h.op_motion_type) = MT_LINE_WISE;
            }
            (*cursor(h)).line = end_lnum;
            (*cursor(h)).col = 0;

            return OK;
        }
    }
}
export!(reovim_current_par,current_par,(oap:*mut c_void,count:i32,include:bool,kind:i32) -> i32);

/// Search quote char from string line[col].
/// Quote character escaped by one of the characters in "escape" is not counted
/// as a quote.  Returns column number of "quotechar" or -1 when not found.
unsafe fn find_next_quote(
    h: &TextObjectHost,
    line: *mut u8,
    mut col: i32,
    quotechar: i32,
    escape: *mut u8,
) -> i32 {
    unsafe {
        loop {
            let c = i32::from(*line.offset(col as isize));
            if c == 0 {
                return -1;
            } else if !escape.is_null() && !(h.strchr)(escape, c).is_null() {
                col += 1;
                if *line.offset(col as isize) == 0 {
                    return -1;
                }
            } else if c == quotechar {
                break;
            }
            col += (h.ptr2len)(line.offset(col as isize));
        }
        col
    }
}
export!(reovim_find_next_quote,find_next_quote,(line:*mut u8,col:i32,quotechar:i32,escape:*mut u8) -> i32);

/// Search backwards in "line" from column "col_start" to find "quotechar".
/// Quote character escaped by one of the characters in "escape" is not counted
/// as a quote.  Return the found column or zero.
unsafe fn find_prev_quote(
    h: &TextObjectHost,
    line: *mut u8,
    mut col_start: i32,
    quotechar: i32,
    escape: *mut u8,
) -> i32 {
    unsafe {
        while col_start > 0 {
            col_start -= 1;
            col_start -= (h.head_off)(line, line.offset(col_start as isize));
            let mut n = 0;
            if !escape.is_null() {
                while col_start - n > 0
                    && !(h.strchr)(
                        escape,
                        i32::from(*line.offset((col_start - n - 1) as isize)),
                    )
                    .is_null()
                {
                    n += 1;
                }
            }
            if n & 1 != 0 {
                col_start -= n; // uneven number of escape chars, skip it
            } else if i32::from(*line.offset(col_start as isize)) == quotechar {
                break;
            }
        }
        col_start
    }
}
export!(reovim_find_prev_quote,find_prev_quote,(line:*mut u8,col_start:i32,quotechar:i32,escape:*mut u8) -> i32);

/// Find quote under the cursor, cursor at end.
/// Returns true if found, else false.
unsafe fn current_quote(
    h: &TextObjectHost,
    oap: *mut c_void,
    count: i32,
    include: bool,
    quotechar: i32,
) -> bool {
    unsafe {
        let line = (h.cursor_line)();
        let at = |i: i32| i32::from(*line.offset(i as isize));
        let mut col_end: i32 = 0;
        let mut col_start = (*cursor(h)).col;
        let mut inclusive = false;
        let mut vis_empty = true; // Visual selection <= 1 char
        let mut vis_bef_curs = false; // Visual starts before cursor
        let mut did_exclusive_adj = false; // adjusted pos for 'selection'
        let mut inside_quotes = false; // Looks like "i'" done before
        let mut selected_quote = false; // Has quote inside selection
        let mut i: i32;
        let mut restore_vis_bef = false; // restore VIsual on abort

        // When 'selection' is "exclusive" move the cursor to where it would be
        // with 'selection' "inclusive", so that the logic is the same for both.
        // The cursor then is moved forward after adjusting the area.
        if *h.visual_active {
            // this only works within one line
            if (*h.visual).line != (*cursor(h)).line {
                return false;
            }

            vis_bef_curs = lt(*h.visual, *cursor(h));
            vis_empty = same(*h.visual, *cursor(h));
            if **h.sel == b'e' {
                if vis_bef_curs {
                    (h.dec_cursor)();
                    did_exclusive_adj = true;
                } else if !vis_empty {
                    (h.dec)(h.visual);
                    did_exclusive_adj = true;
                }
                vis_empty = same(*h.visual, *cursor(h));
                if !vis_bef_curs && !vis_empty {
                    // VIsual needs to be start of Visual selection.
                    core::ptr::swap(cursor(h), h.visual);
                    vis_bef_curs = true;
                    restore_vis_bef = true;
                }
            }
        }

        let qe = load::<*mut u8>(*h.current_buf, h.buf_qe);
        let found = 'search: {
            if !vis_empty {
                // Check if the existing selection exactly spans the text inside
                // quotes.
                if vis_bef_curs {
                    inside_quotes = (*h.visual).col > 0
                        && at((*h.visual).col - 1) == quotechar
                        && at((*cursor(h)).col) != 0
                        && at((*cursor(h)).col + 1) == quotechar;
                    i = (*h.visual).col;
                    col_end = (*cursor(h)).col;
                } else {
                    inside_quotes = (*cursor(h)).col > 0
                        && at((*cursor(h)).col - 1) == quotechar
                        && at((*h.visual).col) != 0
                        && at((*h.visual).col + 1) == quotechar;
                    i = (*cursor(h)).col;
                    col_end = (*h.visual).col;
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
                    col_start = find_next_quote(h, line, col_start + 1, quotechar, ptr::null_mut());
                    if col_start < 0 {
                        break 'search false;
                    }
                    col_end = find_next_quote(h, line, col_start + 1, quotechar, qe);
                    if col_end < 0 {
                        // We were on a starting quote perhaps?
                        col_end = col_start;
                        col_start = (*cursor(h)).col;
                    }
                } else {
                    col_end = find_prev_quote(h, line, col_start, quotechar, ptr::null_mut());
                    if at(col_end) != quotechar {
                        break 'search false;
                    }
                    col_start = find_prev_quote(h, line, col_end, quotechar, qe);
                    if at(col_start) != quotechar {
                        // We were on an ending quote perhaps?
                        col_start = col_end;
                        col_end = (*cursor(h)).col;
                    }
                }
            } else if at(col_start) == quotechar || !vis_empty {
                let mut first_col = col_start;

                if !vis_empty {
                    if vis_bef_curs {
                        first_col = find_next_quote(h, line, col_start, quotechar, ptr::null_mut());
                    } else {
                        first_col = find_prev_quote(h, line, col_start, quotechar, ptr::null_mut());
                    }
                }
                // The cursor is on a quote, we don't know if it's the opening or
                // closing quote.  Search from the start of the line to find out.
                // Also do this when there is a Visual area, a' may leave the cursor
                // in between two strings.
                col_start = 0;
                loop {
                    // Find open quote character.
                    col_start = find_next_quote(h, line, col_start, quotechar, ptr::null_mut());
                    if col_start < 0 || col_start > first_col {
                        break 'search false;
                    }
                    // Find close quote character.
                    col_end = find_next_quote(h, line, col_start + 1, quotechar, qe);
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
                col_start = find_prev_quote(h, line, col_start, quotechar, qe);
                if at(col_start) != quotechar {
                    // No quote before the cursor, look after the cursor.
                    col_start = find_next_quote(h, line, col_start, quotechar, ptr::null_mut());
                    if col_start < 0 {
                        break 'search false;
                    }
                }

                // Find close quote character.
                col_end = find_next_quote(h, line, col_start + 1, quotechar, qe);
                if col_end < 0 {
                    break 'search false;
                }
            }
            true
        };
        if !found {
            if *h.visual_active && **h.sel == b'e' {
                if did_exclusive_adj {
                    (h.inc_cursor)();
                }
                if restore_vis_bef {
                    core::ptr::swap(cursor(h), h.visual);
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
        (*cursor(h)).col = col_start;
        if *h.visual_active {
            // Set the start of the Visual area when the Visual area was empty, we
            // were just inside quotes or the Visual area didn't start at a quote
            // and didn't include a quote.
            if vis_empty
                || (vis_bef_curs
                    && !selected_quote
                    && (inside_quotes
                        || (at((*h.visual).col) != quotechar
                            && ((*h.visual).col == 0 || at((*h.visual).col - 1) != quotechar))))
            {
                *h.visual = *cursor(h);
                (h.redraw_inverted)();
            }
        } else {
            *field::<Position>(oap, h.op_start) = *cursor(h);
            *field::<i32>(oap, h.op_motion_type) = MT_CHAR_WISE;
        }

        // Set end position.
        (*cursor(h)).col = col_end;
        if (include || count > 1 || (!vis_empty && inside_quotes)) && (h.inc_cursor)() == 2 {
            // After vi" another i" must include the ".
            inclusive = true;
        }
        if *h.visual_active {
            if vis_empty || vis_bef_curs {
                // decrement cursor when 'selection' is not exclusive
                if **h.sel != b'e' {
                    (h.dec_cursor)();
                }
            } else {
                // Cursor is at start of Visual area.  Set the end of the Visual
                // area when it was just inside quotes or it didn't end at a
                // quote.
                if inside_quotes
                    || (!selected_quote
                        && at((*h.visual).col) != quotechar
                        && (at((*h.visual).col) == 0 || at((*h.visual).col + 1) != quotechar))
                {
                    (h.dec_cursor)();
                    *h.visual = *cursor(h);
                }
                (*cursor(h)).col = col_start;
            }
            if *h.visual_mode == i32::from(b'V') {
                *h.visual_mode = i32::from(b'v');
                *h.redraw_cmdline = true; // show mode later
            }
        } else {
            // Set inclusive and other oap's flags.
            *field::<bool>(oap, h.op_inclusive) = inclusive;
        }

        true
    }
}
export!(reovim_current_quote,current_quote,(oap:*mut c_void,count:i32,include:bool,quotechar:i32) -> bool);
