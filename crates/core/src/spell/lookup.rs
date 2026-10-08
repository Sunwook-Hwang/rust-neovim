//! Word/prefix/compound trees share one Rust lookup state and dictionary owner.
use super::{
    characters,
    dictionary::{self, DictionaryHost},
    models::Language,
};
use crate::{
    regex::{Match, boundaries},
    text, text_unicode, utf8,
    value::mbyte,
};
use core::{
    ffi::{c_char, c_void},
    mem, ptr,
};
#[repr(C)]
pub struct MatchInfo {
    pub mi_lp: *mut Language,
    pub mi_word: *mut u8,
    pub mi_end: *mut u8,
    pub mi_fend: *mut u8,
    pub mi_cend: *mut u8,
    pub mi_fword: [u8; 255],
    pub mi_fwordlen: i32,
    pub mi_prefarridx: i32,
    pub mi_prefcnt: i32,
    pub mi_prefixlen: i32,
    pub mi_cprefixlen: i32,
    pub mi_compoff: i32,
    pub mi_compflags: [u8; 254],
    pub mi_complen: i32,
    pub mi_compextra: i32,
    pub mi_result: i32,
    pub mi_capflags: i32,
    pub mi_win: *mut c_void,
    pub mi_result2: i32,
    pub mi_end2: *mut u8,
}
#[repr(C)]
pub struct LookupHost {
    pub dictionary: *const DictionaryHost,
    pub offsets: [usize; 2],
    pub camel: u32,
    pub attributes: [i32; 4],
    pub format_error: unsafe extern "C-unwind" fn(),
}
const FOLD: i32 = 0;
const KEEP: i32 = 1;
const PREFIX: i32 = 2;
const COMPOUND: i32 = 3;
const KEEP_COMPOUND: i32 = 4;
const BANNED: i32 = -1;
const RARE: i32 = 0;
const OK: i32 = 1;
const LOCAL: i32 = 2;
const BAD: i32 = 3;
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn chars(h: &LookupHost) -> *const characters::CharacterHost {
    unsafe { (*h.dictionary).characters }
}
unsafe fn advance(h: &LookupHost, p: *mut u8) -> *mut u8 {
    unsafe { characters::advance(&*chars(h), p).cast_mut() }
}
unsafe fn back(h: &LookupHost, base: *mut u8, p: *mut u8) -> *mut u8 {
    unsafe {
        let p = p.sub(1);
        p.sub(mbyte::reovim_utf_head_off(base, p, (*chars(h)).mbyte) as usize)
    }
}
unsafe fn languages(h: &LookupHost, w: *mut c_void) -> *mut crate::garray::GArray {
    unsafe {
        let c = &*chars(h);
        field(characters::syntax(c, w), c.offsets[3])
    }
}
unsafe fn word(h: &LookupHost, p: *const u8, w: *mut c_void) -> bool {
    unsafe { characters::reovim_spell_isword(p, w, chars(h)) }
}
unsafe fn word_nmw(h: &LookupHost, p: *const u8, w: *mut c_void) -> bool {
    unsafe { characters::reovim_spell_isword_nmw(p, w, chars(h)) }
}
unsafe extern "C" {
    fn strncmp(a: *const c_char, b: *const c_char, n: usize) -> i32;
}
unsafe fn equal(a: *const u8, b: *const u8, n: i32) -> bool {
    unsafe { strncmp(a.cast(), b.cast(), n as usize) == 0 }
}
// Preserve the Native ascending-byte tree search, including an empty child range.
#[inline]
unsafe fn child(bytes: *const u8, first: i32, len: i32, code: u8) -> Option<i32> {
    unsafe {
        let mut lo = first;
        let mut hi = first + len - 1;
        while lo < hi {
            let middle = (lo + hi) / 2;
            let b = *bytes.add(middle as usize);
            if b > code {
                hi = middle - 1;
            } else if b < code {
                lo = middle + 1;
            } else {
                lo = middle;
                hi = middle;
                break;
            }
        }
        if hi < lo || *bytes.add(lo as usize) != code {
            None
        } else {
            Some(lo)
        }
    }
}
unsafe fn corresponding(h: &LookupHost, folded: *mut u8, original: *mut u8, len: i32) -> *mut u8 {
    unsafe {
        if equal(folded, original, len) {
            return original.add(len as usize);
        }
        let mut s = folded;
        let mut p = original;
        while s < folded.add(len as usize) {
            s = advance(h, s);
            p = advance(h, p);
        }
        p
    }
}
unsafe fn more(h: &LookupHost, m: *mut MatchInfo) -> i32 {
    unsafe {
        let start = (*m).mi_fend;
        loop {
            (*m).mi_fend = advance(h, (*m).mi_fend);
            if *(*m).mi_fend == 0 || !word(h, (*m).mi_fend, (*m).mi_win) {
                break;
            }
        }
        if *(*m).mi_fend != 0 {
            (*m).mi_fend = advance(h, (*m).mi_fend);
        }
        let out = (*m).mi_fword.as_mut_ptr().add((*m).mi_fwordlen as usize);
        characters::reovim_spell_casefold(
            (*m).mi_win,
            start,
            (*m).mi_fend.offset_from(start) as i32,
            out,
            254 - (*m).mi_fwordlen,
            chars(h),
        );
        let len = text::length(out) as i32;
        (*m).mi_fwordlen += len;
        len
    }
}
unsafe fn prefix(h: &LookupHost, m: *mut MatchInfo, mode: i32) {
    unsafe {
        let p = (*(*m).mi_lp).lp_slang;
        let bytes = (*p).sl_pbyts;
        if bytes.is_null() {
            return;
        }
        let mut input = (*m).mi_fword.as_mut_ptr();
        let mut remaining = (*m).mi_fwordlen;
        if mode == COMPOUND {
            input = input.add((*m).mi_compoff as usize);
            remaining -= (*m).mi_compoff;
        }
        let indices = (*p).sl_pidxs;
        let mut index = 0i32;
        let mut length = 0i32;
        loop {
            if remaining == 0 && *(*m).mi_fend != 0 {
                remaining = more(h, m);
            }
            let mut count = i32::from(*bytes.add(index as usize));
            index += 1;
            if *bytes.add(index as usize) == 0 {
                (*m).mi_prefarridx = index;
                (*m).mi_prefcnt = count;
                while count > 0 && *bytes.add(index as usize) == 0 {
                    index += 1;
                    count -= 1;
                }
                (*m).mi_prefcnt -= count;
                (*m).mi_prefixlen = length;
                if mode == COMPOUND {
                    (*m).mi_prefixlen += (*m).mi_compoff;
                }
                (*m).mi_cprefixlen = characters::reovim_spell_nofold_length(
                    (*m).mi_fword.as_mut_ptr(),
                    (*m).mi_prefixlen,
                    (*m).mi_word,
                    chars(h),
                );
                find(h, m, PREFIX);
                if count == 0 {
                    break;
                }
            }
            let code = *input.add(length as usize);
            if code == 0 {
                break;
            }
            let Some(found) = child(bytes, index, count, code) else {
                break;
            };
            index = *indices.add(found as usize);
            length += 1;
            remaining -= 1;
        }
    }
}
unsafe fn find(h: &LookupHost, m: *mut MatchInfo, mode: i32) {
    unsafe {
        let p = (*(*m).mi_lp).lp_slang;
        let (input, mut remaining, bytes, indices, mut length) =
            if mode == KEEP || mode == KEEP_COMPOUND {
                (
                    (*m).mi_word,
                    9999,
                    (*p).sl_kbyts,
                    (*p).sl_kidxs,
                    if mode == KEEP_COMPOUND {
                        (*m).mi_compoff
                    } else {
                        0
                    },
                )
            } else {
                let offset = if mode == PREFIX {
                    (*m).mi_prefixlen
                } else if mode == COMPOUND {
                    (*m).mi_compoff
                } else {
                    0
                };
                (
                    (*m).mi_fword.as_mut_ptr(),
                    (*m).mi_fwordlen - offset,
                    (*p).sl_fbyts,
                    (*p).sl_fidxs,
                    offset,
                )
            };
        if bytes.is_null() {
            return;
        }
        let mut index = 0i32;
        let mut endings = [0i32; 254];
        let mut ending_indices = [0i32; 254];
        let mut ends = 0usize;
        loop {
            if remaining <= 0 && *(*m).mi_fend != 0 {
                remaining = more(h, m);
            }
            let mut count = i32::from(*bytes.add(index as usize));
            index += 1;
            if *bytes.add(index as usize) == 0 {
                if ends == 254 {
                    (h.format_error)();
                    return;
                }
                endings[ends] = length;
                ending_indices[ends] = index;
                ends += 1;
                index += 1;
                count -= 1;
                while count > 0 && *bytes.add(index as usize) == 0 {
                    index += 1;
                    count -= 1;
                }
                if count == 0 {
                    break;
                }
            }
            let mut code = *input.add(length as usize);
            if code == 0 {
                break;
            }
            if code == 9 {
                code = 32;
            }
            let Some(found) = child(bytes, index, count, code) else {
                break;
            };
            index = *indices.add(found as usize);
            length += 1;
            remaining -= 1;
            if code == 32 {
                loop {
                    if remaining <= 0 && *(*m).mi_fend != 0 {
                        remaining = more(h, m);
                    }
                    if !matches!(*input.add(length as usize), 9 | 32) {
                        break;
                    }
                    length += 1;
                    remaining -= 1;
                }
            }
        }
        while ends > 0 {
            ends -= 1;
            index = ending_indices[ends];
            length = endings[ends];
            if mbyte::reovim_utf_head_off(input, input.add(length as usize), (*chars(h)).mbyte) > 0
            {
                continue;
            }
            let ends_word = if word(h, input.add(length as usize), (*m).mi_win) {
                if (*p).sl_compprog.is_null() && !(*p).sl_nobreak {
                    continue;
                }
                false
            } else {
                true
            };
            let mut prefix_found = false;
            if mode != KEEP {
                length =
                    corresponding(h, input, (*m).mi_word, length).offset_from((*m).mi_word) as i32;
            }
            let mut alternatives = i32::from(*bytes.add((index - 1) as usize));
            while alternatives > 0 && *bytes.add(index as usize) == 0 {
                let current = index;
                index += 1;
                alternatives -= 1;
                let mut flags = *indices.add(current as usize) as u32;
                if mode == FOLD {
                    if (*m).mi_cend != (*m).mi_word.add(length as usize) {
                        (*m).mi_cend = (*m).mi_word.add(length as usize);
                        (*m).mi_capflags =
                            characters::reovim_spell_caps((*m).mi_word, (*m).mi_cend, chars(h));
                    }
                    if (*m).mi_capflags == 0x80
                        || !characters::reovim_spell_valid_case((*m).mi_capflags, flags as i32)
                    {
                        continue;
                    }
                } else if mode == PREFIX && !prefix_found {
                    let result = dictionary::reovim_spell_dictionary_prefix(
                        (*m).mi_prefcnt,
                        (*m).mi_prefarridx,
                        flags as i32,
                        (*m).mi_word.add((*m).mi_cprefixlen as usize),
                        p,
                        false,
                        h.dictionary,
                    );
                    if result == 0 {
                        continue;
                    }
                    if result & 0x0100_0000 != 0 {
                        flags |= 8;
                    }
                    prefix_found = true;
                }
                if (*p).sl_nobreak {
                    if (mode == COMPOUND || mode == KEEP_COMPOUND) && flags & 0x10 == 0 {
                        (*m).mi_result = OK;
                        break;
                    }
                } else if mode == COMPOUND || mode == KEEP_COMPOUND || !ends_word {
                    if flags >> 24 == 0 || length - (*m).mi_compoff < (*p).sl_compminlen {
                        continue;
                    }
                    if (*p).sl_compminlen > 0 {
                        let c = &*chars(h);
                        let count = text_unicode::reovim_text_clusters(
                            (*m).mi_word.add((*m).mi_compoff as usize),
                            length - (*m).mi_compoff,
                            true,
                            c.breaks,
                            *c.arabic != 0 && *c.bidi == 0,
                        );
                        if count < (*p).sl_compminlen {
                            continue;
                        }
                    }
                    if !ends_word
                        && (*m).mi_complen + (*m).mi_compextra + 2 > (*p).sl_compmax
                        && (*p).sl_compsylmax == 254
                    {
                        continue;
                    }
                    if (*m).mi_complen > 0 && flags & 0x1000 != 0 {
                        continue;
                    }
                    if !ends_word && flags & 0x2000 != 0 {
                        continue;
                    }
                    if !characters::reovim_spell_byte_in(
                        if (*m).mi_complen == 0 {
                            (*p).sl_compstartflags
                        } else {
                            (*p).sl_compallflags
                        },
                        (flags >> 24) as i32,
                        chars(h),
                    ) {
                        continue;
                    }
                    if dictionary::reovim_spell_dictionary_compound_pattern(
                        input,
                        length,
                        &mut (*p).sl_comppat,
                        h.dictionary,
                    ) {
                        continue;
                    }
                    if mode == COMPOUND {
                        let mut original = corresponding(h, input, (*m).mi_word, (*m).mi_compoff);
                        let caps = characters::reovim_spell_caps(
                            original,
                            (*m).mi_word.add(length as usize),
                            chars(h),
                        );
                        if caps == 0x80 || (caps == 4 && flags & 0x40 != 0) {
                            continue;
                        }
                        if caps != 4 {
                            original = back(h, (*m).mi_word, original);
                            if if word_nmw(h, original, (*m).mi_win) {
                                caps == 2
                            } else {
                                flags & 2 != 0 && caps != 2
                            } {
                                continue;
                            }
                        }
                    }
                    let comp = (*m).mi_compflags.as_mut_ptr().add((*m).mi_complen as usize);
                    *comp = (flags >> 24) as u8;
                    *comp.add(1) = 0;
                    if ends_word {
                        let mut folded = [0u8; 254];
                        if (*p).sl_compsylmax < 254 {
                            if input == (*m).mi_word {
                                characters::reovim_spell_casefold(
                                    (*m).mi_win,
                                    input,
                                    length,
                                    folded.as_mut_ptr(),
                                    254,
                                    chars(h),
                                );
                            } else {
                                let len = endings[ends] as usize;
                                ptr::copy_nonoverlapping(input, folded.as_mut_ptr(), len);
                                folded[len] = 0;
                            }
                        }
                        if !dictionary::reovim_spell_dictionary_compound(
                            p,
                            folded.as_ptr(),
                            (*m).mi_compflags.as_ptr(),
                            h.dictionary,
                        ) {
                            continue;
                        }
                    } else if !(*p).sl_comprules.is_null()
                        && !dictionary::reovim_spell_dictionary_compound_rule(
                            p,
                            (*m).mi_compflags.as_ptr(),
                            h.dictionary,
                        )
                    {
                        continue;
                    }
                } else if flags & 0x200 != 0 {
                    continue;
                }
                let mut following = OK;
                if !ends_word {
                    let saved_result = (*m).mi_result;
                    let saved_end = (*m).mi_end;
                    let saved_language = (*m).mi_lp;
                    if (*p).sl_nobreak {
                        (*m).mi_result = BAD;
                    }
                    (*m).mi_compoff = endings[ends];
                    if mode == KEEP {
                        (*m).mi_compoff =
                            corresponding(h, input, (*m).mi_fword.as_mut_ptr(), length)
                                .offset_from((*m).mi_fword.as_ptr())
                                as i32;
                    }
                    (*m).mi_complen += 1;
                    if flags & 0x800 != 0 {
                        (*m).mi_compextra += 1;
                    }
                    let mut language_index = 0;
                    while language_index < (*languages(h, (*m).mi_win)).len {
                        if (*p).sl_nobreak {
                            (*m).mi_lp = (*languages(h, (*m).mi_win))
                                .data
                                .cast::<Language>()
                                .add(language_index as usize);
                            let lang = (*(*m).mi_lp).lp_slang;
                            if (*lang).sl_fidxs.is_null() || !(*lang).sl_nobreak {
                                language_index += 1;
                                continue;
                            }
                        }
                        find(h, m, COMPOUND);
                        if !(*p).sl_nobreak || (*m).mi_result == BAD {
                            (*m).mi_compoff = length;
                            find(h, m, KEEP_COMPOUND);
                        }
                        if !(*p).sl_nobreak {
                            break;
                        }
                        language_index += 1;
                    }
                    (*m).mi_complen -= 1;
                    if flags & 0x800 != 0 {
                        (*m).mi_compextra -= 1;
                    }
                    (*m).mi_lp = saved_language;
                    if (*p).sl_nobreak {
                        following = (*m).mi_result;
                        (*m).mi_result = saved_result;
                        (*m).mi_end = saved_end;
                    } else {
                        if (*m).mi_result == OK {
                            break;
                        }
                        continue;
                    }
                }
                let result = if flags & 0x10 != 0 {
                    BANNED
                } else if flags & 1 != 0 {
                    if (*(*m).mi_lp).lp_region as u32 & (flags >> 16) != 0 {
                        OK
                    } else {
                        LOCAL
                    }
                } else if flags & 8 != 0 {
                    RARE
                } else {
                    OK
                };
                let end = (*m).mi_word.add(length as usize);
                if following == BAD {
                    if (*m).mi_result2 > result {
                        (*m).mi_result2 = result;
                        (*m).mi_end2 = end;
                    } else if (*m).mi_result2 == result && (*m).mi_end2 < end {
                        (*m).mi_end2 = end;
                    }
                } else if (*m).mi_result > result {
                    (*m).mi_result = result;
                    (*m).mi_end = end;
                } else if (*m).mi_result == result && (*m).mi_end < end {
                    (*m).mi_end = end;
                }
                if (*m).mi_result == OK {
                    break;
                }
            }
            if (*m).mi_result == OK {
                break;
            }
        }
    }
}
unsafe fn check(
    h: &LookupHost,
    w: *mut c_void,
    input: *mut u8,
    attr: *mut i32,
    cap: *mut i32,
    count: bool,
) -> usize {
    unsafe {
        if *input <= 32 {
            return 1;
        }
        if (*languages(h, w)).len <= 0 {
            return 1;
        }
        let c = &*chars(h);
        let syn = characters::syntax(c, w);
        let mut number = 0usize;
        let mut wrong_caps = 0usize;
        let mut count = count;
        let camel = *field::<u32>(syn, h.offsets[0]) & h.camel != 0;
        let mut is_camel = false;
        let mut state: MatchInfo = mem::zeroed();
        let m = &mut state as *mut MatchInfo;
        if (*input).is_ascii_digit() {
            let end = if *input == b'0' && matches!(*input.add(1), b'b' | b'B') {
                text::reovim_text_skipbin(input.add(2))
            } else if *input == b'0' && matches!(*input.add(1), b'x' | b'X') {
                text::reovim_text_skiphex(input.add(2))
            } else {
                text::reovim_text_skipdigits(input)
            };
            (*m).mi_end = end;
            number = end.offset_from(input) as usize;
        }
        (*m).mi_word = input;
        (*m).mi_fend = input;
        if word(h, (*m).mi_fend, w) {
            if camel {
                (*m).mi_fend = characters::reovim_spell_camel(input, w, &mut is_camel, chars(h));
            } else {
                loop {
                    (*m).mi_fend = advance(h, (*m).mi_fend);
                    if *(*m).mi_fend == 0 || !word(h, (*m).mi_fend, w) {
                        break;
                    }
                }
            }
            if !cap.is_null()
                && *cap == 0
                && !(*field::<*mut crate::regex::Prog>(syn, h.offsets[1])).is_null()
                && !characters::upper(c, utf8::reovim_utf_ptr2char(input))
            {
                wrong_caps = (*m).mi_fend.offset_from(input) as usize;
            }
        }
        if !cap.is_null() {
            *cap = -1;
        }
        (*m).mi_end = (*m).mi_fend;
        (*m).mi_capflags = 0;
        (*m).mi_cend = ptr::null_mut();
        (*m).mi_win = w;
        if *(*m).mi_fend != 0 {
            (*m).mi_fend = advance(h, (*m).mi_fend);
        }
        characters::reovim_spell_casefold(
            w,
            input,
            (*m).mi_fend.offset_from(input) as i32,
            (*m).mi_fword.as_mut_ptr(),
            255,
            chars(h),
        );
        (*m).mi_fwordlen = text::length((*m).mi_fword.as_ptr()) as i32;
        if is_camel && (*m).mi_fwordlen > 0 {
            (*m).mi_fword[(*m).mi_fwordlen as usize - 1] = 32;
        }
        (*m).mi_result = BAD;
        (*m).mi_result2 = BAD;
        let mut i = 0;
        while i < (*languages(h, w)).len {
            (*m).mi_lp = (*languages(h, w)).data.cast::<Language>().add(i as usize);
            let p = (*(*m).mi_lp).lp_slang;
            i += 1;
            if (*p).sl_fidxs.is_null() {
                continue;
            }
            find(h, m, FOLD);
            find(h, m, KEEP);
            prefix(h, m, FOLD);
            if (*p).sl_nobreak && (*m).mi_result == BAD && (*m).mi_result2 != BAD {
                (*m).mi_result = (*m).mi_result2;
                (*m).mi_end = (*m).mi_end2;
            }
            if count && (*m).mi_result == OK {
                dictionary::reovim_spell_dictionary_count_word(
                    p,
                    input,
                    (*m).mi_end.offset_from(input) as i32,
                    1,
                    h.dictionary,
                );
                count = false;
            }
        }
        if (*m).mi_result != OK {
            if number > 0 {
                if (*m).mi_result == BAD || (*m).mi_result == BANNED {
                    return number;
                }
            } else if !word_nmw(h, input, w) {
                let prog = field::<*mut crate::regex::Prog>(characters::syntax(c, w), h.offsets[1]);
                if !cap.is_null() && !(*prog).is_null() {
                    let mut matched: Match = mem::zeroed();
                    matched.prog = *prog;
                    matched.ic = false;
                    let result = boundaries::reovim_regex_exec(
                        &mut matched,
                        input,
                        0,
                        (*h.dictionary).regex,
                    );
                    *field::<*mut crate::regex::Prog>(characters::syntax(c, w), h.offsets[1]) =
                        matched.prog;
                    if result {
                        *cap = matched.end[0].offset_from(input) as i32;
                    }
                }
                return advance(h, input).offset_from(input) as usize;
            } else if (*m).mi_end == input {
                (*m).mi_end = advance(h, (*m).mi_end);
            } else if (*m).mi_result == BAD
                && (*(*(*languages(h, w)).data.cast::<Language>()).lp_slang).sl_nobreak
            {
                let saved = (*m).mi_result;
                (*m).mi_lp = (*languages(h, w)).data.cast();
                if !(*(*(*m).mi_lp).lp_slang).sl_fidxs.is_null() {
                    let mut p = (*m).mi_word;
                    let mut folded = (*m).mi_fword.as_mut_ptr();
                    loop {
                        p = advance(h, p);
                        folded = advance(h, folded);
                        if p >= (*m).mi_end {
                            break;
                        }
                        (*m).mi_compoff = folded.offset_from((*m).mi_fword.as_ptr()) as i32;
                        find(h, m, COMPOUND);
                        if (*m).mi_result != BAD {
                            (*m).mi_end = p;
                            break;
                        }
                    }
                    (*m).mi_result = saved;
                }
            }
            *attr = if (*m).mi_result == BAD || (*m).mi_result == BANNED {
                h.attributes[0]
            } else if (*m).mi_result == RARE {
                h.attributes[2]
            } else {
                h.attributes[3]
            };
        }
        if wrong_caps > 0 && ((*m).mi_result == OK || (*m).mi_result == RARE) {
            *attr = h.attributes[1];
            return wrong_caps;
        }
        (*m).mi_end.offset_from(input) as usize
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// The Native caller supplies valid tree records,live windows and original buffer bounds.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const LookupHost)->$r{unsafe{$inner(&*host,$($a),*)}}
};}
export!(reovim_spell_lookup_check,check,(w:*mut c_void,p:*mut u8,a:*mut i32,c:*mut i32,n:bool)->usize);
export!(reovim_spell_lookup_word,find,(m:*mut MatchInfo,n:i32)->());
export!(reovim_spell_lookup_prefix,prefix,(m:*mut MatchInfo,n:i32)->());
export!(reovim_spell_lookup_more,more,(m:*mut MatchInfo)->i32);
crate::foundations::layout!(
    reovim_spell_lookup_layout,
    LookupHost {
        dictionary,
        offsets,
        camel,
        attributes,
        format_error
    },
    MatchInfo {
        mi_lp,
        mi_word,
        mi_end,
        mi_fend,
        mi_cend,
        mi_fword,
        mi_fwordlen,
        mi_prefarridx,
        mi_prefcnt,
        mi_prefixlen,
        mi_cprefixlen,
        mi_compoff,
        mi_compflags,
        mi_complen,
        mi_compextra,
        mi_result,
        mi_capflags,
        mi_win,
        mi_result2,
        mi_end2
    }
);
