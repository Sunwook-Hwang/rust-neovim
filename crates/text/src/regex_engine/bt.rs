//! Backtracking compiler paths share parser state and bytecode emission in Rust.
// The notice of the backtracking engine in Neovim's regexp.c, from which this file is translated:
//
// Backtracking regular expression implementation.
//
// NOTICE:
//
// This is NOT the original regular expression code as written by Henry
// Spencer.  This code has been modified specifically for use with the VIM
// editor, and should not be used separately from Vim.  If you want a good
// regular expression library, get the original code.  The copyright notice
// that follows is from the original.
//
// END NOTICE
//
//      Copyright (c) 1986 by University of Toronto.
//      Written by Henry Spencer.  Not derived from licensed software.
//
//      Permission is granted to anyone to use this software for any
//      purpose on any computer system, and to redistribute it freely,
//      subject to the following restrictions:
//
//      1. The author is not responsible for the consequences of use of
//              this software, no matter how awful, even if they arise
//              from defects in it.
//
//      2. The origin of this software must not be misrepresented, either
//              by explicit claim or by omission.
//
//      3. Altered versions must be plainly marked as such, and must not
//              be misrepresented as being the original software.
//
// Beware that some of this code is subtly aware of the way operator
// precedence is structured in regular expressions.  Serious changes in
// regular-expression syntax might require a total rethink.
//
// Changes have been made by Tony Andrews, Olaf 'Rhialto' Seibert, Robert
// Webb, Ciaran McCreesh and Bram Moolenaar.
// Named character class support added by Walter Briscoe (1998 Jul 01)

use super::*;
mod execution;
use execution::Need;
pub(super) use execution::bt_regexec_both;
const END: i32 = 0;
const BRANCH: i32 = 3;
const BACK: i32 = 4;
const NOTHING: i32 = 6;
const STAR: i32 = 7;
const PLUS: i32 = 8;
const MATCH: i32 = 9;
const NOMATCH: i32 = 10;
const BEHIND: i32 = 11;
const NOBEHIND: i32 = 12;
const SUBPAT: i32 = 13;
const BRACE_SIMPLE: i32 = 14;
const BRACE_LIMITS: i32 = 17;
const BHPOS: i32 = 19;
const MOPEN: i32 = 80;
const MCLOSE: i32 = 90;
const ZOPEN: i32 = 110;
const ZCLOSE: i32 = 120;
const BRACE_COMPLEX: i32 = 140;
const NOPEN: i32 = 150;
const NCLOSE: i32 = 151;
const HASWIDTH: i32 = 1;
const SIMPLE: i32 = 2;
const SPSTART: i32 = 4;
const HASNL: i32 = 8;
const HASLOOKBH: i32 = 16;
#[cold]
#[inline(never)]
fn error(kind: i32, magic: bool, c: i32) -> Option<usize> {
    super::report_pattern_error(kind, magic, c, true);
    None
}
#[cold]
#[inline(never)]
fn message(text: &core::ffi::CStr) -> Option<usize> {
    super::emsg_cstr(text);
    super::rc_did_emsg_set(true);
    None
}
/// Pure Safe Rust classifier for Vim's `\@=` / `\@!` / `\@>` / `\@<=` / `\@<!` lookaround ops.
pub const fn classify_lookaround_op(first: i32, second: Option<i32>) -> Option<i32> {
    match (first, second) {
        (61, None) => Some(MATCH),
        (33, None) => Some(NOMATCH),
        (62, None) => Some(SUBPAT),
        (60, Some(61)) => Some(BEHIND),
        (60, Some(33)) => Some(NOBEHIND),
        _ => None,
    }
}

// A pattern may nest `\%(` thousands deep before it gets E339: `reg`, `regbranch`, `regconcat`,
// `regpiece`, `regatom` and `percent_atom` call each other once per level. What does not nest is in
// functions that are never inlined into them, so that it takes no stack at every level.
fn regpiece(flagp: &mut i32) -> Option<usize> {
    let mut flags = 0;
    let ret = regatom(&mut flags)?;
    let op = peekchr();
    if re_multi_type(op) == 0 {
        *flagp = flags;
        return Some(ret);
    }
    repeated_piece(op, ret, flags, flagp)
}
/// The multi `op` after the atom at `ret`.
#[inline(never)]
fn repeated_piece(op: i32, ret: usize, flags: i32, flagp: &mut i32) -> Option<usize> {
    *flagp = SPSTART | (flags & (HASNL | HASLOOKBH));
    skipchr();
    match op + 256 {
        42 => {
            if flags & SIMPLE != 0 {
                reginsert(STAR, ret);
            } else {
                reginsert(BRANCH, ret);
                regoptail(Some(ret), regnode(BACK)?);
                regoptail(Some(ret), ret);
                regtail(ret, regnode(BRANCH)?);
                regtail(ret, regnode(NOTHING)?);
            }
        }
        43 => {
            if flags & SIMPLE != 0 {
                reginsert(PLUS, ret);
            } else {
                let next = regnode(BRANCH)?;
                regtail(ret, next);
                regtail(regnode(BACK)?, ret);
                regtail(next, regnode(BRANCH)?);
                regtail(ret, regnode(NOTHING)?);
            }
            *flagp = HASWIDTH | (flags & (HASNL | HASLOOKBH));
        }
        64 => {
            let mut nr = getdecchrs();
            let first = no_Magic(getchr());
            let second = if first == 60 {
                Some(no_Magic(getchr()))
            } else {
                None
            };
            let Some(look) = classify_lookaround_op(first, second) else {
                return error(0, super::reg_magic_get() == 4, 0);
            };
            if matches!(look, BEHIND | NOBEHIND) {
                regtail(ret, regnode(BHPOS)?);
                *flagp |= HASLOOKBH;
            }
            regtail(ret, regnode(END)?);
            if matches!(look, BEHIND | NOBEHIND) {
                if nr < 0 {
                    nr = 0;
                }
                reginsert_nr(look, i64::from(nr as u32), ret);
            } else {
                reginsert(look, ret);
            }
        }
        63 | 61 => {
            reginsert(BRANCH, ret);
            regtail(ret, regnode(BRANCH)?);
            let next = regnode(NOTHING)?;
            regtail(ret, next);
            regoptail(Some(ret), next);
        }
        123 => {
            let mut min = 0;
            let mut max = 0;
            if read_limits(&mut min, &mut max) == 0 {
                return None;
            }
            if flags & SIMPLE != 0 {
                reginsert(BRACE_SIMPLE, ret);
                reginsert_limits(BRACE_LIMITS, i64::from(min), i64::from(max), ret);
            } else {
                if super::num_complex_braces_get() >= 10 {
                    return error(1, super::reg_magic_get() == 4, 0);
                }
                reginsert(BRACE_COMPLEX + super::num_complex_braces_get(), ret);
                regoptail(Some(ret), regnode(BACK)?);
                regoptail(Some(ret), ret);
                reginsert_limits(BRACE_LIMITS, i64::from(min), i64::from(max), ret);
                super::num_complex_braces_inc();
            }
            if min > 0 && max > 0 {
                *flagp = HASWIDTH | (flags & (HASNL | HASLOOKBH));
            }
        }
        _ => {}
    }
    if re_multi_type(peekchr()) != 0 {
        if peekchr() == 42 - 256 {
            return error(2, super::reg_magic_get() >= 3, 0);
        }
        return error(3, super::reg_magic_get() == 4, no_Magic(peekchr()));
    }
    Some(ret)
}
fn regconcat(flagp: &mut i32) -> Option<usize> {
    let mut first: Option<usize> = None;
    let mut chain: Option<usize> = None;
    *flagp = 0;
    loop {
        match peekchr() {
            0 | -132 | -218 | -215 => break,
            -166 => {
                super::regflags_or(8);
                skipchr_keepstart();
            }
            -157 => {
                super::regflags_or(1);
                skipchr_keepstart();
            }
            -189 => {
                super::regflags_or(2);
                skipchr_keepstart();
            }
            -138 | -147 | -179 | -170 => {
                super::reg_magic_set(match super::PARSER_CURSOR.curchr() {
                    -138 => 4,
                    -147 => 3,
                    -179 => 2,
                    _ => 1,
                });
                skipchr_keepstart();
                super::PARSER_CURSOR.set_curchr(-1);
            }
            _ => {
                let mut flags = 0;
                let latest = regpiece(&mut flags)?;
                if super::reg_toolong_get() != 0 {
                    return None;
                }
                *flagp |= flags & (HASWIDTH | HASNL | HASLOOKBH);
                if let Some(prev) = chain {
                    regtail(prev, latest);
                } else {
                    *flagp |= flags & SPSTART;
                }
                chain = Some(latest);
                if first.is_none() {
                    first = Some(latest);
                }
            }
        }
    }
    first.or_else(|| regnode(NOTHING))
}
fn regbranch(flagp: &mut i32) -> Option<usize> {
    *flagp = HASNL;
    let ret = regnode(BRANCH)?;
    let mut chain: Option<usize> = None;
    loop {
        let mut flags = 0;
        let latest = regconcat(&mut flags)?;
        *flagp |= flags & (HASWIDTH | SPSTART | HASLOOKBH);
        *flagp &= !HASNL | (flags & HASNL);
        if let Some(prev) = chain {
            regtail(prev, latest);
        }
        if peekchr() != 38 - 256 {
            break;
        }
        skipchr();
        regtail(latest, regnode(END)?);
        if super::reg_toolong_get() != 0 {
            break;
        }
        reginsert(MATCH, latest);
        chain = Some(latest);
    }
    Some(ret)
}
fn reg(paren: i32, flagp: &mut i32) -> Option<usize> {
    *flagp = HASWIDTH;
    let mut number = 0;
    let ret = if paren == 2 {
        if super::regnzpar_get() >= 10 {
            return message(c"E50: Too many \\z(");
        }
        number = super::regnzpar_fetch_inc();
        regnode(ZOPEN + number)
    } else if paren == 1 {
        if super::regnpar_get() >= 10 {
            return error(4, super::reg_magic_get() == 4, 0);
        }
        number = super::regnpar_fetch_inc();
        regnode(MOPEN + number)
    } else if paren == 3 {
        regnode(NOPEN)
    } else {
        None
    };
    let mut flags = 0;
    let branch = regbranch(&mut flags)?;
    let ret = if let Some(r) = ret {
        regtail(r, branch);
        r
    } else {
        branch
    };
    if flags & HASWIDTH == 0 {
        *flagp &= !HASWIDTH;
    }
    *flagp |= flags & (SPSTART | HASNL | HASLOOKBH);
    while peekchr() == 124 - 256 {
        skipchr();
        let next_branch = regbranch(&mut flags)?;
        if super::reg_toolong_get() != 0 {
            return None;
        }
        regtail(ret, next_branch);
        if flags & HASWIDTH == 0 {
            *flagp &= !HASWIDTH;
        }
        *flagp |= flags & (SPSTART | HASNL | HASLOOKBH);
    }
    let end = regnode(match paren {
        2 => ZCLOSE + number,
        1 => MCLOSE + number,
        3 => NCLOSE,
        _ => END,
    })?;
    regtail(ret, end);
    let mut cur = Some(ret);
    while let Some(b) = cur {
        regoptail(Some(b), end);
        cur = super::bt_code_with(|code| super::bt_code_next(code, b));
    }
    if paren != 0 && getchr() != 41 - 256 {
        return match paren {
            2 => message(c"E52: Unmatched \\z("),
            3 => error(5, super::reg_magic_get() == 4, 0),
            _ => error(6, super::reg_magic_get() == 4, 0),
        };
    } else if paren == 0 && peekchr() != 0 {
        return if super::PARSER_CURSOR.curchr() == 41 - 256 {
            error(7, super::reg_magic_get() == 4, 0)
        } else {
            message(c"E488: Trailing characters")
        };
    }
    if paren == 1 {
        super::had_endbrace_set(number as usize);
    }
    Some(ret)
}
pub(super) fn bt_regcomp(expr: &core::ffi::CStr, flags: i32) -> Option<(u32, Asks, Code)> {
    regcomp_start_bytes(expr.to_bytes(), flags);
    regc(0o234);
    let mut compiled = 0;
    if reg(0, &mut compiled).is_none() || super::reg_toolong_get() != 0 {
        if super::reg_toolong_get() != 0 {
            super::emsg_cstr(c"E339: Pattern too long");
        }
        return None;
    }
    let (start, anchored, longest_off, longest_len) = super::bt_code_with(|code| {
        let mut start = 0i32;
        let mut anchored = false;
        let mut longest_off = None;
        let mut longest_len = 0usize;
        let mut scan = 1usize;
        if let Some(end_pos) = super::bt_code_next(code, scan)
            && i32::from(code[end_pos]) == END
        {
            scan += 3;
            if matches!(code[scan], 1 | 201) {
                anchored = true;
                if let Some(n) = super::bt_code_next(code, scan) {
                    scan = n;
                }
            }
            if code[scan] == 5 {
                start = utf8::decode_with_length_slice(&code[scan + 3..]).1;
            } else if matches!(code[scan], 15 | 16 | 6 | 80 | 150 | 90 | 151)
                && let Some(next) = super::bt_code_next(code, scan)
                && code[next] == 5
            {
                start = utf8::decode_with_length_slice(&code[next + 3..]).1;
            }
            if (compiled & SPSTART != 0 || matches!(code[scan], 15 | 16)) && compiled & HASNL == 0 {
                let mut cur = Some(scan);
                while let Some(s) = cur {
                    if code[s] == 5 {
                        let tail = &code[s + 3..];
                        let scanlen = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
                        if scanlen >= longest_len {
                            longest_off = Some(s + 3);
                            longest_len = scanlen;
                        }
                    }
                    cur = super::bt_code_next(code, s);
                }
            }
        }
        (start, anchored, longest_off, longest_len)
    });
    let mut prog_flags = super::regflags_get();
    if compiled & HASNL != 0 {
        prog_flags |= 4;
    }
    if compiled & HASLOOKBH != 0 {
        prog_flags |= 16;
    }
    let program = BtProgram {
        code: super::bt_code_with(|code| Box::from(code)),
        start,
        anchored,
        must: longest_off,
        must_length: longest_len as i32,
        zgroups: super::re_has_z_get() == 1,
    };
    Some((prog_flags, super::PATTERN_ASKS.get(), Code::Bt(program)))
}

/// Whether the end of the line can be taken for a line break here.
#[inline(always)]
fn takes_line_end(rex: &Rex<'_>) -> bool {
    rex.multi && rex.line_number <= rex.maxline && !rex.linebreak
}
/// The text that is stored in the program at `at`, up to its NUL.
#[inline]
fn literal(code: &[u8], at: usize) -> &[u8] {
    let text = &code[at..];
    &text[..text
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(text.len())]
}
// The repeats start with `count` matches, which are in the lines before this one, and end with
// `most` at the latest. They give the number of matches and leave the input behind them, or need
// the next line to go on.

fn repeat_any(
    rex: &mut Rex<'_>,
    line: &[u8],
    mut count: i32,
    most: i32,
    with_newline: bool,
) -> Result<i32, Need> {
    while count < most {
        let text = text_at(line, rex.col);
        let Some(&first) = text.first() else {
            if with_newline && takes_line_end(rex) {
                return Err(Need::Repeat(count + 1));
            }
            break;
        };
        if first < 128 && text.get(1).is_none_or(|&byte| byte < 128) {
            // A lazy repeat of one item looks at that many bytes only, so it stays linear on long
            // lines.
            let part = &text[..text.len().min((most - count) as usize)];
            let mut n = reovim_base::text_unicode::ascii_run_bytes(part);
            if n > 1 && text.get(n).is_some_and(|&byte| byte >= 128) {
                n -= 1;
            }
            rex.col += n as i32;
            count += n as i32;
        } else {
            rex.col += first_cluster(text) as i32;
            count += 1;
        }
    }
    Ok(count)
}

/// 128-bit ASCII membership bitset used by backtracking `repeat_set` fast paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AsciiBitset([u64; 2]);

impl AsciiBitset {
    /// Builds an [`AsciiBitset`] if every byte in `bytes` is strictly ASCII (`< 128`).
    pub fn from_ascii_bytes(bytes: &[u8]) -> Option<Self> {
        let mut bits = [0u64; 2];
        for &b in bytes {
            if b >= 128 {
                return None;
            }
            bits[(b / 64) as usize] |= 1u64 << (b % 64);
        }
        Some(Self(bits))
    }

    #[inline]
    pub const fn contains_codepoint(self, c: i32) -> bool {
        c >= 0 && c < 128 && (self.0[(c / 64) as usize] & (1u64 << (c % 64))) != 0
    }
}

/// Repeats a character of `set`, or one that is not in it unless `positive`.
fn repeat_set(
    rex: &mut Rex<'_>,
    line: &[u8],
    set: &[u8],
    mut count: i32,
    most: i32,
    with_newline: bool,
    positive: bool,
) -> Result<i32, Need> {
    let arabic = arabic_enabled();
    let mut bits = None;
    // A repeat that gets long is worth a table of the set.
    let mut want_bits = !rex.ic && most > 8;
    while count < most {
        if want_bits && count >= 8 {
            want_bits = false;
            bits = AsciiBitset::from_ascii_bytes(set);
        }
        let text = text_at(line, rex.col);
        let Some(&first) = text.first() else {
            if with_newline && takes_line_end(rex) {
                return Err(Need::Repeat(count + 1));
            }
            break;
        };
        if rex.linebreak && first == b'\n' && with_newline {
            rex.col += 1;
        } else {
            let len = first_cluster(text);
            let c = if len > 1 {
                utf8::decode_with_length_slice(text).1
            } else {
                i32::from(first)
            };
            let included = match bits {
                Some(bits) => bits.contains_codepoint(c),
                None => find_char_known_len_slice(set, rex.ic, c, arabic).is_some(),
            };
            if included != positive {
                break;
            }
            rex.col += len as i32;
        }
        count += 1;
    }
    Ok(count)
}

/// Repeats the node that `node` starts with.
fn regrepeat(
    rex: &mut Rex<'_>,
    line: &[u8],
    node: &[u8],
    mut count: i32,
    most: i32,
) -> Result<i32, Need> {
    let raw = i32::from(node[0]);
    let with_newline = (50..=78).contains(&raw);
    let op = if with_newline { raw - 30 } else { raw };
    match op {
        20 => return repeat_any(rex, line, count, most, with_newline),
        21 | 22 => {
            let set = literal(node, 3);
            return repeat_set(rex, line, set, count, most, with_newline, op == 21);
        }
        23..=48 => {
            let include_digit = op % 2 == 1;
            let mask = [0x100, 1, 2, 4, 8, 16, 32, 64, 128][((op - 31).max(0) / 2) as usize];
            let expected = if include_digit { mask } else { 0 };
            while count < most {
                let text = text_at(line, rex.col);
                let Some(&first) = text.first() else {
                    if with_newline && takes_line_end(rex) {
                        return Err(Need::Repeat(count + 1));
                    }
                    break;
                };
                let line_break = rex.linebreak && first == b'\n' && with_newline;
                let len = if op <= 30 {
                    let (len, c) = utf8::decode_with_length_slice(text);
                    let property = match op {
                        23 | 24 => super::is_ident(c),
                        25 | 26 => rex.is_keyword(c),
                        27 | 28 => super::reovim_regex_is_file(c),
                        _ => super::is_print(c),
                    };
                    if property && (include_digit || !first.is_ascii_digit()) {
                        cluster_len(text, (len, c))
                    } else if line_break {
                        1
                    } else {
                        break;
                    }
                } else {
                    let len = first_cluster(text);
                    let matches = if len > 1 {
                        expected == 0
                    } else {
                        i32::from(super::class_tab_at(first)) & mask == expected || line_break
                    };
                    if !matches {
                        break;
                    }
                    len
                };
                rex.col += len as i32;
                count += 1;
            }
        }
        5 => {
            let c = i32::from(node[3]);
            let (upper, lower) = if rex.ic {
                (super::case_upper(c), super::case_lower(c))
            } else {
                (c, c)
            };
            let text = text_at(line, rex.col).iter().take((most - count) as usize);
            let n = text
                .take_while(|&&byte| i32::from(byte) == upper || i32::from(byte) == lower)
                .count() as i32;
            rex.col += n;
            count += n;
        }
        200 => {
            let wanted = literal(node, 3);
            let len = first_cluster(wanted);
            if len > 1 {
                let folded = super::fold(utf8::decode_with_length_slice(wanted).1);
                while count < most {
                    let text = text_at(line, rex.col);
                    if first_cluster(text) < len {
                        break;
                    }
                    if !text.starts_with(&wanted[..len])
                        && (!rex.ic
                            || super::fold(utf8::decode_with_length_slice(text).1) != folded)
                    {
                        break;
                    }
                    rex.col += len as i32;
                    count += 1;
                }
            }
        }
        18 => {
            while count < most {
                let text = text_at(line, rex.col);
                if text.is_empty() && takes_line_end(rex) {
                    return Err(Need::Repeat(count + 1));
                }
                if !rex.linebreak || text.first() != Some(&b'\n') {
                    break;
                }
                rex.col += first_cluster(text) as i32;
                count += 1;
            }
        }
        _ => return Err(Need::Damaged(c"E44: Corrupted regexp program")),
    }
    Ok(count)
}

#[cold]
#[inline(never)]
fn atom_error(text: &core::ffi::CStr, magic: bool) -> Option<usize> {
    crate::spell_affix::semsg_fmt(
        text.to_bytes(),
        &[crate::spell_affix::FormatArg::Bytes(if magic {
            b""
        } else {
            b"\\"
        })],
    );
    super::rc_did_emsg_set(true);
    None
}
fn one_error() -> Option<usize> {
    atom_error(c"E369: Invalid item in %s%%[]", super::reg_magic_get() == 4)
}
fn literal_atom(flags: &mut i32, mut c: i32, force_multibyte: bool) -> Option<usize> {
    if force_multibyte || use_multibytecode(c) {
        let ret = regnode(200)?;
        regmbc(c);
        *flags |= HASWIDTH | SIMPLE;
        return Some(ret);
    }
    let ret = regnode(5)?;
    let mut len = 0;
    while c != 0
        && (len == 0 || (re_multi_type(peekchr()) == 0 && super::one_exactly_get() == 0 && c >= 0))
    {
        c = no_Magic(c);
        regmbc(c);
        let mut state = 0;
        while let Some(ch) = super::regparse_next_composing(&mut state) {
            regmbc(ch);
            skipchr();
        }
        c = getchr();
        len += 1;
    }
    ungetchr();
    regc(0);
    *flags |= HASWIDTH;
    if len == 1 {
        *flags |= SIMPLE;
    }
    Some(ret)
}
fn collection_atom(flags: &mut i32, c: i32, extra: i32) -> Option<usize> {
    let arabic = arabic_enabled();
    let cpo_lit = super::reg_cpo_lit_get() != 0;
    let close_byte = regparse_with_tail(|tail| {
        tail.get(skip_anyof_slice(tail, cpo_lit, arabic))
            .copied()
            .unwrap_or(0)
    });
    if close_byte != 93 {
        if super::reg_strict_get() != 0 {
            return atom_error(c"E769: Missing ] after %s[", super::reg_magic_get() > 2);
        }
        return literal_atom(flags, c, false);
    }
    let mut start = -1;
    let ret = if regparse_peek() == 94 {
        regparse_advance(1);
        regnode(22 + extra)?
    } else {
        regnode(21 + extra)?
    };
    if matches!(regparse_peek(), 93 | 45) {
        start = i32::from(regparse_peek());
        regc(start);
        regparse_advance(1);
    }
    while regparse_peek() != 0 && regparse_peek() != 93 {
        let b0 = regparse_peek();
        let b1 = regparse_byte_at(1);
        match b0 {
            45 => {
                regparse_advance(1);
                let cur = regparse_peek();
                if matches!(cur, 93 | 0) || start == -1 || (cur == 92 && regparse_byte_at(1) == 110)
                {
                    regc(45);
                    start = 45;
                } else {
                    let mut end = if cur == 91 {
                        regparse_coll_element()
                    } else {
                        0
                    };
                    if end == 0 {
                        let (len, ch) = regparse_with_tail(|tail| {
                            (
                                utf8::byte_length_slice(tail).min(tail.len()),
                                utf8::decode_with_length_slice(tail).1,
                            )
                        });
                        end = ch;
                        regparse_advance(len);
                    }
                    if end == 92 && super::reg_cpo_lit_get() == 0 {
                        end = coll_get_char();
                    }
                    if start > end {
                        return message(c"E944: Reverse range in character class");
                    }
                    let multibyte = char_bytes(start) > 1 || char_bytes(end) > 1;
                    if multibyte && end > start + 256 {
                        return message(c"E945: Range too large in character class");
                    }
                    start += 1;
                    while start <= end {
                        if multibyte {
                            regmbc(start);
                        } else {
                            regc(start);
                        }
                        start += 1;
                    }
                    start = -1;
                }
            }
            92 if b"]^-n\\".contains(&b1) || (!cpo_lit && b"nrtebdoxuU".contains(&b1)) => {
                regparse_advance(1);
                match regparse_peek() {
                    110 => {
                        if super::bt_code_byte(ret) == 21 {
                            super::bt_code_set_byte(ret, 51);
                            *flags |= HASNL;
                        }
                        regparse_advance(1);
                        start = -1;
                    }
                    100 | 111 | 120 | 117 | 85 => {
                        start = coll_get_char();
                        if start == i32::MAX {
                            return message(
                                c"E1541: Value too large, max Unicode codepoint is U+10FFFF",
                            );
                        }
                        if start == 0 {
                            regc(10);
                        } else {
                            regmbc(start);
                        }
                    }
                    cur => {
                        start = backslash_trans(i32::from(cur));
                        regparse_advance(1);
                        regc(start);
                    }
                }
            }
            91 => {
                let class = regparse_char_class();
                start = -1;
                match class {
                    99 => {
                        let equivalent = regparse_equi_class();
                        if equivalent != 0 {
                            reg_equi_class(equivalent);
                        } else {
                            let element = regparse_coll_element();
                            if element != 0 {
                                regmbc(element);
                            } else {
                                start = i32::from(regparse_peek());
                                regparse_advance(1);
                                regc(start);
                            }
                        }
                    }
                    2 => {
                        regc(32);
                        regc(9);
                    }
                    9 => {
                        for ch in 9..=13 {
                            regc(ch);
                        }
                        regc(32);
                    }
                    12..=15 => {
                        regc([9, 13, 8, 27][(class - 12) as usize]);
                    }
                    _ => {
                        let last = if matches!(class, 0 | 1 | 3 | 4 | 5 | 8) {
                            127
                        } else {
                            255
                        };
                        // These members come from 'casemap', 'isprint', 'isident', 'iskeyword'
                        // and 'isfname' as they are now.
                        if matches!(class, 6 | 7 | 10 | 16 | 17 | 18) {
                            super::set_regex_program_embeds_state(true);
                        }
                        for cu in 1..=last {
                            let byte = cu as u8;
                            let matches = match class {
                                0 => byte.is_ascii_alphanumeric(),
                                1 => byte.is_ascii_alphabetic(),
                                3 => byte.is_ascii_control(),
                                4 => byte.is_ascii_digit(),
                                5 => byte.is_ascii_graphic(),
                                6 => super::is_lower(cu) && cu != 170 && cu != 186,
                                7 => super::is_print(cu),
                                8 => byte.is_ascii_punctuation(),
                                10 => super::is_upper(cu),
                                11 => byte.is_ascii_hexdigit(),
                                16 => super::is_ident(cu),
                                17 => super::is_word(cu),
                                18 => super::reovim_regex_is_file(cu),
                                _ => false,
                            };
                            if matches {
                                regmbc(cu);
                            }
                        }
                    }
                }
            }
            _ => {
                let (ch, len) = regparse_with_tail(|tail| {
                    (
                        utf8::decode_with_length_slice(tail).1,
                        reovim_base::grapheme::cluster_len(tail, arabic),
                    )
                });
                start = ch;
                if char_bytes(start) != len {
                    start = -1;
                }
                regparse_with_tail(|tail| {
                    for &b in &tail[..len] {
                        regc(i32::from(b));
                    }
                });
                regparse_advance(len);
            }
        }
    }
    regc(0);
    super::PARSER_CURSOR.set_prevchr_len(1);
    if regparse_peek() != 93 {
        return message(c"E76: Too many [");
    }
    skipchr();
    *flags |= HASWIDTH | SIMPLE;
    Some(ret)
}
/// The group of kind `paren` as an atom.
fn group_atom(paren: i32, flagp: &mut i32) -> Option<usize> {
    if super::one_exactly_get() != 0 {
        return one_error();
    }
    let mut flags = 0;
    let ret = reg(paren, &mut flags)?;
    *flagp |= flags & (HASWIDTH | SPSTART | HASNL | HASLOOKBH);
    Some(ret)
}
fn regatom(flagp: &mut i32) -> Option<usize> {
    *flagp = 0;
    let saved_start = super::PARSER_CURSOR.prev_at_start();
    match getchr() {
        -216 => group_atom(1, flagp),
        -219 => percent_atom(flagp, saved_start),
        c => plain_atom(flagp, c),
    }
}
/// An atom that starts with `c` and is neither `\(` nor `\%`.
#[inline(never)]
fn plain_atom(flagp: &mut i32, mut c: i32) -> Option<usize> {
    let mut extra = 0;
    let underscore = c == 95 - 256;
    if underscore {
        c = no_Magic(getchr());
        if c == 94 {
            return regnode(1);
        }
        if c == 36 {
            super::had_eol_set(1);
            return regnode(2);
        }
        extra = 30;
        *flagp |= HASNL;
        if c == 91 {
            return collection_atom(flagp, c, extra);
        }
    }
    let classchars = b".iIkKfFpPsSdDxXoOwWhHaAlLuU";
    if underscore || (c < 0 && classchars.contains(&(no_Magic(c) as u8))) {
        let code = no_Magic(c);
        let Some(index) = classchars.iter().position(|&v| i32::from(v) == code) else {
            return message(c"E63: Invalid use of \\_");
        };
        if c == 46 - 256 && super::iscomposing(peekchr()) {
            let chr = getchr();
            return literal_atom(flagp, chr, true);
        }
        let op = [
            20, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43,
            44, 45, 46, 47, 48,
        ][index];
        *flagp |= HASWIDTH | SIMPLE;
        return regnode(op + extra);
    }
    match c {
        -162 => regnode(1),
        -220 => {
            super::had_eol_set(1);
            regnode(2)
        }
        -196 => regnode(15),
        -194 => regnode(16),
        -146 => {
            if super::reg_string_get() != 0 {
                let ret = regnode(5)?;
                regc(10);
                regc(0);
                *flagp |= HASWIDTH | SIMPLE;
                Some(ret)
            } else {
                *flagp |= HASWIDTH | HASNL;
                regnode(18)
            }
        }
        0 | -132 | -218 | -215 => {
            if super::one_exactly_get() != 0 {
                return one_error();
            }
            super::siemsg_str("E473: Internal error in regexp");
            super::rc_did_emsg_set(true);
            None
        }
        -195 | -193 | -213 | -192 | -133 | -214 => {
            let c = no_Magic(c);
            error(
                12,
                if c == 42 {
                    super::reg_magic_get() >= 3
                } else {
                    super::reg_magic_get() == 4
                },
                c,
            )
        }
        -130 => {
            super::set_regex_program_embeds_state(true);
            let mut len = 0usize;
            let Some(ret) = super::with_previous_sub(|prev| {
                let bytes = prev?;
                let node = regnode(5)?;
                for &b in bytes {
                    regc(i32::from(b));
                }
                regc(0);
                len = bytes.len();
                Some(node)
            }) else {
                return message(c"E33: No previous substitute regular expression");
            };
            if len > 0 {
                *flagp |= HASWIDTH;
                if len == 1 {
                    *flagp |= SIMPLE;
                }
            }
            Some(ret)
        }
        -207..=-199 => {
            let number = c - (48 - 256);
            if seen_endbrace(number) == 0 {
                return None;
            }
            regnode(100 + number)
        }
        -134 => {
            c = no_Magic(getchr());
            match c {
                40 => {
                    if super::extmatch_flags_get() & 1 == 0 {
                        return message(c"E66: \\z( not allowed here");
                    }
                    let ret = group_atom(2, flagp)?;
                    super::re_has_z_set(1);
                    Some(ret)
                }
                49..=57 => {
                    if super::extmatch_flags_get() & 2 == 0 {
                        return message(c"E67: \\z1 - \\z9 not allowed here");
                    }
                    super::re_has_z_set(2);
                    regnode(130 + c - 48)
                }
                115 | 101 => {
                    let ret = regnode(if c == 115 { MOPEN } else { MCLOSE })?;
                    let name = if c == 115 { c"\\zs" } else { c"\\ze" };
                    if !re_mult_next(name) {
                        return None;
                    }
                    Some(ret)
                }
                _ => message(c"E68: Invalid character after \\z"),
            }
        }
        -165 => collection_atom(flagp, c, extra),
        _ => literal_atom(flagp, c, false),
    }
}
fn percent_atom(flagp: &mut i32, saved_start: i32) -> Option<usize> {
    match no_Magic(getchr()) {
        40 => group_atom(3, flagp),
        c => plain_percent_atom(flagp, c, saved_start),
    }
}
/// The atom `\%` and `c` when it is not `\%(`.
#[inline(never)]
fn plain_percent_atom(flagp: &mut i32, mut c: i32, saved_start: i32) -> Option<usize> {
    match c {
        94 => regnode(201),
        36 => regnode(202),
        35 => {
            if let Some(digit) = super::regparse_engine_directive_digit() {
                super::semsg_str(&format!(
                    "E1281: Atom '\\%#={}' must be at the start of the pattern",
                    digit as char
                ));
                return None;
            }
            regnode(203)
        }
        86 => regnode(208),
        67 => regnode(209),
        91 => {
            if super::one_exactly_get() != 0 {
                return one_error();
            }
            let mut ret: Option<usize> = None;
            let mut last = 0usize;
            loop {
                c = getchr();
                if c == 93 {
                    break;
                }
                if c == 0 {
                    return atom_error(c"E69: Missing ] after %s%%[", super::reg_magic_get() == 4);
                }
                let branch = regnode(BRANCH)?;
                if ret.is_none() {
                    ret = Some(branch);
                } else {
                    regtail(last, branch);
                    if super::reg_toolong_get() != 0 {
                        return None;
                    }
                }
                ungetchr();
                last = super::with_one_exactly(|| regatom(flagp))?;
            }
            let Some(ret) = ret else {
                return atom_error(c"E70: Empty %s%%[]", super::reg_magic_get() == 4);
            };
            let final_branch = regnode(BRANCH)?;
            let nothing = regnode(NOTHING)?;
            regtail(last, nothing);
            regtail(final_branch, nothing);
            let mut branch = ret;
            while branch != last {
                let is_branch = super::bt_code_with(|code| i32::from(code[branch]) == BRANCH);
                if is_branch {
                    regtail(branch, final_branch);
                    if super::reg_toolong_get() != 0 {
                        return None;
                    }
                    branch += 3;
                } else {
                    let Some(next) = super::bt_code_with(|code| super::bt_code_next(code, branch))
                    else {
                        break;
                    };
                    branch = next;
                }
            }
            *flagp &= !(HASWIDTH | SIMPLE);
            Some(ret)
        }
        100 | 111 | 120 | 117 | 85 => {
            let value = match c {
                100 => getdecchrs(),
                111 => getoctchrs(),
                120 => gethexchrs(2),
                117 => gethexchrs(4),
                _ => gethexchrs(8),
            };
            if value < 0 || value > i64::from(i32::MAX) {
                return atom_error(
                    c"E678: Invalid character after %s%%[dxouU]",
                    super::reg_magic_get() == 4,
                );
            }
            let value = value as i32;
            let ret = regnode(if use_multibytecode(value) { 200 } else { 5 })?;
            if value == 0 {
                regc(10);
            } else {
                regmbc(value);
            }
            regc(0);
            *flagp |= HASWIDTH;
            Some(ret)
        }
        _ => {
            if (48..=57).contains(&c) || matches!(c, 60 | 62 | 39 | 46) {
                let cmp = c;
                if matches!(cmp, 60 | 62) {
                    c = getchr();
                }
                let current = no_Magic(c) == 46;
                if current {
                    c = getchr();
                }
                let mut number = 0u32;
                let mut digit = false;
                while (48..=57).contains(&c) {
                    digit = true;
                    number = number.wrapping_mul(10).wrapping_add((c - 48) as u32);
                    c = getchr();
                }
                if no_Magic(c) == 39 && number == 0 {
                    c = getchr();
                    let ret = regnode(207)?;
                    regc(c);
                    regc(cmp);
                    return Some(ret);
                }
                if matches!(c, 108 | 99 | 118) && (current || digit) {
                    if current && number != 0 {
                        return error(11, false, no_Magic(c));
                    }
                    let (cursor, end_vcol) = if current {
                        super::cursor_and_end_vcol_for_program(c == 118)
                    } else {
                        (
                            Position {
                                line: 0,
                                col: 0,
                                extra: 0,
                            },
                            0,
                        )
                    };
                    let opcode = match c {
                        108 => {
                            if current {
                                number = cursor.line as u32;
                            }
                            if saved_start != 0 {
                                super::PARSER_CURSOR.set_at_start(1);
                            }
                            204
                        }
                        99 => {
                            if current {
                                number = (cursor.col as u32).wrapping_add(1);
                            }
                            205
                        }
                        _ => {
                            if current {
                                number = (end_vcol as u32).wrapping_add(1);
                            }
                            206
                        }
                    };
                    let ret = regnode(opcode)?;
                    super::reg_emit_u32(number);
                    regc(cmp);
                    return Some(ret);
                }
            }
            atom_error(
                c"E71: Invalid character after %s%%",
                super::reg_magic_get() == 4,
            )
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn ascii_bitset_builds_and_queries_membership() {
        let set = AsciiBitset::from_ascii_bytes(b"09aZ_").unwrap();
        assert!(set.contains_codepoint(i32::from(b'0')));
        assert!(set.contains_codepoint(i32::from(b'9')));
        assert!(set.contains_codepoint(i32::from(b'a')));
        assert!(set.contains_codepoint(i32::from(b'Z')));
        assert!(set.contains_codepoint(i32::from(b'_')));
        assert!(!set.contains_codepoint(i32::from(b'b')));
        assert!(!set.contains_codepoint(-1));
        assert!(!set.contains_codepoint(128));
        assert_eq!(AsciiBitset::from_ascii_bytes(b"a\xc3\xa9"), None);

        assert_eq!(classify_lookaround_op(i32::from(b'='), None), Some(MATCH));
        assert_eq!(classify_lookaround_op(i32::from(b'!'), None), Some(NOMATCH));
        assert_eq!(classify_lookaround_op(i32::from(b'>'), None), Some(SUBPAT));
        assert_eq!(
            classify_lookaround_op(i32::from(b'<'), Some(i32::from(b'='))),
            Some(BEHIND)
        );
        assert_eq!(
            classify_lookaround_op(i32::from(b'<'), Some(i32::from(b'!'))),
            Some(NOBEHIND)
        );
        assert_eq!(
            classify_lookaround_op(i32::from(b'<'), Some(i32::from(b'>'))),
            None
        );
        assert_eq!(classify_lookaround_op(i32::from(b'x'), None), None);
    }
}
