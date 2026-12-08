//! C indenting helpers.
use crate::value::mbyte::Position;
use core::ffi::c_void;
use core::ptr;

pub mod retired;

macro_rules! export {
    (safe $symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        pub fn $symbol($($arg:$ty),*) -> $ret {
            $kernel($($arg),*)
        }
    };
    (@unsafe $symbol:ident,($($arg:ident:$ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Caller satisfies the corresponding `indent_c.c` editor-state contract.
        pub unsafe fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: Caller satisfies the corresponding `indent_c.c` editor-state contract.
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
use crate::cursor::{field, load};

pub(crate) fn cursor() -> *mut Position {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe { field(*retired::curwin(), retired::W_CURSOR) }
}
const FM_BLOCKSTOP: i32 = 0x04;
fn lt(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}
fn skipwhite_offset(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|&&b| white(b)).count()
}
fn skipwhite_bytes(bytes: &[u8]) -> &[u8] {
    &bytes[skipwhite_offset(bytes)..]
}
fn skiptowhite_offset(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|&&b| !white(b)).count()
}
fn ends_in_backslash_bytes(bytes: &[u8]) -> bool {
    bytes.last() == Some(&b'\\')
}
fn cin_nocode_bytes(bytes: &[u8], hash_comment: bool) -> bool {
    cin_skipcomment_offset(bytes, hash_comment) == bytes.len()
}
fn cin_ispreproc_bytes(bytes: &[u8]) -> bool {
    skipwhite_bytes(bytes).first() == Some(&b'#')
}
fn cin_starts_with_bytes(bytes: &[u8], word: &[u8], is_id: impl Fn(u8) -> bool) -> bool {
    bytes.starts_with(word) && !bytes.get(word.len()).copied().is_some_and(is_id)
}
fn cin_isif_bytes(bytes: &[u8], is_id: impl Fn(u8) -> bool) -> bool {
    cin_starts_with_bytes(bytes, b"if", is_id)
}
fn cin_iselse_bytes(bytes: &[u8], hash_comment: bool, is_id: impl Fn(u8) -> bool) -> bool {
    let s = if let Some(rest) = bytes.strip_prefix(b"}") {
        &rest[cin_skipcomment_offset(rest, hash_comment)..]
    } else {
        bytes
    };
    cin_starts_with_bytes(s, b"else", is_id)
}
fn cin_isdo_bytes(bytes: &[u8], is_id: impl Fn(u8) -> bool) -> bool {
    cin_starts_with_bytes(bytes, b"do", is_id)
}
fn cin_isbreak_bytes(bytes: &[u8], is_id: impl Fn(u8) -> bool) -> bool {
    cin_starts_with_bytes(bytes, b"break", is_id)
}
fn cin_is_cinword_match(line: &[u8], word: &[u8], is_word: impl Fn(u8) -> bool) -> bool {
    if !line.starts_with(word) {
        return false;
    }
    let after = line.get(word.len()).copied().unwrap_or(0);
    let last = word.last().copied().unwrap_or(0);
    !is_word(after) || word.is_empty() || !is_word(last)
}
fn cin_isscopedecl_match(bytes: &[u8], decl: &[u8], hash_comment: bool) -> bool {
    let Some(rest) = bytes.strip_prefix(decl) else {
        return false;
    };
    let skip = &rest[cin_skipcomment_offset(rest, hash_comment)..];
    skip.first() == Some(&b':') && skip.get(1) != Some(&b':')
}
fn curbuf_hash_comment() -> bool {
    // SAFETY: Caller upholds the enclosing unsafe fn and `curbuf` is initialized.
    unsafe {
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
            .read(reovim_state::typed_refs::buf::IND_HASH_COMMENT)
            != 0
    }
}
unsafe fn cstr_bytes<'a>(p: *const u8) -> &'a [u8] {
    // SAFETY: Caller guarantees `p` points to a valid NUL-terminated byte string.
    unsafe { core::ffi::CStr::from_ptr(p.cast()).to_bytes() }
}
unsafe fn skipwhite(p: *const u8) -> *const u8 {
    // SAFETY: `p` is a valid NUL-terminated string; offset stays within `bytes.len()`.
    unsafe { p.add(skipwhite_offset(cstr_bytes(p))) }
}
unsafe fn strlen(p: *const u8) -> usize {
    // SAFETY: `p` is a valid NUL-terminated string.
    unsafe { cstr_bytes(p).len() }
}
fn ind_find_start_comment() -> *mut Position {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        find_start_comment(
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .read(reovim_state::typed_refs::buf::IND_MAXCOMMENT),
        )
    }
}

/// Find the start of a comment, not knowing if we are in a comment right now.
/// Search starts at w_cursor.lnum and goes backwards.
/// Return NULL when not inside a comment.
fn find_start_comment(ind_maxcomment: i32) -> *mut Position {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let mut pos: *mut Position;
        let mut cur_maxcomment = i64::from(ind_maxcomment);

        loop {
            pos = retired::findmatchlimit(
                ptr::null_mut(),
                i32::from(b'*'),
                retired::FM_BACKWARD,
                cur_maxcomment,
            );
            if pos.is_null() {
                break;
            }

            // Check if the comment start we found is inside a string.
            // If it is then restrict the search to below this line and try again.
            if is_pos_in_string(retired::ml_get((*pos).line), (*pos).col) == 0 {
                break;
            }
            cur_maxcomment = i64::from((*cursor()).line - (*pos).line - 1);
            if cur_maxcomment <= 0 {
                pos = ptr::null_mut();
                break;
            }
        }
        pos
    }
}
export!(safe reovim_find_start_comment,find_start_comment,(ind_maxcomment:i32) -> *mut Position);

/// Find the start of a comment or raw string, not knowing if we are in a
/// True when `a` precedes `b` in buffer `(line, col)` order.
fn is_position_before(a: Position, b: Position) -> bool {
    (a.line, a.col) < (b.line, b.col)
}

/// Find the start of a comment or raw string, returning `None` when not inside either.
/// Search starts at `w_cursor.lnum` and goes backwards.
/// If `is_raw` is non-null and returns start of a raw string, sets `*is_raw` to its line.
/// "CORS" -> Comment Or Raw String
fn ind_find_start_cors(is_raw: Option<&mut i32>) -> Option<Position> {
    // SAFETY: Single-threaded editor runtime; `curbuf` and matchlimit statics are live.
    unsafe {
        let max_comment =
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .read(reovim_state::typed_refs::buf::IND_MAXCOMMENT);
        let comment_pos_ptr = find_start_comment(max_comment);
        // Copy by value immediately because `find_start_rawstring()` overwrites
        // `findmatchlimit()`'s static `pos_T`.
        let comment_pos = if comment_pos_ptr.is_null() {
            None
        } else {
            Some(*comment_pos_ptr)
        };
        let rs_pos_ptr = find_start_rawstring(max_comment);
        let rs_pos = if rs_pos_ptr.is_null() {
            None
        } else {
            Some(*rs_pos_ptr)
        };

        // If comment_pos is before rs_pos the raw string is inside the comment.
        // If rs_pos is before comment_pos the comment is inside the raw string.
        match (comment_pos, rs_pos) {
            (None, Some(rs)) => {
                if let Some(raw_out) = is_raw {
                    *raw_out = rs.line;
                }
                Some(rs)
            }
            (Some(c), Some(rs)) if lt(rs, c) => {
                if let Some(raw_out) = is_raw {
                    *raw_out = rs.line;
                }
                Some(rs)
            }
            (c, _) => c,
        }
    }
}

/// Find the start of a raw string, not knowing if we are in one right now.
/// Search starts at w_cursor.lnum and goes backwards.
/// Return NULL when not inside a raw string.
fn find_start_rawstring(ind_maxcomment: i32) -> *mut Position {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let mut pos: *mut Position;
        let mut cur_maxcomment = ind_maxcomment;

        loop {
            pos = retired::findmatchlimit(
                ptr::null_mut(),
                i32::from(b'R'),
                retired::FM_BACKWARD,
                i64::from(cur_maxcomment),
            );
            if pos.is_null() {
                break;
            }

            // Check if the raw string start we found is inside a string.
            // If it is then restrict the search to below this line and try again.
            if is_pos_in_string(retired::ml_get((*pos).line), (*pos).col) == 0 {
                break;
            }
            cur_maxcomment = (*cursor()).line - (*pos).line - 1;
            if cur_maxcomment <= 0 {
                pos = ptr::null_mut();
                break;
            }
        }
        pos
    }
}

/// Pure safe core of `skip_string`: returns the byte offset from `bytes[0]` to the
/// end of any leading C character literal, string literal, or C++ raw string literal
/// (concatenated literals included). Matches the C convention of backing up by 1 when
/// scanning stops at the NUL terminator (returning `-1` on an empty slice).
fn skip_string_offset(bytes: &[u8]) -> isize {
    let mut i = 0usize;
    'next: loop {
        let rest = &bytes[i..];
        if rest.first() == Some(&b'\'') {
            // 'c' or '\n' or '\000'
            if rest.len() > 1 {
                let mut j = 2usize;
                if rest[1] == b'\\' && rest.len() > 2 {
                    j += 1;
                    while rest.get(j - 1).is_some_and(u8::is_ascii_digit) {
                        j += 1;
                    }
                }
                if rest.get(j - 1).is_some() && rest.get(j) == Some(&b'\'') {
                    i += j + 1;
                    continue 'next;
                }
            }
        } else if rest.first() == Some(&b'"') {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 1;
                } else if bytes[i] == b'"' {
                    break;
                }
                i += 1;
            }
            if bytes.get(i) == Some(&b'"') {
                i += 1;
                continue 'next;
            }
        } else if rest.starts_with(b"R\"") {
            // Raw string: R"[delim](...)[delim]"
            let after_prefix = &rest[2..];
            if let Some(delim_len) = after_prefix.iter().position(|&b| b == b'(') {
                let delim = &after_prefix[..delim_len];
                let mut k = 3usize;
                while k < rest.len() {
                    if rest[k] == b')'
                        && rest[k + 1..].starts_with(delim)
                        && rest.get(k + 1 + delim_len) == Some(&b'"')
                    {
                        k += delim_len + 1;
                        break;
                    }
                    k += 1;
                }
                if rest.get(k) == Some(&b'"') {
                    i += k + 1;
                    continue 'next;
                }
                i += k;
            }
        }
        break;
    }
    if i == bytes.len() {
        i as isize - 1
    } else {
        i as isize
    }
}

/// Skip to the end of a "string" and a 'c' character.
/// If there is no string or character, return argument unmodified.
/// # Safety
/// Pointers and host state satisfy the corresponding editor ABI contract.
pub unsafe extern "C-unwind" fn skip_string(p: *const u8) -> *const u8 {
    // SAFETY: `p` is a valid NUL-terminated string; `skip_string_offset` stays within
    // `[-1, len)` matching the original C backup-from-NUL contract.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        p.offset(skip_string_offset(bytes))
    }
}
pub use self::skip_string as reovim_skip_string;

fn is_pos_in_string_bytes(bytes: &[u8], col: i32) -> bool {
    let mut pos = 0usize;
    while pos < bytes.len() && (pos as i32) < col {
        let advance = skip_string_offset(&bytes[pos..]);
        pos = (pos as isize + advance + 1) as usize;
    }
    (pos as i32) > col
}

/// Whether column "col" of "line" is inside a C string.
/// # Safety
/// Pointers and host state satisfy the corresponding editor ABI contract.
pub unsafe extern "C-unwind" fn is_pos_in_string(line: *const u8, col: i32) -> i32 {
    // SAFETY: `line` is a valid NUL-terminated line.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        i32::from(is_pos_in_string_bytes(bytes, col))
    }
}
pub use self::is_pos_in_string as reovim_is_pos_in_string;

/// Calls `pred` on each comma-separated option part in `option` (unescaping `\,` and
/// skipping `, ` via `reovim_base::text::copy_option_part_bytes`), returning `true` on the
/// first match.
fn any_comma_option_part(option: &[u8], mut pred: impl FnMut(&[u8]) -> bool) -> bool {
    let mut stack_buf = [0u8; 128];
    let mut heap_buf = Vec::new();
    let out: &mut [u8] = if option.len() < stack_buf.len() {
        &mut stack_buf[..=option.len()]
    } else {
        heap_buf.resize(option.len() + 1, 0);
        &mut heap_buf
    };
    let mut rest = option;
    while !rest.is_empty() {
        let (len, consumed) = reovim_base::text::copy_option_part_bytes(rest, b",", out);
        if pred(&out[..len]) {
            return true;
        }
        let skip = reovim_base::text::skip_to_option_part_offset(&rest[consumed..]);
        let advance = consumed + skip;
        if advance == 0 {
            break;
        }
        rest = &rest[advance..];
    }
    false
}

fn cin_is_cinword_bytes(line: &[u8], cinwords: &[u8], is_word: impl Fn(u8) -> bool) -> bool {
    let line_bytes = skipwhite_bytes(line);
    any_comma_option_part(cinwords, |word| {
        cin_is_cinword_match(line_bytes, word, &is_word)
    })
}

/// Check that "line" starts with a word from 'cinwords'.
fn cin_is_cinword(line: &[u8]) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `B_P_CINW` are initialized.
    unsafe {
        let cinw = load::<*mut u8>(*retired::curbuf(), retired::B_P_CINW);
        cin_is_cinword_bytes(line, cstr_bytes(cinw), |b| {
            retired::vim_iswordc(i32::from(b))
        })
    }
}
export!(reovim_cin_is_cinword,(line:*const u8) -> bool => cin_is_cinword(cstr_bytes(line)));

/// Whether C indenting (or an indent expression) is in effect.
fn cindent_on() -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let b = *retired::curbuf();
        (*retired::p_paste()) == 0
            && (reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::CINDENT)
                != 0
                || *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::INDENTEXPR)
                    .cast_const()
                    != 0)
    }
}
export!(safe reovim_cindent_on,cindent_on,() -> bool);

fn cin_skipcomment_offset(bytes: &[u8], hash_comment: bool) -> usize {
    let mut i = 0usize;
    while i < bytes.len() {
        let prev = i;
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
            i += 1;
        }
        // Perl/shell # comment continues until eol. Require a space
        // before # to avoid recognizing $#array.
        if hash_comment && i != prev && bytes.get(i) == Some(&b'#') {
            return bytes.len();
        }
        if bytes.get(i) != Some(&b'/') {
            break;
        }
        i += 1;
        if bytes.get(i) == Some(&b'/') {
            // slash-slash comment continues till eol
            return bytes.len();
        }
        if bytes.get(i) != Some(&b'*') {
            break;
        }
        i += 1;
        while i < bytes.len() {
            // skip slash-star comment
            if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                i += 2;
                break;
            }
            i += 1;
        }
    }
    i
}

/// Skip over white space and C comments within the line.
/// Also skip over Perl/shell comments if desired.
unsafe fn cin_skipcomment(s: *const u8) -> *const u8 {
    // SAFETY: `s` is a valid NUL-terminated line and `curbuf` is initialized.
    unsafe {
        let hash_comment =
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .read(reovim_state::typed_refs::buf::IND_HASH_COMMENT)
                != 0;
        let bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
        s.add(cin_skipcomment_offset(bytes, hash_comment))
    }
}

/// Return true if there is no code at *s.  White space and comments are
/// not considered code.
fn cin_nocode(s: &[u8]) -> i32 {
    i32::from(cin_skipcomment_offset(s, curbuf_hash_comment()) >= s.len())
}

fn is_c_comment_start(bytes: &[u8]) -> bool {
    matches!(bytes, [b'/', b'*' | b'/', ..])
}

/// Recognize the start of a C or C++ comment.
/// # Safety
/// Pointers and host state satisfy the corresponding editor ABI contract.
pub unsafe extern "C-unwind" fn cin_iscomment(p: *const u8) -> i32 {
    // SAFETY: `p` is a valid NUL-terminated string.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        i32::from(is_c_comment_start(bytes))
    }
}
pub use self::cin_iscomment as reovim_cin_iscomment;

fn is_line_comment_start(bytes: &[u8]) -> bool {
    bytes.starts_with(b"//")
}

/// Recognize the start of a "//" comment.
/// # Safety
/// Pointers and host state satisfy the corresponding editor ABI contract.
pub unsafe extern "C-unwind" fn cin_islinecomment(p: *const u8) -> i32 {
    // SAFETY: `p` is a valid NUL-terminated string.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        i32::from(is_line_comment_start(bytes))
    }
}
pub use self::cin_islinecomment as reovim_cin_islinecomment;

/// Check previous lines for a "//" line comment, skipping over blank lines.
fn find_line_comment() -> Option<Position> {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let mut pos = *cursor();
        loop {
            pos.line -= 1;
            if pos.line <= 0 {
                break;
            }
            let line = retired::ml_get(pos.line);
            let p = skipwhite(line);
            if cin_islinecomment(p) != 0 {
                pos.col = p.offset_from(line.cast_const()) as i32;
                return Some(pos);
            }
            if *p != 0 {
                break;
            }
        }
        None
    }
}

fn cin_has_js_key_bytes(bytes: &[u8], hash_comment: bool, is_id: impl Fn(u8) -> bool) -> bool {
    let mut s = skipwhite_bytes(bytes);
    let mut quote = 0u8;
    if let Some(&q @ (b'\'' | b'"')) = s.first() {
        // can be 'key': or "key":
        quote = q;
        s = &s[1..];
    }
    if !s.first().copied().is_some_and(&is_id) {
        // need at least one ID character
        return false;
    }
    while s.first().copied().is_some_and(&is_id) {
        s = &s[1..];
    }
    if quote != 0 && s.first() == Some(&quote) {
        s = &s[1..];
    }
    s = &s[cin_skipcomment_offset(s, hash_comment)..];
    // "::" is not a label, it's C++
    s.first() == Some(&b':') && s.get(1) != Some(&b':')
}

/// Whether "text" starts with "key:".
fn cin_has_js_key(text: &[u8]) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `vim_isIDc` tables are initialized.
    unsafe {
        cin_has_js_key_bytes(text, curbuf_hash_comment(), |b| {
            retired::vim_isIDc(i32::from(b))
        })
    }
}

/// Pure safe core of `cin_islabel_skip`: recognizes `"label:"` (excluding `"::"`)
/// and returns the byte offset immediately after the `':'`.
fn cin_islabel_skip_offset(
    bytes: &[u8],
    hash_comment: bool,
    is_id: impl Fn(u8) -> bool,
    char_len: impl Fn(&[u8]) -> usize,
) -> Option<usize> {
    if !bytes.first().copied().is_some_and(&is_id) {
        return None;
    }
    let mut i = 0usize;
    while i < bytes.len() && is_id(bytes[i]) {
        let step = char_len(&bytes[i..]).max(1);
        i = (i + step).min(bytes.len());
    }
    i += cin_skipcomment_offset(&bytes[i..], hash_comment);
    // "::" is not a label, it's C++
    if bytes.get(i) != Some(&b':') || bytes.get(i + 1) == Some(&b':') {
        return None;
    }
    Some(i + 1)
}

/// Recognize a "label:"; skips the label and the colon in "*s".
unsafe fn cin_islabel_skip(s: *mut *const u8) -> bool {
    // SAFETY: `s` is a valid pointer to a NUL-terminated line pointer and `curbuf` is initialized.
    unsafe {
        let bytes = cstr_bytes(*s);
        if let Some(off) = cin_islabel_skip_offset(
            bytes,
            curbuf_hash_comment(),
            |b| retired::vim_isIDc(i32::from(b)),
            |rest| retired::utfc_ptr2len(rest.as_ptr()) as usize,
        ) {
            *s = (*s).add(off);
            true
        } else {
            false
        }
    }
}

/// Recognize a label: "label:".
/// Note: curwin->w_cursor must be where we are looking for the label.
fn cin_islabel() -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let mut s = cin_skipcomment(retired::get_cursor_line_ptr());

        // Exclude "default" from labels, since it should be indented
        // like a switch label.  Same for C++ scope declarations.
        if cin_isdefault_bytes(cstr_bytes(s), curbuf_hash_comment()) {
            return false;
        }
        if cin_isscopedecl(cstr_bytes(s)) {
            return false;
        }
        if !cin_islabel_skip(&raw mut s) {
            return false;
        }

        // Only accept a label if the previous line is terminated or is a case
        // label.
        if ind_find_start_cors(None).is_some() {
            // Don't accept a label in a comment or a raw string.
            return false;
        }

        let cursor_save = *cursor();
        while (*cursor()).line > 1 {
            (*cursor()).line -= 1;

            // If we're in a comment or raw string now, skip to the start of
            // it.
            (*cursor()).col = 0;
            if let Some(trypos) = ind_find_start_cors(None) {
                *cursor() = trypos;
            }

            let mut line: *const u8 = retired::get_cursor_line_ptr();
            if cin_ispreproc(line) != 0 {
                // ignore #defines, #if, etc.
                continue;
            }
            line = cin_skipcomment(line);
            if *line == 0 {
                continue;
            }

            *cursor() = cursor_save;
            return cin_isterminated(cstr_bytes(line), 1, 0) != 0
                || cin_isscopedecl(cstr_bytes(line))
                || cin_iscase(cstr_bytes(line), true)
                || (cin_islabel_skip(&raw mut line) && cin_nocode(cstr_bytes(line)) != 0);
        }
        *cursor() = cursor_save;
        true // label at start of file???
    }
}

/// Strings can be concatenated with comments between: "string0" |*comment*| "string1"
fn cin_skip_comment_and_string_offset(bytes: &[u8], hash_comment: bool) -> usize {
    let mut i = 0usize;
    loop {
        let prev = i;
        i += cin_skipcomment_offset(&bytes[i..], hash_comment);
        if i < bytes.len() {
            i = (i as isize + skip_string_offset(&bytes[i..])) as usize;
        }
        if i == prev {
            break;
        }
    }
    i
}

/// Pure safe core of `cin_is_compound_init`.
fn cin_is_compound_init_bytes(
    bytes: &[u8],
    hash_comment: bool,
    is_id_signed: impl Fn(u8) -> bool,
) -> bool {
    let mut i = 0usize;
    let mut r: Option<usize> = None;

    while i < bytes.len() {
        if bytes[i] == b'=' {
            let next = i + 1 + cin_skipcomment_offset(&bytes[i + 1..], hash_comment);
            r = Some(next);
            i = next;
        } else if bytes[i..].starts_with(b"return")
            && !is_id_signed(bytes.get(i + 6).copied().unwrap_or(0))
            && (i == 0 || !is_id_signed(bytes[i - 1]))
        {
            let next = i + 6 + cin_skipcomment_offset(&bytes[i + 6..], hash_comment);
            r = Some(next);
            i = next;
        } else {
            i = i + 1 + cin_skip_comment_and_string_offset(&bytes[i + 1..], hash_comment);
        }
    }
    let Some(mut i) = r else {
        return false;
    };

    if cin_nocode_bytes(&bytes[i..], hash_comment) {
        return true;
    }

    if bytes.get(i) == Some(&b'&') {
        i = i + 1 + cin_skipcomment_offset(&bytes[i + 1..], hash_comment);
    }

    if bytes.get(i) == Some(&b'(') {
        // skip a "(type)" cast
        let mut open_count = 1i32;
        loop {
            i = i + 1 + cin_skip_comment_and_string_offset(&bytes[i + 1..], hash_comment);
            if cin_nocode_bytes(&bytes[i..], hash_comment) {
                return true;
            }
            open_count += i32::from(bytes[i] == b'(') - i32::from(bytes[i] == b')');
            if open_count == 0 {
                break;
            }
        }
        i = i + 1 + cin_skipcomment_offset(&bytes[i + 1..], hash_comment);
        if cin_nocode_bytes(&bytes[i..], hash_comment) {
            return true;
        }
    }

    while bytes.get(i) == Some(&b'{') {
        i = i + 1 + cin_skipcomment_offset(&bytes[i + 1..], hash_comment);
    }
    cin_nocode_bytes(&bytes[i..], hash_comment)
}

fn cin_isinit_bytes(
    bytes: &[u8],
    hash_comment: bool,
    is_id: impl Fn(u8) -> bool,
    is_compound_id: impl Fn(u8) -> bool,
) -> bool {
    const SKIP: [&[u8]; 4] = [b"static", b"public", b"protected", b"private"];

    let mut s = &bytes[cin_skipcomment_offset(bytes, hash_comment)..];

    if cin_starts_with_bytes(s, b"typedef", &is_id) {
        let after = &s[b"typedef".len()..];
        s = &after[cin_skipcomment_offset(after, hash_comment)..];
    }

    loop {
        let mut matched = false;
        for word in SKIP {
            if cin_starts_with_bytes(s, word, &is_id) {
                let after = &s[word.len()..];
                s = &after[cin_skipcomment_offset(after, hash_comment)..];
                matched = true;
                break;
            }
        }
        if !matched {
            break;
        }
    }

    if cin_starts_with_bytes(s, b"enum", &is_id) {
        return true;
    }

    cin_is_compound_init_bytes(s, hash_comment, is_compound_id)
}

/// Recognize enumerations: "[typedef] [static|public|protected|private] enum"
/// and structure or compound literal initialization.
fn cin_isinit() -> bool {
    // SAFETY: `curbuf` and cursor line are initialized.
    unsafe {
        cin_isinit_bytes(
            cstr_bytes(retired::get_cursor_line_ptr()),
            curbuf_hash_comment(),
            |b| retired::vim_isIDc(i32::from(b)),
            |b| retired::vim_isIDc(i32::from(b as i8)),
        )
    }
}

fn cin_iscase_bytes(
    bytes: &[u8],
    strict: bool,
    hash_comment: bool,
    is_id: impl Fn(u8) -> bool,
) -> bool {
    let s = &bytes[cin_skipcomment_offset(bytes, hash_comment)..];
    if cin_starts_with_bytes(s, b"case", &is_id) {
        let mut i = 4usize;
        while i < s.len() {
            i += cin_skipcomment_offset(&s[i..], hash_comment);
            if i >= s.len() {
                break;
            }
            if s[i] == b':' {
                if s.get(i + 1) == Some(&b':') {
                    // skip over "::" for C++
                    i += 1;
                } else {
                    return true;
                }
            }
            if s[i] == b'\'' && s.get(i + 1).is_some() && s.get(i + 2) == Some(&b'\'') {
                i += 2; // skip over ':'
            } else if s[i] == b'/' && matches!(s.get(i + 1), Some(b'*' | b'/')) {
                return false; // stop at comment
            } else if s[i] == b'"' {
                // JS etc.
                // Not strict: there can't be a ':' in "case xx", stop at string.
                return !strict;
            }
            i += 1;
        }
        return false;
    }

    cin_isdefault_bytes(s, hash_comment)
}

/// Recognize a switch label: "case .*:" or "default:".
fn cin_iscase(s: &[u8], strict: bool) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `vim_isIDc` table are initialized.
    unsafe {
        cin_iscase_bytes(s, strict, curbuf_hash_comment(), |b| {
            retired::vim_isIDc(i32::from(b))
        })
    }
}

fn cin_isdefault_bytes(bytes: &[u8], hash_comment: bool) -> bool {
    let Some(rest) = bytes.strip_prefix(b"default") else {
        return false;
    };
    let rest = &rest[cin_skipcomment_offset(rest, hash_comment)..];
    rest.first() == Some(&b':') && rest.get(1) != Some(&b':')
}

fn cin_isscopedecl_bytes(bytes: &[u8], cinscopedecls: &[u8], hash_comment: bool) -> bool {
    let s = &bytes[cin_skipcomment_offset(bytes, hash_comment)..];
    any_comma_option_part(cinscopedecls, |decl| {
        cin_isscopedecl_match(s, decl, hash_comment)
    })
}

/// Recognize a scope declaration label from the 'cinscopedecls' option.
fn cin_isscopedecl(p: &[u8]) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `B_P_CINSD` are initialized.
    unsafe {
        let cinsd = load::<*mut u8>(*retired::curbuf(), retired::B_P_CINSD);
        cin_isscopedecl_bytes(p, cstr_bytes(cinsd), curbuf_hash_comment())
    }
}

fn cin_is_cpp_namespace_bytes(
    bytes: &[u8],
    hash_comment: bool,
    is_word: impl Fn(u8) -> bool,
) -> bool {
    let mut has_name = false;
    let mut has_name_start = false;

    let mut s = &bytes[cin_skipcomment_offset(bytes, hash_comment)..];

    // skip over "inline" and "export" in any order
    loop {
        let after = if let Some(a) = s.strip_prefix(b"inline") {
            a
        } else if let Some(a) = s.strip_prefix(b"export") {
            a
        } else {
            break;
        };
        if after.first().copied().is_some_and(&is_word) {
            break;
        }
        let after = skipwhite_bytes(after);
        s = &after[cin_skipcomment_offset(after, hash_comment)..];
    }

    let Some(after) = s.strip_prefix(b"namespace") else {
        return false;
    };
    if after.first().copied().is_some_and(&is_word) {
        return false;
    }

    let after = skipwhite_bytes(after);
    let mut p = &after[cin_skipcomment_offset(after, hash_comment)..];
    while let Some(&b) = p.first() {
        if white(b) {
            has_name = true; // found end of a name
            let a = skipwhite_bytes(p);
            p = &a[cin_skipcomment_offset(a, hash_comment)..];
        } else if b == b'{' {
            break;
        } else if is_word(b) {
            has_name_start = true;
            if has_name {
                return false; // word character after skipping past name
            }
            p = &p[1..];
        } else if p.starts_with(b"::") && p.get(2).copied().is_some_and(&is_word) {
            if !has_name_start || has_name {
                return false;
            }
            // C++ 17 nested namespace
            p = &p[3..];
        } else {
            return false;
        }
    }
    true
}

/// Recognize a "namespace" scope declaration.
fn cin_is_cpp_namespace(s: &[u8]) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `vim_iswordc` tables are initialized.
    unsafe {
        cin_is_cpp_namespace_bytes(s, curbuf_hash_comment(), |b| {
            retired::vim_iswordc(i32::from(b))
        })
    }
}

fn after_label_offset(
    bytes: &[u8],
    hash_comment: bool,
    is_id: impl Fn(u8) -> bool,
) -> Option<usize> {
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b':' {
            if bytes.get(i + 1) == Some(&b':') {
                // skip over "::" for C++
                i += 1;
            } else if !cin_iscase_bytes(&bytes[i + 1..], false, hash_comment, &is_id) {
                break;
            }
        } else if bytes[i] == b'\''
            && bytes.get(i + 1).is_some()
            && bytes.get(i + 2) == Some(&b'\'')
        {
            i += 2; // skip over 'x'
        }
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }
    let next = i + 1 + cin_skipcomment_offset(&bytes[i + 1..], hash_comment);
    (next < bytes.len()).then_some(next)
}

/// Return a pointer to the first non-empty non-comment character after a ':'.
/// Return NULL if not found.
unsafe fn after_label(l: *const u8) -> *const u8 {
    // SAFETY: `l` is a valid NUL-terminated line and `curbuf` is initialized.
    unsafe {
        match after_label_offset(cstr_bytes(l), curbuf_hash_comment(), |b| {
            retired::vim_isIDc(i32::from(b))
        }) {
            Some(off) => l.add(off),
            None => ptr::null(),
        }
    }
}

/// Get indent of line "lnum", skipping a label.
/// Return 0 if there is nothing after the label.
fn get_indent_nolabel(lnum: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let l: *const u8 = retired::ml_get(lnum);
        let p = after_label(l);
        if p.is_null() {
            return 0;
        }

        let mut fp = Position {
            line: lnum,
            col: p.offset_from(l) as i32,
            extra: 0,
        };
        {
            let mut col = 0;
            retired::getvcol(
                *retired::curwin(),
                &raw mut fp,
                &raw mut col,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            col
        }
    }
}

/// Find indent for line "lnum", ignoring any case or jump label.
/// Also return a pointer to the text (after the label) in "pp".
unsafe fn skip_label(lnum: i32, pp: *mut *const u8) -> i32 {
    unsafe {
        let amount;
        let cursor_save = *cursor();
        (*cursor()).line = lnum;
        let mut l: *const u8 = retired::get_cursor_line_ptr();
        // XXX
        if cin_iscase(cstr_bytes(l), false) || cin_isscopedecl(cstr_bytes(l)) || cin_islabel() {
            amount = get_indent_nolabel(lnum);
            l = after_label(retired::get_cursor_line_ptr());
            if l.is_null() {
                // just in case
                l = retired::get_cursor_line_ptr();
            }
        } else {
            amount = retired::get_indent();
            l = retired::get_cursor_line_ptr();
        }
        *pp = l;

        *cursor() = cursor_save;
        amount
    }
}

fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
/// Whether the non-empty line ends in a backslash.
fn ends_in_backslash(line: &[u8]) -> bool {
    ends_in_backslash_bytes(line)
}
pub(crate) fn line_count() -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and `curbuf` is initialized.
    unsafe {
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
            .read(reovim_state::typed_refs::buf::LINES)
    }
}

fn cin_first_id_col(bytes: &[u8], hash_comment: bool, is_id: impl Fn(u8) -> bool) -> Option<usize> {
    let mut i = skipwhite_offset(bytes);
    let mut len = skiptowhite_offset(&bytes[i..]);
    if len == 6 && bytes[i..].starts_with(b"static") {
        i += 6;
        i += skipwhite_offset(&bytes[i..]);
        len = skiptowhite_offset(&bytes[i..]);
    }
    if len == 6 && bytes[i..].starts_with(b"struct") {
        i += 6;
        i += skipwhite_offset(&bytes[i..]);
    } else if len == 4 && bytes[i..].starts_with(b"enum") {
        i += 4;
        i += skipwhite_offset(&bytes[i..]);
    } else if (len == 8 && bytes[i..].starts_with(b"unsigned"))
        || (len == 6 && bytes[i..].starts_with(b"signed"))
    {
        let s_idx = i + len + skipwhite_offset(&bytes[i + len..]);
        let s = &bytes[s_idx..];
        let is_int_type = (s.starts_with(b"int") && s.get(3).copied().is_some_and(white))
            || (s.starts_with(b"long") && s.get(4).copied().is_some_and(white))
            || (s.starts_with(b"short") && s.get(5).copied().is_some_and(white))
            || (s.starts_with(b"char") && s.get(4).copied().is_some_and(white));
        if is_int_type {
            i = s_idx;
        }
    }
    let mut id_len = 0usize;
    while bytes.get(i + id_len).copied().is_some_and(&is_id) {
        id_len += 1;
    }
    if id_len == 0
        || !bytes.get(i + id_len).copied().is_some_and(white)
        || cin_nocode_bytes(&bytes[i..], hash_comment)
    {
        return None;
    }
    i += id_len;
    i += skipwhite_offset(&bytes[i..]);
    Some(i)
}

/// Return the indent of the first variable name after a type in a declaration.
///  int        a,          indent of "a"
///  static struct foo    b,        indent of "b"
///  enum bla    c,     indent of "c"
/// Returns zero when it doesn't look like a declaration.
fn cin_first_id_amount() -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and `curwin`/`curbuf` are initialized.
    unsafe {
        let line: *const u8 = retired::get_cursor_line_ptr();
        let Some(col) = cin_first_id_col(cstr_bytes(line), curbuf_hash_comment(), |b| {
            retired::vim_isIDc(i32::from(b))
        }) else {
            return 0;
        };

        let mut fp = Position {
            line: (*cursor()).line,
            col: col as i32,
            extra: 0,
        };
        {
            let mut col = 0;
            retired::getvcol(
                *retired::curwin(),
                &raw mut fp,
                &raw mut col,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            col
        }
    }
}

fn cin_get_equal_col(bytes: &[u8], hash_comment: bool) -> Option<usize> {
    let mut i = 0usize;
    while i < bytes.len() && !b"=;{}\"'".contains(&bytes[i]) {
        if is_c_comment_start(&bytes[i..]) {
            // ignore comments
            i += cin_skipcomment_offset(&bytes[i..], hash_comment);
        } else {
            i += 1;
        }
    }
    if bytes.get(i) != Some(&b'=') {
        return None;
    }

    i += 1;
    i += skipwhite_offset(&bytes[i..]);
    if cin_nocode_bytes(&bytes[i..], hash_comment) {
        return None;
    }

    if bytes.get(i) == Some(&b'"') {
        // nice alignment for continued strings
        i += 1;
    }
    Some(i)
}

/// Return the indent of the first non-blank after an equal sign.
///       char *foo = "here";
/// Return zero if no (useful) equal sign found.
/// Return -1 if the line above "lnum" ends in a backslash.
///      foo = "asdf\
///      asdf\
///      here";
fn cin_get_equal_amount(lnum: i32) -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and `lnum` is valid in `curbuf`.
    unsafe {
        if lnum > 1 && ends_in_backslash(cstr_bytes(retired::ml_get(lnum - 1))) {
            return -1;
        }

        let line: *const u8 = retired::ml_get(lnum);
        let Some(col) = cin_get_equal_col(cstr_bytes(line), curbuf_hash_comment()) else {
            return 0;
        };

        let mut fp = Position {
            line: lnum,
            col: col as i32,
            extra: 0,
        };
        {
            let mut col = 0;
            retired::getvcol(
                *retired::curwin(),
                &raw mut fp,
                &raw mut col,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            col
        }
    }
}

/// Recognize a preprocessor statement: Any line that starts with '#'.
/// # Safety
/// Pointers and host state satisfy the corresponding editor ABI contract.
pub unsafe extern "C-unwind" fn cin_ispreproc(s: *const u8) -> i32 {
    // SAFETY: `s` is a valid NUL-terminated line.
    unsafe { i32::from(cin_ispreproc_bytes(cstr_bytes(s))) }
}
pub use self::cin_ispreproc as reovim_cin_ispreproc;

/// Return true if line "*pp" at "*lnump" is a preprocessor statement or a
/// continuation line of a preprocessor statement.  Decrease "*lnump" to the
/// start and return the line in "*pp".
/// Put the amount of indent in "*amount".
unsafe fn cin_ispreproc_cont(pp: *mut *const u8, lnump: *mut i32, amount: *mut i32) -> i32 {
    unsafe {
        let mut line = *pp;
        let mut lnum = *lnump;
        let mut retval = 0;
        let mut candidate_amount = *amount;

        if ends_in_backslash(cstr_bytes(line)) {
            candidate_amount = retired::get_indent_lnum(lnum);
        }

        loop {
            if cin_ispreproc(line) != 0 {
                retval = 1;
                *lnump = lnum;
                break;
            }
            if lnum == 1 {
                break;
            }
            lnum -= 1;
            line = retired::ml_get(lnum);
            if !ends_in_backslash(cstr_bytes(line)) {
                break;
            }
        }

        if lnum != *lnump {
            *pp = retired::ml_get(*lnump);
        }
        if retval != 0 {
            *amount = candidate_amount;
        }
        retval
    }
}

fn cin_isterminated_bytes(
    bytes: &[u8],
    incl_open: bool,
    incl_comma: bool,
    hash_comment: bool,
    is_id: impl Fn(u8) -> bool,
) -> u8 {
    let mut found_start = 0u8;
    let mut n_open = 0u32;
    let mut is_else = false;

    let mut i = cin_skipcomment_offset(bytes, hash_comment);
    let rest = &bytes[i..];

    if rest.first() == Some(&b'{')
        || (rest.first() == Some(&b'}') && !cin_iselse_bytes(rest, hash_comment, &is_id))
    {
        found_start = rest[0];
    }

    if found_start == 0 {
        is_else = cin_iselse_bytes(rest, hash_comment, &is_id);
    }

    while i < bytes.len() {
        // skip over comments, "" strings and 'c'haracters
        i += cin_skipcomment_offset(&bytes[i..], hash_comment);
        if i >= bytes.len() {
            break;
        }
        i = (i as isize + skip_string_offset(&bytes[i..])) as usize;
        let b = bytes[i];
        if b == b'}' && n_open > 0 {
            n_open -= 1;
        }
        if (!is_else || n_open == 0)
            && (b == b';' || b == b'}' || (incl_comma && b == b','))
            && cin_nocode_bytes(&bytes[i + 1..], hash_comment)
        {
            return b;
        } else if b == b'{' {
            if incl_open && cin_nocode_bytes(&bytes[i + 1..], hash_comment) {
                return b;
            }
            n_open += 1;
        }

        i += 1;
    }
    found_start
}

/// Recognize a line that starts with '{' or '}', or ends with ';', ',', '{' or '}'.
/// Don't consider "} else" a terminated line.
/// If a line begins with an "else", only consider it terminated if no unmatched
/// opening braces follow (handle "else { foo();" correctly).
/// Return the character terminating the line (ending char's have precedence if
/// both apply in order to determine initializations).
fn cin_isterminated(s: &[u8], incl_open: i32, incl_comma: i32) -> i8 {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `vim_isIDc` table are initialized.
    unsafe {
        cin_isterminated_bytes(
            s,
            incl_open != 0,
            incl_comma != 0,
            curbuf_hash_comment(),
            |b| retired::vim_isIDc(i32::from(b)),
        ) as i8
    }
}

/// Recognizes the basic picture of a function declaration -- it needs to
/// have an open paren somewhere and a close paren at the end of the line and
/// no semicolons anywhere.
/// When a line ends in a comma we continue looking in the next line.
/// "sp" points to a string with the line.  When looking at other lines it must
/// be restored to the line.  When it's NULL fetch lines here.
/// Pure Safe Rust scanner for `cin_isfuncdecl`: checks whether the lines starting at
/// `(start_lnum, initial_line)` form a C/C++ function declaration parameter list.
/// Returns `(matched, final_lnum)` so the caller knows whether `ml_get` moved off `first_lnum`.
fn scan_cin_funcdecl_bytes<'a>(
    initial_line: &'a [u8],
    start_lnum: i32,
    first_lnum: i32,
    total_lines: i32,
    hash_comment: bool,
    get_line: impl Fn(i32) -> &'a [u8],
) -> (bool, i32) {
    let mut lnum = start_lnum;
    let mut line = initial_line;

    // Ignore line starting with #.
    if cin_ispreproc_bytes(line) {
        return (false, lnum);
    }

    let mut idx = 0usize;
    while idx < line.len() && !matches!(line[idx], b'(' | b';' | b'\'' | b'"') {
        if is_c_comment_start(&line[idx..]) {
            idx += cin_skipcomment_offset(&line[idx..], hash_comment);
        } else if line[idx] == b':' {
            if line.get(idx + 1) == Some(&b':') {
                idx += 2;
            } else {
                // Avoid mistaking C++ constructor initializer (`A::A()\n : a(0)`) for a funcdecl.
                return (false, lnum);
            }
        } else {
            idx += 1;
        }
    }
    if line.get(idx) != Some(&b'(') {
        return (false, lnum);
    }

    let mut retval = false;
    let mut just_started = true;
    while idx < line.len() && !matches!(line[idx], b';' | b'\'' | b'"') {
        if line[idx] == b')' && cin_nocode_bytes(&line[idx + 1..], hash_comment) {
            // ')' at the end: verify previous line does not end in a backslash continuation.
            lnum = first_lnum - 1;
            let prev = get_line(lnum);
            if !ends_in_backslash_bytes(prev) {
                retval = true;
            }
            break;
        }
        if (line[idx] == b',' && cin_nocode_bytes(&line[idx + 1..], hash_comment))
            || idx + 1 >= line.len()
            || cin_nocode_bytes(&line[idx..], hash_comment)
        {
            let comma = line[idx] == b',';
            loop {
                if lnum >= total_lines {
                    break;
                }
                lnum += 1;
                line = get_line(lnum);
                if !cin_ispreproc_bytes(line) {
                    break;
                }
            }
            if lnum >= total_lines {
                break;
            }
            idx = skipwhite_offset(line);
            if !just_started && (!comma && !matches!(line.get(idx), Some(b',' | b')'))) {
                break;
            }
            just_started = false;
        } else if is_c_comment_start(&line[idx..]) {
            idx += cin_skipcomment_offset(&line[idx..], hash_comment);
        } else {
            idx += 1;
            just_started = false;
        }
    }

    (retval, lnum)
}

/// "first_lnum" is where we start looking.
/// "min_lnum" is the line before which we will not be looking.
unsafe fn cin_isfuncdecl(sp: *mut *const u8, first_lnum: i32, min_lnum: i32) -> i32 {
    unsafe {
        let mut lnum = first_lnum;
        let save_lnum = (*cursor()).line;

        let mut s: *const u8 = if sp.is_null() {
            retired::ml_get(lnum)
        } else {
            *sp
        };

        (*cursor()).line = lnum;
        if find_last_paren(cstr_bytes(s), b'(' as i8, b')' as i8) != 0
            && let Some(trypos) = find_match_paren(
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                    .read(reovim_state::typed_refs::buf::IND_MAXPAREN),
            )
        {
            lnum = trypos.line;
            if lnum < min_lnum {
                (*cursor()).line = save_lnum;
                return 0;
            }
            s = retired::ml_get(lnum);
        }
        (*cursor()).line = save_lnum;

        let hash_comment = curbuf_hash_comment();
        let total_lines = line_count();
        let (matched, final_lnum) = scan_cin_funcdecl_bytes(
            cstr_bytes(s),
            lnum,
            first_lnum,
            total_lines,
            hash_comment,
            |n| cstr_bytes(retired::ml_get(n)),
        );

        if final_lnum != first_lnum && !sp.is_null() {
            *sp = retired::ml_get(first_lnum);
        }

        i32::from(matched)
    }
}

fn cin_isif(p: &[u8]) -> i32 {
    // SAFETY: Single-threaded editor runtime; `vim_isIDc` table is initialized.
    unsafe { i32::from(cin_isif_bytes(p, |b| retired::vim_isIDc(i32::from(b)))) }
}

fn cin_iselse(p: &[u8]) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `vim_isIDc` table are initialized.
    unsafe {
        i32::from(cin_iselse_bytes(p, curbuf_hash_comment(), |b| {
            retired::vim_isIDc(i32::from(b))
        }))
    }
}

fn cin_isdo(p: &[u8]) -> i32 {
    // SAFETY: Single-threaded editor runtime; `vim_isIDc` table is initialized.
    unsafe { i32::from(cin_isdo_bytes(p, |b| retired::vim_isIDc(i32::from(b)))) }
}

/// Check if this is a "while" that should have a matching "do".
/// We only accept a "while (condition) ;", with only white space between the
/// ')' and ';'. The condition may be spread over several lines.
fn cin_iswhileofdo(p: &[u8], lnum: i32) -> i32 {
    let hash_comment = curbuf_hash_comment();
    let mut rest = &p[cin_skipcomment_offset(p, hash_comment)..];
    if let Some(after_brace) = rest.strip_prefix(b"}") {
        // accept "} while (cond);"
        rest = &after_brace[cin_skipcomment_offset(after_brace, hash_comment)..];
    }
    if cin_starts_with(rest, b"while") == 0 {
        return 0;
    }
    // SAFETY: Single-threaded editor runtime; `curwin`/`curbuf` and cursor are live.
    unsafe {
        let mut retval = 0;
        let cursor_save = *cursor();
        (*cursor()).line = lnum;
        (*cursor()).col = 0;
        let line_bytes = cstr_bytes(retired::get_cursor_line_ptr());
        // skip any '}', until the 'w' of the "while"
        (*cursor()).col = find_byte_or_len(line_bytes, b'w') as i32;
        let trypos = retired::findmatchlimit(
            ptr::null_mut(),
            0,
            0,
            i64::from(
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                    .read(reovim_state::typed_refs::buf::IND_MAXPAREN),
            ),
        );
        if !trypos.is_null() && *cin_skipcomment(retired::ml_get_pos(trypos).add(1)) == b';' {
            retval = 1;
        }
        *cursor() = cursor_save;
        retval
    }
}

fn cin_is_if_for_while_before_offset_bytes(
    line: &[u8],
    mut offset: usize,
    is_id: impl Fn(u8) -> bool,
) -> Option<usize> {
    if offset < 2 {
        return None;
    }
    offset -= 1;
    while offset > 2 && line.get(offset).copied().is_some_and(white) {
        offset -= 1;
    }

    let matched = if let Some(pos) = offset.checked_sub(1)
        && line.get(pos..).is_some_and(|s| s.starts_with(b"if"))
    {
        pos
    } else if let Some(pos) = offset.checked_sub(2)
        && line.get(pos..).is_some_and(|s| s.starts_with(b"for"))
    {
        pos
    } else if let Some(pos) = offset.checked_sub(4)
        && line.get(pos..).is_some_and(|s| s.starts_with(b"while"))
    {
        pos
    } else {
        return None;
    };

    if matched == 0 || !is_id(line[matched - 1]) {
        Some(matched)
    } else {
        None
    }
}

/// Check whether in "p" there is an "if", "for" or "while" before "*poffset".
/// Return 0 if there is none.
/// Otherwise return !0 and update "*poffset" to point to the place where the
/// string was found.
fn cin_is_if_for_while_before_offset(line: &[u8], poffset: &mut i32) -> i32 {
    let Ok(offset) = usize::try_from(*poffset) else {
        return 0;
    };
    // SAFETY: Single-threaded editor runtime; `vim_isIDc` table is initialized.
    let found = unsafe {
        cin_is_if_for_while_before_offset_bytes(line, offset, |b| retired::vim_isIDc(i32::from(b)))
    };
    if let Some(found) = found {
        *poffset = found as i32;
        1
    } else {
        0
    }
}

/// Return true if we are at the end of a do-while.
///    do
///       nothing;
///    while (foo
///        && bar);  <-- here
/// Adjust the cursor to the line with "while".
fn cin_iswhileofdo_end(terminated: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        if terminated != i32::from(b';') {
            // there must be a ';' at the end
            return 0;
        }

        let mut line: *const u8 = retired::get_cursor_line_ptr();
        let mut p = line;
        while *p != 0 {
            p = cin_skipcomment(p);
            if *p == b')' {
                let mut s = skipwhite(p.add(1));
                if *s == b';' && cin_nocode(cstr_bytes(s.add(1))) != 0 {
                    // Found ");" at end of the line, now check there is "while"
                    // before the matching '('.  XXX
                    let i = p.offset_from(line) as i32;
                    (*cursor()).col = i;
                    if let Some(trypos) = find_match_paren(
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                            .read(reovim_state::typed_refs::buf::IND_MAXPAREN),
                    ) {
                        s = cin_skipcomment(retired::ml_get(trypos.line));
                        if *s == b'}' {
                            // accept "} while (cond);"
                            s = cin_skipcomment(s.add(1));
                        }
                        if cin_starts_with(cstr_bytes(s), b"while") != 0 {
                            (*cursor()).line = trypos.line;
                            return 1;
                        }
                    }

                    // Searching may have made "line" invalid, get it again.
                    line = retired::get_cursor_line_ptr();
                    p = line.offset(i as isize);
                }
            }
            if *p != 0 {
                p = p.add(1);
            }
        }
        0
    }
}

fn cin_isbreak(p: &[u8]) -> i32 {
    // SAFETY: Single-threaded editor runtime; `vim_isIDc` table is initialized.
    unsafe { i32::from(cin_isbreak_bytes(p, |b| retired::vim_isIDc(i32::from(b)))) }
}

/// Return true when "s" starts with "word" and then a non-ID character.
fn cin_starts_with(s: &[u8], word: &[u8]) -> i32 {
    // SAFETY: Single-threaded editor runtime; `vim_isIDc` table is initialized.
    unsafe {
        i32::from(cin_starts_with_bytes(s, word, |b| {
            retired::vim_isIDc(i32::from(b))
        }))
    }
}

/// Find result cache for cpp_baseclass (cpp_baseclass_cache_T).
#[repr(C)]
pub struct BaseclassCache {
    found: i32,
    lnum: i32,
    col: i32,
}

/// Pure Safe Rust scanner for `cin_is_cpp_baseclass`: determines whether `cursor_lnum` is a
/// C++ base-class list or constructor initializer, updating `cached` in place.
fn scan_cpp_baseclass_bytes<'a>(
    cached: &mut BaseclassCache,
    cursor_lnum: i32,
    cursor_line: &'a [u8],
    hash_comment: bool,
    is_id: impl Fn(u8) -> bool,
    get_line: impl Fn(i32) -> &'a [u8],
) -> bool {
    if cached.lnum <= cursor_lnum {
        return cached.found != 0;
    }

    cached.col = 0;

    let trimmed = skipwhite_bytes(cursor_line);
    if trimmed.first() == Some(&b'#') {
        // skip #define FOO x ? (x) : x
        return false;
    }
    if cin_skipcomment_offset(trimmed, hash_comment) == trimmed.len() {
        return false;
    }

    let mut lnum = cursor_lnum;
    while lnum > 1 {
        if cin_line_has_stmt_boundary(get_line(lnum - 1), hash_comment) {
            break;
        }
        lnum -= 1;
    }

    cached.lnum = lnum;
    let mut line = get_line(lnum);
    let mut idx = 0usize;
    let mut cpp_base_class = false;
    let mut lookfor_ctor_init = false;
    let mut class_or_struct = false;

    loop {
        if idx >= line.len() {
            if lnum == cursor_lnum {
                break;
            }
            lnum += 1;
            line = get_line(lnum);
            idx = 0;
        }
        if idx == 0 {
            if cin_iscase_bytes(line, false, hash_comment, &is_id) {
                break;
            }
            idx = cin_skipcomment_offset(line, hash_comment);
            if idx >= line.len() {
                continue;
            }
        }

        let b = line[idx];
        if b == b'"' || (b == b'R' && line.get(idx + 1) == Some(&b'"')) {
            let skip = skip_string_offset(&line[idx..]);
            idx = (idx as isize + skip + 1).clamp(0, line.len() as isize) as usize;
        } else if b == b':' {
            if line.get(idx + 1) == Some(&b':') {
                lookfor_ctor_init = false;
                idx += 2;
                idx += cin_skipcomment_offset(&line[idx..], hash_comment);
            } else if lookfor_ctor_init || class_or_struct {
                cpp_base_class = true;
                lookfor_ctor_init = false;
                class_or_struct = false;
                cached.col = 0;
                idx += 1;
                idx += cin_skipcomment_offset(&line[idx..], hash_comment);
            } else {
                idx += 1;
                idx += cin_skipcomment_offset(&line[idx..], hash_comment);
            }
        } else if cin_starts_with_bytes(&line[idx..], b"class", &is_id)
            || cin_starts_with_bytes(&line[idx..], b"struct", &is_id)
        {
            class_or_struct = true;
            lookfor_ctor_init = false;
            idx += if b == b'c' { 5 } else { 6 };
            idx += cin_skipcomment_offset(&line[idx..], hash_comment);
        } else {
            if matches!(b, b'{' | b'}' | b';') {
                cpp_base_class = false;
                lookfor_ctor_init = false;
                class_or_struct = false;
            } else if b == b')' {
                class_or_struct = false;
                lookfor_ctor_init = true;
            } else if b == b'?' {
                // Avoid seeing '() :' after '?' as constructor init.
                return false;
            } else if !is_id(b) {
                class_or_struct = false;
                lookfor_ctor_init = false;
            } else if cached.col == 0 {
                lookfor_ctor_init = false;
                if cpp_base_class {
                    cached.col = idx as i32;
                }
            }

            if lnum == cursor_lnum && b == b',' && cin_nocode_bytes(&line[idx + 1..], hash_comment)
            {
                cached.col = 0;
            }

            idx += 1;
            idx += cin_skipcomment_offset(&line[idx..], hash_comment);
        }
    }

    cached.found = i32::from(cpp_base_class);
    if cpp_base_class {
        cached.lnum = lnum;
    }
    cpp_base_class
}

/// Return true if the current line is a C++ base class declaration or
/// constructor initialization; the position of the first item is cached.
fn cin_is_cpp_baseclass(cached: &mut BaseclassCache) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin`/`curbuf` and `vim_isIDc` are initialized.
    unsafe {
        let cursor_lnum = (*cursor()).line;
        let cursor_line = cstr_bytes(retired::get_cursor_line_ptr());
        let hash_comment = curbuf_hash_comment();
        let found = scan_cpp_baseclass_bytes(
            cached,
            cursor_lnum,
            cursor_line,
            hash_comment,
            |b| retired::vim_isIDc(i32::from(b)),
            |n| cstr_bytes(retired::ml_get(n)),
        );
        i32::from(found)
    }
}

fn get_baseclass_amount(col: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let mut amount;
        let base: i32 = load(*retired::curbuf(), retired::B_IND_CPP_BASECLASS);

        if col == 0 {
            amount = retired::get_indent();
            if find_last_paren(
                cstr_bytes(retired::get_cursor_line_ptr()),
                b'(' as i8,
                b')' as i8,
            ) != 0
                && let Some(trypos) = find_match_paren(
                    reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                        .read(reovim_state::typed_refs::buf::IND_MAXPAREN),
                )
            {
                amount = retired::get_indent_lnum(trypos.line); // XXX
            }
            if cin_ends_in(cstr_bytes(retired::get_cursor_line_ptr()), b",") == 0 {
                amount += base;
            }
        } else {
            (*cursor()).col = col;
            amount = {
                let mut col = 0;
                retired::getvcol(
                    *retired::curwin(),
                    cursor(),
                    &raw mut col,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                col
            };
        }
        if amount < base {
            amount = base;
        }
        amount
    }
}

fn cin_ends_in_bytes(bytes: &[u8], find: &[u8], hash_comment: bool) -> bool {
    let mut i = 0usize;
    while i < bytes.len() {
        i += cin_skipcomment_offset(&bytes[i..], hash_comment);
        if bytes[i..].starts_with(find) {
            let after = skipwhite_bytes(&bytes[i + find.len()..]);
            if cin_nocode_bytes(after, hash_comment) {
                return true;
            }
        }
        if i < bytes.len() {
            i += 1;
        }
    }
    false
}

/// Return true if string "s" ends with the string "find", possibly followed by
/// white space and comments.  Skip strings and comments.
fn cin_ends_in(s: &[u8], find: &[u8]) -> i32 {
    i32::from(cin_ends_in_bytes(s, find, curbuf_hash_comment()))
}

fn cin_is_cpp_extern_c_bytes(
    bytes: &[u8],
    hash_comment: bool,
    is_word: impl Fn(u8) -> bool,
) -> bool {
    let mut has_string_literal = false;

    let s = &bytes[cin_skipcomment_offset(bytes, hash_comment)..];
    let Some(after) = s.strip_prefix(b"extern") else {
        return false;
    };
    if after.first().copied().is_some_and(&is_word) {
        return false;
    }

    let after = skipwhite_bytes(after);
    let mut p = &after[cin_skipcomment_offset(after, hash_comment)..];
    while let Some(&b) = p.first() {
        if white(b) {
            let a = skipwhite_bytes(p);
            p = &a[cin_skipcomment_offset(a, hash_comment)..];
        } else if b == b'{' {
            break;
        } else if let Some(rest) = p.strip_prefix(b"\"C\"") {
            if has_string_literal {
                return false;
            }
            has_string_literal = true;
            p = rest;
        } else if let Some(rest) = p.strip_prefix(b"\"C++\"") {
            if has_string_literal {
                return false;
            }
            has_string_literal = true;
            p = rest;
        } else {
            return false;
        }
    }
    has_string_literal
}

/// Recognize a `extern "C"` or `extern "C++"` linkage specifications.
fn cin_is_cpp_extern_c(s: &[u8]) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `vim_iswordc` are initialized.
    unsafe {
        i32::from(cin_is_cpp_extern_c_bytes(s, curbuf_hash_comment(), |b| {
            retired::vim_iswordc(i32::from(b))
        }))
    }
}

fn cin_skip2pos_offset(bytes: &[u8], target_col: usize, hash_comment: bool) -> usize {
    let mut i = 0usize;
    while i < bytes.len() && i < target_col {
        if is_c_comment_start(&bytes[i..]) {
            i += cin_skipcomment_offset(&bytes[i..], hash_comment);
        } else {
            let adv = skip_string_offset(&bytes[i..]);
            if adv == 0 {
                i += 1;
            } else {
                i = (i as isize + adv) as usize;
            }
        }
    }
    i
}

/// Return the column of the first non-comment/string text up to "trypos".
fn cin_skip2pos(trypos: &Position) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` is initialized and `trypos.line` is valid.
    unsafe {
        let line: *const u8 = retired::ml_get(trypos.line);
        let Ok(target_col) = usize::try_from(trypos.col) else {
            return 0;
        };
        cin_skip2pos_offset(cstr_bytes(line), target_col, curbuf_hash_comment()) as i32
    }
}

/// Find the '{' at the start of the block we are in.
/// Return NULL if no match found.
/// Ignore a '{' that is in a comment, makes indenting the next three lines work.
fn find_start_brace() -> Option<Position> {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let cursor_save = *cursor();
        let mut trypos: Option<Position>;
        loop {
            let found = retired::findmatchlimit(ptr::null_mut(), i32::from(b'{'), FM_BLOCKSTOP, 0);
            if found.is_null() {
                trypos = None;
                break;
            }
            let pos_val = *found; // copy pos_T, next findmatch will change it
            trypos = Some(pos_val);
            *cursor() = pos_val;
            let mut pos = None;
            // ignore the { if it's in a // or / *  * / comment
            if cin_skip2pos(&pos_val) == pos_val.col {
                pos = ind_find_start_cors(None);
                if pos.is_none() {
                    break;
                }
            }
            if let Some(p) = pos {
                *cursor() = p;
            }
        }
        *cursor() = cursor_save;
        trypos
    }
}

/// Find the matching '(', ignoring it if it is in a comment.
/// @returns None or the found match.
fn find_match_paren(ind_maxparen: i32) -> Option<Position> {
    find_match_char(b'(' as i8, ind_maxparen)
}

fn find_match_char(c: i8, ind_maxparen: i32) -> Option<Position> {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let cursor_save = *cursor();
        let mut ind_maxp_wk = ind_maxparen;
        let mut trypos: Option<Position>;
        loop {
            let found = retired::findmatchlimit(
                ptr::null_mut(),
                i32::from(c as u8),
                0,
                i64::from(ind_maxp_wk),
            );
            if found.is_null() {
                trypos = None;
            } else {
                let pos_val = *found;
                // check if the ( is in a // comment
                if cin_skip2pos(&pos_val) > pos_val.col {
                    ind_maxp_wk = ind_maxparen - (cursor_save.line - pos_val.line);
                    if ind_maxp_wk > 0 {
                        *cursor() = pos_val;
                        (*cursor()).col = 0;
                        continue;
                    }
                    trypos = None;
                } else {
                    trypos = Some(pos_val);
                    *cursor() = pos_val;
                    if let Some(trypos_wk) = ind_find_start_cors(None) {
                        ind_maxp_wk = ind_maxparen - (cursor_save.line - trypos_wk.line);
                        if ind_maxp_wk > 0 {
                            *cursor() = trypos_wk;
                            continue;
                        }
                        trypos = None;
                    }
                }
            }
            break;
        }
        *cursor() = cursor_save;
        trypos
    }
}

/// Find the matching '(', ignoring it if it is in a comment or before an
/// unmatched {.
/// @returns None or the found match.
fn find_match_paren_after_brace(ind_maxparen: i32) -> Option<Position> {
    let trypos = find_match_paren(ind_maxparen)?;
    let brace = find_start_brace();
    // If both an unmatched '(' and '{' is found.  Ignore the '('
    // position if the '{' is further down.
    if brace.is_some_and(|b| is_position_before(trypos, b)) {
        None
    } else {
        Some(trypos)
    }
}

/// Return ind_maxparen corrected for the difference in line number between the
/// cursor position and "startpos".  This makes sure that searching for a
/// matching paren above the cursor line doesn't find a match because of
/// looking a few lines further.
fn corr_ind_maxparen(startpos: &Position) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin`/`curbuf` and cursor are live.
    unsafe {
        let n = startpos.line - (*cursor()).line;
        let maxparen: i32 =
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .read(reovim_state::typed_refs::buf::IND_MAXPAREN);
        if n > 0 && n < maxparen / 2 {
            return maxparen - n;
        }
        maxparen
    }
}

fn find_last_paren_offset(bytes: &[u8], start: u8, end: u8, hash_comment: bool) -> Option<usize> {
    let mut found = None;
    let mut open_count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        i += cin_skipcomment_offset(&bytes[i..], hash_comment); // ignore parens in comments
        if i >= bytes.len() {
            break;
        }
        i = (i as isize + skip_string_offset(&bytes[i..])) as usize; // ignore parens in quotes
        let c = bytes[i];
        if c == start {
            open_count += 1;
        } else if c == end {
            if open_count > 0 {
                open_count -= 1;
            } else {
                found = Some(i);
            }
        }
        i += 1;
    }
    found
}

/// Set w_cursor.col to the column number of the last unmatched ')' or '{' in
/// line "l".  "l" must point to the start of the line.
fn find_last_paren(l: &[u8], start: i8, end: i8) -> i32 {
    let found = find_last_paren_offset(l, start as u8, end as u8, curbuf_hash_comment());
    // SAFETY: Single-threaded editor runtime; `curwin` cursor is live.
    unsafe {
        (*cursor()).col = found.map_or(0, |col| col as i32);
    }
    i32::from(found.is_some())
}

fn set_ind(buf: reovim_state::typed_refs::BufferRef, offset: usize, value: i32) {
    // SAFETY: `BufferRef` guarantees `buf` is a live `buf_T` with an `i32` indent field at `offset`.
    unsafe { *field::<i32>(buf.as_ptr(), offset) = value }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CinoOption {
    Level,
    OpenImag,
    NoBrace,
    FirstOpen,
    OpenExtra,
    CloseExtra,
    OpenLeftImag,
    JumpLabel,
    Case,
    CaseCode,
    CaseBreak,
    Param,
    FuncType,
    Comment,
    InComment,
    InComment2,
    CppBaseclass,
    Continuation,
    Unclosed,
    Unclosed2,
    UnclosedNoignore,
    UnclosedWrapped,
    UnclosedWhiteok,
    MatchingParen,
    ParenPrev,
    Maxparen,
    Maxcomment,
    Scopedecl,
    ScopedeclCode,
    Java,
    Js,
    KeepCaseLabel,
    HashComment,
    CppNamespace,
    IfForWhile,
    CppExternC,
    Pragma,
}

impl CinoOption {
    // When adding an entry here, also update the default 'cinoptions' in
    // doc/indent.txt, and add explanation for it!
    fn from_byte(b: u8) -> Option<Self> {
        Some(match b {
            b'>' => Self::Level,
            b'e' => Self::OpenImag,
            b'n' => Self::NoBrace,
            b'f' => Self::FirstOpen,
            b'{' => Self::OpenExtra,
            b'}' => Self::CloseExtra,
            b'^' => Self::OpenLeftImag,
            b'L' => Self::JumpLabel,
            b':' => Self::Case,
            b'=' => Self::CaseCode,
            b'b' => Self::CaseBreak,
            b'p' => Self::Param,
            b't' => Self::FuncType,
            b'/' => Self::Comment,
            b'c' => Self::InComment,
            b'C' => Self::InComment2,
            b'i' => Self::CppBaseclass,
            b'+' => Self::Continuation,
            b'(' => Self::Unclosed,
            b'u' => Self::Unclosed2,
            b'U' => Self::UnclosedNoignore,
            b'W' => Self::UnclosedWrapped,
            b'w' => Self::UnclosedWhiteok,
            b'm' => Self::MatchingParen,
            b'M' => Self::ParenPrev,
            b')' => Self::Maxparen,
            b'*' => Self::Maxcomment,
            b'g' => Self::Scopedecl,
            b'h' => Self::ScopedeclCode,
            b'j' => Self::Java,
            b'J' => Self::Js,
            b'l' => Self::KeepCaseLabel,
            b'#' => Self::HashComment,
            b'N' => Self::CppNamespace,
            b'k' => Self::IfForWhile,
            b'E' => Self::CppExternC,
            b'P' => Self::Pragma,
            _ => return None,
        })
    }

    fn buf_offset(self) -> usize {
        match self {
            Self::Level => retired::B_IND_LEVEL,
            Self::OpenImag => retired::B_IND_OPEN_IMAG,
            Self::NoBrace => retired::B_IND_NO_BRACE,
            Self::FirstOpen => retired::B_IND_FIRST_OPEN,
            Self::OpenExtra => retired::B_IND_OPEN_EXTRA,
            Self::CloseExtra => retired::B_IND_CLOSE_EXTRA,
            Self::OpenLeftImag => retired::B_IND_OPEN_LEFT_IMAG,
            Self::JumpLabel => retired::B_IND_JUMP_LABEL,
            Self::Case => retired::B_IND_CASE,
            Self::CaseCode => retired::B_IND_CASE_CODE,
            Self::CaseBreak => retired::B_IND_CASE_BREAK,
            Self::Param => retired::B_IND_PARAM,
            Self::FuncType => retired::B_IND_FUNC_TYPE,
            Self::Comment => retired::B_IND_COMMENT,
            Self::InComment => retired::B_IND_IN_COMMENT,
            Self::InComment2 => retired::B_IND_IN_COMMENT2,
            Self::CppBaseclass => retired::B_IND_CPP_BASECLASS,
            Self::Continuation => retired::B_IND_CONTINUATION,
            Self::Unclosed => retired::B_IND_UNCLOSED,
            Self::Unclosed2 => retired::B_IND_UNCLOSED2,
            Self::UnclosedNoignore => retired::B_IND_UNCLOSED_NOIGNORE,
            Self::UnclosedWrapped => retired::B_IND_UNCLOSED_WRAPPED,
            Self::UnclosedWhiteok => retired::B_IND_UNCLOSED_WHITEOK,
            Self::MatchingParen => retired::B_IND_MATCHING_PAREN,
            Self::ParenPrev => retired::B_IND_PAREN_PREV,
            Self::Maxparen => retired::B_IND_MAXPAREN,
            Self::Maxcomment => retired::B_IND_MAXCOMMENT,
            Self::Scopedecl => retired::B_IND_SCOPEDECL,
            Self::ScopedeclCode => retired::B_IND_SCOPEDECL_CODE,
            Self::Java => retired::B_IND_JAVA,
            Self::Js => retired::B_IND_JS,
            Self::KeepCaseLabel => retired::B_IND_KEEP_CASE_LABEL,
            Self::HashComment => retired::B_IND_HASH_COMMENT,
            Self::CppNamespace => retired::B_IND_CPP_NAMESPACE,
            Self::IfForWhile => retired::B_IND_IF_FOR_WHILE,
            Self::CppExternC => retired::B_IND_CPP_EXTERN_C,
            Self::Pragma => retired::B_IND_PRAGMA,
        }
    }
}

/// Pure Safe Rust parser for `'cinoptions'`, invoking `on_option` for each recognized option.
fn parse_cino_bytes(bytes: &[u8], sw: i32, mut on_option: impl FnMut(CinoOption, i32)) {
    let mut i = 0usize;
    while i < bytes.len() {
        let opt_byte = bytes[i];
        i += 1;
        let negative = bytes.get(i) == Some(&b'-');
        if negative {
            i += 1;
        }
        let digits_start = i;
        let (digits_val, digits_consumed) =
            reovim_base::text::getdigits_i32_bytes(&bytes[i..], true, 0);
        let mut n = i64::from(digits_val);
        i += digits_consumed;

        let mut fraction = 0i32;
        let mut divider = 0i32;
        if bytes.get(i) == Some(&b'.') {
            // ".5s" means a fraction.
            let (frac, div, consumed) = parse_cino_fraction(&bytes[i + 1..]);
            fraction = frac;
            divider = div;
            i += 1 + consumed;
        }
        if bytes.get(i) == Some(&b's') {
            // "2s" means two times 'shiftwidth'.
            if i == digits_start {
                n = i64::from(sw); // just "s" is one 'shiftwidth'.
            } else {
                n *= i64::from(sw);
                if divider != 0 {
                    n += (i64::from(sw) * i64::from(fraction) + i64::from(divider / 2))
                        / i64::from(divider);
                }
            }
            i += 1;
        }
        if negative {
            n = -n;
        }

        let n = n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        if let Some(opt) = CinoOption::from_byte(opt_byte) {
            on_option(opt, n);
        }
        if bytes.get(i) == Some(&b',') {
            i += 1;
        }
    }
}

/// Parse 'cinoptions' and set the values in "buf".
/// Must be called when 'cinoptions', 'shiftwidth' and/or 'tabstop' changes.
fn parse_cino(buf: reovim_state::typed_refs::BufferRef) {
    // SAFETY: `BufferRef` guarantees `buf` is a live `buf_T` and `B_P_CINO` is NUL-terminated.
    unsafe {
        let sw = retired::get_sw_value(buf.as_ptr());

        // Set the default values.
        for (offset, value) in [
            (retired::B_IND_LEVEL, sw),
            (retired::B_IND_OPEN_IMAG, 0),
            (retired::B_IND_NO_BRACE, 0),
            (retired::B_IND_FIRST_OPEN, 0),
            (retired::B_IND_OPEN_EXTRA, 0),
            (retired::B_IND_CLOSE_EXTRA, 0),
            (retired::B_IND_OPEN_LEFT_IMAG, 0),
            (retired::B_IND_JUMP_LABEL, -1),
            (retired::B_IND_CASE, sw),
            (retired::B_IND_CASE_CODE, sw),
            (retired::B_IND_CASE_BREAK, 0),
            (retired::B_IND_SCOPEDECL, sw),
            (retired::B_IND_SCOPEDECL_CODE, sw),
            (retired::B_IND_PARAM, sw),
            (retired::B_IND_FUNC_TYPE, sw),
            (retired::B_IND_CPP_BASECLASS, sw),
            (retired::B_IND_CONTINUATION, sw),
            (retired::B_IND_UNCLOSED, sw.wrapping_mul(2)),
            (retired::B_IND_UNCLOSED2, sw),
            (retired::B_IND_UNCLOSED_NOIGNORE, 0),
            (retired::B_IND_UNCLOSED_WRAPPED, 0),
            (retired::B_IND_UNCLOSED_WHITEOK, 0),
            (retired::B_IND_MATCHING_PAREN, 0),
            (retired::B_IND_PAREN_PREV, 0),
            (retired::B_IND_COMMENT, 0),
            (retired::B_IND_IN_COMMENT, 3),
            (retired::B_IND_IN_COMMENT2, 0),
            (retired::B_IND_MAXPAREN, 20),
            (retired::B_IND_MAXCOMMENT, 70),
            (retired::B_IND_JAVA, 0),
            (retired::B_IND_JS, 0),
            (retired::B_IND_KEEP_CASE_LABEL, 0),
            (retired::B_IND_CPP_NAMESPACE, 0),
            (retired::B_IND_IF_FOR_WHILE, 0),
            (retired::B_IND_HASH_COMMENT, 0),
            (retired::B_IND_CPP_EXTERN_C, 0),
            (retired::B_IND_PRAGMA, 0),
        ] {
            set_ind(buf, offset, value);
        }

        let cino = load::<*mut u8>(buf.as_ptr(), retired::B_P_CINO);
        parse_cino_bytes(cstr_bytes(cino), sw, |opt, value| {
            set_ind(buf, opt.buf_offset(), value);
        });
    }
}
export!(reovim_parse_cino,(buf:*mut c_void) -> () => parse_cino(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)));

const MAXCOL: i32 = i32::MAX;
const MODE_INSERT: i32 = 0x10;
const COM_MAX_LEN: usize = 50;
const FIND_NAMESPACE_LIM: i32 = 20;
const OK: i32 = 1;
const FAIL: i32 = 0;
const BRACE_IN_COL0: i32 = 1; // '{' is in column 0
const BRACE_AT_START: i32 = 2; // '{' is at start of line
const BRACE_AT_END: i32 = 3; // '{' is at end of line
const LOOKFOR_INITIAL: i32 = 0;
const LOOKFOR_IF: i32 = 1;
const LOOKFOR_DO: i32 = 2;
const LOOKFOR_CASE: i32 = 3;
const LOOKFOR_ANY: i32 = 4;
const LOOKFOR_TERM: i32 = 5;
const LOOKFOR_UNTERM: i32 = 6;
const LOOKFOR_SCOPEDECL: i32 = 7;
const LOOKFOR_NOBREAK: i32 = 8;
const LOOKFOR_CPP_BASECLASS: i32 = 9;
const LOOKFOR_ENUM_OR_INIT: i32 = 10;
const LOOKFOR_JS_KEY: i32 = 11;
const LOOKFOR_COMMA: i32 = 12;
const LPAREN: i8 = b'(' as i8;
const RPAREN: i8 = b')' as i8;
const LBRACE: i8 = b'{' as i8;
const RBRACE: i8 = b'}' as i8;

/// Return the indent C code would get for the cursor line.
#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    unused_assignments
)]
fn get_c_indent() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let b = *retired::curbuf();
        let ind = |offset: usize| -> i32 { load::<i32>(b, offset) };
        let cur = cursor();
        let cl = || -> *const u8 { retired::get_cursor_line_ptr() };
        let gl = |lnum: i32| -> *const u8 { retired::ml_get(lnum) };
        let maxparen = || -> i32 {
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::IND_MAXPAREN)
        };

        let mut scope_amount: i32;
        let mut cur_amount = MAXCOL;
        let mut col: i32;
        let mut trypos: Option<Position>;
        let mut trypos_brace: Option<Position> = None;
        let zero = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        let mut trypos_copy = zero;
        let mut our_paren_pos = zero;
        let start_brace: i32;
        let mut l: *const u8 = ptr::null();
        let mut look: *const u8 = ptr::null();
        let mut lookfor: i32;
        let mut whilelevel: i32;
        let mut lnum: i32;
        let mut n: i32;
        let mut lookfor_break: bool;
        let mut lookfor_cpp_namespace = false;
        let mut cont_amount = 0; // amount for continuation line
        let mut added_to_amount = 0;
        let mut raw_string_start: i32 = 0;
        let mut cache = BaseclassCache {
            found: 0,
            lnum: i32::MAX,
            col: 0,
        };

        // make a copy, value is changed below
        let mut ind_continuation = ind(retired::B_IND_CONTINUATION);

        // remember where the cursor was when we started
        let cur_curpos = *cur;

        // if we are at line 1 zero indent is fine, right?
        if cur_curpos.line == 1 {
            return 0;
        }

        // Get a copy of the current contents of the line.
        // This is required, because only the most recent line obtained with
        // ml_get is valid!
        let src: *const u8 = retired::ml_get(cur_curpos.line);
        let src_len = strlen(src);
        let mut linecopy = core::slice::from_raw_parts(src, src_len + 1).to_vec();

        // In insert mode and the cursor is on a ')' truncate the line at the
        // cursor position.  We don't want to line up with the matching '(' when
        // inserting new stuff.
        // For unknown reasons the cursor might be past the end of the line, thus
        // check for that.
        if ((*retired::State()) & MODE_INSERT) != 0
            && (*cur).col >= 0
            && ((*cur).col as usize) < src_len
            && linecopy[(*cur).col as usize] == b')'
        {
            linecopy[(*cur).col as usize] = 0;
        }

        let theline: *const u8 = skipwhite(linecopy.as_ptr());
        let t0 = *theline;

        // move the cursor to the start of the line
        (*cur).col = 0;

        let original_line_islabel = cin_islabel(); // XXX

        macro_rules! continued {
            ($amount:ident) => {
                if cont_amount > 0 {
                    $amount = cont_amount;
                } else {
                    $amount += ind_continuation;
                }
            };
        }

        let amount = 'laterend: {
            let mut amount: i32;
            'theend: {
                // If we are inside a raw string we don't change the indent.
                // Ignore a raw string inside a comment.
                let mut comment_pos = ind_find_start_comment();
                if !comment_pos.is_null() {
                    // findmatchlimit() static pos is overwritten, make a copy
                    trypos_copy = *comment_pos;
                    comment_pos = &raw mut trypos_copy;
                }
                let rs_pos = find_start_rawstring(ind(retired::B_IND_MAXCOMMENT));
                if !rs_pos.is_null() && (comment_pos.is_null() || lt(*rs_pos, *comment_pos)) {
                    break 'laterend -1;
                }

                // #defines and so on go at the left when included in 'cinkeys',
                // excluding pragmas when customized in 'cinoptions'
                if t0 == b'#'
                    && (linecopy[0] == b'#' || in_cinkeys(i32::from(b'#'), i32::from(b' '), true))
                {
                    let directive = skipwhite(theline.add(1));
                    if ind(retired::B_IND_PRAGMA) == 0
                        || !cstr_bytes(directive).starts_with(b"pragma")
                    {
                        amount = ind(retired::B_IND_HASH_COMMENT);
                        break 'theend;
                    }
                }

                // Is it a non-case label?  Then that goes at the left margin too unless:
                //  - JS flag is set.
                //  - 'L' item has a positive value.
                if original_line_islabel
                    && ind(retired::B_IND_JS) == 0
                    && ind(retired::B_IND_JUMP_LABEL) < 0
                {
                    amount = 0;
                    break 'theend;
                }
                // If we're inside a "//" comment and there is a "//" comment in a
                // previous line, lineup with that one.
                if cin_islinecomment(theline) != 0 {
                    trypos = find_line_comment(); // XXX
                    if trypos.is_none() && (*cur).line > 1 {
                        // There may be a statement before the comment, search from the end
                        // of the line for a comment start.
                        let col = retired::check_linecomment(gl((*cur).line - 1).cast_mut());
                        if col != MAXCOL {
                            trypos = Some(Position {
                                line: (*cur).line - 1,
                                col,
                                extra: 0,
                            });
                        }
                    }
                    if let Some(mut comment_pos) = trypos {
                        // find how indented the line beginning the comment is
                        amount = {
                            let mut col = 0;
                            retired::getvcol(
                                *retired::curwin(),
                                &raw mut comment_pos,
                                &raw mut col,
                                ptr::null_mut(),
                                ptr::null_mut(),
                            );
                            col
                        };
                        break 'theend;
                    }
                }
                // If we're inside a comment and not looking at the start of the
                // comment, try using the 'comments' option.
                if cin_iscomment(theline) == 0 && !comment_pos.is_null() {
                    // XXX
                    let mut lead_start_len = 2usize;
                    let mut lead_middle_len = 1usize;
                    let mut lead_start = [0u8; COM_MAX_LEN]; // start-comment string
                    let mut lead_middle = [0u8; COM_MAX_LEN]; // middle-comment string
                    let mut lead_end = [0u8; COM_MAX_LEN]; // end-comment string
                    let mut start_align = 0u8;
                    let mut start_off = 0;
                    let mut done = false;

                    // find how indented the line beginning the comment is
                    amount = {
                        let mut col = 0;
                        retired::getvcol(
                            *retired::curwin(),
                            comment_pos,
                            &raw mut col,
                            ptr::null_mut(),
                            ptr::null_mut(),
                        );
                        col
                    };
                    let mut p = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                        .read(reovim_state::typed_refs::buf::COMMENTS);
                    while *p != 0 {
                        let parsed = parse_comment_flag_prefix(cstr_bytes(p));
                        let align = parsed.align;
                        let off = parsed.offset;
                        let what = parsed.what;
                        p = p.add(parsed.consumed);
                        let lead_end_len = retired::copy_option_part(
                            &raw mut p,
                            lead_end.as_mut_ptr(),
                            COM_MAX_LEN,
                            c",".as_ptr().cast_mut().cast(),
                        );
                        if what == b's' {
                            lead_start = lead_end;
                            lead_start_len = lead_end_len;
                            start_off = off;
                            start_align = align;
                        } else if what == b'm' {
                            lead_middle = lead_end;
                            lead_middle_len = lead_end_len;
                        } else if what == b'e' {
                            // If our line starts with the middle comment string, line it
                            // up with the comment opener per the 'comments' option.
                            let theline_bytes = cstr_bytes(theline);
                            if theline_bytes.starts_with(&lead_middle[..lead_middle_len])
                                && !theline_bytes.starts_with(&lead_end[..lead_end_len])
                            {
                                done = true;
                                if (*cur).line > 1 {
                                    // If the start comment string matches in the previous
                                    // line, use the indent of that line plus offset.  If
                                    // the middle comment string matches in the previous
                                    // line, use the indent of that line.  XXX
                                    look = skipwhite(gl((*cur).line - 1));
                                    let look_bytes = cstr_bytes(look);
                                    if look_bytes.starts_with(&lead_start[..lead_start_len]) {
                                        amount = retired::get_indent_lnum((*cur).line - 1);
                                    } else if look_bytes
                                        .starts_with(&lead_middle[..lead_middle_len])
                                    {
                                        amount = retired::get_indent_lnum((*cur).line - 1);
                                        break;
                                    } else if !cstr_bytes(
                                        gl((*comment_pos).line).offset((*comment_pos).col as isize),
                                    )
                                    .starts_with(&lead_start[..lead_start_len])
                                    {
                                        // If the start comment string doesn't match with the
                                        // start of the comment, skip this entry. XXX
                                        continue;
                                    }
                                }
                                if start_off != 0 {
                                    amount += start_off;
                                } else if start_align == b'r' {
                                    amount += retired::vim_strsize(lead_start.as_ptr())
                                        - retired::vim_strsize(lead_middle.as_ptr());
                                }
                                break;
                            }

                            // If our line starts with the end comment string, line it up
                            // with the middle comment
                            if !theline_bytes.starts_with(&lead_middle[..lead_middle_len])
                                && theline_bytes.starts_with(&lead_end[..lead_end_len])
                            {
                                amount = retired::get_indent_lnum((*cur).line - 1);
                                // XXX
                                if off != 0 {
                                    amount += off;
                                } else if align == b'r' {
                                    amount += retired::vim_strsize(lead_start.as_ptr())
                                        - retired::vim_strsize(lead_middle.as_ptr());
                                }
                                done = true;
                                break;
                            }
                        }
                    }

                    // If our line starts with an asterisk, line up with the
                    // asterisk in the comment opener; otherwise, line up
                    // with the first character of the comment text.
                    if done {
                        // skip
                    } else if t0 == b'*' {
                        amount += 1;
                    } else {
                        // If we are more than one line away from the comment opener, take
                        // the indent of the previous non-empty line.  If 'cino' has "CO"
                        // and we are just below the comment opener and there are any
                        // white characters after it line up with the text after it;
                        // otherwise, add the amount specified by "c" in 'cino'
                        amount = -1;
                        lnum = cur_curpos.line - 1;
                        while lnum > (*comment_pos).line {
                            if !retired::linewhite(lnum) {
                                amount = retired::get_indent_lnum(lnum);
                                break;
                            }
                            lnum -= 1;
                        }
                        if amount == -1 {
                            // use the comment opener
                            if ind(retired::B_IND_IN_COMMENT2) == 0 {
                                let start = gl((*comment_pos).line);
                                look = start.offset((*comment_pos).col as isize + 2); // skip / and *
                                if *look != 0 {
                                    // if something after it
                                    (*comment_pos).col = skipwhite(look).offset_from(start) as i32;
                                }
                            }
                            amount = {
                                let mut col = 0;
                                retired::getvcol(
                                    *retired::curwin(),
                                    comment_pos,
                                    &raw mut col,
                                    ptr::null_mut(),
                                    ptr::null_mut(),
                                );
                                col
                            };
                            if ind(retired::B_IND_IN_COMMENT2) != 0 || *look == 0 {
                                amount += ind(retired::B_IND_IN_COMMENT);
                            }
                        }
                    }
                    break 'theend;
                }
                // Are we looking at a ']' that has a match?
                if *skipwhite(theline) == b']'
                    && let Some(pos) = find_match_char(b'[' as i8, maxparen())
                {
                    // align with the line containing the '['.
                    amount = retired::get_indent_lnum(pos.line);
                    break 'theend;
                }
                // Are we inside parentheses or braces?
                // XXX
                trypos = find_match_paren(maxparen());
                if (trypos.is_some() && ind(retired::B_IND_JAVA) == 0)
                    || {
                        trypos_brace = find_start_brace();
                        trypos_brace.is_some()
                    }
                    || trypos.is_some()
                {
                    if let (Some(p), Some(b)) = (trypos, trypos_brace) {
                        // Both an unmatched '(' and '{' is found.  Use the one which is
                        // closer to the current cursor position, set the other to None.
                        if is_position_before(p, b) {
                            trypos = None;
                        } else {
                            trypos_brace = None;
                        }
                    }

                    if let Some(paren_pos) = trypos {
                        our_paren_pos = paren_pos;
                        // If the matching paren is more than one line away, use the indent of
                        // a previous non-empty line that matches the same paren.
                        if t0 == b')' && ind(retired::B_IND_PAREN_PREV) != 0 {
                            // Line up with the start of the matching paren line.
                            amount = retired::get_indent_lnum((*cur).line - 1); // XXX
                        } else {
                            amount = -1;
                            lnum = cur_curpos.line - 1;
                            'paren: while lnum > our_paren_pos.line {
                                'body: {
                                    l = skipwhite(gl(lnum));
                                    if cin_nocode(cstr_bytes(l)) != 0 {
                                        // skip comment lines
                                        break 'body;
                                    }
                                    if cin_ispreproc_cont(
                                        &raw mut l,
                                        &raw mut lnum,
                                        &raw mut amount,
                                    ) != 0
                                    {
                                        break 'body; // ignore #define, #if, etc.
                                    }
                                    (*cur).line = lnum;

                                    // Skip a comment or raw string. XXX
                                    if let Some(cors_pos) = ind_find_start_cors(None) {
                                        lnum = cors_pos.line + 1;
                                        break 'body;
                                    }

                                    // XXX
                                    if let Some(p) =
                                        find_match_paren(corr_ind_maxparen(&cur_curpos))
                                        && p.line == our_paren_pos.line
                                        && p.col == our_paren_pos.col
                                    {
                                        amount = retired::get_indent_lnum(lnum); // XXX

                                        if t0 == b')' {
                                            if our_paren_pos.line != lnum && cur_amount > amount {
                                                cur_amount = amount;
                                            }
                                            amount = -1;
                                        }
                                        break 'paren;
                                    }
                                }
                                lnum -= 1;
                            }
                        }

                        // Line up with line where the matching paren is. XXX
                        // If the line starts with a '(' or the indent for unclosed
                        // parentheses is zero, line up with the unclosed parentheses.
                        if amount == -1 {
                            let mut ignore_paren_col = 0;
                            let mut is_if_for_while = 0;

                            if ind(retired::B_IND_IF_FOR_WHILE) != 0 {
                                // Look for the outermost opening parenthesis on this line
                                // and check whether it belongs to an "if", "for" or "while".
                                let cursor_save = *cur;
                                let mut outermost = our_paren_pos;
                                loop {
                                    (*cur).line = outermost.line;
                                    (*cur).col = outermost.col;

                                    match find_match_paren(maxparen()) {
                                        Some(p) if p.line == outermost.line => outermost = p,
                                        _ => break,
                                    }
                                }

                                *cur = cursor_save;

                                let line = gl(outermost.line);

                                is_if_for_while = cin_is_if_for_while_before_offset(
                                    cstr_bytes(line),
                                    &mut outermost.col,
                                );
                            }

                            amount = skip_label(our_paren_pos.line, &raw mut look);
                            look = skipwhite(look);
                            if *look == b'(' {
                                let save_lnum = (*cur).line;

                                // Ignore a '(' in front of the line that has a match before
                                // our matching '('.
                                (*cur).line = our_paren_pos.line;
                                let line = cl();
                                let look_col = look.offset_from(line) as i32;
                                (*cur).col = look_col + 1;
                                let matched = retired::findmatchlimit(
                                    ptr::null_mut(),
                                    i32::from(b')'),
                                    0,
                                    i64::from(maxparen()),
                                );
                                if !matched.is_null()
                                    && (*matched).line == our_paren_pos.line
                                    && (*matched).col < our_paren_pos.col
                                {
                                    ignore_paren_col = (*matched).col + 1;
                                }

                                (*cur).line = save_lnum;
                                look = gl(our_paren_pos.line).offset(look_col as isize);
                            }
                            if t0 == b')'
                                || (ind(retired::B_IND_UNCLOSED) == 0 && is_if_for_while == 0)
                                || (ind(retired::B_IND_UNCLOSED_NOIGNORE) == 0
                                    && *look == b'('
                                    && ignore_paren_col == 0)
                            {
                                // If we're looking at a close paren, line up right there;
                                // otherwise, line up with the next (non-white) character.
                                // When b_ind_unclosed_wrapped is set and the matching paren is
                                // the last nonwhite character of the line, use either the
                                // indent of the current line or the indentation of the next
                                // outer paren and add b_ind_unclosed_wrapped (for very long
                                // lines).
                                if t0 != b')' {
                                    cur_amount = MAXCOL;
                                    l = gl(our_paren_pos.line);
                                    if ind(retired::B_IND_UNCLOSED_WRAPPED) != 0
                                        && cin_ends_in(cstr_bytes(l), b"(") != 0
                                    {
                                        // look for opening unmatched paren, indent one level
                                        // for each additional level
                                        n = 1;
                                        col = 0;
                                        while col < our_paren_pos.col {
                                            match *l.offset(col as isize) {
                                                b'(' | b'{' => n += 1,
                                                b')' | b'}' if n > 1 => n -= 1,
                                                _ => {}
                                            }
                                            col += 1;
                                        }

                                        our_paren_pos.col = 0;
                                        amount += n * ind(retired::B_IND_UNCLOSED_WRAPPED);
                                    } else if ind(retired::B_IND_UNCLOSED_WHITEOK) != 0 {
                                        our_paren_pos.col += 1;
                                    } else {
                                        col = our_paren_pos.col + 1;
                                        while white(*l.offset(col as isize)) {
                                            col += 1;
                                        }
                                        if *l.offset(col as isize) != 0 {
                                            // not just white
                                            our_paren_pos.col = col;
                                        } else {
                                            our_paren_pos.col += 1;
                                        }
                                    }
                                }

                                // Find how indented the paren is, or the character after it
                                // if we did the above "if".
                                if our_paren_pos.col > 0 {
                                    col = {
                                        let mut col = 0;
                                        retired::getvcol(
                                            *retired::curwin(),
                                            &raw mut our_paren_pos,
                                            &raw mut col,
                                            ptr::null_mut(),
                                            ptr::null_mut(),
                                        );
                                        col
                                    };
                                    if cur_amount > col {
                                        cur_amount = col;
                                    }
                                }
                            }

                            if t0 == b')' && ind(retired::B_IND_MATCHING_PAREN) != 0 {
                                // Line up with the start of the matching paren line.
                            } else if (ind(retired::B_IND_UNCLOSED) == 0 && is_if_for_while == 0)
                                || (ind(retired::B_IND_UNCLOSED_NOIGNORE) == 0
                                    && *look == b'('
                                    && ignore_paren_col == 0)
                            {
                                if cur_amount != MAXCOL {
                                    amount = cur_amount;
                                }
                            } else {
                                // Add b_ind_unclosed2 for each '(' before our matching one,
                                // but ignore (void) before the line (ignore_paren_col).
                                col = our_paren_pos.col;
                                while our_paren_pos.col > ignore_paren_col {
                                    our_paren_pos.col -= 1;
                                    match *retired::ml_get_pos(&raw mut our_paren_pos) {
                                        b'(' => {
                                            amount += ind(retired::B_IND_UNCLOSED2);
                                            col = our_paren_pos.col;
                                        }
                                        b')' => {
                                            amount -= ind(retired::B_IND_UNCLOSED2);
                                            col = MAXCOL;
                                        }
                                        _ => {}
                                    }
                                }

                                // Use b_ind_unclosed once, when the first '(' is not inside
                                // braces
                                if col == MAXCOL {
                                    amount += ind(retired::B_IND_UNCLOSED);
                                } else {
                                    (*cur).line = our_paren_pos.line;
                                    (*cur).col = col;
                                    if find_match_paren_after_brace(maxparen()).is_some() {
                                        amount += ind(retired::B_IND_UNCLOSED2);
                                    } else if is_if_for_while != 0 {
                                        amount += ind(retired::B_IND_IF_FOR_WHILE);
                                    } else {
                                        amount += ind(retired::B_IND_UNCLOSED);
                                    }
                                }
                                // For a line starting with ')' use the minimum of the two
                                // positions, to avoid giving it more indent than the previous
                                // lines:
                                //  func_long_name(		    if (x
                                //	arg				    && yy
                                //	)	  ^ not here	       )    ^ not here
                                if cur_amount < amount {
                                    amount = cur_amount;
                                }
                            }
                        }

                        // add extra indent for a comment
                        if cin_iscomment(theline) != 0 {
                            amount += ind(retired::B_IND_COMMENT);
                        }
                    } else {
                        // We are inside braces, there is a { before this line at the position
                        // stored in trypos_brace.
                        let mut brace_pos = trypos_brace.unwrap_or(zero);
                        let mut ourscope = brace_pos.line;
                        let start = gl(ourscope);

                        // Now figure out how indented the line is in general.
                        // If the brace was at the start of the line, we use that;
                        // otherwise, check out the indentation of the line as
                        // a whole and then add the "imaginary indent" to that.
                        look = skipwhite(start);
                        if *look == b'{' {
                            amount = {
                                let mut col = 0;
                                retired::getvcol(
                                    *retired::curwin(),
                                    &raw mut brace_pos,
                                    &raw mut col,
                                    ptr::null_mut(),
                                    ptr::null_mut(),
                                );
                                col
                            };
                            if *start == b'{' {
                                start_brace = BRACE_IN_COL0;
                            } else {
                                start_brace = BRACE_AT_START;
                            }
                        } else {
                            // That opening brace might have been on a continuation
                            // line.  If so, find the start of the line.
                            (*cur).line = ourscope;

                            // Position the cursor over the rightmost paren, so that
                            // matching it will take us back to the start of the line.
                            lnum = ourscope;
                            if find_last_paren(cstr_bytes(start), LPAREN, RPAREN) != 0
                                && let Some(p) = find_match_paren(maxparen())
                            {
                                lnum = p.line;
                            }

                            // It could have been something like
                            //	   case 1: if (asdf &&
                            //			ldfd) {
                            //		    }
                            if (ind(retired::B_IND_JS) != 0
                                || ind(retired::B_IND_KEEP_CASE_LABEL) != 0)
                                && cin_iscase(cstr_bytes(skipwhite(cl())), false)
                            {
                                amount = retired::get_indent();
                            } else if ind(retired::B_IND_JS) != 0 {
                                amount = retired::get_indent_lnum(lnum);
                            } else {
                                amount = skip_label(lnum, &raw mut l);
                            }

                            start_brace = BRACE_AT_END;
                        }

                        // For Javascript check if the line starts with "key:".
                        let mut js_cur_has_key =
                            ind(retired::B_IND_JS) != 0 && cin_has_js_key(cstr_bytes(theline));

                        // If we're looking at a closing brace, that's where
                        // we want to be.  Otherwise, add the amount of room
                        // that an indent is supposed to be.
                        if t0 == b'}' {
                            // they may want closing braces to line up with something
                            // other than the open brace.  indulge them, if so.
                            amount += ind(retired::B_IND_CLOSE_EXTRA);
                        } else {
                            // If we're looking at an "else", try to find an "if"
                            // to match it with.
                            // If we're looking at a "while", try to find a "do"
                            // to match it with.
                            lookfor = LOOKFOR_INITIAL;
                            if cin_iselse(cstr_bytes(theline)) != 0 {
                                lookfor = LOOKFOR_IF;
                            } else if cin_iswhileofdo(cstr_bytes(theline), cur_curpos.line) != 0 {
                                // XXX
                                lookfor = LOOKFOR_DO;
                            }
                            if lookfor != LOOKFOR_INITIAL {
                                (*cur).line = cur_curpos.line;
                                if find_match(lookfor, ourscope) == OK {
                                    amount = retired::get_indent(); // XXX
                                    break 'theend;
                                }
                            }

                            // We get here if we are not on an "while-of-do" or "else" (or
                            // failed to find a matching "if").
                            // Search backwards for something to line up with.
                            // First set amount for when we don't find anything.

                            // if the '{' is  _really_ at the left margin, use the imaginary
                            // location of a left-margin brace.  Otherwise, correct the
                            // location for b_ind_open_extra.
                            if start_brace == BRACE_IN_COL0 {
                                // '{' is in column 0
                                amount = ind(retired::B_IND_OPEN_LEFT_IMAG);
                                lookfor_cpp_namespace = true;
                            } else if start_brace == BRACE_AT_END {
                                // '{' is at end of line
                                amount += ind(retired::B_IND_OPEN_IMAG);

                                l = skipwhite(cl());
                                if cin_is_cpp_namespace(cstr_bytes(l)) {
                                    amount += ind(retired::B_IND_CPP_NAMESPACE);
                                } else if cin_is_cpp_extern_c(cstr_bytes(l)) != 0 {
                                    amount += ind(retired::B_IND_CPP_EXTERN_C);
                                }
                            } else {
                                // Compensate for adding b_ind_open_extra later.
                                amount -= ind(retired::B_IND_OPEN_EXTRA);
                                if amount < 0 {
                                    amount = 0;
                                }
                            }

                            lookfor_break = false;

                            if cin_iscase(cstr_bytes(theline), false) {
                                // it's a switch() label
                                lookfor = LOOKFOR_CASE; // find a previous switch() label
                                amount += ind(retired::B_IND_CASE);
                            } else if cin_isscopedecl(cstr_bytes(theline)) {
                                // private:, ...
                                lookfor = LOOKFOR_SCOPEDECL; // class decl is this block
                                amount += ind(retired::B_IND_SCOPEDECL);
                            } else {
                                if ind(retired::B_IND_CASE_BREAK) != 0
                                    && cin_isbreak(cstr_bytes(theline)) != 0
                                {
                                    // break; ...
                                    lookfor_break = true;
                                }

                                lookfor = LOOKFOR_INITIAL;
                                // b_ind_level from start of block
                                amount += ind(retired::B_IND_LEVEL);
                            }
                            scope_amount = amount;
                            whilelevel = 0;

                            // Search backwards.  If we find something we recognize, line up
                            // with that.
                            //
                            // If we're looking at an open brace, indent
                            // the usual amount relative to the conditional
                            // that opens the block.
                            *cur = cur_curpos;
                            'main: loop {
                                (*cur).line -= 1;
                                (*cur).col = 0;

                                // If we went all the way back to the start of our scope, line
                                // up with it.
                                if (*cur).line <= ourscope {
                                    // We reached end of scope:
                                    // If looking for an enum or structure initialization
                                    // go further back:
                                    // If it is an initializer (enum xxx or xxx =), then
                                    // don't add ind_continuation, otherwise it is a variable
                                    // declaration:
                                    // int x,
                                    //     here; <-- add ind_continuation
                                    if lookfor == LOOKFOR_ENUM_OR_INIT {
                                        if (*cur).line == 0 || (*cur).line < ourscope - maxparen() {
                                            // nothing found (abuse b_ind_maxparen as limit)
                                            // assume terminated line (i.e. a variable
                                            // initialization)
                                            if cont_amount > 0 {
                                                amount = cont_amount;
                                            } else if ind(retired::B_IND_JS) == 0 {
                                                amount += ind_continuation;
                                            }
                                            break 'main;
                                        }

                                        // If we're in a comment or raw string now, skip to
                                        // the start of it.
                                        if let Some(p) = ind_find_start_cors(None) {
                                            (*cur).line = p.line + 1;
                                            (*cur).col = 0;
                                            continue 'main;
                                        }

                                        l = cl();

                                        // Skip preprocessor directives and blank lines.
                                        if cin_ispreproc_cont(
                                            &raw mut l,
                                            &raw mut (*cur).line,
                                            &raw mut amount,
                                        ) != 0
                                        {
                                            continue 'main;
                                        }

                                        if cin_nocode(cstr_bytes(l)) != 0 {
                                            continue 'main;
                                        }

                                        let terminated =
                                            cin_isterminated(cstr_bytes(l), 0, 1) as u8;

                                        // If we are at top level and the line looks like a
                                        // function declaration, we are done
                                        // (it's a variable declaration).
                                        if start_brace != BRACE_IN_COL0
                                            || cin_isfuncdecl(&raw mut l, (*cur).line, 0) == 0
                                        {
                                            // if the line is terminated with another ','
                                            // it is a continued variable initialization.
                                            // don't add extra indent.
                                            // TODO(vim): does not work, if  a function
                                            // declaration is split over multiple lines:
                                            // cin_isfuncdecl returns false then.
                                            if terminated == b',' {
                                                break 'main;
                                            }

                                            // if it is an enum declaration or an assignment,
                                            // we are done.
                                            if terminated != b';' && cin_isinit() {
                                                break 'main;
                                            }

                                            // nothing useful found
                                            if terminated == 0 || terminated == b'{' {
                                                continue 'main;
                                            }
                                        }

                                        if terminated != b';' {
                                            // Skip parens and braces. Position the cursor
                                            // over the rightmost paren, so that matching it
                                            // will take us back to the start of the line.
                                            // XXX
                                            trypos = None;
                                            if find_last_paren(cstr_bytes(l), LPAREN, RPAREN) != 0 {
                                                trypos = find_match_paren(maxparen());
                                            }

                                            if trypos.is_none()
                                                && find_last_paren(cstr_bytes(l), LBRACE, RBRACE)
                                                    != 0
                                            {
                                                trypos = find_start_brace();
                                            }

                                            if let Some(p) = trypos {
                                                (*cur).line = p.line + 1;
                                                (*cur).col = 0;
                                                continue 'main;
                                            }
                                        }

                                        // it's a variable declaration, add indentation
                                        // like in
                                        // int a,
                                        //    b;
                                        continued!(amount);
                                    } else if lookfor == LOOKFOR_UNTERM {
                                        continued!(amount);
                                    } else {
                                        if lookfor != LOOKFOR_TERM
                                            && lookfor != LOOKFOR_CPP_BASECLASS
                                            && lookfor != LOOKFOR_COMMA
                                        {
                                            amount = scope_amount;
                                            if t0 == b'{' {
                                                amount += ind(retired::B_IND_OPEN_EXTRA);
                                                added_to_amount = ind(retired::B_IND_OPEN_EXTRA);
                                            }
                                        }

                                        if lookfor_cpp_namespace {
                                            // Looking for C++ namespace, need to look further
                                            // back.
                                            if (*cur).line == ourscope {
                                                continue 'main;
                                            }

                                            if (*cur).line == 0
                                                || (*cur).line < ourscope - FIND_NAMESPACE_LIM
                                            {
                                                break 'main;
                                            }

                                            // If we're in a comment or raw string now, skip
                                            // to the start of it.
                                            if let Some(p) = ind_find_start_cors(None) {
                                                (*cur).line = p.line + 1;
                                                (*cur).col = 0;
                                                continue 'main;
                                            }

                                            l = cl();

                                            // Skip preprocessor directives and blank lines.
                                            if cin_ispreproc_cont(
                                                &raw mut l,
                                                &raw mut (*cur).line,
                                                &raw mut amount,
                                            ) != 0
                                            {
                                                continue 'main;
                                            }

                                            // Finally the actual check for "namespace".
                                            if cin_is_cpp_namespace(cstr_bytes(l)) {
                                                amount += ind(retired::B_IND_CPP_NAMESPACE)
                                                    - added_to_amount;
                                                break 'main;
                                            } else if cin_is_cpp_extern_c(cstr_bytes(l)) != 0 {
                                                amount += ind(retired::B_IND_CPP_EXTERN_C)
                                                    - added_to_amount;
                                                break 'main;
                                            }

                                            if cin_nocode(cstr_bytes(l)) != 0 {
                                                continue 'main;
                                            }
                                        }
                                    }
                                    break 'main;
                                }

                                // If we're in a comment or raw string now, skip to the start
                                // of it.
                                // XXX
                                if let Some(p) = ind_find_start_cors(Some(&mut raw_string_start)) {
                                    (*cur).line = p.line + 1;
                                    (*cur).col = 0;
                                    continue 'main;
                                }

                                l = cl();

                                // If this is a switch() label, may line up relative to that.
                                // If this is a C++ scope declaration, do the same.
                                let mut iscase = cin_iscase(cstr_bytes(l), false);
                                if iscase || cin_isscopedecl(cstr_bytes(l)) {
                                    // we are only looking for cpp base class
                                    // declaration/initialization any longer
                                    if lookfor == LOOKFOR_CPP_BASECLASS {
                                        break 'main;
                                    }

                                    // When looking for a "do" we are not interested in
                                    // labels.
                                    if whilelevel > 0 {
                                        continue 'main;
                                    }

                                    //	case xx:
                                    //	    c = 99 +	    <- this indent plus continuation
                                    // ->	   here;
                                    if lookfor == LOOKFOR_UNTERM || lookfor == LOOKFOR_ENUM_OR_INIT
                                    {
                                        continued!(amount);
                                        break 'main;
                                    }

                                    //	case xx:	<- line up with this case
                                    //	    x = 333;
                                    //	case yy:
                                    if (iscase && lookfor == LOOKFOR_CASE)
                                        || (iscase && lookfor_break)
                                        || (!iscase && lookfor == LOOKFOR_SCOPEDECL)
                                    {
                                        // Check that this case label is not for another
                                        // switch()
                                        // XXX
                                        if find_start_brace().is_none_or(|p| p.line == ourscope) {
                                            amount = retired::get_indent(); // XXX
                                            break 'main;
                                        }
                                        continue 'main;
                                    }

                                    n = get_indent_nolabel((*cur).line); // XXX

                                    //	 case xx: if (cond)	    <- line up with this if
                                    //		      y = y + 1;
                                    // ->	      s = 99;
                                    //
                                    //	 case xx:
                                    //	     if (cond)		<- line up with this line
                                    //		 y = y + 1;
                                    // ->	     s = 99;
                                    if lookfor == LOOKFOR_TERM {
                                        if n != 0 {
                                            amount = n;
                                        }

                                        if !lookfor_break {
                                            break 'main;
                                        }
                                    }

                                    //	 case xx: x = x + 1;	    <- line up with this x
                                    // ->	  y = y + 1;
                                    //
                                    //	 case xx: if (cond)	    <- line up with this if
                                    // ->	       y = y + 1;
                                    if n != 0 {
                                        amount = n;
                                        l = after_label(cl());
                                        if !l.is_null() && cin_is_cinword(cstr_bytes(l)) {
                                            if t0 == b'{' {
                                                amount += ind(retired::B_IND_OPEN_EXTRA);
                                            } else {
                                                amount += ind(retired::B_IND_LEVEL)
                                                    + ind(retired::B_IND_NO_BRACE);
                                            }
                                        }
                                        break 'main;
                                    }

                                    // Try to get the indent of a statement before the switch
                                    // label.  If nothing is found, line up relative to the
                                    // switch label.
                                    //	    break;		<- may line up with this line
                                    //	 case xx:
                                    // ->   y = 1;
                                    scope_amount = retired::get_indent()
                                        + if iscase {
                                            // XXX
                                            ind(retired::B_IND_CASE_CODE)
                                        } else {
                                            ind(retired::B_IND_SCOPEDECL_CODE)
                                        };
                                    lookfor = if ind(retired::B_IND_CASE_BREAK) != 0 {
                                        LOOKFOR_NOBREAK
                                    } else {
                                        LOOKFOR_ANY
                                    };
                                    continue 'main;
                                }

                                // Looking for a switch() label or C++ scope declaration,
                                // ignore other lines, skip {}-blocks.
                                if lookfor == LOOKFOR_CASE || lookfor == LOOKFOR_SCOPEDECL {
                                    if find_last_paren(cstr_bytes(l), LBRACE, RBRACE) != 0
                                        && let Some(p) = find_start_brace()
                                    {
                                        (*cur).line = p.line + 1;
                                        (*cur).col = 0;
                                    }
                                    continue 'main;
                                }

                                // Ignore jump labels with nothing after them.
                                if ind(retired::B_IND_JS) == 0 && cin_islabel() {
                                    l = after_label(cl());
                                    if l.is_null() || cin_nocode(cstr_bytes(l)) != 0 {
                                        continue 'main;
                                    }
                                }

                                // Ignore #defines, #if, etc.
                                // Ignore comment and empty lines.
                                // (need to get the line again, cin_islabel() may have
                                // unlocked it)
                                l = cl();
                                if cin_ispreproc_cont(
                                    &raw mut l,
                                    &raw mut (*cur).line,
                                    &raw mut amount,
                                ) != 0
                                    || cin_nocode(cstr_bytes(l)) != 0
                                {
                                    continue 'main;
                                }

                                // Are we at the start of a cpp base class declaration or
                                // constructor initialization?  XXX
                                n = 0;
                                if lookfor != LOOKFOR_TERM && ind(retired::B_IND_CPP_BASECLASS) > 0
                                {
                                    n = cin_is_cpp_baseclass(&mut cache);
                                    l = cl();
                                }
                                if n != 0 {
                                    if lookfor == LOOKFOR_UNTERM {
                                        continued!(amount);
                                    } else if t0 == b'{' {
                                        // Need to find start of the declaration.
                                        lookfor = LOOKFOR_UNTERM;
                                        ind_continuation = 0;
                                        continue 'main;
                                    } else {
                                        // XXX
                                        amount = get_baseclass_amount(cache.col);
                                    }
                                    break 'main;
                                } else if lookfor == LOOKFOR_CPP_BASECLASS {
                                    // only look, whether there is a cpp base class
                                    // declaration or initialization before the opening brace.
                                    if cin_isterminated(cstr_bytes(l), 1, 0) != 0 {
                                        break 'main;
                                    }
                                    continue 'main;
                                }

                                // What happens next depends on the line being terminated.
                                // If terminated with a ',' only consider it terminating if
                                // there is another unterminated statement behind, eg:
                                //   123,
                                //   sizeof
                                //	  here
                                // Otherwise check whether it is an enumeration or structure
                                // initialisation (not indented) or a variable declaration
                                // (indented).
                                let terminated = cin_isterminated(cstr_bytes(l), 0, 1) as u8;

                                if js_cur_has_key {
                                    js_cur_has_key = false; // only check the first line
                                    if ind(retired::B_IND_JS) != 0 && terminated == b',' {
                                        // For Javascript we might be inside an object:
                                        //   key: something,  <- align with this
                                        //   key: something
                                        // or:
                                        //   key: something +  <- align with this
                                        //       something,
                                        //   key: something
                                        lookfor = LOOKFOR_JS_KEY;
                                    }
                                }
                                if lookfor == LOOKFOR_JS_KEY && cin_has_js_key(cstr_bytes(l)) {
                                    amount = retired::get_indent();
                                    break 'main;
                                }
                                if lookfor == LOOKFOR_COMMA {
                                    if trypos_brace.is_some_and(|b| b.line >= (*cur).line) {
                                        break 'main;
                                    }
                                    if terminated == b',' {
                                        // Line below current line is the one that starts a
                                        // (possibly broken) line ending in a comma.
                                        break 'main;
                                    }
                                    amount = retired::get_indent();
                                    if (*cur).line - 1 == ourscope {
                                        // line above is start of the scope, thus current
                                        // line is the one that stars a (possibly broken)
                                        // line ending in a comma.
                                        break 'main;
                                    }
                                }

                                if terminated == 0
                                    || (lookfor != LOOKFOR_UNTERM && terminated == b',')
                                {
                                    if lookfor != LOOKFOR_ENUM_OR_INIT
                                        && (*skipwhite(l) == b'[' || *l.add(strlen(l) - 1) == b'[')
                                    {
                                        amount += ind_continuation;
                                    }
                                    // if we're in the middle of a paren thing,
                                    // go back to the line that starts it so
                                    // we can get the right prevailing indent
                                    //	   if ( foo &&
                                    //		    bar )

                                    // Position the cursor over the rightmost paren, so that
                                    // matching it will take us back to the start of the line.
                                    // Ignore a match before the start of the block.
                                    find_last_paren(cstr_bytes(l), LPAREN, RPAREN);
                                    trypos = find_match_paren(corr_ind_maxparen(&cur_curpos));
                                    if let (Some(p), Some(b)) = (trypos, trypos_brace)
                                        && is_position_before(p, b)
                                    {
                                        trypos = None;
                                    }

                                    l = cl();

                                    // If we are looking for ',', we also look for matching
                                    // braces.
                                    if trypos.is_none() && terminated == b',' {
                                        if find_last_paren(cstr_bytes(l), LBRACE, RBRACE) != 0 {
                                            trypos = find_start_brace();
                                        }
                                        l = cl();
                                    }

                                    if let Some(p) = trypos {
                                        // Check if we are on a case label now.  This is
                                        // handled above.
                                        //	   case xx:  if ( asdf &&
                                        //			    asdf)
                                        *cur = p;
                                        l = cl();
                                        if cin_iscase(cstr_bytes(l), false)
                                            || cin_isscopedecl(cstr_bytes(l))
                                        {
                                            (*cur).line += 1;
                                            (*cur).col = 0;
                                            continue 'main;
                                        }
                                    }

                                    // Skip over continuation lines to find the one to get the
                                    // indent from
                                    // char *usethis = "bla{backslash}
                                    //		 bla",
                                    //      here;
                                    if terminated == b',' {
                                        while (*cur).line > 1 {
                                            l = gl((*cur).line - 1);
                                            if !ends_in_backslash(cstr_bytes(l)) {
                                                break;
                                            }
                                            (*cur).line -= 1;
                                            (*cur).col = 0;
                                        }
                                        l = cl();
                                    }

                                    // Get indent and pointer to text for current line,
                                    // ignoring any jump label.  XXX
                                    if ind(retired::B_IND_JS) != 0 {
                                        cur_amount = retired::get_indent();
                                    } else {
                                        cur_amount = skip_label((*cur).line, &raw mut l);
                                    }
                                    // If this is just above the line we are indenting, and it
                                    // starts with a '{', line it up with this line.
                                    //		while (not)
                                    // ->		{
                                    //		}
                                    if terminated != b',' && lookfor != LOOKFOR_TERM && t0 == b'{' {
                                        amount = cur_amount;
                                        // Only add b_ind_open_extra when the current line
                                        // doesn't start with a '{', which must have a match
                                        // in the same line (scope is the same).  Probably:
                                        //	{ 1, 2 },
                                        // ->	{ 3, 4 }
                                        if *skipwhite(l) != b'{' {
                                            amount += ind(retired::B_IND_OPEN_EXTRA);
                                        }

                                        if ind(retired::B_IND_CPP_BASECLASS) != 0
                                            && ind(retired::B_IND_JS) == 0
                                        {
                                            // have to look back, whether it is a cpp base
                                            // class declaration or initialization
                                            lookfor = LOOKFOR_CPP_BASECLASS;
                                            continue 'main;
                                        }
                                        break 'main;
                                    }

                                    // Check if we are after an "if", "while", etc.
                                    // Also allow "   } else".
                                    if cin_is_cinword(cstr_bytes(l))
                                        || cin_iselse(cstr_bytes(skipwhite(l))) != 0
                                    {
                                        // Found an unterminated line after an if (), line up
                                        // with the last one.
                                        //	 if (cond)
                                        //		    100 +
                                        // ->		here;
                                        if lookfor == LOOKFOR_UNTERM
                                            || lookfor == LOOKFOR_ENUM_OR_INIT
                                        {
                                            continued!(amount);
                                            break 'main;
                                        }

                                        // If this is just above the line we are indenting, we
                                        // are finished.
                                        //	    while (not)
                                        // ->		here;
                                        // Otherwise this indent can be used when the line
                                        // before this is terminated.
                                        //	yyy;
                                        //	if (stat)
                                        //	    while (not)
                                        //		xxx;
                                        // ->	here;
                                        amount = cur_amount;
                                        if t0 == b'{' {
                                            amount += ind(retired::B_IND_OPEN_EXTRA);
                                        }
                                        if lookfor != LOOKFOR_TERM {
                                            amount += ind(retired::B_IND_LEVEL)
                                                + ind(retired::B_IND_NO_BRACE);
                                            break 'main;
                                        }

                                        // Special trick: when expecting the while () after a
                                        // do, line up with the while()
                                        //     do
                                        //	    x = 1;
                                        // ->  here
                                        l = skipwhite(cl());
                                        if cin_isdo(cstr_bytes(l)) != 0 {
                                            if whilelevel == 0 {
                                                break 'main;
                                            }
                                            whilelevel -= 1;
                                        }

                                        // When searching for a terminated line, don't use the
                                        // one between the "if" and the matching "else".
                                        // Need to use the scope of this "else".  XXX
                                        // If whilelevel != 0 continue looking for a "do {".
                                        if cin_iselse(cstr_bytes(l)) != 0 && whilelevel == 0 {
                                            // If we're looking at "} else", let's make sure we
                                            // find the opening brace of the enclosing scope,
                                            // not the one from "if () {".
                                            if *l == b'}' {
                                                (*cur).col = l.offset_from(cl()) as i32 + 1;
                                            }

                                            if find_start_brace().is_none_or(|p| {
                                                find_match(LOOKFOR_IF, p.line) == FAIL
                                            }) {
                                                break 'main;
                                            }
                                        }
                                    } else {
                                        // If we're below an unterminated line that is not an
                                        // "if" or something, we may line up with this line or
                                        // add something for a continuation line, depending on
                                        // the line before this one.

                                        // Found two unterminated lines on a row, line up with
                                        // the last one.
                                        //   c = 99 +
                                        //	    100 +
                                        // ->  here;
                                        if lookfor == LOOKFOR_UNTERM {
                                            // When line ends in a comma add extra indent
                                            if terminated == b',' {
                                                amount += ind_continuation;
                                            }
                                            break 'main;
                                        }

                                        if lookfor == LOOKFOR_ENUM_OR_INIT {
                                            // Found two lines ending in ',', lineup with the
                                            // lowest one, but check for cpp base class
                                            // declaration/initialization, if it is an
                                            // opening brace or we are looking just for
                                            // enumerations/initializations.
                                            if terminated == b',' {
                                                if ind(retired::B_IND_CPP_BASECLASS) == 0 {
                                                    break 'main;
                                                }

                                                lookfor = LOOKFOR_CPP_BASECLASS;
                                                continue 'main;
                                            }

                                            // Ignore unterminated lines in between, but
                                            // reduce indent.
                                            if amount > cur_amount {
                                                amount = cur_amount;
                                            }
                                        } else {
                                            // Found first unterminated line on a row, may
                                            // line up with this line, remember its indent
                                            //	    100 +
                                            // ->	    here;
                                            l = cl();
                                            amount = cur_amount;

                                            n = strlen(l) as i32;
                                            if ind(retired::B_IND_JS) != 0
                                                && terminated == b','
                                                && (*skipwhite(l) == b']'
                                                    || (n >= 2
                                                        && *l.offset(n as isize - 2) == b']'))
                                            {
                                                break 'main;
                                            }

                                            // If previous line ends in ',', check whether we
                                            // are in an initialization or enum
                                            // struct xxx =
                                            // {
                                            //      sizeof a,
                                            //      124 };
                                            // or a normal possible continuation line.
                                            // but only, of no other statement has been found
                                            // yet.
                                            if lookfor == LOOKFOR_INITIAL && terminated == b',' {
                                                if ind(retired::B_IND_JS) != 0 {
                                                    // Search for a line ending in a comma
                                                    // and line up with the line below it
                                                    // (could be the current line).
                                                    // some = [
                                                    //     1,     <- line up here
                                                    //     2,
                                                    // some = [
                                                    //     3 +    <- line up here
                                                    //       4 *
                                                    //        5,
                                                    //     6,
                                                    if cin_iscomment(skipwhite(l)) != 0 {
                                                        break 'main;
                                                    }
                                                    lookfor = LOOKFOR_COMMA;
                                                    if let Some(p) =
                                                        find_match_char(b'[' as i8, maxparen())
                                                    {
                                                        if p.line == (*cur).line - 1 {
                                                            // Current line is first inside
                                                            // [], line up with it.
                                                            break 'main;
                                                        }
                                                        ourscope = p.line;
                                                    }
                                                } else {
                                                    lookfor = LOOKFOR_ENUM_OR_INIT;
                                                    cont_amount = cin_first_id_amount();
                                                }
                                            } else {
                                                if lookfor == LOOKFOR_INITIAL
                                                    && ends_in_backslash(cstr_bytes(l))
                                                {
                                                    // XXX
                                                    cont_amount = cin_get_equal_amount((*cur).line);
                                                }
                                                if lookfor != LOOKFOR_TERM
                                                    && lookfor != LOOKFOR_JS_KEY
                                                    && lookfor != LOOKFOR_COMMA
                                                    && raw_string_start != (*cur).line
                                                {
                                                    lookfor = LOOKFOR_UNTERM;
                                                }
                                            }
                                        }
                                    }
                                } else if cin_iswhileofdo_end(i32::from(terminated)) != 0 {
                                    // Check whether this is a "while" that should have a
                                    // matching "do"
                                    // XXX
                                    // Found an unterminated line after a while ();, line up
                                    // with the last one.
                                    //	    while (cond);
                                    //	    100 +		<- line up with this one
                                    // ->	    here;
                                    if lookfor == LOOKFOR_UNTERM || lookfor == LOOKFOR_ENUM_OR_INIT
                                    {
                                        continued!(amount);
                                        break 'main;
                                    }

                                    if whilelevel == 0 {
                                        lookfor = LOOKFOR_TERM;
                                        amount = retired::get_indent(); // XXX
                                        if t0 == b'{' {
                                            amount += ind(retired::B_IND_OPEN_EXTRA);
                                        }
                                    }
                                    whilelevel += 1;
                                } else {
                                    // We are after a "normal" statement.
                                    // If we had another statement we can stop now and use the
                                    // indent of that other statement.
                                    // Otherwise the indent of the current statement may be
                                    // used, search backwards for the next "normal" statement.

                                    // Skip single break line, if before a switch label. It
                                    // may be lined up with the case label.
                                    if lookfor == LOOKFOR_NOBREAK
                                        && cin_isbreak(cstr_bytes(skipwhite(cl()))) != 0
                                    {
                                        lookfor = LOOKFOR_ANY;
                                        continue 'main;
                                    }

                                    // Handle "do {" line.
                                    if whilelevel > 0 {
                                        l = cin_skipcomment(cl());
                                        if cin_isdo(cstr_bytes(l)) != 0 {
                                            amount = retired::get_indent(); // XXX
                                            whilelevel -= 1;
                                            continue 'main;
                                        }
                                    }

                                    // Found a terminated line above an unterminated line. Add
                                    // the amount for a continuation line.
                                    //   x = 1;
                                    //   y = foo +
                                    // ->	here;
                                    // or
                                    //   int x = 1;
                                    //   int foo,
                                    // ->	here;
                                    if lookfor == LOOKFOR_UNTERM || lookfor == LOOKFOR_ENUM_OR_INIT
                                    {
                                        continued!(amount);
                                        break 'main;
                                    }

                                    // Found a terminated line above a terminated line or "if"
                                    // etc. line. Use indent of last line below this.
                                    //   x = 1;
                                    //   if (asdf)	    <- line up with this one
                                    //	x = 3;
                                    // ->	here;
                                    if lookfor == LOOKFOR_TERM {
                                        if !lookfor_break && whilelevel == 0 {
                                            break 'main;
                                        }
                                    } else {
                                        // First line above the one we're indenting is
                                        // terminated.  To know what needs to be done look
                                        // further backward for a terminated line.
                                        loop {
                                            // Skip "if (stat)" etc.: position the cursor over
                                            // the rightmost paren, so that matching it will
                                            // take us back to the start of the line.
                                            // XXX
                                            l = cl();
                                            if find_last_paren(cstr_bytes(l), LPAREN, RPAREN) != 0
                                                && let Some(p) = find_match_paren(maxparen())
                                            {
                                                // Check if we are on a case label now.
                                                // This is handled above.
                                                //	   case xx:  if ( asdf &&
                                                //			    asdf)
                                                *cur = p;
                                                l = cl();
                                                if cin_iscase(cstr_bytes(l), false)
                                                    || cin_isscopedecl(cstr_bytes(l))
                                                {
                                                    (*cur).line += 1;
                                                    (*cur).col = 0;
                                                    continue 'main;
                                                }
                                            }

                                            // When aligning with the case statement, don't
                                            // align to a statement after it.
                                            //  case 1: {   <-- don't use this { position
                                            //	stat;
                                            //  }
                                            //  case 2:
                                            //	stat;
                                            // }
                                            iscase = ind(retired::B_IND_KEEP_CASE_LABEL) != 0
                                                && cin_iscase(cstr_bytes(l), false);

                                            // Get indent and pointer to text for current
                                            // line, ignoring any jump label.
                                            amount = skip_label((*cur).line, &raw mut l);

                                            if t0 == b'{' {
                                                amount += ind(retired::B_IND_OPEN_EXTRA);
                                            }
                                            // See remark above: "Only add b_ind_open_extra.."
                                            l = skipwhite(l);
                                            if *l == b'{' {
                                                amount -= ind(retired::B_IND_OPEN_EXTRA);
                                            }
                                            lookfor =
                                                if iscase { LOOKFOR_ANY } else { LOOKFOR_TERM };

                                            // When a terminated line starts with "else" skip
                                            // to the matching "if":
                                            //       else 3;
                                            //	     indent this;
                                            // Need to use the scope of this "else".  XXX
                                            // If whilelevel != 0 continue looking for a
                                            // "do {".
                                            if lookfor == LOOKFOR_TERM
                                                && *l != b'}'
                                                && cin_iselse(cstr_bytes(l)) != 0
                                                && whilelevel == 0
                                            {
                                                if find_start_brace().is_none_or(|p| {
                                                    find_match(LOOKFOR_IF, p.line) == FAIL
                                                }) {
                                                    break 'main;
                                                }
                                                continue 'main;
                                            }

                                            // If we're at the end of a block, skip to the
                                            // start of that block.
                                            l = cl();
                                            if find_last_paren(cstr_bytes(l), LBRACE, RBRACE) != 0 {
                                                // XXX
                                                if let Some(p) = find_start_brace() {
                                                    *cur = p;
                                                    // if not "else {" check for terminated
                                                    // again, but skip block for "} else {"
                                                    l = cin_skipcomment(cl());
                                                    if *l == b'}' || cin_iselse(cstr_bytes(l)) == 0
                                                    {
                                                        continue;
                                                    }
                                                    (*cur).line += 1;
                                                    (*cur).col = 0;
                                                }
                                            }
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // add extra indent for a comment
                    if cin_iscomment(theline) != 0 {
                        amount += ind(retired::B_IND_COMMENT);
                    }

                    // subtract extra left-shift for jump labels
                    if ind(retired::B_IND_JUMP_LABEL) > 0 && original_line_islabel {
                        amount -= ind(retired::B_IND_JUMP_LABEL);
                    }

                    break 'theend;
                }

                // Ok -- we're not inside any sort of structure at all!
                //
                // this means we're at the top level, and everything should
                // basically just match where the previous line is, except
                // for the lines immediately following a function declaration,
                // which are K&R-style parameters and need to be indented.

                // if our line starts with an open brace, forget about any
                // prevailing indent and make sure it looks like the start
                // of a function
                if t0 == b'{' {
                    amount = ind(retired::B_IND_FIRST_OPEN);
                    break 'theend;
                }
                // If the NEXT line is a function declaration, the current
                // line needs to be indented as a function type spec.
                // Don't do this if the current line looks like a comment or if the
                // current line is terminated, ie. ends in ';', or if the current line
                // contains { or }: "void f() {\n if (1)"
                if cur_curpos.line < line_count()
                    && cin_nocode(cstr_bytes(theline)) == 0
                    && !core::ffi::CStr::from_ptr(theline.cast())
                        .to_bytes()
                        .iter()
                        .any(|c| *c == b'{' || *c == b'}')
                    && cin_ends_in(cstr_bytes(theline), b":") == 0
                    && cin_ends_in(cstr_bytes(theline), b",") == 0
                    && cin_isfuncdecl(ptr::null_mut(), cur_curpos.line + 1, cur_curpos.line + 1)
                        != 0
                    && cin_isterminated(cstr_bytes(theline), 0, 1) == 0
                {
                    amount = ind(retired::B_IND_FUNC_TYPE);
                    break 'theend;
                }

                // search backwards until we find something we recognize
                amount = 0;
                *cur = cur_curpos;
                while (*cur).line > 1 {
                    (*cur).line -= 1;
                    (*cur).col = 0;

                    l = cl();

                    // If we're in a comment or raw string now, skip to the start
                    // of it.
                    // XXX
                    if let Some(p) = ind_find_start_cors(None) {
                        (*cur).line = p.line + 1;
                        (*cur).col = 0;
                        continue;
                    }

                    // Are we at the start of a cpp base class declaration or
                    // constructor initialization?  XXX
                    n = 0;
                    if ind(retired::B_IND_CPP_BASECLASS) != 0 {
                        n = cin_is_cpp_baseclass(&mut cache);
                        l = cl();
                    }
                    if n != 0 {
                        // XXX
                        amount = get_baseclass_amount(cache.col);
                        break;
                    }

                    // Skip preprocessor directives and blank lines.
                    if cin_ispreproc_cont(&raw mut l, &raw mut (*cur).line, &raw mut amount) != 0 {
                        continue;
                    }

                    if cin_nocode(cstr_bytes(l)) != 0 {
                        continue;
                    }

                    // If the previous line ends in ',', use one level of
                    // indentation:
                    // int foo,
                    //     bar;
                    // do this before checking for '}' in case of eg.
                    // enum foobar
                    // {
                    //   ...
                    // } foo,
                    //   bar;
                    let mut continues = cin_ends_in(cstr_bytes(l), b",") != 0;
                    if !continues && *l != 0 {
                        n = i32::from(*l.add(strlen(l) - 1));
                        continues = n == i32::from(b'\\');
                    }
                    if continues {
                        // take us back to opening paren
                        if find_last_paren(cstr_bytes(l), LPAREN, RPAREN) != 0
                            && let Some(p) = find_match_paren(maxparen())
                        {
                            *cur = p;
                        }

                        // For a line ending in ',' that is a continuation line go
                        // back to the first line with a backslash:
                        // char *foo = "bla{backslash}
                        //		 bla",
                        //      here;
                        while n == 0 && (*cur).line > 1 {
                            l = gl((*cur).line - 1);
                            if !ends_in_backslash(cstr_bytes(l)) {
                                break;
                            }
                            (*cur).line -= 1;
                            (*cur).col = 0;
                        }

                        amount = retired::get_indent(); // XXX

                        if amount == 0 {
                            amount = cin_first_id_amount();
                        }
                        if amount == 0 {
                            amount = ind_continuation;
                        }
                        break;
                    }

                    // If the line looks like a function declaration, and we're
                    // not in a comment, put it the left margin.
                    if cin_isfuncdecl(ptr::null_mut(), cur_curpos.line, 0) != 0 {
                        // XXX
                        break;
                    }
                    l = cl();

                    // Finding the closing '}' of a previous function.  Put
                    // current line at the left margin.  For when 'cino' has "fs".
                    if *skipwhite(l) == b'}' {
                        break;
                    }

                    //			    (matching {)
                    // If the previous line ends on '};' (maybe followed by
                    // comments) align at column 0.  For example:
                    // char *string_array[] = { "foo",
                    //     / * x * / "b};ar" }; / * foobar * /
                    if cin_ends_in(cstr_bytes(l), b"};") != 0 {
                        break;
                    }

                    // If the previous line ends on '[' we are probably in an
                    // array constant:
                    // something = [
                    //     234,  <- extra indent
                    if cin_ends_in(cstr_bytes(l), b"[") != 0 {
                        amount = retired::get_indent() + ind_continuation;
                        break;
                    }

                    // Find a line only has a semicolon that belongs to a previous
                    // line ending in '}', e.g. before an #endif.  Don't increase
                    // indent then.
                    look = skipwhite(l);
                    if *look == b';' && cin_nocode(cstr_bytes(look.add(1))) != 0 {
                        let curpos_save = *cur;

                        while (*cur).line > 1 {
                            (*cur).line -= 1;
                            look = gl((*cur).line);
                            if !(cin_nocode(cstr_bytes(look)) != 0
                                || cin_ispreproc_cont(
                                    &raw mut look,
                                    &raw mut (*cur).line,
                                    &raw mut amount,
                                ) != 0)
                            {
                                break;
                            }
                        }
                        if (*cur).line > 0 && cin_ends_in(cstr_bytes(look), b"}") != 0 {
                            break;
                        }

                        *cur = curpos_save;
                    }

                    // If the PREVIOUS line is a function declaration, the current
                    // line (and the ones that follow) needs to be indented as
                    // parameters.
                    if cin_isfuncdecl(&raw mut l, (*cur).line, 0) != 0 {
                        amount = ind(retired::B_IND_PARAM);
                        break;
                    }

                    // If the previous line ends in ';' and the line before the
                    // previous line ends in ',' or '\', ident to column zero:
                    // int foo,
                    //     bar;
                    // indent_to_0 here;
                    if cin_ends_in(cstr_bytes(l), b";") != 0 {
                        l = gl((*cur).line - 1);
                        if cin_ends_in(cstr_bytes(l), b",") != 0 || ends_in_backslash(cstr_bytes(l))
                        {
                            break;
                        }
                        l = cl();
                    }

                    // Doesn't look like anything interesting... so just
                    // use the indent of this line.
                    //
                    // Position the cursor over the rightmost paren, so that
                    // matching it will take us back to the start of the line.
                    find_last_paren(cstr_bytes(l), LPAREN, RPAREN);

                    if let Some(p) = find_match_paren(maxparen()) {
                        *cur = p;
                    }
                    amount = retired::get_indent(); // XXX
                    break;
                }

                // add extra indent for a comment
                if cin_iscomment(theline) != 0 {
                    amount += ind(retired::B_IND_COMMENT);
                }

                // add extra indent if the previous line ended in a backslash:
                //	      "asdfasdf{backslash}
                //		  here";
                //	    char *foo = "asdf{backslash}
                //			 here";
                if cur_curpos.line > 1 {
                    l = gl(cur_curpos.line - 1);
                    if ends_in_backslash(cstr_bytes(l)) {
                        cur_amount = cin_get_equal_amount(cur_curpos.line - 1);
                        if cur_amount > 0 {
                            amount = cur_amount;
                        } else if cur_amount == 0 {
                            amount += ind_continuation;
                        }
                    }
                }
            }
            if amount < 0 {
                amount = 0;
            }
            amount
        };

        // put the cursor back where it belongs
        *cur = cur_curpos;

        amount
    }
}
export!(safe reovim_get_c_indent,get_c_indent,() -> i32);

/// Find the matching "if" for an "else" (or "do" for a "while") within the
/// scope starting at "ourscope"; leaves the cursor on it and returns OK.
fn find_match(lookfor: i32, ourscope: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        let cur = cursor();
        let mut elselevel;
        let mut whilelevel;

        if lookfor == LOOKFOR_IF {
            elselevel = 1;
            whilelevel = 0;
        } else {
            elselevel = 0;
            whilelevel = 1;
        }

        (*cur).col = 0;

        while (*cur).line > ourscope + 1 {
            (*cur).line -= 1;
            (*cur).col = 0;

            let mut look = cin_skipcomment(retired::get_cursor_line_ptr());
            if cin_iselse(cstr_bytes(look)) == 0
                && cin_isif(cstr_bytes(look)) == 0
                && cin_isdo(cstr_bytes(look)) == 0 // XXX
                && cin_iswhileofdo(cstr_bytes(look), (*cur).line) == 0
            {
                continue;
            }

            // if we've gone outside the braces entirely,
            // we must be out of scope...
            let Some(theirscope) = find_start_brace() else {
                break;
            };

            // and if the brace enclosing this is further
            // back than the one enclosing the else, we're
            // out of luck too.
            if theirscope.line < ourscope {
                break;
            }

            // and if they're enclosed in a *deeper* brace,
            // then we can ignore it because it's in a
            // different scope...
            if theirscope.line > ourscope {
                continue;
            }

            // if it was an "else" (that's not an "else if")
            // then we need to go back to another if, so
            // increment elselevel
            look = cin_skipcomment(retired::get_cursor_line_ptr());
            if !(lookfor == LOOKFOR_IF && whilelevel != 0) {
                if cin_iselse(cstr_bytes(look)) != 0 {
                    let mightbeif = cin_skipcomment(look.add(4));
                    if cin_isif(cstr_bytes(mightbeif)) == 0 {
                        elselevel += 1;
                    }
                    continue;
                }

                // if it was a "while" then we need to go back to
                // another "do", so increment whilelevel.  XXX
                if cin_isif(cstr_bytes(look)) != 0 {
                    elselevel -= 1;
                    // When looking for an "if" ignore "while"s that
                    // get in the way.
                    if elselevel == 0 && lookfor == LOOKFOR_IF {
                        whilelevel = 0;
                    }
                }
            }

            if cin_iswhileofdo(cstr_bytes(look), (*cur).line) != 0 {
                whilelevel += 1;
                continue;
            }

            // If it's a "do" decrement whilelevel
            if cin_isdo(cstr_bytes(look)) != 0 {
                whilelevel -= 1;
            }

            // if we've used up all the elses, then
            // this must be the if that we want!
            // match the indent level of that if.
            if elselevel <= 0 && whilelevel <= 0 {
                return OK;
            }
        }
        FAIL
    }
}

const KEY_OPEN_FORW: i32 = 0x101;
const KEY_OPEN_BACK: i32 = 0x102;
const KEY_COMPLETE: i32 = 0x103;

static CINKEYS_PARSE_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Dump `cinkeys`/`indentkeys` parse count if `RVI_CINKEYS_STATS_PATH` is set.
pub fn dump_cinkeys_stats() {
    if let Ok(path) = std::env::var("RVI_CINKEYS_STATS_PATH")
        && !path.is_empty()
    {
        let count = CINKEYS_PARSE_COUNT.load(std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"parses\":{count}}}\n"));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyWhen {
    Default,
    Star,
    Bang,
}

#[derive(Debug, PartialEq, Eq)]
enum IndentKeyKind {
    Key(i32),
    Else,
    Colon,
    Word {
        text: Box<[u8]>,
        icase: bool,
        last_byte: u8,
    },
}

#[derive(Debug, PartialEq, Eq)]
struct IndentKey {
    when: KeyWhen,
    only_empty: bool,
    kind: IndentKeyKind,
}

struct ParsedCinkeys {
    raw: Box<[u8]>,
    items: Box<[IndentKey]>,
    /// Per-stage (`0='*'`, `1='!'`, `2=default`) 128-bit ASCII bitmask of keys
    /// that can possibly match at least one item in that stage.
    ascii_mask: [u128; 3],
    /// Whether any item in that stage can match a non-ASCII or special keycode.
    has_other: [bool; 3],
}

#[inline]
fn cinkeys_stage(when: i32) -> usize {
    match when as u8 {
        b'*' => 0,
        b'!' => 1,
        _ => 2,
    }
}

#[inline]
fn item_matches_stage(item_when: KeyWhen, stage: usize) -> bool {
    match stage {
        0 => item_when == KeyWhen::Star,
        1 => item_when == KeyWhen::Bang,
        _ => item_when != KeyWhen::Star,
    }
}

fn parse_cinkeys_bytes(raw: &[u8], mut resolve_special: impl FnMut(&[u8]) -> i32) -> ParsedCinkeys {
    CINKEYS_PARSE_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut items = Vec::new();
    let mut ascii_mask = [0u128; 3];
    let mut has_other = [false; 3];
    let mut i = 0usize;
    let len = raw.len();

    while i < len {
        let when = match raw[i] {
            b'*' => {
                i += 1;
                KeyWhen::Star
            }
            b'!' => {
                i += 1;
                KeyWhen::Bang
            }
            _ => KeyWhen::Default,
        };
        let only_empty = if i < len && raw[i] == b'0' {
            i += 1;
            true
        } else {
            false
        };

        let mut push_item = |kind: IndentKeyKind| {
            for stage in 0..3 {
                if !item_matches_stage(when, stage) {
                    continue;
                }
                match &kind {
                    IndentKeyKind::Key(k) => {
                        if (0..128).contains(k) {
                            ascii_mask[stage] |= 1u128 << (*k as u32);
                        } else {
                            has_other[stage] = true;
                        }
                    }
                    IndentKeyKind::Else => {
                        ascii_mask[stage] |= 1u128 << u32::from(b'e');
                    }
                    IndentKeyKind::Colon => {
                        ascii_mask[stage] |= 1u128 << u32::from(b':');
                    }
                    IndentKeyKind::Word {
                        icase, last_byte, ..
                    } => {
                        // `KEY_COMPLETE` can match any `Word` item.
                        has_other[stage] = true;
                        if *last_byte < 128 {
                            ascii_mask[stage] |= 1u128 << u32::from(*last_byte);
                            if *icase {
                                ascii_mask[stage] |=
                                    1u128 << u32::from(last_byte.to_ascii_lowercase());
                                ascii_mask[stage] |=
                                    1u128 << u32::from(last_byte.to_ascii_uppercase());
                            }
                        }
                    }
                }
            }
            items.push(IndentKey {
                when,
                only_empty,
                kind,
            });
        };

        if i + 1 < len && raw[i] == b'^' && (b'?'..=b'_').contains(&raw[i + 1]) {
            push_item(IndentKeyKind::Key(i32::from(raw[i + 1] ^ 0x40)));
            i += 2;
        } else if i < len && raw[i] == b'o' {
            push_item(IndentKeyKind::Key(KEY_OPEN_FORW));
            i += 1;
        } else if i < len && raw[i] == b'O' {
            push_item(IndentKeyKind::Key(KEY_OPEN_BACK));
            i += 1;
        } else if i < len && raw[i] == b'e' {
            push_item(IndentKeyKind::Else);
            i += 1;
        } else if i < len && raw[i] == b':' {
            push_item(IndentKeyKind::Colon);
            i += 1;
        } else if i < len && raw[i] == b'<' {
            // Neovim checks BOTH the single-char pseudo-names (`<>!*oOe0:`) AND
            // `get_special_key_code(look + 1)` independently (so e.g. `*<enter>`
            // matches both literal `'e'` and `<CR>`).
            if i + 1 < len {
                let literal = if b"<>!*oOe0:".contains(&raw[i + 1]) {
                    let code = i32::from(raw[i + 1]);
                    push_item(IndentKeyKind::Key(code));
                    Some(code)
                } else {
                    None
                };
                let special = resolve_special(&raw[i + 1..]);
                if special != 0 && literal != Some(special) {
                    push_item(IndentKeyKind::Key(special));
                }
            }
            while i < len && raw[i] != b'>' {
                i += 1;
            }
            while i < len && raw[i] == b'>' {
                i += 1;
            }
        } else if i + 1 < len && raw[i] == b'=' && raw[i + 1] != b',' {
            i += 1;
            let icase = i < len && raw[i] == b'~';
            if icase {
                i += 1;
            }
            let start = i;
            while i < len && raw[i] != b',' {
                i += 1;
            }
            if i > start {
                let word = &raw[start..i];
                push_item(IndentKeyKind::Word {
                    text: word.into(),
                    icase,
                    last_byte: word[word.len() - 1],
                });
            }
        } else if i < len {
            push_item(IndentKeyKind::Key(i32::from(raw[i])));
            i += 1;
        }

        // Skip over ", " separator (matches `reovim_skip_to_option_part`).
        if i < len && raw[i] == b',' {
            i += 1;
        }
        while i < len && raw[i] == b' ' {
            i += 1;
        }
    }

    ParsedCinkeys {
        raw: raw.into(),
        items: items.into_boxed_slice(),
        ascii_mask,
        has_other,
    }
}

const CINKEYS_CACHE_CAP: usize = 8;

struct CinkeysCache {
    entries: Vec<ParsedCinkeys>,
}

impl CinkeysCache {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn get_or_parse(
        &mut self,
        raw: &[u8],
        resolve_special: impl FnMut(&[u8]) -> i32,
    ) -> &ParsedCinkeys {
        if let Some(pos) = self.entries.iter().position(|e| e.raw.as_ref() == raw) {
            if pos != 0 {
                let entry = self.entries.remove(pos);
                self.entries.insert(0, entry);
            }
            return &self.entries[0];
        }
        let parsed = parse_cinkeys_bytes(raw, resolve_special);
        if self.entries.len() >= CINKEYS_CACHE_CAP {
            self.entries.pop();
        }
        self.entries.insert(0, parsed);
        &self.entries[0]
    }
}

thread_local! {
    static CINKEYS_CACHE: std::cell::RefCell<CinkeysCache> =
        const { std::cell::RefCell::new(CinkeysCache::new()) };
}

/// Check if character "keytyped" is in 'cinkeys' (or 'indentkeys' when an
/// indent expression is set) for the stage "when".
fn in_cinkeys(keytyped: i32, when: i32, line_is_empty: bool) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        if keytyped == 0 {
            // Can happen with CTRL-Y and CTRL-E on a short line.
            return false;
        }

        let b = *retired::curbuf();
        let look: *const u8 = if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::INDENTEXPR)
            .cast_const()
            != 0
        {
            load(b, retired::B_P_INDK) // 'indentexpr' set: use 'indentkeys'
        } else {
            load(b, retired::B_P_CINK) // 'indentexpr' empty: use 'cinkeys'
        };
        if look.is_null() || *look == 0 {
            return false;
        }
        let raw_len = crate::garray::string_len(look);
        let raw = core::slice::from_raw_parts(look, raw_len);
        let stage = cinkeys_stage(when);

        CINKEYS_CACHE.with_borrow_mut(|cache| {
            let parsed = cache.get_or_parse(raw, |tail| {
                // `tail` is a subslice of `raw` which is NUL-terminated at `look.add(raw_len)`.
                let offset = tail.as_ptr().offset_from(look);
                retired::get_special_key_code(look.offset(offset))
            });

            if (0..128).contains(&keytyped) {
                if (parsed.ascii_mask[stage] & (1u128 << (keytyped as u32))) == 0 {
                    return false;
                }
            } else if !parsed.has_other[stage] {
                return false;
            }

            let cur = cursor();
            for item in &parsed.items {
                let mut try_match = item_matches_stage(item.when, stage);
                let try_match_word = if item.only_empty {
                    let w = try_match;
                    if !line_is_empty {
                        try_match = false;
                    }
                    w
                } else {
                    false
                };

                match &item.kind {
                    IndentKeyKind::Key(code) => {
                        if try_match && keytyped == *code {
                            return true;
                        }
                    }
                    IndentKeyKind::Else => {
                        if try_match && keytyped == i32::from(b'e') && (*cur).col >= 4 {
                            let p: *const u8 = retired::get_cursor_line_ptr();
                            let at = p.offset((*cur).col as isize - 4);
                            if skipwhite(p) == at && cstr_bytes(at).starts_with(b"else") {
                                return true;
                            }
                        }
                    }
                    IndentKeyKind::Colon => {
                        if try_match && keytyped == i32::from(b':') {
                            let mut p = retired::get_cursor_line_ptr();
                            if cin_iscase(cstr_bytes(p), false)
                                || cin_isscopedecl(cstr_bytes(p))
                                || cin_islabel()
                            {
                                return true;
                            }
                            p = retired::get_cursor_line_ptr();
                            let col = (*cur).col as isize;
                            if col > 2 && *p.offset(col - 1) == b':' && *p.offset(col - 2) == b':' {
                                *p.offset(col - 1) = b' ';
                                let i = cin_iscase(cstr_bytes(p), false)
                                    || cin_isscopedecl(cstr_bytes(p))
                                    || cin_islabel();
                                p = retired::get_cursor_line_ptr();
                                *p.offset(col - 1) = b':';
                                if i {
                                    return true;
                                }
                            }
                        }
                    }
                    IndentKeyKind::Word {
                        text,
                        icase,
                        last_byte,
                    } => {
                        let len = text.len() as isize;
                        if (try_match || try_match_word) && (*cur).col as isize >= len {
                            let mut matched = false;
                            let same = |s: *const u8| -> bool {
                                if *icase {
                                    retired::mb_strnicmp(s, text.as_ptr(), text.len()) == 0
                                } else {
                                    cstr_bytes(s).starts_with(text)
                                }
                            };

                            if keytyped == KEY_COMPLETE {
                                let line: *const u8 = retired::get_cursor_line_ptr();
                                let mut s = line.offset((*cur).col as isize);
                                while s > line {
                                    let n = retired::mb_prevptr((line).cast_mut(), (s).cast_mut());
                                    if !retired::vim_iswordp(n) {
                                        break;
                                    }
                                    s = n;
                                }
                                if s.offset(len) <= line.offset((*cur).col as isize) && same(s) {
                                    matched = true;
                                }
                            } else {
                                let last = i32::from(*last_byte);
                                if keytyped == last
                                    || (*icase
                                        && (0..256).contains(&keytyped)
                                        && retired::tolower(keytyped) == retired::tolower(last))
                                {
                                    let line: *const u8 = retired::get_cursor_pos_ptr();
                                    if ((*cur).col as isize == len
                                        || !retired::vim_iswordc(i32::from(*line.offset(-len - 1))))
                                        && same(line.offset(-len))
                                    {
                                        matched = true;
                                    }
                                }
                            }
                            if matched
                                && try_match_word
                                && !try_match
                                && retired::getwhitecols_curline() != (*cur).col as isize - len
                            {
                                matched = false;
                            }
                            if matched {
                                return true;
                            }
                        }
                    }
                }
            }
            false
        })
    }
}
export!(safe reovim_in_cinkeys,in_cinkeys,(keytyped:i32,when:i32,line_is_empty:bool) -> bool);

/// Return `true` if `line` is empty, a `#` preprocessor line, or contains a statement
/// boundary (`{`, `}`, or `;` followed by no code) outside comments.
fn cin_line_has_stmt_boundary(line: &[u8], hash_comment: bool) -> bool {
    let mut s = skipwhite_bytes(line);
    if s.is_empty() || s[0] == b'#' {
        return true;
    }
    while !s.is_empty() {
        let skip = cin_skipcomment_offset(s, hash_comment);
        s = &s[skip..];
        if s.is_empty() {
            break;
        }
        if s[0] == b'{' || s[0] == b'}' || (s[0] == b';' && cin_nocode_bytes(&s[1..], hash_comment))
        {
            return true;
        }
        s = &s[1..];
    }
    false
}

/// Pure Safe parser for the fractional digits after `'.'` in `'cinoptions'` (e.g. `.5s`).
/// Returns `(fraction_value, divider, bytes_consumed)`.
fn parse_cino_fraction(bytes: &[u8]) -> (i32, i32, usize) {
    let mut val: i64 = 0;
    let mut divider = 0i32;
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        val = val
            .saturating_mul(10)
            .saturating_add(i64::from(bytes[i] - b'0'));
        divider = if divider != 0 {
            divider.wrapping_mul(10)
        } else {
            10
        };
        i += 1;
    }
    (
        val.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        divider,
        i,
    )
}

/// Return the index of the first occurrence of `needle` in `bytes`, or `bytes.len()`.
fn find_byte_or_len(bytes: &[u8], needle: u8) -> usize {
    bytes
        .iter()
        .position(|&b| b == needle)
        .unwrap_or(bytes.len())
}

/// Parsed `'comments'` flag prefix (up to and including any trailing `':'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CommentFlagPrefix {
    what: u8,
    align: u8,
    offset: i32,
    consumed: usize,
}

/// Pure Safe parser for a `'comments'` option entry's flag prefix (`s`/`e`/`m`, `l`/`r`,
/// optional signed ASCII integer offset) stopping at and consuming a trailing `':'`.
fn parse_comment_flag_prefix(bytes: &[u8]) -> CommentFlagPrefix {
    let mut what = 0u8;
    let mut align = 0u8;
    let mut offset = 0i32;
    let mut i = 0usize;
    while i < bytes.len() && bytes[i] != b':' {
        let b = bytes[i];
        if matches!(b, b's' | b'e' | b'm') {
            what = b;
            i += 1;
        } else if matches!(b, b'l' | b'r') {
            align = b;
            i += 1;
        } else if b.is_ascii_digit() || b == b'-' {
            let neg = b == b'-';
            if neg {
                i += 1;
            }
            let mut val: i64 = 0;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                val = val
                    .saturating_mul(10)
                    .saturating_add(i64::from(bytes[i] - b'0'));
                i += 1;
            }
            let signed = if neg { -val } else { val };
            offset = signed.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        } else {
            i += 1;
        }
    }
    if i < bytes.len() && bytes[i] == b':' {
        i += 1;
    }
    CommentFlagPrefix {
        what,
        align,
        offset,
        consumed: i,
    }
}

#[cfg(test)]
mod cinkeys_tests {
    use super::*;

    #[test]
    fn rs235_default_cinkeys_fast_reject_mask() {
        let parsed = parse_cinkeys_bytes(b"0{,0},0),0],:,0#,!^F,o,O,e", |_| 0);
        // Stage 0 ('*'): nothing has '*' prefix, so all ASCII keys reject in 1 bit test.
        assert_eq!(parsed.ascii_mask[0], 0);
        // Stage 1 ('!'): only Ctrl-F (0x06) has '!' prefix.
        assert_eq!(parsed.ascii_mask[1], 1u128 << 6);
        // Stage 2 (default): '{', '}', ')', ']', ':', '#', Ctrl-F, 'e' are set; 'a', 'z', ' ' are 0.
        for &ch in b"{})]:#e" {
            assert_ne!(parsed.ascii_mask[2] & (1u128 << u32::from(ch)), 0);
        }
        for &ch in b"abcxyz0123 " {
            assert_eq!(parsed.ascii_mask[2] & (1u128 << u32::from(ch)), 0);
        }
    }

    #[test]
    fn rs235_lua_indentkeys_word_and_icase_mask() {
        let parsed = parse_cinkeys_bytes(b"o,O,0=end,0=~done,0}", |_| 0);
        assert_ne!(parsed.ascii_mask[2] & (1u128 << u32::from(b'd')), 0);
        assert_ne!(parsed.ascii_mask[2] & (1u128 << u32::from(b'e')), 0);
        assert_ne!(parsed.ascii_mask[2] & (1u128 << u32::from(b'E')), 0);
        assert_ne!(parsed.ascii_mask[2] & (1u128 << u32::from(b'}')), 0);
        assert_eq!(parsed.ascii_mask[2] & (1u128 << u32::from(b'x')), 0);
    }

    #[test]
    fn angle_special_key_checks_both_literal_and_special_code() {
        // Matches Neovim `in_cinkeys()`: `*<enter>` matches both literal `'e'` and `<CR>` (13).
        let parsed = parse_cinkeys_bytes(b"*<enter>,<end>,<e>,<>>", |tail| {
            if tail.starts_with(b"enter>") {
                13
            } else if tail.starts_with(b"end>") {
                -25000
            } else {
                0
            }
        });
        assert_ne!(parsed.ascii_mask[0] & (1u128 << u32::from(b'e')), 0);
        assert_ne!(parsed.ascii_mask[0] & (1u128 << 13), 0);
        assert!(parsed.has_other[2]);
        assert_ne!(parsed.ascii_mask[2] & (1u128 << u32::from(b'e')), 0);
        assert_ne!(parsed.ascii_mask[2] & (1u128 << u32::from(b'>')), 0);
    }
}

/// Do C or expression indenting on the current line.
fn do_c_expr_indent() {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and cursor are live.
    unsafe {
        retired::fixthisline(
            if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .read(reovim_state::typed_refs::buf::INDENTEXPR)
                .cast_const()
                != 0
            {
                retired::get_expr_indent
            } else {
                retired::get_c_indent_c
            },
        )
    }
}
export!(safe reovim_do_c_expr_indent,do_c_expr_indent,() -> ());

/// "cindent(lnum)" function
fn f_cindent(argvars: &mut crate::value::Value, rettv: &mut crate::value::Value) {
    // SAFETY: `argvars` and `rettv` are valid mutable `Value` refs; `curwin`/cursor are live.
    unsafe {
        let cur = cursor();
        let pos = *cur;
        let lnum = retired::tv_get_lnum((argvars as *mut crate::value::Value).cast());
        let number = if lnum >= 1 && lnum <= line_count() {
            (*cur).line = lnum;
            let n = get_c_indent();
            *cur = pos;
            i64::from(n)
        } else {
            -1
        };
        rettv.data.number = number;
    }
}
export!(reovim_f_cindent,(argvars:*mut c_void,rettv:*mut c_void,_fptr:*mut c_void) -> () => {
    f_cindent(&mut *argvars.cast::<crate::value::Value>(), &mut *rettv.cast::<crate::value::Value>())
});

#[cfg(test)]
mod tests {
    use super::{
        after_label_offset, cin_ends_in_bytes, cin_first_id_col, cin_get_equal_col,
        cin_has_js_key_bytes, cin_is_cinword_match, cin_is_compound_init_bytes,
        cin_is_cpp_extern_c_bytes, cin_is_cpp_namespace_bytes,
        cin_is_if_for_while_before_offset_bytes, cin_isbreak_bytes, cin_iscase_bytes,
        cin_isdefault_bytes, cin_isdo_bytes, cin_iselse_bytes, cin_isif_bytes, cin_isinit_bytes,
        cin_islabel_skip_offset, cin_ispreproc_bytes, cin_isscopedecl_match,
        cin_isterminated_bytes, cin_nocode_bytes, cin_skip_comment_and_string_offset,
        cin_skip2pos_offset, cin_skipcomment_offset, cin_starts_with_bytes,
        ends_in_backslash_bytes, find_last_paren_offset, is_c_comment_start, is_line_comment_start,
        is_pos_in_string_bytes, skip_string_offset,
    };

    fn is_ascii_id(b: u8) -> bool {
        b.is_ascii_alphanumeric() || b == b'_'
    }

    #[test]
    fn skip_string_offset_handles_char_string_and_raw_literals() {
        assert_eq!(skip_string_offset(b""), -1);
        assert_eq!(skip_string_offset(b"abc"), 0);
        assert_eq!(skip_string_offset(b"'a'x"), 3);
        assert_eq!(skip_string_offset(b"'\\n'y"), 4);
        assert_eq!(skip_string_offset(b"'"), 0);
        assert_eq!(skip_string_offset(b"\"hi\"\"lo\"z"), 8);
        assert_eq!(skip_string_offset(b"\"a\\\"b\""), 5);
        assert_eq!(skip_string_offset(b"\"unterminated"), 12);
        assert_eq!(skip_string_offset(b"R\"tag(a)b)tag\"!"), 14);
        assert_eq!(skip_string_offset(b"R\"(unclosed"), 10);
    }

    #[test]
    fn is_pos_in_string_bytes_tracks_string_boundaries() {
        let line = b"foo(\"bar\", 'x');";
        assert!(!is_pos_in_string_bytes(line, 0));
        assert!(!is_pos_in_string_bytes(line, 4));
        assert!(is_pos_in_string_bytes(line, 5));
        assert!(is_pos_in_string_bytes(line, 8));
        assert!(!is_pos_in_string_bytes(line, 10));
        assert!(is_pos_in_string_bytes(line, 12));
        assert!(!is_pos_in_string_bytes(line, 15));
        assert!(!is_pos_in_string_bytes(b"", 0));
    }

    #[test]
    fn cin_skipcomment_offset_skips_c_cpp_and_hash_comments() {
        assert_eq!(cin_skipcomment_offset(b"", false), 0);
        assert_eq!(cin_skipcomment_offset(b"  \tcode", false), 3);
        assert_eq!(cin_skipcomment_offset(b"/* a */  /* b */x", false), 16);
        assert_eq!(cin_skipcomment_offset(b"  // rest of line", false), 17);
        assert_eq!(cin_skipcomment_offset(b" /not_comment", false), 2);
        assert_eq!(cin_skipcomment_offset(b"  # shell comment", true), 17);
        assert_eq!(cin_skipcomment_offset(b"#no_leading_space", true), 0);
        assert_eq!(cin_skipcomment_offset(b"  # not enabled", false), 2);
        assert!(is_c_comment_start(b"/*x"));
        assert!(is_c_comment_start(b"//x"));
        assert!(!is_c_comment_start(b"/x"));
        assert!(is_line_comment_start(b"//x"));
        assert!(!is_line_comment_start(b"/*x"));
    }

    #[test]
    fn cin_keywords_preproc_and_nocode_classification() {
        assert!(cin_ispreproc_bytes(b"  \t#define X 1"));
        assert!(!cin_ispreproc_bytes(b"int x = 1;"));
        assert!(ends_in_backslash_bytes(b"foo \\"));
        assert!(!ends_in_backslash_bytes(b""));
        assert!(!ends_in_backslash_bytes(b"foo"));
        assert!(cin_nocode_bytes(b"  /* c */ // rest", false));
        assert!(!cin_nocode_bytes(b"  /* c */ x", false));

        assert!(cin_starts_with_bytes(b"while (x)", b"while", is_ascii_id));
        assert!(!cin_starts_with_bytes(b"while_loop", b"while", is_ascii_id));
        assert!(cin_isif_bytes(b"if (a)", is_ascii_id));
        assert!(!cin_isif_bytes(b"ifdef", is_ascii_id));
        assert!(cin_iselse_bytes(b"} /* c */ else {", false, is_ascii_id));
        assert!(!cin_iselse_bytes(b"} elseif", false, is_ascii_id));
        assert!(cin_isdo_bytes(b"do {", is_ascii_id));
        assert!(!cin_isdo_bytes(b"done;", is_ascii_id));
        assert!(cin_isbreak_bytes(b"break;", is_ascii_id));
        assert!(!cin_isbreak_bytes(b"breaker;", is_ascii_id));

        assert!(cin_is_cinword_match(b"if (x)", b"if", is_ascii_id));
        assert!(!cin_is_cinword_match(b"ifdef", b"if", is_ascii_id));
        assert!(cin_isscopedecl_match(
            b"public /* ok */ :",
            b"public",
            false
        ));
        assert!(!cin_isscopedecl_match(b"public::foo", b"public", false));
    }

    #[test]
    fn cin_case_default_js_key_and_after_label() {
        assert!(cin_isdefault_bytes(b"default /* c */ :", false));
        assert!(!cin_isdefault_bytes(b"default::x", false));
        assert!(cin_iscase_bytes(
            b"  case Foo::BAR:",
            true,
            false,
            is_ascii_id
        ));
        assert!(cin_iscase_bytes(b"case ':':", true, false, is_ascii_id));
        assert!(!cin_iscase_bytes(
            b"case \"str\":",
            true,
            false,
            is_ascii_id
        ));
        assert!(cin_iscase_bytes(
            b"case \"str\":",
            false,
            false,
            is_ascii_id
        ));
        assert!(cin_iscase_bytes(b"  default:", true, false, is_ascii_id));

        assert!(cin_has_js_key_bytes(
            b"  \"foo\" /* c */ : 1",
            false,
            is_ascii_id
        ));
        assert!(cin_has_js_key_bytes(b"  'bar': 2", false, is_ascii_id));
        assert!(!cin_has_js_key_bytes(b"  std::vector", false, is_ascii_id));
        assert!(!cin_has_js_key_bytes(b"  : 1", false, is_ascii_id));

        assert_eq!(
            after_label_offset(b"lbl:  foo();", false, is_ascii_id),
            Some(6)
        );
        assert_eq!(after_label_offset(b"std::foo();", false, is_ascii_id), None);
        assert_eq!(
            after_label_offset(b"lbl:  /* only comment */", false, is_ascii_id),
            None
        );
    }

    #[test]
    fn cin_cpp_namespace_extern_c_and_compound_init() {
        assert!(cin_is_cpp_namespace_bytes(
            b"inline export namespace foo::bar {",
            false,
            is_ascii_id
        ));
        assert!(cin_is_cpp_namespace_bytes(
            b"namespace {",
            false,
            is_ascii_id
        ));
        assert!(!cin_is_cpp_namespace_bytes(
            b"namespace foo bar {",
            false,
            is_ascii_id
        ));
        assert!(!cin_is_cpp_namespace_bytes(
            b"namespace ::foo {",
            false,
            is_ascii_id
        ));

        assert!(cin_is_cpp_extern_c_bytes(
            b"extern \"C\" {",
            false,
            is_ascii_id
        ));
        assert!(cin_is_cpp_extern_c_bytes(
            b"extern \"C++\" {",
            false,
            is_ascii_id
        ));
        assert!(!cin_is_cpp_extern_c_bytes(
            b"extern \"C\" \"C\" {",
            false,
            is_ascii_id
        ));
        assert!(!cin_is_cpp_extern_c_bytes(
            b"extern int x;",
            false,
            is_ascii_id
        ));

        assert_eq!(
            cin_skip_comment_and_string_offset(b"\"a\" /* c */ \"b\"x", false),
            15
        );
        assert!(cin_is_compound_init_bytes(
            b"struct S s = {",
            false,
            is_ascii_id
        ));
        assert!(cin_is_compound_init_bytes(
            b"return (struct S) {",
            false,
            is_ascii_id
        ));
        assert!(cin_is_compound_init_bytes(
            b"x = &(int) {",
            false,
            is_ascii_id
        ));
        assert!(!cin_is_compound_init_bytes(
            b"int x = 42;",
            false,
            is_ascii_id
        ));
        assert!(!cin_is_compound_init_bytes(b"foo();", false, is_ascii_id));
        assert!(cin_isinit_bytes(
            b"typedef static enum Color {",
            false,
            is_ascii_id,
            is_ascii_id
        ));
        assert!(cin_isinit_bytes(
            b"  /* c */ public enum Kind {",
            false,
            is_ascii_id,
            is_ascii_id
        ));
        assert!(cin_isinit_bytes(
            b"static struct S s = {",
            false,
            is_ascii_id,
            is_ascii_id
        ));
        assert!(!cin_isinit_bytes(
            b"enumerate();",
            false,
            is_ascii_id,
            is_ascii_id
        ));
        assert_eq!(
            cin_islabel_skip_offset(b"done: x = 1;", false, is_ascii_id, |_| 1),
            Some(5)
        );
        assert_eq!(
            cin_islabel_skip_offset(b"done /* c */ : x", false, is_ascii_id, |_| 1),
            Some(14)
        );
        assert_eq!(
            cin_islabel_skip_offset(b"std::vector", false, is_ascii_id, |_| 1),
            None
        );
        assert_eq!(
            cin_islabel_skip_offset(b":leading", false, is_ascii_id, |_| 1),
            None
        );
    }

    #[test]
    fn cin_terminated_ends_in_decl_and_paren_scanners() {
        assert_eq!(
            cin_isterminated_bytes(b"foo(); // end", false, false, false, is_ascii_id),
            b';'
        );
        assert_eq!(
            cin_isterminated_bytes(b"x, // comma", false, true, false, is_ascii_id),
            b','
        );
        assert_eq!(
            cin_isterminated_bytes(b"if (a) {", true, false, false, is_ascii_id),
            b'{'
        );
        assert_eq!(
            cin_isterminated_bytes(b"} else", false, false, false, is_ascii_id),
            0
        );
        assert_eq!(
            cin_isterminated_bytes(b"else { foo();", false, false, false, is_ascii_id),
            0
        );

        assert_eq!(
            cin_first_id_col(b"  static struct foo   bar,", false, is_ascii_id),
            Some(22)
        );
        assert_eq!(
            cin_first_id_col(b"unsigned long   count;", false, is_ascii_id),
            Some(16)
        );
        assert_eq!(cin_first_id_col(b"foo();", false, is_ascii_id), None);

        assert_eq!(cin_get_equal_col(b"char *foo = \"here\";", false), Some(13));
        assert_eq!(cin_get_equal_col(b"int x /* = 0 */ = 42;", false), Some(18));
        assert_eq!(cin_get_equal_col(b"int x = // nothing", false), None);

        assert_eq!(
            cin_is_if_for_while_before_offset_bytes(b"  while (x)", 8, is_ascii_id),
            Some(2)
        );
        assert_eq!(
            cin_is_if_for_while_before_offset_bytes(b"  if(x)", 4, is_ascii_id),
            Some(2)
        );
        assert_eq!(
            cin_is_if_for_while_before_offset_bytes(b"  myif (x)", 7, is_ascii_id),
            None
        );

        assert!(cin_ends_in_bytes(b"foo(a, /* c */", b",", false));
        assert!(!cin_ends_in_bytes(b"foo(a, b)", b",", false));

        assert_eq!(cin_skip2pos_offset(b"/* ( */ x", 4, false), 8);
        assert_eq!(cin_skip2pos_offset(b"foo(x)", 3, false), 3);

        assert_eq!(
            find_last_paren_offset(b"a(b) + c)", b'(', b')', false),
            Some(8)
        );
        assert_eq!(
            find_last_paren_offset(b"a(b) /* ) */", b'(', b')', false),
            None
        );
        assert_eq!(find_last_paren_offset(b"a(\")\")", b'(', b')', false), None);

        assert_eq!(
            super::parse_comment_flag_prefix(b"sr-2:/*"),
            super::CommentFlagPrefix {
                what: b's',
                align: b'r',
                offset: -2,
                consumed: 5,
            }
        );
        assert_eq!(
            super::parse_comment_flag_prefix(b"m1:*,ex:*/"),
            super::CommentFlagPrefix {
                what: b'm',
                align: 0,
                offset: 1,
                consumed: 3,
            }
        );
        assert_eq!(
            super::parse_comment_flag_prefix(b"el"),
            super::CommentFlagPrefix {
                what: b'e',
                align: b'l',
                offset: 0,
                consumed: 2,
            }
        );

        assert_eq!(super::find_byte_or_len(b"} while (x);", b'w'), 2);
        assert_eq!(super::find_byte_or_len(b"while (x);", b'w'), 0);
        assert_eq!(super::find_byte_or_len(b"no match", b'w'), 8);

        assert!(super::cin_line_has_stmt_boundary(b"   ", false));
        assert!(super::cin_line_has_stmt_boundary(b"  #define X 1", false));
        assert!(super::cin_line_has_stmt_boundary(b"  foo(); // end", false));
        assert!(super::cin_line_has_stmt_boundary(b"  if (x) {", false));
        assert!(!super::cin_line_has_stmt_boundary(b"  foo(a,", false));
        assert!(!super::cin_line_has_stmt_boundary(
            b"  foo(/* ; */ a)",
            false
        ));

        assert_eq!(super::parse_cino_fraction(b"5s"), (5, 10, 1));
        assert_eq!(super::parse_cino_fraction(b"25s"), (25, 100, 2));
        assert_eq!(super::parse_cino_fraction(b"s"), (0, 0, 0));
    }

    #[test]
    fn parse_cino_bytes_handles_shiftwidth_fractions_signs_and_unknowns() {
        use super::CinoOption;

        let mut parsed = Vec::new();
        super::parse_cino_bytes(b">2s,e-s,{.5s,g0,:1.5s,L-1,z99,N-s", 4, |opt, val| {
            parsed.push((opt, val));
        });
        assert_eq!(
            parsed,
            vec![
                (CinoOption::Level, 8),
                (CinoOption::OpenImag, -4),
                (CinoOption::OpenExtra, 2),
                (CinoOption::Scopedecl, 0),
                (CinoOption::Case, 6),
                (CinoOption::JumpLabel, -1),
                (CinoOption::CppNamespace, -4),
            ]
        );
    }

    #[test]
    fn cin_is_cinword_and_scopedecl_bytes_split_comma_options() {
        let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        assert!(super::cin_is_cinword_bytes(
            b"   while (x)",
            b"if,else,while,do,for,switch",
            is_word
        ));
        assert!(!super::cin_is_cinword_bytes(
            b"   while_loop()",
            b"if,else,while",
            is_word
        ));
        assert!(super::cin_isscopedecl_bytes(
            b"  protected:",
            b"public,protected,private",
            false
        ));
        assert!(!super::cin_isscopedecl_bytes(
            b"  protected::x",
            b"public,protected,private",
            false
        ));
    }

    #[test]
    fn is_position_before_orders_by_line_then_col() {
        let p = |line, col| super::Position {
            line,
            col,
            extra: 0,
        };
        assert!(super::is_position_before(p(1, 5), p(2, 0)));
        assert!(super::is_position_before(p(2, 3), p(2, 4)));
        assert!(!super::is_position_before(p(2, 4), p(2, 4)));
        assert!(!super::is_position_before(p(3, 0), p(2, 9)));
    }

    #[test]
    fn scan_cin_funcdecl_bytes_handles_multiline_ctor_and_macro_continuation() {
        let get = |lines: &[&'static [u8]], n: i32| -> &'static [u8] {
            if n >= 1 && (n as usize) <= lines.len() {
                lines[(n - 1) as usize]
            } else {
                b""
            }
        };

        // Multiline C++ method declaration with leading comma on continuation line.
        let lines1: &[&[u8]] = &[
            b"",
            b"int Foo::bar(int a",
            b"    , int b) // trailing comment",
            b"{",
        ];
        assert_eq!(
            super::scan_cin_funcdecl_bytes(lines1[1], 2, 2, 4, false, |n| get(lines1, n)),
            (true, 1)
        );

        // Constructor initializer line `: a(0)` must NOT match as a function declaration.
        let lines2: &[&[u8]] = &[b"Foo::Foo(int a)", b"    : a(0)"];
        assert_eq!(
            super::scan_cin_funcdecl_bytes(lines2[1], 2, 2, 2, false, |n| get(lines2, n)),
            (false, 2)
        );

        // Previous line ending with backslash rejects macro continuation.
        let lines3: &[&[u8]] = &[b"#if defined(x) && \\", b"    defined(y)"];
        assert_eq!(
            super::scan_cin_funcdecl_bytes(lines3[1], 2, 2, 2, false, |n| get(lines3, n)),
            (false, 1)
        );
    }

    #[test]
    fn scan_cpp_baseclass_bytes_detects_inheritance_ctor_and_rejects_ternary_or_case() {
        let is_id = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        let get = |lines: &[&'static [u8]], n: i32| -> &'static [u8] { lines[(n - 1) as usize] };

        // Class inheritance with base alignment column.
        let lines1: &[&[u8]] = &[b"class Derived", b"    : public Base"];
        let mut cache1 = super::BaseclassCache {
            found: 0,
            lnum: 99,
            col: 0,
        };
        assert!(super::scan_cpp_baseclass_bytes(
            &mut cache1,
            2,
            lines1[1],
            false,
            is_id,
            |n| get(lines1, n)
        ));
        assert_eq!(cache1.found, 1);
        assert_eq!(cache1.col, 6);

        // Ternary expression `cond ? func() : asdf` is rejected.
        let lines2: &[&[u8]] = &[b"a = cond ?", b"    func() :"];
        let mut cache2 = super::BaseclassCache {
            found: 0,
            lnum: 99,
            col: 0,
        };
        assert!(!super::scan_cpp_baseclass_bytes(
            &mut cache2,
            2,
            lines2[1],
            false,
            is_id,
            |n| get(lines2, n)
        ));

        // `case (foo):` is not a base class.
        let lines3: &[&[u8]] = &[b"case (foo):"];
        let mut cache3 = super::BaseclassCache {
            found: 0,
            lnum: 99,
            col: 0,
        };
        assert!(!super::scan_cpp_baseclass_bytes(
            &mut cache3,
            1,
            lines3[0],
            false,
            is_id,
            |n| get(lines3, n)
        ));
    }
}
