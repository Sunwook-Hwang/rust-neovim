//! Backtracking compiler paths share parser state and bytecode emission in Rust.
use super::*;
mod execution;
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
fn error(kind: i32, magic: bool, c: i32) -> *mut u8 {
    // SAFETY: `msg` is valid UTF-8 for `msg.len()` bytes and `rc_did_emsg()` is the editor-thread flag.
    unsafe {
        if let Some((is_internal, msg)) = super::format_regex_bt_error(kind, magic, c) {
            if is_internal {
                crate::upcalls::reovim_upcall_l0_siemsg_bytes(msg.as_ptr(), msg.len());
            } else {
                crate::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len());
            }
        }
        *super::rc_did_emsg() = true;
    }
    ptr::null_mut()
}
fn message(text: &core::ffi::CStr) -> *mut u8 {
    // SAFETY: `text` is a NUL-terminated CStr and `rc_did_emsg()` is the editor-thread flag.
    unsafe {
        super::message(text.as_ptr().cast());
        *super::rc_did_emsg() = true;
    }
    ptr::null_mut()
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

fn regpiece(flagp: &mut i32) -> *mut u8 {
    // SAFETY: Compiled bytecode pointers from `regatom`/`regnode` belong to the active buffer.
    unsafe {
        let mut flags = 0;
        let ret = regatom(&mut flags);
        if ret.is_null() {
            return ptr::null_mut();
        }
        let op = peekchr();
        if re_multi_type(op) == 0 {
            *flagp = flags;
            return ret;
        }
        *flagp = SPSTART | (flags & (HASNL | HASLOOKBH));
        skipchr();
        match op + 256 {
            42 => {
                if flags & SIMPLE != 0 {
                    reginsert(STAR, ret);
                } else {
                    reginsert(BRANCH, ret);
                    regoptail(ret, regnode(BACK));
                    regoptail(ret, ret);
                    regtail(ret, regnode(BRANCH));
                    regtail(ret, regnode(NOTHING));
                }
            }
            43 => {
                if flags & SIMPLE != 0 {
                    reginsert(PLUS, ret);
                } else {
                    let next = regnode(BRANCH);
                    regtail(ret, next);
                    regtail(regnode(BACK), ret);
                    regtail(next, regnode(BRANCH));
                    regtail(ret, regnode(NOTHING));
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
                    regtail(ret, regnode(BHPOS));
                    *flagp |= HASLOOKBH;
                }
                regtail(ret, regnode(END));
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
                regtail(ret, regnode(BRANCH));
                let next = regnode(NOTHING);
                regtail(ret, next);
                regoptail(ret, next);
            }
            123 => {
                let mut min = 0;
                let mut max = 0;
                if read_limits(&mut min, &mut max) == 0 {
                    return ptr::null_mut();
                }
                if flags & SIMPLE != 0 {
                    reginsert(BRACE_SIMPLE, ret);
                    reginsert_limits(BRACE_LIMITS, i64::from(min), i64::from(max), ret);
                } else {
                    if super::num_complex_braces_get() >= 10 {
                        return error(1, super::reg_magic_get() == 4, 0);
                    }
                    reginsert(BRACE_COMPLEX + super::num_complex_braces_get(), ret);
                    regoptail(ret, regnode(BACK));
                    regoptail(ret, ret);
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
        ret
    }
}
fn regconcat(flagp: &mut i32) -> *mut u8 {
    // SAFETY: Compiled bytecode pointers from `regpiece`/`regnode` belong to the active buffer.
    unsafe {
        let mut first: *mut u8 = ptr::null_mut();
        let mut chain: *mut u8 = ptr::null_mut();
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
                    let latest = regpiece(&mut flags);
                    if latest.is_null() || super::reg_toolong_get() != 0 {
                        return ptr::null_mut();
                    }
                    *flagp |= flags & (HASWIDTH | HASNL | HASLOOKBH);
                    if chain.is_null() {
                        *flagp |= flags & SPSTART;
                    } else {
                        regtail(chain, latest);
                    }
                    chain = latest;
                    if first.is_null() {
                        first = latest;
                    }
                }
            }
        }
        if first.is_null() {
            first = regnode(NOTHING);
        }
        first
    }
}
fn regbranch(flagp: &mut i32) -> *mut u8 {
    // SAFETY: Compiled bytecode pointers from `regconcat`/`regnode` belong to the active buffer.
    unsafe {
        *flagp = HASNL;
        let ret = regnode(BRANCH);
        let mut chain: *mut u8 = ptr::null_mut();
        loop {
            let mut flags = 0;
            let latest = regconcat(&mut flags);
            if latest.is_null() {
                return ptr::null_mut();
            }
            *flagp |= flags & (HASWIDTH | SPSTART | HASLOOKBH);
            *flagp &= !HASNL | (flags & HASNL);
            if !chain.is_null() {
                regtail(chain, latest);
            }
            if peekchr() != 38 - 256 {
                break;
            }
            skipchr();
            regtail(latest, regnode(END));
            if super::reg_toolong_get() != 0 {
                break;
            }
            reginsert(MATCH, latest);
            chain = latest;
        }
        ret
    }
}
fn reg(paren: i32, flagp: &mut i32) -> *mut u8 {
    // SAFETY: Compiled bytecode pointers from `regbranch`/`regnode` belong to the active buffer.
    unsafe {
        *flagp = HASWIDTH;
        let mut number = 0;
        let mut ret;
        if paren == 2 {
            if super::regnzpar_get() >= 10 {
                return message(c"E50: Too many \\z(");
            }
            number = super::regnzpar_fetch_inc();
            ret = regnode(ZOPEN + number);
        } else if paren == 1 {
            if super::regnpar_get() >= 10 {
                return error(4, super::reg_magic_get() == 4, 0);
            }
            number = super::regnpar_fetch_inc();
            ret = regnode(MOPEN + number);
        } else if paren == 3 {
            ret = regnode(NOPEN);
        } else {
            ret = ptr::null_mut();
        }
        let mut flags = 0;
        let mut branch = regbranch(&mut flags);
        if branch.is_null() {
            return ptr::null_mut();
        }
        if !ret.is_null() {
            regtail(ret, branch);
        } else {
            ret = branch;
        }
        if flags & HASWIDTH == 0 {
            *flagp &= !HASWIDTH;
        }
        *flagp |= flags & (SPSTART | HASNL | HASLOOKBH);
        while peekchr() == 124 - 256 {
            skipchr();
            branch = regbranch(&mut flags);
            if branch.is_null() || super::reg_toolong_get() != 0 {
                return ptr::null_mut();
            }
            regtail(ret, branch);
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
        });
        regtail(ret, end);
        branch = ret;
        while !branch.is_null() {
            regoptail(branch, end);
            branch = regnext(branch);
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
        ret
    }
}
#[repr(C)]
pub(super) struct BtProg {
    engine: *mut c_void,
    flags: u32,
    engine_number: u32,
    re_flags: u32,
    in_use: bool,
    start: i32,
    anchored: u8,
    must: *mut u8,
    length: i32,
    zgroups: u8,
    program: [u8; 0],
}
pub(super) fn bt_regcomp(expr: *mut u8, flags: i32) -> *mut Prog {
    // SAFETY: Caller passes a valid NUL-terminated pattern `expr` on the main editor thread.
    unsafe {
        if expr.is_null() {
            return error(8, false, 0).cast();
        }
        // CLASS_TAB is initialized at compile time via `const fn build_class_tab()`.
        regcomp_start(expr, flags);
        super::regcode_set(ptr::without_provenance_mut(usize::MAX));
        regc(0o234);
        let mut compiled = 0;
        if reg(0, &mut compiled).is_null() {
            return ptr::null_mut();
        }
        let prog = super::alloc(super::bt_program_offset() + super::regsize_get() as usize)
            .cast::<BtProg>();
        (*prog).in_use = false;
        regcomp_start(expr, flags);
        super::regcode_set(prog.cast::<u8>().add(super::bt_program_offset()));
        regc(0o234);
        if reg(0, &mut compiled).is_null() || super::reg_toolong_get() != 0 {
            super::free(prog.cast());
            if super::reg_toolong_get() != 0 {
                super::message(c"E339: Pattern too long".as_ptr().cast());
            }
            return ptr::null_mut();
        }
        (*prog).start = 0;
        (*prog).anchored = 0;
        (*prog).must = ptr::null_mut();
        (*prog).length = 0;
        (*prog).flags = super::regflags_get();
        if compiled & HASNL != 0 {
            (*prog).flags |= 4;
        }
        if compiled & HASLOOKBH != 0 {
            (*prog).flags |= 16;
        }
        (*prog).zgroups = super::re_has_z_get() as u8;
        let mut scan = prog.cast::<u8>().add(super::bt_program_offset() + 1);
        if *regnext(scan) == END as u8 {
            scan = scan.add(3);
            if matches!(*scan, 1 | 201) {
                (*prog).anchored += 1;
                scan = regnext(scan);
            }
            if *scan == 5 {
                (*prog).start = utf8::reovim_utf_ptr2char(scan.add(3));
            } else if matches!(*scan, 15 | 16 | 6 | 80 | 150 | 90 | 151) {
                let next = regnext(scan);
                if *next == 5 {
                    (*prog).start = utf8::reovim_utf_ptr2char(next.add(3));
                }
            }
            if (compiled & SPSTART != 0 || matches!(*scan, 15 | 16)) && compiled & HASNL == 0 {
                let mut longest = ptr::null_mut();
                let mut len = 0;
                while !scan.is_null() {
                    if *scan == 5 {
                        let scanlen = garray::string_len(scan.add(3));
                        if scanlen >= len {
                            longest = scan.add(3);
                            len = scanlen;
                        }
                    }
                    scan = regnext(scan);
                }
                (*prog).must = longest;
                (*prog).length = len as i32;
            }
        }
        (*prog).engine = super::bt_engine().cast_mut();
        prog.cast()
    }
}

fn regtry(prog: *mut BtProg, col: i32, tm: *mut u64, timed_out: *mut i32) -> i32 {
    // SAFETY: `prog` is a live `BtProg` and `rex()` holds active match state for `col`.
    unsafe {
        let r = super::rex();
        (*r).input = (*r).line.offset(col as isize);
        (*r).clear = 1;
        (*r).clear_z = i32::from((*prog).zgroups == 1);
        if !execution::regmatch(
            prog.cast::<u8>().add(super::bt_program_offset() + 1),
            tm,
            timed_out,
        ) {
            return 0;
        }
        cleanup_subexpr();
        if (*r).single.is_null() {
            if (*(*r).startpos).line < 0 {
                *(*r).startpos = Pos { line: 0, col };
            }
            if (*(*r).endpos).line < 0 {
                *(*r).endpos = Pos {
                    line: (*r).line_number,
                    col: (*r).input.offset_from((*r).line) as i32,
                };
            } else {
                (*r).line_number = (*(*r).endpos).line;
            }
        } else {
            if (*(*r).startp).is_null() {
                *(*r).startp = (*r).line.offset(col as isize);
            }
            if (*(*r).endp).is_null() {
                *(*r).endp = (*r).input;
            }
        }
        unref_extmatch(*super::ext_out());
        *super::ext_out() = ptr::null_mut();
        if (*prog).zgroups == 1 {
            cleanup_zsubexpr();
            *super::ext_out() = make_extmatch();
            for i in 0..10 {
                let (start, len) = if (*r).single.is_null() {
                    let a = super::zsub_get_pos(false, i);
                    let b = super::zsub_get_pos(true, i);
                    if a.line < 0 || b.line != a.line || b.col < a.col {
                        continue;
                    }
                    (
                        line(a.line).offset(a.col as isize),
                        (b.col - a.col) as usize,
                    )
                } else {
                    let a = super::zsub_get_ptr(false, i);
                    let b = super::zsub_get_ptr(true, i);
                    if a.is_null() || b.is_null() {
                        continue;
                    }
                    (a, b.offset_from(a) as usize)
                };
                let out = super::alloc(len + 1).cast::<u8>();
                ptr::copy_nonoverlapping(start, out, len);
                *out.add(len) = 0;
                (**super::ext_out()).matches[i] = out;
            }
        }
        1 + (*r).line_number
    }
}

// C breakcheck services may update the interrupt flag through the host pointer.
#[allow(clippy::while_immutable_condition)]
pub(super) fn bt_regexec_both(
    mut text: *mut u8,
    mut col: i32,
    tm: *mut u64,
    timed_out: *mut i32,
) -> i32 {
    // SAFETY: `rex()` holds active single/multi match state and `text`/`tm`/`timed_out` follow the BT exec contract.
    unsafe {
        let r = super::rex();
        let prog = if (*r).single.is_null() {
            text = line(0);
            (*r).startpos = ptr::addr_of_mut!((*(*r).multi).start).cast();
            (*r).endpos = ptr::addr_of_mut!((*(*r).multi).end).cast();
            (*(*r).multi).prog.cast::<BtProg>()
        } else {
            (*r).startp = ptr::addr_of_mut!((*(*r).single).start).cast();
            (*r).endp = ptr::addr_of_mut!((*(*r).single).end).cast();
            (*(*r).single).prog.cast::<BtProg>()
        };
        let mut result = 0;
        'execute: {
            if prog.is_null() || text.is_null() {
                const MSG: &[u8] = b"E38: Null argument";
                crate::upcalls::reovim_upcall_l0_siemsg_bytes(MSG.as_ptr(), MSG.len());
                break 'execute;
            }
            if prog_magic_wrong() != 0 || ((*r).maxcol > 0 && col >= (*r).maxcol) {
                break 'execute;
            }
            if (*prog).flags & 1 != 0 {
                (*r).ic = true;
            } else if (*prog).flags & 2 != 0 {
                (*r).ic = false;
            }
            if (*prog).flags & 8 != 0 {
                (*r).icombine = true;
            }
            if !(*prog).must.is_null() {
                let c = utf8::reovim_utf_ptr2char((*prog).must);
                let mut s = text.offset(col as isize);
                loop {
                    s = if (*r).ic {
                        cstrchr(s, c)
                    } else {
                        find_char(core::ffi::CStr::from_ptr(s.cast()), c)
                            .map_or(ptr::null_mut(), |idx| s.add(idx))
                    };
                    if s.is_null() {
                        break 'execute;
                    }
                    if cstrncmp(s, (*prog).must, ptr::addr_of_mut!((*prog).length)) == 0 {
                        break;
                    }
                    s = s.add(cluster(s));
                }
            }
            (*r).line = text;
            (*r).line_number = 0;
            super::reg_toolong_set(0);
            if (*prog).anchored != 0 {
                let c = utf8::reovim_utf_ptr2char(text.offset(col as isize));
                let start = (*prog).start;
                if start == 0
                    || start == c
                    || ((*r).ic
                        && (super::fold(start) == super::fold(c)
                            || (c < 255
                                && start < 255
                                && super::case_lower(start) == super::case_lower(c))))
                {
                    result = regtry(prog, col, tm, timed_out);
                }
            } else {
                let mut time_count = 0;
                while !*crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                    if (*prog).start != 0 {
                        let s = cstrchr((*r).line.offset(col as isize), (*prog).start);
                        if s.is_null() {
                            result = 0;
                            break;
                        }
                        col = s.offset_from((*r).line) as i32;
                    }
                    if (*r).maxcol > 0 && col >= (*r).maxcol {
                        result = 0;
                        break;
                    }
                    result = regtry(prog, col, tm, timed_out);
                    if result > 0 {
                        break;
                    }
                    if (*r).line_number != 0 {
                        (*r).line_number = 0;
                        (*r).line = line(0);
                    }
                    if *(*r).line.offset(col as isize) == 0 {
                        break;
                    }
                    col += cluster((*r).line.offset(col as isize)) as i32;
                    if !tm.is_null() {
                        time_count += 1;
                        if time_count == 20 {
                            time_count = 0;
                            if crate::upcalls::reovim_upcall_l4e_profile_passed_limit(*tm) {
                                if !timed_out.is_null() {
                                    *timed_out = 1;
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }
        super::trim_line_copy_buf();
        super::regstack_trim();
        super::backpos_trim();
        if result > 0 {
            if (*r).single.is_null() {
                let m = (*r).multi;
                let start = (*m).start[0];
                let end = (*m).end[0];
                if end.line < start.line || (end.line == start.line && end.col < start.col) {
                    (*m).end[0] = start;
                }
                (*m).col = col;
            } else {
                let m = (*r).single;
                if (*m).end[0] < (*m).start[0] {
                    (*m).end[0] = (*m).start[0];
                }
                (*m).col = col;
            }
        }
        result
    }
}

fn repeat_any<const BULK: bool>(maxcount: i64, with_newline: bool) -> i32 {
    // SAFETY: Active `rex` input and line pointers point to live NUL-terminated buffer text.
    unsafe {
        let r = super::rex();
        let mut scan = (*r).input;
        let mut end: *mut u8 = ptr::null_mut();
        let mut count = 0i64;
        while count < maxcount {
            while *scan != 0 && count < maxcount {
                if BULK && *scan < 128 && *scan.add(1) < 128 {
                    // Scan only one byte past the remaining count, so lazy
                    // repeats of one item stay linear on long lines.
                    let want = (maxcount - count) as usize;
                    if end.is_null() || (*end != 0 && end.offset_from(scan) <= want as isize) {
                        end = scan.add(strnlen(scan.cast(), want.saturating_add(1)));
                    }
                    let available = end.offset_from(scan) as usize;
                    let cap = available.min((maxcount - count) as usize);
                    let mut n = reovim_base::text_unicode::ascii_run(scan, cap);
                    if n < available && *scan.add(n) >= 128 && n != 0 {
                        n -= 1;
                    }
                    if n != 0 {
                        scan = scan.add(n);
                        count += n as i64;
                        continue;
                    }
                }
                count += 1;
                scan = scan.add(cluster(scan));
            }
            if !(*r).single.is_null()
                || !with_newline
                || (*r).line_number > (*r).maxline
                || (*r).linebreak
                || count == maxcount
            {
                break;
            }
            count += 1;
            reg_nextline();
            scan = (*r).input;
            end = ptr::null_mut();
            if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                break;
            }
        }
        (*r).input = scan;
        count as i32
    }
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

fn repeat_set<const BITSET: bool>(
    operand: *mut u8,
    maxcount: i64,
    with_newline: bool,
    positive: bool,
) -> i32 {
    // SAFETY: `operand` is a NUL-terminated character-class operand inside a live BT program.
    unsafe {
        let r = super::rex();
        let mut scan = (*r).input;
        let mut count = 0i64;
        let mut ascii_set: Option<AsciiBitset> = None;
        while count < maxcount {
            if BITSET && count == 8 {
                let bytes = core::ffi::CStr::from_ptr(operand.cast()).to_bytes();
                ascii_set = AsciiBitset::from_ascii_bytes(bytes);
            }
            if *scan == 0 {
                if !(*r).single.is_null()
                    || !with_newline
                    || (*r).line_number > (*r).maxline
                    || (*r).linebreak
                {
                    break;
                }
                reg_nextline();
                scan = (*r).input;
                if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                    break;
                }
            } else if (*r).linebreak && *scan == 10 && with_newline {
                scan = scan.add(1);
            } else {
                let len = cluster(scan);
                let c = if len > 1 {
                    utf8::reovim_utf_ptr2char(scan)
                } else {
                    i32::from(*scan)
                };
                let included = if BITSET {
                    if let Some(bits) = ascii_set {
                        bits.contains_codepoint(c)
                    } else {
                        !cstrchr(operand, c).is_null()
                    }
                } else {
                    !cstrchr(operand, c).is_null()
                };
                if included != positive {
                    break;
                }
                scan = scan.add(len);
            }
            count += 1;
        }
        (*r).input = scan;
        count as i32
    }
}

fn regrepeat(program: *mut u8, maxcount: i64) -> i32 {
    // SAFETY: `program` points to a live BT bytecode instruction and `rex()` holds active match state.
    unsafe {
        let r = super::rex();
        let mut scan = (*r).input;
        let operand = program.add(3);
        let raw = i32::from(*program);
        let with_newline = (50..=78).contains(&raw);
        let op = if with_newline { raw - 30 } else { raw };
        let mut count = 0i64;
        match op {
            20 => {
                return if *scan != 0 && *scan < 128 && *scan.add(1) < 128 {
                    repeat_any::<true>(maxcount, with_newline)
                } else {
                    repeat_any::<false>(maxcount, with_newline)
                };
            }
            23..=30 => {
                let include_digit = op % 2 == 1;
                while count < maxcount {
                    let accepted = if op >= 29 && *scan == 0 {
                        false
                    } else {
                        let c = utf8::reovim_utf_ptr2char(scan);
                        let property = match op {
                            23 | 24 => super::is_ident(c),
                            25 | 26 => super::word_text(scan, (*r).buf),
                            27 | 28 => super::reovim_regex_is_file(c),
                            _ => super::is_print(c),
                        };
                        property && (include_digit || !(*scan).is_ascii_digit())
                    };
                    if accepted {
                        scan = scan.add(cluster(scan));
                    } else if *scan == 0 {
                        if !(*r).single.is_null()
                            || !with_newline
                            || (*r).line_number > (*r).maxline
                            || (*r).linebreak
                        {
                            break;
                        }
                        reg_nextline();
                        scan = (*r).input;
                        if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                            break;
                        }
                    } else if (*r).linebreak && *scan == 10 && with_newline {
                        scan = scan.add(1);
                    } else {
                        break;
                    }
                    count += 1;
                }
            }
            31..=48 => {
                let mask = [0x100, 1, 2, 4, 8, 16, 32, 64, 128][((op - 31) / 2) as usize];
                let expected = if op % 2 == 1 { mask } else { 0 };
                while count < maxcount {
                    if *scan == 0 {
                        if !(*r).single.is_null()
                            || !with_newline
                            || (*r).line_number > (*r).maxline
                            || (*r).linebreak
                        {
                            break;
                        }
                        reg_nextline();
                        scan = (*r).input;
                        if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                            break;
                        }
                    } else {
                        let len = cluster(scan);
                        if len > 1 {
                            if expected != 0 {
                                break;
                            }
                            scan = scan.add(len);
                        } else if i32::from(super::class_tab_at(*scan)) & mask == expected
                            || ((*r).linebreak && *scan == 10 && with_newline)
                        {
                            scan = scan.add(1);
                        } else {
                            break;
                        }
                    }
                    count += 1;
                }
            }
            5 => {
                let c = i32::from(*operand);
                let upper = if (*r).ic { super::case_upper(c) } else { c };
                let lower = if (*r).ic { super::case_lower(c) } else { c };
                while count < maxcount && (i32::from(*scan) == upper || i32::from(*scan) == lower) {
                    count += 1;
                    scan = scan.add(1);
                }
            }
            200 => {
                let len = cluster(operand);
                if len > 1 {
                    let folded = if (*r).ic {
                        super::fold(utf8::reovim_utf_ptr2char(operand))
                    } else {
                        0
                    };
                    while count < maxcount && cluster(scan) >= len {
                        let equal = (0..len).all(|i| *operand.add(i) == *scan.add(i));
                        if !equal
                            && (!(*r).ic || super::fold(utf8::reovim_utf_ptr2char(scan)) != folded)
                        {
                            break;
                        }
                        scan = scan.add(len);
                        count += 1;
                    }
                }
            }
            21 | 22 => {
                return if !(*r).ic && maxcount > 8 {
                    repeat_set::<true>(operand, maxcount, with_newline, op == 21)
                } else {
                    repeat_set::<false>(operand, maxcount, with_newline, op == 21)
                };
            }
            18 => {
                while count < maxcount
                    && ((*scan == 0
                        && (*r).line_number <= (*r).maxline
                        && !(*r).linebreak
                        && (*r).single.is_null())
                        || (*scan == 10 && (*r).linebreak))
                {
                    count += 1;
                    if (*r).linebreak {
                        (*r).input = (*r).input.add(cluster((*r).input));
                    } else {
                        reg_nextline();
                    }
                    scan = (*r).input;
                    if *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() {
                        break;
                    }
                }
            }
            _ => {
                super::internal_message(c"E44: Corrupted regexp program".as_ptr().cast());
            }
        }
        (*r).input = scan;
        count as i32
    }
}

fn atom_error(text: &core::ffi::CStr, magic: bool) -> *mut u8 {
    // SAFETY: `text` is a valid CStr and `rc_did_emsg()` is the editor-thread flag.
    unsafe {
        crate::spell_affix::semsg_fmt(
            text.as_ptr().cast(),
            &[crate::spell_affix::FormatArg::Str(if magic {
                c"".as_ptr().cast()
            } else {
                c"\\".as_ptr().cast()
            })],
        );
        *super::rc_did_emsg() = true;
    }
    ptr::null_mut()
}
fn one_error() -> *mut u8 {
    atom_error(c"E369: Invalid item in %s%%[]", super::reg_magic_get() == 4)
}
fn literal_atom(flags: &mut i32, mut c: i32, force_multibyte: bool) -> *mut u8 {
    // SAFETY: `regparse_get()` points into a live NUL-terminated pattern string.
    unsafe {
        if force_multibyte || use_multibytecode(c) {
            let ret = regnode(200);
            regmbc(c);
            *flags |= HASWIDTH | SIMPLE;
            return ret;
        }
        let ret = regnode(5);
        let mut len = 0;
        while c != 0
            && (len == 0
                || (re_multi_type(peekchr()) == 0 && super::one_exactly_get() == 0 && c >= 0))
        {
            c = no_Magic(c);
            regmbc(c);
            let mut state = 0;
            loop {
                let p = super::regparse_get();
                let bytes = utf8::reovim_utf_ptr2len(p) as usize;
                if !compose(p, p.add(bytes), &mut state) {
                    break;
                }
                regmbc(utf8::reovim_utf_ptr2char(p));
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
        ret
    }
}
fn collection_atom(flags: &mut i32, c: i32, extra: i32) -> *mut u8 {
    // SAFETY: `regparse_get()` points into a live NUL-terminated pattern string.
    unsafe {
        let close = skip_anyof(super::regparse_get());
        if *close != 93 {
            if super::reg_strict_get() != 0 {
                return atom_error(c"E769: Missing ] after %s[", super::reg_magic_get() > 2);
            }
            return literal_atom(flags, c, false);
        }
        let mut start = -1;
        let ret = if *super::regparse_get() == 94 {
            super::regparse_set(super::regparse_get().add(1));
            regnode(22 + extra)
        } else {
            regnode(21 + extra)
        };
        if matches!(*super::regparse_get(), 93 | 45) {
            let p = super::regparse_get();
            start = i32::from(*p);
            regc(start);
            super::regparse_set(p.add(1));
        }
        while *super::regparse_get() != 0 && *super::regparse_get() != 93 {
            let p = super::regparse_get();
            match *p {
                45 => {
                    super::regparse_set(p.add(1));
                    let p = super::regparse_get();
                    if matches!(*p, 93 | 0) || start == -1 || (*p == 92 && *p.add(1) == 110) {
                        regc(45);
                        start = 45;
                    } else {
                        let mut end = if *p == 91 {
                            super::regparse_with_mut(|rp| get_coll_element(rp))
                        } else {
                            0
                        };
                        if end == 0 {
                            let p = super::regparse_get();
                            end = utf8::reovim_utf_ptr2char(p);
                            super::regparse_set(p.add(utf8::reovim_utf_ptr2len(p) as usize));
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
                92 if b"]^-n\\".contains(&*p.add(1))
                    || (super::reg_cpo_lit_get() == 0 && b"nrtebdoxuU".contains(&*p.add(1))) =>
                {
                    super::regparse_set(p.add(1));
                    match *super::regparse_get() {
                        110 => {
                            if ret as usize != usize::MAX && *ret == 21 {
                                *ret = 51;
                                *flags |= HASNL;
                            }
                            super::regparse_set(super::regparse_get().add(1));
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
                        _ => {
                            let cur = super::regparse_get();
                            start = backslash_trans(i32::from(*cur));
                            super::regparse_set(cur.add(1));
                            regc(start);
                        }
                    }
                }
                91 => {
                    let class = super::regparse_with_mut(|rp| get_char_class(rp));
                    start = -1;
                    match class {
                        99 => {
                            let equivalent = super::regparse_with_mut(|rp| get_equi_class(rp));
                            if equivalent != 0 {
                                reg_equi_class(equivalent);
                            } else {
                                let element = super::regparse_with_mut(|rp| get_coll_element(rp));
                                if element != 0 {
                                    regmbc(element);
                                } else {
                                    let cur = super::regparse_get();
                                    start = i32::from(*cur);
                                    super::regparse_set(cur.add(1));
                                    regc(start);
                                }
                            }
                        }
                        2 => {
                            regc(32);
                            regc(9);
                        }
                        9 => {
                            for c in 9..=13 {
                                regc(c);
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
                    start = utf8::reovim_utf_ptr2char(p);
                    let len = cluster(p);
                    if char_bytes(start) != len {
                        start = -1;
                    }
                    for _ in 0..len {
                        let cur = super::regparse_get();
                        regc(i32::from(*cur));
                        super::regparse_set(cur.add(1));
                    }
                }
            }
        }
        regc(0);
        super::PARSER_CURSOR.set_prevchr_len(1);
        if *super::regparse_get() != 93 {
            return message(c"E76: Too many [");
        }
        skipchr();
        *flags |= HASWIDTH | SIMPLE;
        ret
    }
}
fn regatom(flagp: &mut i32) -> *mut u8 {
    // SAFETY: `regparse_get()`, `had_eol()`, and `extmatch_flags()` hold editor-thread state.
    unsafe {
        *flagp = 0;
        let saved_start = super::PARSER_CURSOR.prev_at_start();
        let mut c = getchr();
        let mut extra = 0;
        let underscore = c == 95 - 256;
        if underscore {
            c = no_Magic(getchr());
            if c == 94 {
                return regnode(1);
            }
            if c == 36 {
                *super::had_eol() = 1;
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
                20, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42,
                43, 44, 45, 46, 47, 48,
            ][index];
            *flagp |= HASWIDTH | SIMPLE;
            return regnode(op + extra);
        }
        match c {
            -162 => regnode(1),
            -220 => {
                *super::had_eol() = 1;
                regnode(2)
            }
            -196 => regnode(15),
            -194 => regnode(16),
            -146 => {
                if super::reg_string_get() != 0 {
                    let ret = regnode(5);
                    regc(10);
                    regc(0);
                    *flagp |= HASWIDTH | SIMPLE;
                    ret
                } else {
                    *flagp |= HASWIDTH | HASNL;
                    regnode(18)
                }
            }
            -216 => {
                if super::one_exactly_get() != 0 {
                    return one_error();
                }
                let mut flags = 0;
                let ret = reg(1, &mut flags);
                if !ret.is_null() {
                    *flagp |= flags & (HASWIDTH | SPSTART | HASNL | HASLOOKBH);
                }
                ret
            }
            0 | -132 | -218 | -215 => {
                if super::one_exactly_get() != 0 {
                    return one_error();
                }
                super::internal_message(c"E473: Internal error in regexp".as_ptr().cast());
                *super::rc_did_emsg() = true;
                ptr::null_mut()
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
                super::uses_prev_sub_set(true);
                let mut len = 0usize;
                let ret = super::with_previous_sub(|prev| {
                    let Some(bytes) = prev else {
                        return ptr::null_mut();
                    };
                    let node = regnode(5);
                    for &b in bytes {
                        regc(i32::from(b));
                    }
                    regc(0);
                    len = bytes.len();
                    node
                });
                if ret.is_null() {
                    return message(c"E33: No previous substitute regular expression");
                }
                if len > 0 {
                    *flagp |= HASWIDTH;
                    if len == 1 {
                        *flagp |= SIMPLE;
                    }
                }
                ret
            }
            -207..=-199 => {
                let number = c - (48 - 256);
                if seen_endbrace(number) == 0 {
                    return ptr::null_mut();
                }
                regnode(100 + number)
            }
            -134 => {
                c = no_Magic(getchr());
                match c {
                    40 => {
                        if *super::extmatch_flags() & 1 == 0 {
                            return message(c"E66: \\z( not allowed here");
                        }
                        if super::one_exactly_get() != 0 {
                            return one_error();
                        }
                        let mut flags = 0;
                        let ret = reg(2, &mut flags);
                        if ret.is_null() {
                            return ret;
                        }
                        *flagp |= flags & (HASWIDTH | SPSTART | HASNL | HASLOOKBH);
                        super::re_has_z_set(1);
                        ret
                    }
                    49..=57 => {
                        if *super::extmatch_flags() & 2 == 0 {
                            return message(c"E67: \\z1 - \\z9 not allowed here");
                        }
                        super::re_has_z_set(2);
                        regnode(130 + c - 48)
                    }
                    115 | 101 => {
                        let ret = regnode(if c == 115 { MOPEN } else { MCLOSE });
                        let name = if c == 115 { c"\\zs" } else { c"\\ze" };
                        if !re_mult_next(name) {
                            return ptr::null_mut();
                        }
                        ret
                    }
                    _ => message(c"E68: Invalid character after \\z"),
                }
            }
            -219 => percent_atom(flagp, saved_start),
            -165 => collection_atom(flagp, c, extra),
            _ => literal_atom(flagp, c, false),
        }
    }
}
fn percent_atom(flagp: &mut i32, saved_start: i32) -> *mut u8 {
    // SAFETY: `regparse_get()` and window cursor upcalls rely on editor-thread regex state.
    unsafe {
        let mut c = no_Magic(getchr());
        match c {
            40 => {
                if super::one_exactly_get() != 0 {
                    return one_error();
                }
                let mut flags = 0;
                let ret = reg(3, &mut flags);
                if !ret.is_null() {
                    *flagp |= flags & (HASWIDTH | SPSTART | HASNL | HASLOOKBH);
                }
                ret
            }
            94 => regnode(201),
            36 => regnode(202),
            35 => {
                let p = super::regparse_get();
                if *p == 61 && (48..=50).contains(&*p.add(1)) {
                    let msg = format!(
                        "E1281: Atom '\\%#={}' must be at the start of the pattern",
                        (*p.add(1)) as char
                    );
                    crate::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len());
                    return ptr::null_mut();
                }
                regnode(203)
            }
            86 => regnode(208),
            67 => regnode(209),
            91 => {
                if super::one_exactly_get() != 0 {
                    return one_error();
                }
                let mut ret = ptr::null_mut::<u8>();
                let mut last = ptr::null_mut();
                loop {
                    c = getchr();
                    if c == 93 {
                        break;
                    }
                    if c == 0 {
                        return atom_error(
                            c"E69: Missing ] after %s%%[",
                            super::reg_magic_get() == 4,
                        );
                    }
                    let branch = regnode(BRANCH);
                    if ret.is_null() {
                        ret = branch;
                    } else {
                        regtail(last, branch);
                        if super::reg_toolong_get() != 0 {
                            return ptr::null_mut();
                        }
                    }
                    ungetchr();
                    super::one_exactly_set(1);
                    last = regatom(flagp);
                    super::one_exactly_set(0);
                    if last.is_null() {
                        return last;
                    }
                }
                if ret.is_null() {
                    return atom_error(c"E70: Empty %s%%[]", super::reg_magic_get() == 4);
                }
                let final_branch = regnode(BRANCH);
                let nothing = regnode(NOTHING);
                if ret as usize != usize::MAX {
                    regtail(last, nothing);
                    regtail(final_branch, nothing);
                    let mut branch = ret;
                    while branch != last {
                        if *branch == BRANCH as u8 {
                            regtail(branch, final_branch);
                            if super::reg_toolong_get() != 0 {
                                return ptr::null_mut();
                            }
                            branch = branch.add(3);
                        } else {
                            branch = regnext(branch);
                        }
                    }
                }
                *flagp &= !(HASWIDTH | SIMPLE);
                ret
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
                let ret = regnode(if use_multibytecode(value) { 200 } else { 5 });
                if value == 0 {
                    regc(10);
                } else {
                    regmbc(value);
                }
                regc(0);
                *flagp |= HASWIDTH;
                ret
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
                        let ret = regnode(207);
                        regc(c);
                        regc(cmp);
                        return ret;
                    }
                    if matches!(c, 108 | 99 | 118) && (current || digit) {
                        if current && number != 0 {
                            return error(11, false, no_Magic(c));
                        }
                        let w = *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                            .cast::<*mut core::ffi::c_void>();
                        let cursor = w
                            .cast::<u8>()
                            .add(super::window_cursor())
                            .cast::<super::Position>();
                        let opcode = match c {
                            108 => {
                                if current {
                                    number = (*cursor).line as u32;
                                }
                                if saved_start != 0 {
                                    super::PARSER_CURSOR.set_at_start(1);
                                }
                                204
                            }
                            99 => {
                                if current {
                                    number = ((*cursor).col as u32).wrapping_add(1);
                                }
                                205
                            }
                            _ => {
                                if current {
                                    let mut end = 0;
                                    crate::upcalls::reovim_upcall_l5c_getvvcol(
                                        w,
                                        cursor.cast(),
                                        ptr::null_mut(),
                                        ptr::null_mut(),
                                        &mut end,
                                    );
                                    number = (end as u32).wrapping_add(1);
                                }
                                206
                            }
                        };
                        let ret = regnode(opcode);
                        if ret as usize == usize::MAX {
                            super::regsize_add(5);
                        } else {
                            let next_code = re_put_uint32(super::regcode_get(), number);
                            super::regcode_set(next_code);
                            regc(cmp);
                        }
                        return ret;
                    }
                }
                atom_error(
                    c"E71: Invalid character after %s%%",
                    super::reg_magic_get() == 4,
                )
            }
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn bt_prog_shares_prog_prefix() {
        assert_eq!(offset_of!(BtProg, engine), offset_of!(Prog, engine));
        assert_eq!(offset_of!(BtProg, flags), offset_of!(Prog, flags));
        assert_eq!(
            offset_of!(BtProg, engine_number),
            offset_of!(Prog, engine_number)
        );
        assert_eq!(offset_of!(BtProg, re_flags), offset_of!(Prog, re_flags));
        assert_eq!(offset_of!(BtProg, in_use), offset_of!(Prog, in_use));
    }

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
