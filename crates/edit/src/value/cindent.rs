//! C indenting helpers.
use crate::value::mbyte::Position;
use core::ffi::c_void;
use core::ptr;

pub(crate) mod retired;

macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Caller satisfies the corresponding `indent_c.c` editor-state contract.
        pub unsafe fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: Caller satisfies the corresponding `indent_c.c` editor-state contract.
            unsafe { $kernel($($arg),*) }
        }
    };
}
#[allow(dead_code)]
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
#[allow(dead_code)]
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { ptr::read(field(p, offset)) }
}

unsafe fn cursor() -> *mut Position {
    unsafe { field(*retired::curwin(), retired::W_CURSOR) }
}
const FM_BLOCKSTOP: i32 = 0x04;
fn lt(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}
unsafe fn skipwhite(mut p: *const u8) -> *const u8 {
    unsafe {
        while *p == b' ' || *p == b'\t' {
            p = p.add(1);
        }
        p
    }
}
unsafe fn strlen(p: *const u8) -> usize {
    unsafe {
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        n
    }
}
/// strncmp(a, b, n) == 0
unsafe fn same_prefix(a: *const u8, b: *const u8, n: usize) -> bool {
    unsafe {
        for i in 0..n {
            if *a.add(i) != *b.add(i) {
                return false;
            }
            if *a.add(i) == 0 {
                break;
            }
        }
        true
    }
}

unsafe fn ind_find_start_comment() -> *mut Position {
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
unsafe fn find_start_comment(ind_maxcomment: i32) -> *mut Position {
    unsafe {
        let mut pos: *mut Position;
        let mut cur_maxcomment = i64::from(ind_maxcomment);

        loop {
            pos = retired::findmatch_back(i32::from(b'*'), cur_maxcomment);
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
export!(reovim_find_start_comment,find_start_comment,(ind_maxcomment:i32) -> *mut Position);

/// Find the start of a comment or raw string, not knowing if we are in a
/// comment or raw string right now.
/// Search starts at w_cursor.lnum and goes backwards.
/// If is_raw is given and returns start of raw_string, sets it to true.
/// Return NULL when not inside a comment or raw string.
/// "CORS" -> Comment Or Raw String
unsafe fn ind_find_start_cors(is_raw: *mut i32) -> *mut Position {
    unsafe {
        let mut comment_pos = find_start_comment(
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .read(reovim_state::typed_refs::buf::IND_MAXCOMMENT),
        );
        if !comment_pos.is_null() {
            // Need to make a copy of the static pos in findmatchlimit(),
            // calling find_start_rawstring() may change it.
            *retired::reovim_cindent_comment_pos.get() = *comment_pos;
            comment_pos = retired::reovim_cindent_comment_pos.get();
        }
        let rs_pos = find_start_rawstring(
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .read(reovim_state::typed_refs::buf::IND_MAXCOMMENT),
        );

        // If comment_pos is before rs_pos the raw string is inside the comment.
        // If rs_pos is before comment_pos the comment is inside the raw string.
        if comment_pos.is_null() || (!rs_pos.is_null() && lt(*rs_pos, *comment_pos)) {
            if !is_raw.is_null() && !rs_pos.is_null() {
                *is_raw = (*rs_pos).line;
            }
            return rs_pos;
        }
        comment_pos
    }
}

/// Find the start of a raw string, not knowing if we are in one right now.
/// Search starts at w_cursor.lnum and goes backwards.
/// Return NULL when not inside a raw string.
unsafe fn find_start_rawstring(ind_maxcomment: i32) -> *mut Position {
    unsafe {
        let mut pos: *mut Position;
        let mut cur_maxcomment = ind_maxcomment;

        loop {
            pos = retired::findmatch_back(i32::from(b'R'), i64::from(cur_maxcomment));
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
unsafe fn skip_string(p: *const u8) -> *const u8 {
    // SAFETY: `p` is a valid NUL-terminated string; `skip_string_offset` stays within
    // `[-1, len)` matching the original C backup-from-NUL contract.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        p.offset(skip_string_offset(bytes))
    }
}
/// # Safety
/// "p" is a NUL-terminated line.
pub unsafe extern "C-unwind" fn reovim_skip_string(p: *const u8) -> *const u8 {
    // SAFETY: caller upholds the NUL-terminated line contract.
    unsafe { skip_string(p) }
}

fn is_pos_in_string_bytes(bytes: &[u8], col: i32) -> bool {
    let mut pos = 0usize;
    while pos < bytes.len() && (pos as i32) < col {
        let advance = skip_string_offset(&bytes[pos..]);
        pos = (pos as isize + advance + 1) as usize;
    }
    (pos as i32) > col
}

/// Whether column "col" of "line" is inside a C string.
unsafe fn is_pos_in_string(line: *const u8, col: i32) -> i32 {
    // SAFETY: `line` is a valid NUL-terminated line.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        i32::from(is_pos_in_string_bytes(bytes, col))
    }
}
/// # Safety
/// "line" is a NUL-terminated line.
pub unsafe extern "C-unwind" fn reovim_is_pos_in_string(line: *const u8, col: i32) -> i32 {
    // SAFETY: caller upholds the NUL-terminated line contract.
    unsafe { is_pos_in_string(line, col) }
}

/// Check that "line" starts with a word from 'cinwords'.
unsafe fn cin_is_cinword(line: *const u8) -> bool {
    unsafe {
        let mut retval = false;
        let mut cinw = load::<*mut u8>(*retired::curbuf(), retired::B_P_CINW);
        let cinw_len = strlen(cinw) + 1;
        let mut cinw_buf = vec![0u8; cinw_len];

        let line = skipwhite(line);

        while *cinw != 0 {
            let len = retired::option_part(
                &raw mut cinw,
                cinw_buf.as_mut_ptr(),
                cinw_len,
                c",".as_ptr().cast(),
            );
            if same_prefix(line, cinw_buf.as_ptr(), len)
                && (!retired::vim_iswordc(i32::from(*line.add(len)))
                    || !retired::vim_iswordc(i32::from(*line.add(len).sub(1))))
            {
                retval = true;
                break;
            }
        }
        retval
    }
}
export!(reovim_cin_is_cinword,cin_is_cinword,(line:*const u8) -> bool);

/// Whether C indenting (or an indent expression) is in effect.
unsafe fn cindent_on() -> bool {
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
export!(reovim_cindent_on,cindent_on,() -> bool);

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
unsafe fn cin_nocode(s: *const u8) -> i32 {
    // SAFETY: `s` is a valid NUL-terminated line.
    unsafe { i32::from(*cin_skipcomment(s) == 0) }
}

fn is_c_comment_start(bytes: &[u8]) -> bool {
    matches!(bytes, [b'/', b'*' | b'/', ..])
}

/// Recognize the start of a C or C++ comment.
unsafe fn cin_iscomment(p: *const u8) -> i32 {
    // SAFETY: `p` is a valid NUL-terminated string.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        i32::from(is_c_comment_start(bytes))
    }
}
/// # Safety
/// "p" is a NUL-terminated string.
pub unsafe extern "C-unwind" fn reovim_cin_iscomment(p: *const u8) -> i32 {
    // SAFETY: caller upholds the NUL-terminated string contract.
    unsafe { cin_iscomment(p) }
}

fn is_line_comment_start(bytes: &[u8]) -> bool {
    bytes.starts_with(b"//")
}

/// Recognize the start of a "//" comment.
unsafe fn cin_islinecomment(p: *const u8) -> i32 {
    // SAFETY: `p` is a valid NUL-terminated string.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        i32::from(is_line_comment_start(bytes))
    }
}
/// # Safety
/// "p" is a NUL-terminated string.
pub unsafe extern "C-unwind" fn reovim_cin_islinecomment(p: *const u8) -> i32 {
    // SAFETY: caller upholds the NUL-terminated string contract.
    unsafe { cin_islinecomment(p) }
}

/// Check previous lines for a "//" line comment, skipping over blank lines.
unsafe fn find_line_comment() -> *mut Position {
    unsafe {
        let pos = retired::reovim_cindent_line_pos.get();
        *pos = *cursor();
        loop {
            (*pos).line -= 1;
            if (*pos).line <= 0 {
                break;
            }
            let line = retired::ml_get((*pos).line);
            let p = skipwhite(line);
            if cin_islinecomment(p) != 0 {
                (*pos).col = p.offset_from(line.cast_const()) as i32;
                return pos;
            }
            if *p != 0 {
                break;
            }
        }
        ptr::null_mut()
    }
}

/// Whether "text" starts with "key:".
unsafe fn cin_has_js_key(text: *const u8) -> bool {
    unsafe {
        let mut s = skipwhite(text);

        let mut quote = 0u8;
        if *s == b'\'' || *s == b'"' {
            // can be 'key': or "key":
            quote = *s;
            s = s.add(1);
        }
        if !retired::vim_isIDc(i32::from(*s)) {
            // need at least one ID character
            return false;
        }

        while retired::vim_isIDc(i32::from(*s)) {
            s = s.add(1);
        }
        if *s != 0 && *s == quote {
            s = s.add(1);
        }

        s = cin_skipcomment(s);

        // "::" is not a label, it's C++
        *s == b':' && *s.add(1) != b':'
    }
}

unsafe fn idc_signed(p: *const u8) -> bool {
    unsafe { retired::vim_isIDc(i32::from(*p as i8)) }
}

/// Recognize a "label:"; skips the label and the colon in "*s".
unsafe fn cin_islabel_skip(s: *mut *const u8) -> bool {
    unsafe {
        if !retired::vim_isIDc(i32::from(**s)) {
            // need at least one ID character
            return false;
        }

        while retired::vim_isIDc(i32::from(**s)) {
            *s = (*s).add(retired::utfc_ptr2len(*s) as usize);
        }

        *s = cin_skipcomment(*s);

        // "::" is not a label, it's C++
        if **s != b':' {
            return false;
        }
        *s = (*s).add(1);
        **s != b':'
    }
}

/// Recognize a label: "label:".
/// Note: curwin->w_cursor must be where we are looking for the label.
unsafe fn cin_islabel() -> bool {
    unsafe {
        let mut s = cin_skipcomment(retired::get_cursor_line_ptr());

        // Exclude "default" from labels, since it should be indented
        // like a switch label.  Same for C++ scope declarations.
        if cin_isdefault(s) != 0 {
            return false;
        }
        if cin_isscopedecl(s) {
            return false;
        }
        if !cin_islabel_skip(&raw mut s) {
            return false;
        }

        // Only accept a label if the previous line is terminated or is a case
        // label.
        if !ind_find_start_cors(ptr::null_mut()).is_null() {
            // Don't accept a label in a comment or a raw string.
            return false;
        }

        let cursor_save = *cursor();
        while (*cursor()).line > 1 {
            (*cursor()).line -= 1;

            // If we're in a comment or raw string now, skip to the start of
            // it.
            (*cursor()).col = 0;
            let trypos = ind_find_start_cors(ptr::null_mut());
            if !trypos.is_null() {
                *cursor() = *trypos;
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
            return cin_isterminated(line, 1, 0) != 0
                || cin_isscopedecl(line)
                || cin_iscase(line, true)
                || (cin_islabel_skip(&raw mut line) && cin_nocode(line) != 0);
        }
        *cursor() = cursor_save;
        true // label at start of file???
    }
}

/// Strings can be concatenated with comments between: "string0" |*comment*| "string1"
unsafe fn cin_skip_comment_and_string(s: *const u8) -> *const u8 {
    unsafe {
        let mut p = s;
        loop {
            let r = p;
            p = cin_skipcomment(p);
            if *p != 0 {
                p = skip_string(p);
            }
            if p == r {
                break;
            }
        }
        p
    }
}

/// Recognize structure or compound literal initialization.
unsafe fn cin_is_compound_init(s: *const u8) -> bool {
    unsafe {
        let mut p = s;
        let mut r: *const u8 = ptr::null();

        while *p != 0 {
            if *p == b'=' {
                r = cin_skipcomment(p.add(1));
                p = r;
            } else if same_prefix(p, c"return".as_ptr().cast(), 6)
                && !idc_signed(p.add(6))
                && (p == s || (p > s && !idc_signed(p.sub(1))))
            {
                r = cin_skipcomment(p.add(6));
                p = r;
            } else {
                p = cin_skip_comment_and_string(p.add(1));
            }
        }
        if r.is_null() {
            return false;
        }
        p = r; // p points to the first byte following '=' or "return"

        if cin_nocode(p) != 0 {
            return true;
        }

        if *p == b'&' {
            p = cin_skipcomment(p.add(1));
        }

        if *p == b'(' {
            // skip a "(type)" cast
            let mut open_count = 1;
            loop {
                p = cin_skip_comment_and_string(p.add(1));
                if cin_nocode(p) != 0 {
                    return true;
                }
                open_count += i32::from(*p == b'(') - i32::from(*p == b')');
                if open_count == 0 {
                    break;
                }
            }
            p = cin_skipcomment(p.add(1));
            if cin_nocode(p) != 0 {
                return true;
            }
        }

        while *p == b'{' {
            p = cin_skipcomment(p.add(1));
        }
        cin_nocode(p) != 0
    }
}

/// Recognize enumerations: "[typedef] [static|public|protected|private] enum"
/// and structure or compound literal initialization.
unsafe fn cin_isinit() -> bool {
    unsafe {
        let skip: [&core::ffi::CStr; 4] = [c"static", c"public", c"protected", c"private"];

        let mut s = cin_skipcomment(retired::get_cursor_line_ptr());

        if cin_starts_with(s, c"typedef".as_ptr().cast()) != 0 {
            s = cin_skipcomment(s.add(7));
        }

        loop {
            let mut matched = false;
            for word in skip {
                if cin_starts_with(s, word.as_ptr().cast()) != 0 {
                    s = cin_skipcomment(s.add(word.to_bytes().len()));
                    matched = true;
                    break;
                }
            }
            if !matched {
                break;
            }
        }

        if cin_starts_with(s, c"enum".as_ptr().cast()) != 0 {
            return true;
        }

        cin_is_compound_init(s)
    }
}

/// Recognize a switch label: "case .*:" or "default:".
unsafe fn cin_iscase(s: *const u8, strict: bool) -> bool {
    unsafe {
        let mut s = cin_skipcomment(s);
        if cin_starts_with(s, c"case".as_ptr().cast()) != 0 {
            s = s.add(4);
            while *s != 0 {
                s = cin_skipcomment(s);
                if *s == 0 {
                    break;
                }
                if *s == b':' {
                    if *s.add(1) == b':' {
                        // skip over "::" for C++
                        s = s.add(1);
                    } else {
                        return true;
                    }
                }
                if *s == b'\'' && *s.add(1) != 0 && *s.add(2) == b'\'' {
                    s = s.add(2); // skip over ':'
                } else if *s == b'/' && (*s.add(1) == b'*' || *s.add(1) == b'/') {
                    return false; // stop at comment
                } else if *s == b'"' {
                    // JS etc.
                    // Not strict: there can't be a ':' in "case xx", stop at string.
                    return !strict;
                }
                s = s.add(1);
            }
            return false;
        }

        cin_isdefault(s) != 0
    }
}

/// Recognize a "default" switch label.
unsafe fn cin_isdefault(s: *const u8) -> i32 {
    unsafe {
        if !same_prefix(s, c"default".as_ptr().cast(), 7) {
            return 0;
        }
        let s = cin_skipcomment(s.add(7));
        i32::from(*s == b':' && *s.add(1) != b':')
    }
}

/// Recognize a scope declaration label from the 'cinscopedecls' option.
unsafe fn cin_isscopedecl(p: *const u8) -> bool {
    unsafe {
        let s = cin_skipcomment(p);

        let mut cinsd = load::<*mut u8>(*retired::curbuf(), retired::B_P_CINSD);
        let cinsd_len = strlen(cinsd) + 1;
        let mut cinsd_buf = vec![0u8; cinsd_len];

        let mut found = false;

        while *cinsd != 0 {
            let len = retired::option_part(
                &raw mut cinsd,
                cinsd_buf.as_mut_ptr(),
                cinsd_len,
                c",".as_ptr().cast(),
            );
            if same_prefix(s, cinsd_buf.as_ptr(), len) {
                let skip = cin_skipcomment(s.add(len));
                if *skip == b':' && *skip.add(1) != b':' {
                    found = true;
                    break;
                }
            }
        }
        found
    }
}

/// Recognize a "namespace" scope declaration.
unsafe fn cin_is_cpp_namespace(s: *const u8) -> bool {
    unsafe {
        let mut has_name = false;
        let mut has_name_start = false;

        let mut s = cin_skipcomment(s);

        // skip over "inline" and "export" in any order
        while (same_prefix(s, c"inline".as_ptr().cast(), 6)
            || same_prefix(s, c"export".as_ptr().cast(), 6))
            && (*s.add(6) == 0 || !retired::vim_iswordc(i32::from(*s.add(6))))
        {
            s = cin_skipcomment(skipwhite(s.add(6)));
        }

        if same_prefix(s, c"namespace".as_ptr().cast(), 9)
            && (*s.add(9) == 0 || !retired::vim_iswordc(i32::from(*s.add(9))))
        {
            let mut p = cin_skipcomment(skipwhite(s.add(9)));
            while *p != 0 {
                if *p == b' ' || *p == b'\t' {
                    has_name = true; // found end of a name
                    p = cin_skipcomment(skipwhite(p));
                } else if *p == b'{' {
                    break;
                } else if retired::vim_iswordc(i32::from(*p)) {
                    has_name_start = true;
                    if has_name {
                        return false; // word character after skipping past name
                    }
                    p = p.add(1);
                } else if *p == b':'
                    && *p.add(1) == b':'
                    && retired::vim_iswordc(i32::from(*p.add(2)))
                {
                    if !has_name_start || has_name {
                        return false;
                    }
                    // C++ 17 nested namespace
                    p = p.add(3);
                } else {
                    return false;
                }
            }
            return true;
        }
        false
    }
}

/// Return a pointer to the first non-empty non-comment character after a ':'.
/// Return NULL if not found.
unsafe fn after_label(mut l: *const u8) -> *const u8 {
    unsafe {
        while *l != 0 {
            if *l == b':' {
                if *l.add(1) == b':' {
                    // skip over "::" for C++
                    l = l.add(1);
                } else if !cin_iscase(l.add(1), false) {
                    break;
                }
            } else if *l == b'\'' && *l.add(1) != 0 && *l.add(2) == b'\'' {
                l = l.add(2); // skip over 'x'
            }
            l = l.add(1);
        }
        if *l == 0 {
            return ptr::null();
        }
        l = cin_skipcomment(l.add(1));
        if *l == 0 {
            return ptr::null();
        }
        l
    }
}

/// Get indent of line "lnum", skipping a label.
/// Return 0 if there is nothing after the label.
unsafe fn get_indent_nolabel(lnum: i32) -> i32 {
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
        retired::vcol(&raw mut fp)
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
        if cin_iscase(l, false) || cin_isscopedecl(l) || cin_islabel() {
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

unsafe fn starts(p: *const u8, lit: &[u8]) -> bool {
    unsafe { same_prefix(p, lit.as_ptr(), lit.len()) }
}
unsafe fn skiptowhite(mut p: *const u8) -> *const u8 {
    unsafe {
        while *p != b' ' && *p != b'\t' && *p != 0 {
            p = p.add(1);
        }
        p
    }
}
fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
/// Whether the non-empty line ends in a backslash.
unsafe fn ends_in_backslash(line: *const u8) -> bool {
    unsafe { *line != 0 && *line.add(strlen(line) - 1) == b'\\' }
}
unsafe fn line_count() -> i32 {
    unsafe {
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
            .read(reovim_state::typed_refs::buf::LINES)
    }
}

/// Return the indent of the first variable name after a type in a declaration.
///  int        a,          indent of "a"
///  static struct foo    b,        indent of "b"
///  enum bla    c,     indent of "c"
/// Returns zero when it doesn't look like a declaration.
unsafe fn cin_first_id_amount() -> i32 {
    unsafe {
        let line: *const u8 = retired::get_cursor_line_ptr();
        let mut p = skipwhite(line);
        let mut len = skiptowhite(p).offset_from(p) as usize;
        if len == 6 && starts(p, b"static") {
            p = skipwhite(p.add(6));
            len = skiptowhite(p).offset_from(p) as usize;
        }
        if len == 6 && starts(p, b"struct") {
            p = skipwhite(p.add(6));
        } else if len == 4 && starts(p, b"enum") {
            p = skipwhite(p.add(4));
        } else if (len == 8 && starts(p, b"unsigned")) || (len == 6 && starts(p, b"signed")) {
            let s = skipwhite(p.add(len));
            if (starts(s, b"int") && white(*s.add(3)))
                || (starts(s, b"long") && white(*s.add(4)))
                || (starts(s, b"short") && white(*s.add(5)))
                || (starts(s, b"char") && white(*s.add(4)))
            {
                p = s;
            }
        }
        len = 0;
        while retired::vim_isIDc(i32::from(*p.add(len))) {
            len += 1;
        }
        if len == 0 || !white(*p.add(len)) || cin_nocode(p) != 0 {
            return 0;
        }

        p = skipwhite(p.add(len));
        let mut fp = Position {
            line: (*cursor()).line,
            col: p.offset_from(line) as i32,
            extra: 0,
        };
        retired::vcol(&raw mut fp)
    }
}

/// Return the indent of the first non-blank after an equal sign.
///       char *foo = "here";
/// Return zero if no (useful) equal sign found.
/// Return -1 if the line above "lnum" ends in a backslash.
///      foo = "asdf\
///      asdf\
///      here";
unsafe fn cin_get_equal_amount(lnum: i32) -> i32 {
    unsafe {
        if lnum > 1 && ends_in_backslash(retired::ml_get(lnum - 1)) {
            return -1;
        }

        let line: *const u8 = retired::ml_get(lnum);
        let mut s = line;
        while *s != 0 && !b"=;{}\"'".contains(&*s) {
            if cin_iscomment(s) != 0 {
                // ignore comments
                s = cin_skipcomment(s);
            } else {
                s = s.add(1);
            }
        }
        if *s != b'=' {
            return 0;
        }

        s = skipwhite(s.add(1));
        if cin_nocode(s) != 0 {
            return 0;
        }

        if *s == b'"' {
            // nice alignment for continued strings
            s = s.add(1);
        }

        let mut fp = Position {
            line: lnum,
            col: s.offset_from(line) as i32,
            extra: 0,
        };
        retired::vcol(&raw mut fp)
    }
}

/// Recognize a preprocessor statement: Any line that starts with '#'.
unsafe fn cin_ispreproc(s: *const u8) -> i32 {
    unsafe { i32::from(*skipwhite(s) == b'#') }
}
/// # Safety
/// "s" is a NUL-terminated line.
pub unsafe extern "C-unwind" fn reovim_cin_ispreproc(s: *const u8) -> i32 {
    unsafe { cin_ispreproc(s) }
}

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

        if ends_in_backslash(line) {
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
            if !ends_in_backslash(line) {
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

/// Recognize a line that starts with '{' or '}', or ends with ';', ',', '{' or '}'.
/// Don't consider "} else" a terminated line.
/// If a line begins with an "else", only consider it terminated if no unmatched
/// opening braces follow (handle "else { foo();" correctly).
/// Return the character terminating the line (ending char's have precedence if
/// both apply in order to determine initializations).
unsafe fn cin_isterminated(s: *const u8, incl_open: i32, incl_comma: i32) -> i8 {
    unsafe {
        let mut found_start = 0u8;
        let mut n_open = 0u32;
        let mut is_else = false;

        let mut s = cin_skipcomment(s);

        if *s == b'{' || (*s == b'}' && cin_iselse(s) == 0) {
            found_start = *s;
        }

        if found_start == 0 {
            is_else = cin_iselse(s) != 0;
        }

        while *s != 0 {
            // skip over comments, "" strings and 'c'haracters
            s = skip_string(cin_skipcomment(s));
            if *s == b'}' && n_open > 0 {
                n_open -= 1;
            }
            if (!is_else || n_open == 0)
                && (*s == b';' || *s == b'}' || (incl_comma != 0 && *s == b','))
                && cin_nocode(s.add(1)) != 0
            {
                return *s as i8;
            } else if *s == b'{' {
                if incl_open != 0 && cin_nocode(s.add(1)) != 0 {
                    return *s as i8;
                }
                n_open += 1;
            }

            if *s != 0 {
                s = s.add(1);
            }
        }
        found_start as i8
    }
}

/// Recognizes the basic picture of a function declaration -- it needs to
/// have an open paren somewhere and a close paren at the end of the line and
/// no semicolons anywhere.
/// When a line ends in a comma we continue looking in the next line.
/// "sp" points to a string with the line.  When looking at other lines it must
/// be restored to the line.  When it's NULL fetch lines here.
/// "first_lnum" is where we start looking.
/// "min_lnum" is the line before which we will not be looking.
unsafe fn cin_isfuncdecl(sp: *mut *const u8, first_lnum: i32, min_lnum: i32) -> i32 {
    unsafe {
        let mut lnum = first_lnum;
        let save_lnum = (*cursor()).line;
        let mut retval = 0;
        let mut just_started = true;

        let mut s: *const u8 = if sp.is_null() {
            retired::ml_get(lnum)
        } else {
            *sp
        };

        (*cursor()).line = lnum;
        if find_last_paren(s, b'(' as i8, b')' as i8) != 0 {
            let trypos = find_match_paren(
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                    .read(reovim_state::typed_refs::buf::IND_MAXPAREN),
            );
            if !trypos.is_null() {
                lnum = (*trypos).line;
                if lnum < min_lnum {
                    (*cursor()).line = save_lnum;
                    return 0;
                }
                s = retired::ml_get(lnum);
            }
        }
        (*cursor()).line = save_lnum;

        // Ignore line starting with #.
        if cin_ispreproc(s) != 0 {
            return 0;
        }

        while *s != 0 && *s != b'(' && *s != b';' && *s != b'\'' && *s != b'"' {
            // ignore comments
            if cin_iscomment(s) != 0 {
                s = cin_skipcomment(s);
            } else if *s == b':' {
                if *s.add(1) == b':' {
                    s = s.add(2);
                } else {
                    // To avoid a mistake in the following situation:
                    // A::A(int a, int b)
                    //     : a(0)  // <--not a function decl
                    //     , b(0)
                    // {...
                    return 0;
                }
            } else {
                s = s.add(1);
            }
        }
        if *s != b'(' {
            return 0; // ';', ' or "  before any () or no '('
        }

        'done: {
            while *s != 0 && *s != b';' && *s != b'\'' && *s != b'"' {
                if *s == b')' && cin_nocode(s.add(1)) != 0 {
                    // ')' at the end: may have found a match
                    // Check for the previous line not to end in a backslash:
                    //       #if defined(x) && {backslash}
                    //		 defined(y)
                    lnum = first_lnum - 1;
                    s = retired::ml_get(lnum);
                    if *s == 0 || *s.add(strlen(s) - 1) != b'\\' {
                        retval = 1;
                    }
                    break 'done;
                }
                if (*s == b',' && cin_nocode(s.add(1)) != 0) || *s.add(1) == 0 || cin_nocode(s) != 0
                {
                    let comma = *s == b',';

                    // ',' at the end: continue looking in the next line.
                    // At the end: check for ',' in the next line, for this style:
                    // func(arg1
                    //       , arg2)
                    loop {
                        if lnum >= line_count() {
                            break;
                        }
                        lnum += 1;
                        s = retired::ml_get(lnum);
                        if cin_ispreproc(s) == 0 {
                            break;
                        }
                    }
                    if lnum >= line_count() {
                        break;
                    }
                    // Require a comma at end of the line or a comma or ')' at the
                    // start of next line.
                    s = skipwhite(s);
                    if !just_started && (!comma && *s != b',' && *s != b')') {
                        break;
                    }
                    just_started = false;
                } else if cin_iscomment(s) != 0 {
                    // ignore comments
                    s = cin_skipcomment(s);
                } else {
                    s = s.add(1);
                    just_started = false;
                }
            }
        }

        if lnum != first_lnum && !sp.is_null() {
            *sp = retired::ml_get(first_lnum);
        }

        retval
    }
}

unsafe fn cin_isif(p: *const u8) -> i32 {
    unsafe { i32::from(starts(p, b"if") && !retired::vim_isIDc(i32::from(*p.add(2)))) }
}

unsafe fn cin_iselse(mut p: *const u8) -> i32 {
    unsafe {
        if *p == b'}' {
            // accept "} else"
            p = cin_skipcomment(p.add(1));
        }
        i32::from(starts(p, b"else") && !retired::vim_isIDc(i32::from(*p.add(4))))
    }
}

unsafe fn cin_isdo(p: *const u8) -> i32 {
    unsafe { i32::from(starts(p, b"do") && !retired::vim_isIDc(i32::from(*p.add(2)))) }
}

/// Check if this is a "while" that should have a matching "do".
/// We only accept a "while (condition) ;", with only white space between the
/// ')' and ';'. The condition may be spread over several lines.
unsafe fn cin_iswhileofdo(p: *const u8, lnum: i32) -> i32 {
    unsafe {
        let mut retval = 0;

        let mut p = cin_skipcomment(p);
        if *p == b'}' {
            // accept "} while (cond);"
            p = cin_skipcomment(p.add(1));
        }
        if cin_starts_with(p, c"while".as_ptr().cast()) != 0 {
            let cursor_save = *cursor();
            (*cursor()).line = lnum;
            (*cursor()).col = 0;
            p = retired::get_cursor_line_ptr();
            while *p != 0 && *p != b'w' {
                // skip any '}', until the 'w' of the "while"
                p = p.add(1);
                (*cursor()).col += 1;
            }
            let trypos = retired::findmatch_any(i64::from(
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                    .read(reovim_state::typed_refs::buf::IND_MAXPAREN),
            ));
            if !trypos.is_null() && *cin_skipcomment(retired::ml_get_pos(trypos).add(1)) == b';' {
                retval = 1;
            }
            *cursor() = cursor_save;
        }
        retval
    }
}

/// Check whether in "p" there is an "if", "for" or "while" before "*poffset".
/// Return 0 if there is none.
/// Otherwise return !0 and update "*poffset" to point to the place where the
/// string was found.
unsafe fn cin_is_if_for_while_before_offset(line: *const u8, poffset: *mut i32) -> i32 {
    unsafe {
        let mut offset = *poffset;

        let before = offset;
        offset -= 1;
        if before < 2 {
            return 0;
        }
        while offset > 2 && white(*line.offset(offset as isize)) {
            offset -= 1;
        }

        'found: {
            offset -= 1;
            if starts(line.offset(offset as isize), b"if") {
                break 'found;
            }

            if offset >= 1 {
                offset -= 1;
                if starts(line.offset(offset as isize), b"for") {
                    break 'found;
                }

                if offset >= 2 {
                    offset -= 2;
                    if starts(line.offset(offset as isize), b"while") {
                        break 'found;
                    }
                }
            }
            return 0;
        }

        if offset == 0 || !retired::vim_isIDc(i32::from(*line.offset((offset - 1) as isize))) {
            *poffset = offset;
            return 1;
        }
        0
    }
}

/// Return true if we are at the end of a do-while.
///    do
///       nothing;
///    while (foo
///        && bar);  <-- here
/// Adjust the cursor to the line with "while".
unsafe fn cin_iswhileofdo_end(terminated: i32) -> i32 {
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
                if *s == b';' && cin_nocode(s.add(1)) != 0 {
                    // Found ");" at end of the line, now check there is "while"
                    // before the matching '('.  XXX
                    let i = p.offset_from(line) as i32;
                    (*cursor()).col = i;
                    let trypos = find_match_paren(
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                            .read(reovim_state::typed_refs::buf::IND_MAXPAREN),
                    );
                    if !trypos.is_null() {
                        s = cin_skipcomment(retired::ml_get((*trypos).line));
                        if *s == b'}' {
                            // accept "} while (cond);"
                            s = cin_skipcomment(s.add(1));
                        }
                        if cin_starts_with(s, c"while".as_ptr().cast()) != 0 {
                            (*cursor()).line = (*trypos).line;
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

unsafe fn cin_isbreak(p: *const u8) -> i32 {
    unsafe { i32::from(starts(p, b"break") && !retired::vim_isIDc(i32::from(*p.add(5)))) }
}

/// Return true when "s" starts with "word" and then a non-ID character.
unsafe fn cin_starts_with(s: *const u8, word: *const u8) -> i32 {
    unsafe {
        let l = strlen(word);
        i32::from(same_prefix(s, word, l) && !retired::vim_isIDc(i32::from(*s.add(l))))
    }
}

/// Find result cache for cpp_baseclass (cpp_baseclass_cache_T).
#[repr(C)]
pub struct BaseclassCache {
    found: i32,
    lnum: i32,
    col: i32,
}

/// Return true if the current line is a C++ base class declaration or
/// constructor initialization; the position of the first item is cached.
unsafe fn cin_is_cpp_baseclass(cached: *mut BaseclassCache) -> i32 {
    unsafe {
        let mut lnum = (*cursor()).line;
        let mut line: *const u8 = retired::get_cursor_line_ptr();

        if (*cached).lnum <= lnum {
            return (*cached).found;
        }

        (*cached).col = 0;

        let mut s = skipwhite(line);
        if *s == b'#' {
            // skip #define FOO x ? (x) : x
            return 0;
        }
        s = cin_skipcomment(s);
        if *s == 0 {
            return 0;
        }

        let mut cpp_base_class = false;
        let mut lookfor_ctor_init = false;
        let mut class_or_struct = false;

        // Search for a line starting with '#', empty, ending in ';' or containing
        // '{' or '}' and start below it.  This handles the following situations:
        //	a = cond ?
        //	      func() :
        //	           asdf;
        //	func::foo()
        //	      : something
        //	{}
        //	Foo::Foo (int one, int two)
        //		: something(4),
        //		somethingelse(3)
        //	{}
        while lnum > 1 {
            line = retired::ml_get(lnum - 1);
            s = skipwhite(line);
            if *s == b'#' || *s == 0 {
                break;
            }
            while *s != 0 {
                s = cin_skipcomment(s);
                if *s == b'{' || *s == b'}' || (*s == b';' && cin_nocode(s.add(1)) != 0) {
                    break;
                }
                if *s != 0 {
                    s = s.add(1);
                }
            }
            if *s != 0 {
                break;
            }
            lnum -= 1;
        }

        (*cached).lnum = lnum;
        line = retired::ml_get(lnum);
        s = line;
        loop {
            if *s == 0 {
                if lnum == (*cursor()).line {
                    break;
                }
                // Continue in the cursor line.
                lnum += 1;
                line = retired::ml_get(lnum);
                s = line;
            }
            if s == line {
                // don't recognize "case (foo):" as a baseclass
                if cin_iscase(s, false) {
                    break;
                }
                s = cin_skipcomment(line);
                if *s == 0 {
                    continue;
                }
            }

            if *s == b'"' || (*s == b'R' && *s.add(1) == b'"') {
                s = skip_string(s).add(1);
            } else if *s == b':' {
                if *s.add(1) == b':' {
                    // skip double colon. It can't be a constructor
                    // initialization any more
                    lookfor_ctor_init = false;
                    s = cin_skipcomment(s.add(2));
                } else if lookfor_ctor_init || class_or_struct {
                    // we have something found, that looks like the start of
                    // cpp-base-class-declaration or constructor-initialization
                    cpp_base_class = true;
                    lookfor_ctor_init = false;
                    class_or_struct = false;
                    (*cached).col = 0;
                    s = cin_skipcomment(s.add(1));
                } else {
                    s = cin_skipcomment(s.add(1));
                }
            } else if (starts(s, b"class") && !retired::vim_isIDc(i32::from(*s.add(5))))
                || (starts(s, b"struct") && !retired::vim_isIDc(i32::from(*s.add(6))))
            {
                class_or_struct = true;
                lookfor_ctor_init = false;

                if *s == b'c' {
                    s = cin_skipcomment(s.add(5));
                } else {
                    s = cin_skipcomment(s.add(6));
                }
            } else {
                if *s == b'{' || *s == b'}' || *s == b';' {
                    cpp_base_class = false;
                    lookfor_ctor_init = false;
                    class_or_struct = false;
                } else if *s == b')' {
                    // Constructor-initialization is assumed if we come across
                    // something like "):"
                    class_or_struct = false;
                    lookfor_ctor_init = true;
                } else if *s == b'?' {
                    // Avoid seeing '() :' after '?' as constructor init.
                    return 0;
                } else if !retired::vim_isIDc(i32::from(*s)) {
                    // if it is not an identifier, we are wrong
                    class_or_struct = false;
                    lookfor_ctor_init = false;
                } else if (*cached).col == 0 {
                    // it can't be a constructor-initialization any more
                    lookfor_ctor_init = false;

                    // the first statement starts here: lineup with this one...
                    if cpp_base_class {
                        (*cached).col = s.offset_from(line) as i32;
                    }
                }

                // When the line ends in a comma don't align with it.
                if lnum == (*cursor()).line && *s == b',' && cin_nocode(s.add(1)) != 0 {
                    (*cached).col = 0;
                }

                s = cin_skipcomment(s.add(1));
            }
        }

        (*cached).found = i32::from(cpp_base_class);
        if cpp_base_class {
            (*cached).lnum = lnum;
        }
        i32::from(cpp_base_class)
    }
}

unsafe fn get_baseclass_amount(col: i32) -> i32 {
    unsafe {
        let mut amount;
        let base: i32 = load(*retired::curbuf(), retired::B_IND_CPP_BASECLASS);

        if col == 0 {
            amount = retired::get_indent();
            if find_last_paren(retired::get_cursor_line_ptr(), b'(' as i8, b')' as i8) != 0 {
                let trypos = find_match_paren(
                    reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                        .read(reovim_state::typed_refs::buf::IND_MAXPAREN),
                );
                if !trypos.is_null() {
                    amount = retired::get_indent_lnum((*trypos).line); // XXX
                }
            }
            if cin_ends_in(retired::get_cursor_line_ptr(), c",".as_ptr().cast()) == 0 {
                amount += base;
            }
        } else {
            (*cursor()).col = col;
            amount = retired::vcol(cursor());
        }
        if amount < base {
            amount = base;
        }
        amount
    }
}

/// Return true if string "s" ends with the string "find", possibly followed by
/// white space and comments.  Skip strings and comments.
unsafe fn cin_ends_in(s: *const u8, find: *const u8) -> i32 {
    unsafe {
        let mut p = s;
        let len = strlen(find);

        while *p != 0 {
            p = cin_skipcomment(p);
            if same_prefix(p, find, len) {
                let r = skipwhite(p.add(len));
                if cin_nocode(r) != 0 {
                    return 1;
                }
            }
            if *p != 0 {
                p = p.add(1);
            }
        }
        0
    }
}

/// Recognize a `extern "C"` or `extern "C++"` linkage specifications.
unsafe fn cin_is_cpp_extern_c(s: *const u8) -> i32 {
    unsafe {
        let mut has_string_literal = false;

        let s = cin_skipcomment(s);
        if starts(s, b"extern") && (*s.add(6) == 0 || !retired::vim_iswordc(i32::from(*s.add(6)))) {
            let mut p = cin_skipcomment(skipwhite(s.add(6)));
            while *p != 0 {
                if white(*p) {
                    p = cin_skipcomment(skipwhite(p));
                } else if *p == b'{' {
                    break;
                } else if *p == b'"' && *p.add(1) == b'C' && *p.add(2) == b'"' {
                    if has_string_literal {
                        return 0;
                    }
                    has_string_literal = true;
                    p = p.add(3);
                } else if *p == b'"'
                    && *p.add(1) == b'C'
                    && *p.add(2) == b'+'
                    && *p.add(3) == b'+'
                    && *p.add(4) == b'"'
                {
                    if has_string_literal {
                        return 0;
                    }
                    has_string_literal = true;
                    p = p.add(5);
                } else {
                    return 0;
                }
            }
            return i32::from(has_string_literal);
        }
        0
    }
}

/// Return the column of the first non-comment/string text up to "trypos".
unsafe fn cin_skip2pos(trypos: *mut Position) -> i32 {
    unsafe {
        let line: *const u8 = retired::ml_get((*trypos).line);
        let mut p = line;
        while *p != 0 && (p.offset_from(line) as i32) < (*trypos).col {
            if cin_iscomment(p) != 0 {
                p = cin_skipcomment(p);
            } else {
                let new_p = skip_string(p);
                if new_p == p {
                    p = p.add(1);
                } else {
                    p = new_p;
                }
            }
        }
        p.offset_from(line) as i32
    }
}

/// Find the '{' at the start of the block we are in.
/// Return NULL if no match found.
/// Ignore a '{' that is in a comment, makes indenting the next three lines work.
unsafe fn find_start_brace() -> *mut Position {
    unsafe {
        let cursor_save = *cursor();
        let mut trypos;
        loop {
            trypos = retired::findmatchlimit_(i32::from(b'{'), FM_BLOCKSTOP, 0);
            if trypos.is_null() {
                break;
            }
            *retired::reovim_cindent_brace_pos.get() = *trypos; // copy pos_T, next findmatch will change it
            trypos = retired::reovim_cindent_brace_pos.get();
            *cursor() = *trypos;
            let mut pos = ptr::null_mut();
            // ignore the { if it's in a // or / *  * / comment
            if cin_skip2pos(trypos) == (*trypos).col {
                pos = ind_find_start_cors(ptr::null_mut());
                if pos.is_null() {
                    break;
                }
            }
            if !pos.is_null() {
                *cursor() = *pos;
            }
        }
        *cursor() = cursor_save;
        trypos
    }
}

/// Find the matching '(', ignoring it if it is in a comment.
/// @returns NULL or the found match.
unsafe fn find_match_paren(ind_maxparen: i32) -> *mut Position {
    unsafe { find_match_char(b'(' as i8, ind_maxparen) }
}

unsafe fn find_match_char(c: i8, ind_maxparen: i32) -> *mut Position {
    unsafe {
        let cursor_save = *cursor();
        let mut ind_maxp_wk = ind_maxparen;
        let mut trypos;
        loop {
            trypos = retired::findmatchlimit_(i32::from(c as u8), 0, i64::from(ind_maxp_wk));
            if !trypos.is_null() {
                // check if the ( is in a // comment
                if cin_skip2pos(trypos) > (*trypos).col {
                    ind_maxp_wk = ind_maxparen - (cursor_save.line - (*trypos).line);
                    if ind_maxp_wk > 0 {
                        *cursor() = *trypos;
                        (*cursor()).col = 0;
                        continue;
                    }
                    trypos = ptr::null_mut();
                } else {
                    *retired::reovim_cindent_match_pos.get() = *trypos; // copy trypos, findmatch will change it
                    trypos = retired::reovim_cindent_match_pos.get();
                    *cursor() = *trypos;
                    let trypos_wk = ind_find_start_cors(ptr::null_mut()); // XXX
                    if !trypos_wk.is_null() {
                        ind_maxp_wk = ind_maxparen - (cursor_save.line - (*trypos_wk).line);
                        if ind_maxp_wk > 0 {
                            *cursor() = *trypos_wk;
                            continue;
                        }
                        trypos = ptr::null_mut();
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
/// @returns NULL or the found match.
unsafe fn find_match_paren_after_brace(ind_maxparen: i32) -> *mut Position {
    unsafe {
        let mut trypos = find_match_paren(ind_maxparen);
        if trypos.is_null() {
            return ptr::null_mut();
        }

        let brace = find_start_brace();
        // If both an unmatched '(' and '{' is found.  Ignore the '('
        // position if the '{' is further down.
        if !brace.is_null()
            && (if (*trypos).line != (*brace).line {
                (*trypos).line < (*brace).line
            } else {
                (*trypos).col < (*brace).col
            })
        {
            trypos = ptr::null_mut();
        }
        trypos
    }
}

/// Return ind_maxparen corrected for the difference in line number between the
/// cursor position and "startpos".  This makes sure that searching for a
/// matching paren above the cursor line doesn't find a match because of
/// looking a few lines further.
unsafe fn corr_ind_maxparen(startpos: *mut Position) -> i32 {
    unsafe {
        let n = (*startpos).line - (*cursor()).line;
        let maxparen: i32 =
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .read(reovim_state::typed_refs::buf::IND_MAXPAREN);
        if n > 0 && n < maxparen / 2 {
            return maxparen - n;
        }
        maxparen
    }
}

/// Set w_cursor.col to the column number of the last unmatched ')' or '{' in
/// line "l".  "l" must point to the start of the line.
unsafe fn find_last_paren(l: *const u8, start: i8, end: i8) -> i32 {
    unsafe {
        let mut retval = 0;
        let mut open_count = 0;

        (*cursor()).col = 0; // default is start of line

        let mut i: isize = 0;
        while *l.offset(i) != 0 {
            i = cin_skipcomment(l.offset(i)).offset_from(l); // ignore parens in comments
            i = skip_string(l.offset(i)).offset_from(l); // ignore parens in quotes
            let c = *l.offset(i) as i8;
            if c == start {
                open_count += 1;
            } else if c == end {
                if open_count > 0 {
                    open_count -= 1;
                } else {
                    (*cursor()).col = i as i32;
                    retval = 1;
                }
            }
            i += 1;
        }

        retval
    }
}

unsafe fn set_ind(buf: *mut c_void, offset: usize, value: i32) {
    unsafe { *field::<i32>(buf, offset) = value }
}

/// Parse 'cinoptions' and set the values in "buf".
/// Must be called when 'cinoptions', 'shiftwidth' and/or 'tabstop' changes.
unsafe fn parse_cino(buf: *mut c_void) {
    unsafe {
        let mut fraction = 0;
        let sw = retired::get_sw_value(buf);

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

        let mut p = load::<*mut u8>(buf, retired::B_P_CINO);
        while *p != 0 {
            let l = p;
            p = p.add(1);
            if *p == b'-' {
                p = p.add(1);
            }
            let digits_start = p; // remember where the digits start
            let mut n = i64::from(retired::getdigits(&raw mut p));
            let mut divider = 0i32;
            if *p == b'.' {
                // ".5s" means a fraction.
                p = p.add(1);
                fraction = retired::atoi(p);
                while (*p).is_ascii_digit() {
                    p = p.add(1);
                    if divider != 0 {
                        divider = divider.wrapping_mul(10);
                    } else {
                        divider = 10;
                    }
                }
            }
            if *p == b's' {
                // "2s" means two times 'shiftwidth'.
                if p == digits_start {
                    n = i64::from(sw); // just "s" is one 'shiftwidth'.
                } else {
                    n *= i64::from(sw);
                    if divider != 0 {
                        n += (i64::from(sw) * i64::from(fraction) + i64::from(divider / 2))
                            / i64::from(divider);
                    }
                }
                p = p.add(1);
            }
            if *l.add(1) == b'-' {
                n = -n;
            }

            let n = n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;

            // When adding an entry here, also update the default 'cinoptions' in
            // doc/indent.txt, and add explanation for it!
            let offset = match *l {
                b'>' => retired::B_IND_LEVEL,
                b'e' => retired::B_IND_OPEN_IMAG,
                b'n' => retired::B_IND_NO_BRACE,
                b'f' => retired::B_IND_FIRST_OPEN,
                b'{' => retired::B_IND_OPEN_EXTRA,
                b'}' => retired::B_IND_CLOSE_EXTRA,
                b'^' => retired::B_IND_OPEN_LEFT_IMAG,
                b'L' => retired::B_IND_JUMP_LABEL,
                b':' => retired::B_IND_CASE,
                b'=' => retired::B_IND_CASE_CODE,
                b'b' => retired::B_IND_CASE_BREAK,
                b'p' => retired::B_IND_PARAM,
                b't' => retired::B_IND_FUNC_TYPE,
                b'/' => retired::B_IND_COMMENT,
                b'c' => retired::B_IND_IN_COMMENT,
                b'C' => retired::B_IND_IN_COMMENT2,
                b'i' => retired::B_IND_CPP_BASECLASS,
                b'+' => retired::B_IND_CONTINUATION,
                b'(' => retired::B_IND_UNCLOSED,
                b'u' => retired::B_IND_UNCLOSED2,
                b'U' => retired::B_IND_UNCLOSED_NOIGNORE,
                b'W' => retired::B_IND_UNCLOSED_WRAPPED,
                b'w' => retired::B_IND_UNCLOSED_WHITEOK,
                b'm' => retired::B_IND_MATCHING_PAREN,
                b'M' => retired::B_IND_PAREN_PREV,
                b')' => retired::B_IND_MAXPAREN,
                b'*' => retired::B_IND_MAXCOMMENT,
                b'g' => retired::B_IND_SCOPEDECL,
                b'h' => retired::B_IND_SCOPEDECL_CODE,
                b'j' => retired::B_IND_JAVA,
                b'J' => retired::B_IND_JS,
                b'l' => retired::B_IND_KEEP_CASE_LABEL,
                b'#' => retired::B_IND_HASH_COMMENT,
                b'N' => retired::B_IND_CPP_NAMESPACE,
                b'k' => retired::B_IND_IF_FOR_WHILE,
                b'E' => retired::B_IND_CPP_EXTERN_C,
                b'P' => retired::B_IND_PRAGMA,
                _ => usize::MAX,
            };
            if offset != usize::MAX {
                set_ind(buf, offset, n);
            }
            if *p == b',' {
                p = p.add(1);
            }
        }
    }
}
export!(reovim_parse_cino,parse_cino,(buf:*mut c_void) -> ());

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
unsafe fn get_c_indent() -> i32 {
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
        let mut trypos: *mut Position;
        let mut trypos_brace: *mut Position = ptr::null_mut();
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
        let mut cur_curpos = *cur;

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
                trypos = find_start_rawstring(ind(retired::B_IND_MAXCOMMENT));
                if !trypos.is_null() && (comment_pos.is_null() || lt(*trypos, *comment_pos)) {
                    break 'laterend -1;
                }

                // #defines and so on go at the left when included in 'cinkeys',
                // excluding pragmas when customized in 'cinoptions'
                if t0 == b'#'
                    && (linecopy[0] == b'#' || in_cinkeys(i32::from(b'#'), i32::from(b' '), true))
                {
                    let directive = skipwhite(theline.add(1));
                    if ind(retired::B_IND_PRAGMA) == 0 || !starts(directive, b"pragma") {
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
                    let mut linecomment_pos = zero;

                    trypos = find_line_comment(); // XXX
                    if trypos.is_null() && (*cur).line > 1 {
                        // There may be a statement before the comment, search from the end
                        // of the line for a comment start.
                        linecomment_pos.col =
                            retired::check_linecomment(gl((*cur).line - 1).cast_mut());
                        if linecomment_pos.col != MAXCOL {
                            trypos = &raw mut linecomment_pos;
                            (*trypos).line = (*cur).line - 1;
                        }
                    }
                    if !trypos.is_null() {
                        // find how indented the line beginning the comment is
                        amount = retired::vcol(trypos);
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
                    amount = retired::vcol(comment_pos);
                    let mut p = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                        .read(reovim_state::typed_refs::buf::COMMENTS);
                    while *p != 0 {
                        let mut align = 0u8;
                        let mut off = 0;
                        let mut what = 0u8;

                        while *p != 0 && *p != b':' {
                            if *p == b's' || *p == b'e' || *p == b'm' {
                                what = *p;
                                p = p.add(1);
                            } else if *p == b'l' || *p == b'r' {
                                align = *p;
                                p = p.add(1);
                            } else if (*p).is_ascii_digit() || *p == b'-' {
                                off = retired::getdigits(&raw mut p);
                            } else {
                                p = p.add(1);
                            }
                        }

                        if *p == b':' {
                            p = p.add(1);
                        }
                        let lead_end_len = retired::option_part(
                            &raw mut p,
                            lead_end.as_mut_ptr(),
                            COM_MAX_LEN,
                            c",".as_ptr().cast(),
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
                            if same_prefix(theline, lead_middle.as_ptr(), lead_middle_len)
                                && !same_prefix(theline, lead_end.as_ptr(), lead_end_len)
                            {
                                done = true;
                                if (*cur).line > 1 {
                                    // If the start comment string matches in the previous
                                    // line, use the indent of that line plus offset.  If
                                    // the middle comment string matches in the previous
                                    // line, use the indent of that line.  XXX
                                    look = skipwhite(gl((*cur).line - 1));
                                    if same_prefix(look, lead_start.as_ptr(), lead_start_len) {
                                        amount = retired::get_indent_lnum((*cur).line - 1);
                                    } else if same_prefix(
                                        look,
                                        lead_middle.as_ptr(),
                                        lead_middle_len,
                                    ) {
                                        amount = retired::get_indent_lnum((*cur).line - 1);
                                        break;
                                    } else if !same_prefix(
                                        gl((*comment_pos).line).offset((*comment_pos).col as isize),
                                        lead_start.as_ptr(),
                                        lead_start_len,
                                    ) {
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
                            if !same_prefix(theline, lead_middle.as_ptr(), lead_middle_len)
                                && same_prefix(theline, lead_end.as_ptr(), lead_end_len)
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
                            amount = retired::vcol(comment_pos);
                            if ind(retired::B_IND_IN_COMMENT2) != 0 || *look == 0 {
                                amount += ind(retired::B_IND_IN_COMMENT);
                            }
                        }
                    }
                    break 'theend;
                }
                // Are we looking at a ']' that has a match?
                if *skipwhite(theline) == b']' {
                    trypos = find_match_char(b'[' as i8, maxparen());
                    if !trypos.is_null() {
                        // align with the line containing the '['.
                        amount = retired::get_indent_lnum((*trypos).line);
                        break 'theend;
                    }
                }
                // Are we inside parentheses or braces?
                // XXX
                trypos = find_match_paren(maxparen());
                if (!trypos.is_null() && ind(retired::B_IND_JAVA) == 0)
                    || {
                        trypos_brace = find_start_brace();
                        !trypos_brace.is_null()
                    }
                    || !trypos.is_null()
                {
                    if !trypos.is_null() && !trypos_brace.is_null() {
                        // Both an unmatched '(' and '{' is found.  Use the one which is
                        // closer to the current cursor position, set the other to NULL.
                        if if (*trypos).line != (*trypos_brace).line {
                            (*trypos).line < (*trypos_brace).line
                        } else {
                            (*trypos).col < (*trypos_brace).col
                        } {
                            trypos = ptr::null_mut();
                        } else {
                            trypos_brace = ptr::null_mut();
                        }
                    }

                    if !trypos.is_null() {
                        our_paren_pos = *trypos;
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
                                    if cin_nocode(l) != 0 {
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
                                    trypos = ind_find_start_cors(ptr::null_mut());
                                    if !trypos.is_null() {
                                        lnum = (*trypos).line + 1;
                                        break 'body;
                                    }

                                    // XXX
                                    trypos =
                                        find_match_paren(corr_ind_maxparen(&raw mut cur_curpos));
                                    if !trypos.is_null()
                                        && (*trypos).line == our_paren_pos.line
                                        && (*trypos).col == our_paren_pos.col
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
                                let mut outermost;

                                trypos = &raw mut our_paren_pos;
                                loop {
                                    outermost = *trypos;
                                    (*cur).line = outermost.line;
                                    (*cur).col = outermost.col;

                                    trypos = find_match_paren(maxparen());
                                    if trypos.is_null() || (*trypos).line != outermost.line {
                                        break;
                                    }
                                }

                                *cur = cursor_save;

                                let line = gl(outermost.line);

                                is_if_for_while =
                                    cin_is_if_for_while_before_offset(line, &raw mut outermost.col);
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
                                trypos = retired::findmatchlimit_(
                                    i32::from(b')'),
                                    0,
                                    i64::from(maxparen()),
                                );
                                if !trypos.is_null()
                                    && (*trypos).line == our_paren_pos.line
                                    && (*trypos).col < our_paren_pos.col
                                {
                                    ignore_paren_col = (*trypos).col + 1;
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
                                        && cin_ends_in(l, c"(".as_ptr().cast()) != 0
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
                                    col = retired::vcol(&raw mut our_paren_pos);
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
                                    if !find_match_paren_after_brace(maxparen()).is_null() {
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
                        // stored in tryposBrace.
                        // Make a copy of tryposBrace, it may point to pos_copy inside
                        // find_start_brace(), which may be changed somewhere.
                        trypos_copy = *trypos_brace;
                        trypos_brace = &raw mut trypos_copy;
                        trypos = trypos_brace;
                        let mut ourscope = (*trypos).line;
                        let start = gl(ourscope);

                        // Now figure out how indented the line is in general.
                        // If the brace was at the start of the line, we use that;
                        // otherwise, check out the indentation of the line as
                        // a whole and then add the "imaginary indent" to that.
                        look = skipwhite(start);
                        if *look == b'{' {
                            amount = retired::vcol(trypos);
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
                            if find_last_paren(start, LPAREN, RPAREN) != 0 {
                                trypos = find_match_paren(maxparen());
                                if !trypos.is_null() {
                                    lnum = (*trypos).line;
                                }
                            }

                            // It could have been something like
                            //	   case 1: if (asdf &&
                            //			ldfd) {
                            //		    }
                            if (ind(retired::B_IND_JS) != 0
                                || ind(retired::B_IND_KEEP_CASE_LABEL) != 0)
                                && cin_iscase(skipwhite(cl()), false)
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
                            ind(retired::B_IND_JS) != 0 && cin_has_js_key(theline);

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
                            if cin_iselse(theline) != 0 {
                                lookfor = LOOKFOR_IF;
                            } else if cin_iswhileofdo(theline, cur_curpos.line) != 0 {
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
                                if cin_is_cpp_namespace(l) {
                                    amount += ind(retired::B_IND_CPP_NAMESPACE);
                                } else if cin_is_cpp_extern_c(l) != 0 {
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

                            if cin_iscase(theline, false) {
                                // it's a switch() label
                                lookfor = LOOKFOR_CASE; // find a previous switch() label
                                amount += ind(retired::B_IND_CASE);
                            } else if cin_isscopedecl(theline) {
                                // private:, ...
                                lookfor = LOOKFOR_SCOPEDECL; // class decl is this block
                                amount += ind(retired::B_IND_SCOPEDECL);
                            } else {
                                if ind(retired::B_IND_CASE_BREAK) != 0 && cin_isbreak(theline) != 0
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
                                        trypos = ind_find_start_cors(ptr::null_mut());
                                        if !trypos.is_null() {
                                            (*cur).line = (*trypos).line + 1;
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

                                        if cin_nocode(l) != 0 {
                                            continue 'main;
                                        }

                                        let terminated = cin_isterminated(l, 0, 1) as u8;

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
                                            trypos = ptr::null_mut();
                                            if find_last_paren(l, LPAREN, RPAREN) != 0 {
                                                trypos = find_match_paren(maxparen());
                                            }

                                            if trypos.is_null()
                                                && find_last_paren(l, LBRACE, RBRACE) != 0
                                            {
                                                trypos = find_start_brace();
                                            }

                                            if !trypos.is_null() {
                                                (*cur).line = (*trypos).line + 1;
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
                                            trypos = ind_find_start_cors(ptr::null_mut());
                                            if !trypos.is_null() {
                                                (*cur).line = (*trypos).line + 1;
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
                                            if cin_is_cpp_namespace(l) {
                                                amount += ind(retired::B_IND_CPP_NAMESPACE)
                                                    - added_to_amount;
                                                break 'main;
                                            } else if cin_is_cpp_extern_c(l) != 0 {
                                                amount += ind(retired::B_IND_CPP_EXTERN_C)
                                                    - added_to_amount;
                                                break 'main;
                                            }

                                            if cin_nocode(l) != 0 {
                                                continue 'main;
                                            }
                                        }
                                    }
                                    break 'main;
                                }

                                // If we're in a comment or raw string now, skip to the start
                                // of it.
                                // XXX
                                trypos = ind_find_start_cors(&raw mut raw_string_start);
                                if !trypos.is_null() {
                                    (*cur).line = (*trypos).line + 1;
                                    (*cur).col = 0;
                                    continue 'main;
                                }

                                l = cl();

                                // If this is a switch() label, may line up relative to that.
                                // If this is a C++ scope declaration, do the same.
                                let mut iscase = cin_iscase(l, false);
                                if iscase || cin_isscopedecl(l) {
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
                                        trypos = find_start_brace();
                                        if trypos.is_null() || (*trypos).line == ourscope {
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
                                        if !l.is_null() && cin_is_cinword(l) {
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
                                    if find_last_paren(l, LBRACE, RBRACE) != 0 {
                                        trypos = find_start_brace();
                                        if !trypos.is_null() {
                                            (*cur).line = (*trypos).line + 1;
                                            (*cur).col = 0;
                                        }
                                    }
                                    continue 'main;
                                }

                                // Ignore jump labels with nothing after them.
                                if ind(retired::B_IND_JS) == 0 && cin_islabel() {
                                    l = after_label(cl());
                                    if l.is_null() || cin_nocode(l) != 0 {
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
                                    || cin_nocode(l) != 0
                                {
                                    continue 'main;
                                }

                                // Are we at the start of a cpp base class declaration or
                                // constructor initialization?  XXX
                                n = 0;
                                if lookfor != LOOKFOR_TERM && ind(retired::B_IND_CPP_BASECLASS) > 0
                                {
                                    n = cin_is_cpp_baseclass(&raw mut cache);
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
                                    if cin_isterminated(l, 1, 0) != 0 {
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
                                let terminated = cin_isterminated(l, 0, 1) as u8;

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
                                if lookfor == LOOKFOR_JS_KEY && cin_has_js_key(l) {
                                    amount = retired::get_indent();
                                    break 'main;
                                }
                                if lookfor == LOOKFOR_COMMA {
                                    if !trypos_brace.is_null()
                                        && (*trypos_brace).line >= (*cur).line
                                    {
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
                                    find_last_paren(l, LPAREN, RPAREN);
                                    trypos =
                                        find_match_paren(corr_ind_maxparen(&raw mut cur_curpos));
                                    if !trypos.is_null()
                                        && ((*trypos).line < (*trypos_brace).line
                                            || ((*trypos).line == (*trypos_brace).line
                                                && (*trypos).col < (*trypos_brace).col))
                                    {
                                        trypos = ptr::null_mut();
                                    }

                                    l = cl();

                                    // If we are looking for ',', we also look for matching
                                    // braces.
                                    if trypos.is_null() && terminated == b',' {
                                        if find_last_paren(l, LBRACE, RBRACE) != 0 {
                                            trypos = find_start_brace();
                                        }
                                        l = cl();
                                    }

                                    if !trypos.is_null() {
                                        // Check if we are on a case label now.  This is
                                        // handled above.
                                        //	   case xx:  if ( asdf &&
                                        //			    asdf)
                                        *cur = *trypos;
                                        l = cl();
                                        if cin_iscase(l, false) || cin_isscopedecl(l) {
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
                                            if !ends_in_backslash(l) {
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
                                    if cin_is_cinword(l) || cin_iselse(skipwhite(l)) != 0 {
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
                                        if cin_isdo(l) != 0 {
                                            if whilelevel == 0 {
                                                break 'main;
                                            }
                                            whilelevel -= 1;
                                        }

                                        // When searching for a terminated line, don't use the
                                        // one between the "if" and the matching "else".
                                        // Need to use the scope of this "else".  XXX
                                        // If whilelevel != 0 continue looking for a "do {".
                                        if cin_iselse(l) != 0 && whilelevel == 0 {
                                            // If we're looking at "} else", let's make sure we
                                            // find the opening brace of the enclosing scope,
                                            // not the one from "if () {".
                                            if *l == b'}' {
                                                (*cur).col = l.offset_from(cl()) as i32 + 1;
                                            }

                                            trypos = find_start_brace();
                                            if trypos.is_null()
                                                || find_match(LOOKFOR_IF, (*trypos).line) == FAIL
                                            {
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
                                                    trypos =
                                                        find_match_char(b'[' as i8, maxparen());
                                                    if !trypos.is_null() {
                                                        if (*trypos).line == (*cur).line - 1 {
                                                            // Current line is first inside
                                                            // [], line up with it.
                                                            break 'main;
                                                        }
                                                        ourscope = (*trypos).line;
                                                    }
                                                } else {
                                                    lookfor = LOOKFOR_ENUM_OR_INIT;
                                                    cont_amount = cin_first_id_amount();
                                                }
                                            } else {
                                                if lookfor == LOOKFOR_INITIAL
                                                    && ends_in_backslash(l)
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
                                        && cin_isbreak(skipwhite(cl())) != 0
                                    {
                                        lookfor = LOOKFOR_ANY;
                                        continue 'main;
                                    }

                                    // Handle "do {" line.
                                    if whilelevel > 0 {
                                        l = cin_skipcomment(cl());
                                        if cin_isdo(l) != 0 {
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
                                            if find_last_paren(l, LPAREN, RPAREN) != 0 {
                                                trypos = find_match_paren(maxparen());
                                                if !trypos.is_null() {
                                                    // Check if we are on a case label now.
                                                    // This is handled above.
                                                    //	   case xx:  if ( asdf &&
                                                    //			    asdf)
                                                    *cur = *trypos;
                                                    l = cl();
                                                    if cin_iscase(l, false) || cin_isscopedecl(l) {
                                                        (*cur).line += 1;
                                                        (*cur).col = 0;
                                                        continue 'main;
                                                    }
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
                                                && cin_iscase(l, false);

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
                                                && cin_iselse(l) != 0
                                                && whilelevel == 0
                                            {
                                                trypos = find_start_brace();
                                                if trypos.is_null()
                                                    || find_match(LOOKFOR_IF, (*trypos).line)
                                                        == FAIL
                                                {
                                                    break 'main;
                                                }
                                                continue 'main;
                                            }

                                            // If we're at the end of a block, skip to the
                                            // start of that block.
                                            l = cl();
                                            if find_last_paren(l, LBRACE, RBRACE) != 0 {
                                                // XXX
                                                trypos = find_start_brace();
                                                if !trypos.is_null() {
                                                    *cur = *trypos;
                                                    // if not "else {" check for terminated
                                                    // again, but skip block for "} else {"
                                                    l = cin_skipcomment(cl());
                                                    if *l == b'}' || cin_iselse(l) == 0 {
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
                    && cin_nocode(theline) == 0
                    && !core::ffi::CStr::from_ptr(theline.cast())
                        .to_bytes()
                        .iter()
                        .any(|c| *c == b'{' || *c == b'}')
                    && cin_ends_in(theline, c":".as_ptr().cast()) == 0
                    && cin_ends_in(theline, c",".as_ptr().cast()) == 0
                    && cin_isfuncdecl(ptr::null_mut(), cur_curpos.line + 1, cur_curpos.line + 1)
                        != 0
                    && cin_isterminated(theline, 0, 1) == 0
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
                    trypos = ind_find_start_cors(ptr::null_mut());
                    if !trypos.is_null() {
                        (*cur).line = (*trypos).line + 1;
                        (*cur).col = 0;
                        continue;
                    }

                    // Are we at the start of a cpp base class declaration or
                    // constructor initialization?  XXX
                    n = 0;
                    if ind(retired::B_IND_CPP_BASECLASS) != 0 {
                        n = cin_is_cpp_baseclass(&raw mut cache);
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

                    if cin_nocode(l) != 0 {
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
                    let mut continues = cin_ends_in(l, c",".as_ptr().cast()) != 0;
                    if !continues && *l != 0 {
                        n = i32::from(*l.add(strlen(l) - 1));
                        continues = n == i32::from(b'\\');
                    }
                    if continues {
                        // take us back to opening paren
                        if find_last_paren(l, LPAREN, RPAREN) != 0 {
                            trypos = find_match_paren(maxparen());
                            if !trypos.is_null() {
                                *cur = *trypos;
                            }
                        }

                        // For a line ending in ',' that is a continuation line go
                        // back to the first line with a backslash:
                        // char *foo = "bla{backslash}
                        //		 bla",
                        //      here;
                        while n == 0 && (*cur).line > 1 {
                            l = gl((*cur).line - 1);
                            if !ends_in_backslash(l) {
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
                    if cin_ends_in(l, c"};".as_ptr().cast()) != 0 {
                        break;
                    }

                    // If the previous line ends on '[' we are probably in an
                    // array constant:
                    // something = [
                    //     234,  <- extra indent
                    if cin_ends_in(l, c"[".as_ptr().cast()) != 0 {
                        amount = retired::get_indent() + ind_continuation;
                        break;
                    }

                    // Find a line only has a semicolon that belongs to a previous
                    // line ending in '}', e.g. before an #endif.  Don't increase
                    // indent then.
                    look = skipwhite(l);
                    if *look == b';' && cin_nocode(look.add(1)) != 0 {
                        let curpos_save = *cur;

                        while (*cur).line > 1 {
                            (*cur).line -= 1;
                            look = gl((*cur).line);
                            if !(cin_nocode(look) != 0
                                || cin_ispreproc_cont(
                                    &raw mut look,
                                    &raw mut (*cur).line,
                                    &raw mut amount,
                                ) != 0)
                            {
                                break;
                            }
                        }
                        if (*cur).line > 0 && cin_ends_in(look, c"}".as_ptr().cast()) != 0 {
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
                    if cin_ends_in(l, c";".as_ptr().cast()) != 0 {
                        l = gl((*cur).line - 1);
                        if cin_ends_in(l, c",".as_ptr().cast()) != 0 || ends_in_backslash(l) {
                            break;
                        }
                        l = cl();
                    }

                    // Doesn't look like anything interesting... so just
                    // use the indent of this line.
                    //
                    // Position the cursor over the rightmost paren, so that
                    // matching it will take us back to the start of the line.
                    find_last_paren(l, LPAREN, RPAREN);

                    trypos = find_match_paren(maxparen());
                    if !trypos.is_null() {
                        *cur = *trypos;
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
                    if ends_in_backslash(l) {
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
export!(reovim_get_c_indent,get_c_indent,() -> i32);

/// Find the matching "if" for an "else" (or "do" for a "while") within the
/// scope starting at "ourscope"; leaves the cursor on it and returns OK.
unsafe fn find_match(lookfor: i32, ourscope: i32) -> i32 {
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
            if cin_iselse(look) == 0
                && cin_isif(look) == 0
                && cin_isdo(look) == 0 // XXX
                && cin_iswhileofdo(look, (*cur).line) == 0
            {
                continue;
            }

            // if we've gone outside the braces entirely,
            // we must be out of scope...
            let theirscope = find_start_brace(); // XXX
            if theirscope.is_null() {
                break;
            }

            // and if the brace enclosing this is further
            // back than the one enclosing the else, we're
            // out of luck too.
            if (*theirscope).line < ourscope {
                break;
            }

            // and if they're enclosed in a *deeper* brace,
            // then we can ignore it because it's in a
            // different scope...
            if (*theirscope).line > ourscope {
                continue;
            }

            // if it was an "else" (that's not an "else if")
            // then we need to go back to another if, so
            // increment elselevel
            look = cin_skipcomment(retired::get_cursor_line_ptr());
            if !(lookfor == LOOKFOR_IF && whilelevel != 0) {
                if cin_iselse(look) != 0 {
                    let mightbeif = cin_skipcomment(look.add(4));
                    if cin_isif(mightbeif) == 0 {
                        elselevel += 1;
                    }
                    continue;
                }

                // if it was a "while" then we need to go back to
                // another "do", so increment whilelevel.  XXX
                if cin_isif(look) != 0 {
                    elselevel -= 1;
                    // When looking for an "if" ignore "while"s that
                    // get in the way.
                    if elselevel == 0 && lookfor == LOOKFOR_IF {
                        whilelevel = 0;
                    }
                }
            }

            if cin_iswhileofdo(look, (*cur).line) != 0 {
                whilelevel += 1;
                continue;
            }

            // If it's a "do" decrement whilelevel
            if cin_isdo(look) != 0 {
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
unsafe fn in_cinkeys(keytyped: i32, when: i32, line_is_empty: bool) -> bool {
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
                            if skipwhite(p) == at && starts(at, b"else") {
                                return true;
                            }
                        }
                    }
                    IndentKeyKind::Colon => {
                        if try_match && keytyped == i32::from(b':') {
                            let mut p = retired::get_cursor_line_ptr();
                            if cin_iscase(p, false) || cin_isscopedecl(p) || cin_islabel() {
                                return true;
                            }
                            p = retired::get_cursor_line_ptr();
                            let col = (*cur).col as isize;
                            if col > 2 && *p.offset(col - 1) == b':' && *p.offset(col - 2) == b':' {
                                *p.offset(col - 1) = b' ';
                                let i = cin_iscase(p, false) || cin_isscopedecl(p) || cin_islabel();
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
                                    same_prefix(s, text.as_ptr(), text.len())
                                }
                            };

                            if keytyped == KEY_COMPLETE {
                                let line: *const u8 = retired::get_cursor_line_ptr();
                                let mut s = line.offset((*cur).col as isize);
                                while s > line {
                                    let n = retired::prevptr(line, s);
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
export!(reovim_in_cinkeys,in_cinkeys,(keytyped:i32,when:i32,line_is_empty:bool) -> bool);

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
unsafe fn do_c_expr_indent() {
    unsafe {
        retired::fixthisline_(
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*retired::curbuf())
                .read(reovim_state::typed_refs::buf::INDENTEXPR)
                .cast_const()
                != 0,
        )
    }
}
export!(reovim_do_c_expr_indent,do_c_expr_indent,() -> ());

/// "cindent(lnum)" function
unsafe fn f_cindent(argvars: *mut c_void, rettv: *mut c_void, _fptr: *mut c_void) {
    unsafe {
        let cur = cursor();
        let pos = *cur;
        let lnum = retired::tv_lnum(argvars);
        let number = if lnum >= 1 && lnum <= line_count() {
            (*cur).line = lnum;
            let n = get_c_indent();
            *cur = pos;
            i64::from(n)
        } else {
            -1
        };
        *field::<i64>(rettv, retired::TV_NUMBER) = number;
    }
}
export!(reovim_f_cindent,f_cindent,(argvars:*mut c_void,rettv:*mut c_void,fptr:*mut c_void) -> ());

#[cfg(test)]
mod tests {
    use super::{
        cin_skipcomment_offset, is_c_comment_start, is_line_comment_start, is_pos_in_string_bytes,
        skip_string_offset,
    };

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
}
