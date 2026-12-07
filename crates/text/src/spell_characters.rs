//! Word characters, capitalization and spelling copies retain dictionary case tables.
use crate::upcalls::{
    reovim_upcall_l3_mb_islower as mb_islower, reovim_upcall_l3_mb_isupper as mb_isupper,
    reovim_upcall_l3_mb_toupper as mb_toupper, reovim_upcall_l3_text_fname as text_fname,
    reovim_upcall_l3_utf_head_off as utf_head_off,
};
use core::{ffi::c_void, ptr};
use reovim_base::SyncCell;
use reovim_base::text::{copy_option_part_cstr as copy_option_part, valid_name_cstr as valid_name};
use reovim_base::unicode::utf_class_with_chartab as utf_class;
use reovim_base::upcalls::emsg_cstr as emsg;
use reovim_base::{
    garray::GArray,
    grapheme::{self, utf8proc_grapheme_break_stateful},
    render, text,
    text_unicode::{self, reovim_utf8proc_decompose_casefold as utf8proc_decompose_char},
    unicode, utf8,
};

const UTF8PROC_CASEFOLD: i32 = 1024;

#[allow(non_upper_case_globals)]
pub static spelltab: SyncCell<Table> = SyncCell::new(Table {
    word: [false; 256],
    upper: [false; 256],
    fold: [0; 256],
    capitals: [0; 256],
});

#[allow(non_upper_case_globals)]
pub static did_set_spelltab: SyncCell<bool> = SyncCell::new(false);

pub const OFF_W_S: usize = 16;
pub const OFF_W_P_SPELL: usize = 1036;
pub const OFF_B_P_SPL: usize = 1104;
pub const OFF_B_LANGP: usize = 792;
pub const OFF_B_SPELL_ISMW: usize = 816;
pub const OFF_B_SPELL_ISMW_MB: usize = 1072;
pub const OFF_B_CJK: usize = 1124;
pub const OFF_B_CHARTAB: usize = 5592;

#[repr(C)]
pub struct Table {
    pub word: [bool; 256],
    pub upper: [bool; 256],
    pub fold: [u8; 256],
    pub capitals: [u8; 256],
}
use crate::spell_dictionary::field;
pub unsafe fn syntax(w: *const c_void) -> *mut c_void {
    // SAFETY: caller guarantees `w` is a live window pointer.
    unsafe { *field(w, OFF_W_S) }
}
pub unsafe fn advance(p: *const u8) -> *const u8 {
    unsafe {
        p.add(grapheme::reovim_cluster_len(
            p,
            0,
            false,
            utf8proc_grapheme_break_stateful,
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(25).cast::<i32>() != 0
                && *crate::upcalls::reovim_upcall_l2_undo_global_ptr(26).cast::<i32>() == 0,
        ) as usize)
    }
}
pub unsafe fn upper(c: i32) -> bool {
    // SAFETY: `spelltab` is initialized for ASCII and `mb_isupper` handles non-ASCII codepoints.
    unsafe {
        if c >= 128 {
            mb_isupper(c)
        } else {
            (*spelltab.get()).upper[c as usize]
        }
    }
}
unsafe fn fold(c: i32) -> i32 {
    // SAFETY: `spelltab` is initialized for ASCII and `reovim_text_fold` handles non-ASCII codepoints.
    unsafe {
        if c >= 128 {
            text_unicode::reovim_text_fold(c, UTF8PROC_CASEFOLD, utf8proc_decompose_char)
        } else {
            (*spelltab.get()).fold[c as usize].into()
        }
    }
}
pub unsafe fn capital(c: i32) -> i32 {
    // SAFETY: `spelltab` is initialized for ASCII and `mb_toupper` handles non-ASCII codepoints.
    unsafe {
        if c >= 128 {
            mb_toupper(c)
        } else {
            (*spelltab.get()).capitals[c as usize].into()
        }
    }
}
unsafe fn character_type(c: i32) -> i32 {
    unsafe {
        if (48..=57).contains(&c) {
            2
        } else if upper(c) {
            1
        } else {
            0
        }
    }
}
unsafe fn word_class(class: i32, w: *const c_void) -> bool {
    unsafe {
        if *field::<i32>(syntax(w), OFF_B_CJK) != 0 {
            class == 2 || class == 0x2800
        } else {
            class >= 2 && class != 0x2070 && class != 0x2080 && class != 3
        }
    }
}
pub unsafe fn class(c: i32) -> i32 {
    // SAFETY: `curbuf_ptr` points to the active buffer with a valid `OFF_B_CHARTAB`.
    unsafe {
        utf_class(
            c,
            field(
                *crate::upcalls::reovim_upcall_l2_undo_global_ptr(21)
                    .cast::<*mut core::ffi::c_void>(),
                OFF_B_CHARTAB,
            ),
        )
    }
}
unsafe fn is_word(p: *const u8, w: *const c_void) -> bool {
    // SAFETY: caller guarantees `p` is NUL-terminated and `w` is a live window pointer.
    unsafe {
        let s = syntax(w);
        let mid = field::<bool>(s, OFF_B_SPELL_ISMW);
        if (*p).is_ascii() && !*mid.add(*p as usize) {
            return (*spelltab.get()).word[*p as usize];
        }
        let decoded = render::decode_bounded(p, usize::MAX).unwrap();
        let l = if *p == 0 {
            0
        } else {
            grapheme::decoded_cluster::<false>(
                p,
                usize::MAX,
                decoded,
                utf8proc_grapheme_break_stateful,
                *crate::upcalls::reovim_upcall_l2_undo_global_ptr(25).cast::<i32>() != 0
                    && *crate::upcalls::reovim_upcall_l2_undo_global_ptr(26).cast::<i32>() == 0,
            )
        };
        let mut next = p;
        if l == 1 {
            if *mid.add(*p as usize) {
                next = p.add(1);
            }
        } else {
            let c = decoded.1;
            if if c < 256 {
                *mid.add(c as usize)
            } else {
                let m = *field::<*const u8>(s, OFF_B_SPELL_ISMW_MB);
                !m.is_null()
                    && utf8_contains_codepoint(core::ffi::CStr::from_ptr(m.cast()).to_bytes(), c)
            } {
                next = p.add(l);
            }
        }
        let c = if next == p {
            decoded.1
        } else {
            utf8::reovim_utf_ptr2char(next)
        };
        if c > 255 {
            word_class(class(c), w)
        } else {
            (*spelltab.get()).word[c as usize]
        }
    }
}
unsafe fn is_word_without_mid(p: *const u8, w: *const c_void) -> bool {
    unsafe {
        let c = utf8::reovim_utf_ptr2char(p);
        if c > 255 {
            word_class(class(c), w)
        } else {
            (*spelltab.get()).word[c as usize]
        }
    }
}
unsafe fn wide_word(p: *const i32, w: *const c_void) -> bool {
    unsafe {
        let s = syntax(w);
        let mid = if *p < 256 {
            *field::<bool>(s, OFF_B_SPELL_ISMW).add(*p as usize)
        } else {
            let m = *field::<*const u8>(s, OFF_B_SPELL_ISMW_MB);
            !m.is_null()
                && utf8_contains_codepoint(core::ffi::CStr::from_ptr(m.cast()).to_bytes(), *p)
        };
        let next = if mid { p.add(1) } else { p };
        if *next > 255 {
            word_class(class(*next), w)
        } else {
            (*spelltab.get()).word[*next as usize]
        }
    }
}
unsafe fn camel(start: *mut u8, w: *mut c_void, result: *mut bool) -> *mut u8 {
    unsafe {
        *result = false;
        if *start == 0 {
            return start;
        }
        let c = utf8::reovim_utf_ptr2char(start);
        let mut end = advance(start);
        let mut previous = -1;
        let mut last = character_type(c);
        while *end != 0 && is_word(end, w) {
            let current = character_type(utf8::reovim_utf_ptr2char(end));
            if previous == 1 && last == 1 && current == 0 {
                *result = true;
                end = end.sub(utf_head_off(start, end.sub(1)) as usize + 1);
                break;
            } else if (current == 1 && last == 0)
                || (current != last && (current == 2 || last == 2))
            {
                *result = true;
                break;
            }
            previous = last;
            last = current;
            end = advance(end);
        }
        end.cast_mut()
    }
}
pub fn valid_case(word: i32, tree: i32) -> bool {
    (word == 4 && tree & 0x40 == 0) || (tree & (4 | 0x80) == 0 && (tree & 2 == 0 || word & 2 != 0))
}
unsafe fn check_window(w: *mut c_void) -> bool {
    unsafe {
        if *field::<i32>(w, OFF_W_P_SPELL) == 0 {
            return false;
        }
        let s = syntax(w);
        let language = *field::<*const u8>(s, OFF_B_P_SPL);
        if *language == 0 {
            return false;
        }
        let a = &*field::<GArray>(s, OFF_B_LANGP);
        a.len > 0 && !a.data.cast::<*const c_void>().read().is_null()
    }
}
pub unsafe extern "C-unwind" fn no_spell_error() {
    // SAFETY: static NUL-terminated error message literal.
    unsafe {
        emsg(c"E756: Spell checking is not possible".as_ptr().cast());
    }
}
unsafe fn no_spell(w: *mut c_void) -> bool {
    unsafe {
        if *field::<i32>(w, OFF_W_P_SPELL) == 0
            || **field::<*const u8>(syntax(w), OFF_B_P_SPL) == 0
            || (*field::<GArray>(syntax(w), OFF_B_LANGP)).len == 0
        {
            no_spell_error();
            true
        } else {
            false
        }
    }
}
unsafe fn cat_line(buf: *mut u8, line: *mut u8, max: i32) {
    unsafe {
        let mut p = line;
        while matches!(*p, b' ' | b'\t' | b'*' | b'#' | b'/' | b'"') {
            p = p.add(1);
        }
        if *p == 0 {
            return;
        }
        let n = p.offset_from(line) as i32 + 1;
        if n < max - 1 {
            ptr::write_bytes(buf, b' ', n as usize);
            text::reovim_text_strlcpy(buf.add(n as usize), p, (max - n) as usize);
        }
    }
}
pub unsafe fn encoding() -> *mut u8 {
    // SAFETY: `p_enc_ptr` yields the live NUL-terminated encoding option string.
    unsafe {
        let p = *crate::upcalls::reovim_upcall_l2_undo_global_ptr(24).cast::<*mut u8>();
        if text::length(p) < 60 && core::ffi::CStr::from_ptr(p.cast()).to_bytes() != b"iso-8859-15"
        {
            p
        } else {
            c"latin1".as_ptr().cast_mut().cast()
        }
    }
}
/// Pure Safe Rust check for whether a non-NUL ASCII/byte code `n` occurs in `bytes`.
pub fn byte_in_cstr_bytes(bytes: &[u8], n: i32) -> bool {
    u8::try_from(n)
        .ok()
        .is_some_and(|b| b != 0 && bytes.contains(&b))
}

unsafe fn byte_in_string(p: *mut u8, n: i32) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated string pointer `p`.
    unsafe { byte_in_cstr_bytes(core::ffi::CStr::from_ptr(p.cast()).to_bytes(), n) }
}
unsafe fn clear_table(t: *mut Table) {
    unsafe {
        (*t).word.fill(false);
        (*t).upper.fill(false);
        for i in 0..256 {
            (*t).fold[i] = i as u8;
            (*t).capitals[i] = i as u8;
        }
        for i in 48..=57 {
            (*t).word[i] = true;
        }
        for i in 65..=90 {
            (*t).word[i] = true;
            (*t).upper[i] = true;
            (*t).fold[i] = (i + 32) as u8;
        }
        for i in 97..=122 {
            (*t).word[i] = true;
            (*t).capitals[i] = (i - 32) as u8;
        }
    }
}
unsafe fn initialize_table() {
    unsafe {
        *did_set_spelltab.get() = false;
        clear_table(spelltab.get());
        for i in 128..256 {
            let f = fold(i as i32);
            let u = mb_toupper(i as i32);
            (*spelltab.get()).upper[i] = mb_isupper(i as i32);
            (*spelltab.get()).word[i] = (*spelltab.get()).upper[i] || mb_islower(i as i32);
            (*spelltab.get()).fold[i] = if f < 256 { f as u8 } else { i as u8 };
            (*spelltab.get()).capitals[i] = if u < 256 { u as u8 } else { i as u8 };
        }
    }
}
unsafe fn casefold(w: *const c_void, str: *const u8, len: i32, buf: *mut u8, capacity: i32) -> i32 {
    unsafe {
        if len >= capacity {
            *buf = 0;
            return 0;
        }
        let mut out = 0;
        let mut p = str;
        let end = str.offset(len as isize);
        while p < end {
            if out + 21 > capacity {
                *buf.add(out as usize) = 0;
                return 0;
            }
            if *p != 0 && (*p).is_ascii() {
                let folded = (*spelltab.get()).fold[*p as usize];
                if folded.is_ascii() {
                    *buf.add(out as usize) = folded;
                    out += 1;
                    p = p.add(1);
                    continue;
                }
            }
            let mut c = text_unicode::reovim_text_char_adv(&mut p);
            if c == 0x03a3 || c == 0x03c2 {
                c = if p == end || !is_word(p, w) {
                    0x03c2
                } else {
                    0x03c3
                };
            } else {
                c = fold(c);
            }
            out += unicode::reovim_utf_char2bytes(c, buf.add(out as usize));
        }
        *buf.add(out as usize) = 0;
        1
    }
}
unsafe fn caps(word: *const u8, end: *const u8) -> i32 {
    unsafe {
        let mut p = word;
        while !is_word_without_mid(
            p,
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
        ) {
            if if end.is_null() { *p == 0 } else { p >= end } {
                return 0;
            }
            p = advance(p);
        }
        let c = utf8::reovim_utf_ptr2char(p);
        p = advance(p);
        let first = upper(c);
        let mut all = first;
        let mut second = false;
        while if end.is_null() { *p != 0 } else { p < end } {
            if is_word_without_mid(
                p,
                *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                    .cast::<*mut core::ffi::c_void>(),
            ) {
                if !upper(utf8::reovim_utf_ptr2char(p)) {
                    if second && all {
                        return 0x80;
                    }
                    all = false;
                } else if !all {
                    return 0x80;
                }
                second = true;
            }
            p = advance(p);
        }
        if all {
            4
        } else if first {
            2
        } else {
            0
        }
    }
}
unsafe fn one_cap(word: *const u8, output: *mut u8, up: bool) {
    unsafe {
        let mut p = word;
        let c = text_unicode::reovim_text_char_adv(&mut p);
        let c = if up { capital(c) } else { fold(c) };
        let n = unicode::reovim_utf_char2bytes(c, output);
        text::reovim_text_strlcpy(output.add(n as usize), p, (254 - n) as usize);
    }
}
unsafe fn all_cap(word: *const u8, output: *mut u8) {
    unsafe {
        let mut p = word;
        let mut dst = output;
        while *p != 0 {
            if (*p).is_ascii() {
                let mapped = (*spelltab.get()).capitals[*p as usize];
                if mapped.is_ascii() {
                    if dst.offset_from(output) >= 254 - 21 {
                        break;
                    }
                    *dst = mapped;
                    dst = dst.add(1);
                    p = p.add(1);
                    continue;
                }
            }
            let mut c = text_unicode::reovim_text_char_adv(&mut p);
            if c == 0xdf {
                c = 83;
                if dst.offset_from(output) >= 253 {
                    break;
                }
                *dst = c as u8;
                dst = dst.add(1);
            } else {
                c = capital(c);
            }
            if dst.offset_from(output) >= 254 - 21 {
                break;
            }
            dst = dst.add(unicode::reovim_utf_char2bytes(c, dst) as usize);
        }
        *dst = 0;
    }
}
unsafe fn nofold_length(folded: *mut u8, len: i32, word: *mut u8) -> i32 {
    unsafe {
        let end = folded.offset(len as isize);
        let mut p = folded;
        let mut original = word;
        while p < end
            && *p != 0
            && (*p).is_ascii()
            && (*p.add(1)).is_ascii()
            && *original != 0
            && (*original).is_ascii()
            && (*original.add(1)).is_ascii()
        {
            p = p.add(1);
            original = original.add(1);
        }
        let mut count = 0;
        while p < end {
            count += 1;
            p = advance(p).cast_mut();
        }
        p = original;
        while count > 0 {
            count -= 1;
            p = advance(p).cast_mut();
        }
        p.offset_from(word) as i32
    }
}
unsafe fn make_case(word: *mut u8, out: *mut u8, flags: i32) {
    unsafe {
        if flags & 4 != 0 {
            all_cap(word, out);
        } else if flags & 2 != 0 {
            one_cap(word, out, true);
        } else {
            let n = text::length(word) + 1;
            ptr::copy_nonoverlapping(word, out, n);
        }
    }
}
unsafe fn word_end(start: *mut u8, w: *mut c_void) -> *mut u8 {
    unsafe {
        let mut p = start;
        while *p != 0 && is_word(p, w) {
            p = advance(p).cast_mut();
        }
        p
    }
}
unsafe fn valid_language(value: *const u8) -> bool {
    // SAFETY: caller guarantees `value` is NUL-terminated.
    unsafe { valid_name(value, c".-_,@".as_ptr().cast()) }
}
/// Pure Safe validator for a single `'spellfile'` entry: length in `4..4092`,
/// ends with `.add`, and every byte satisfies `is_fname`.
pub(crate) fn is_valid_spellfile_entry(name: &[u8], is_fname: impl Fn(u8) -> bool) -> bool {
    (4..4092).contains(&name.len()) && name.ends_with(b".add") && name.iter().all(|&b| is_fname(b))
}

unsafe fn valid_file(value: *const u8) -> bool {
    // SAFETY: caller guarantees `value` is NUL-terminated.
    unsafe {
        let mut name = [0; 4096];
        let mut p = value.cast_mut();
        while *p != 0 {
            let n = copy_option_part(
                &mut p,
                name.as_mut_ptr(),
                4096,
                c",".as_ptr().cast_mut().cast(),
            );
            if !is_valid_spellfile_entry(&name[..n], |b| text_fname(b.into())) {
                return false;
            }
        }
        true
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{unsafe{$inner($($a),*)}}
};}
export!(reovim_spell_character_type,character_type,(c:i32)->i32);
export!(reovim_spell_camel,camel,(s:*mut u8,w:*mut c_void,r:*mut bool)->*mut u8);
/// # Safety
/// Flags obey the Native spelling bit layout.
pub extern "C" fn reovim_spell_valid_case(word: i32, tree: i32) -> bool {
    valid_case(word, tree)
}
export!(reovim_spell_check_window,check_window,(w:*mut c_void)->bool);
export!(reovim_spell_no_check,no_spell,(w:*mut c_void)->bool);
export!(reovim_spell_cat_line,cat_line,(b:*mut u8,l:*mut u8,n:i32)->());
export!(reovim_spell_encoding,encoding,()->*mut u8);
export!(reovim_spell_byte_in,byte_in_string,(s:*mut u8,n:i32)->bool);
export!(reovim_spell_table_clear,clear_table,(t:*mut Table)->());
export!(reovim_spell_table_init,initialize_table,()->());
export!(reovim_spell_isword,is_word,(p:*const u8,w:*const c_void)->bool);
export!(reovim_spell_isword_nmw,is_word_without_mid,(p:*const u8,w:*const c_void)->bool);
export!(reovim_spell_word_class,word_class,(c:i32,w:*const c_void)->bool);
export!(reovim_spell_isword_wide,wide_word,(p:*const i32,w:*const c_void)->bool);
export!(reovim_spell_casefold,casefold,(w:*const c_void,p:*const u8,n:i32,b:*mut u8,z:i32)->i32);
export!(reovim_spell_caps,caps,(w:*const u8,e:*const u8)->i32);
export!(reovim_spell_onecap,one_cap,(p:*const u8,b:*mut u8,u:bool)->());
export!(reovim_spell_allcap,all_cap,(p:*const u8,b:*mut u8)->());
export!(reovim_spell_nofold_length,nofold_length,(p:*mut u8,n:i32,w:*mut u8)->i32);
export!(reovim_spell_make_case,make_case,(p:*mut u8,b:*mut u8,f:i32)->());
export!(reovim_spell_word_end,word_end,(p:*mut u8,w:*mut c_void)->*mut u8);
export!(reovim_spell_valid_language,valid_language,(p:*const u8)->bool);
export!(reovim_spell_valid_file,valid_file,(p:*const u8)->bool);

/// Pure Safe Rust check for whether `codepoint` (`> 0`) appears in UTF-8 byte slice `haystack`
/// (equivalent to `vim_strchr(haystack, codepoint) != NULL`).
pub fn utf8_contains_codepoint(haystack: &[u8], codepoint: i32) -> bool {
    if codepoint <= 0 {
        return false;
    }
    if codepoint < 128 {
        return haystack.contains(&(codepoint as u8));
    }
    let Ok(ch) = char::try_from(codepoint as u32) else {
        return false;
    };
    let mut buf = [0u8; 4];
    let needle = ch.encode_utf8(&mut buf).as_bytes();
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod spell_characters_safe_tests {
    use super::{reovim_spell_valid_case, utf8_contains_codepoint};

    #[test]
    fn spell_valid_case_enforces_keepcase_and_allcap_rules() {
        assert!(reovim_spell_valid_case(0, 0));
        assert!(reovim_spell_valid_case(0x01, 0x01));
        assert!(!reovim_spell_valid_case(0, 0x04));
    }

    #[test]
    fn utf8_contains_codepoint_matches_ascii_and_multibyte_chars() {
        let s = "abcé한🦀".as_bytes();
        assert!(utf8_contains_codepoint(s, i32::from(b'a')));
        assert!(utf8_contains_codepoint(s, i32::from(b'c')));
        assert!(utf8_contains_codepoint(s, 'é' as i32));
        assert!(utf8_contains_codepoint(s, '한' as i32));
        assert!(utf8_contains_codepoint(s, '🦀' as i32));
        assert!(!utf8_contains_codepoint(s, i32::from(b'z')));
        assert!(!utf8_contains_codepoint(s, '글' as i32));
        assert!(!utf8_contains_codepoint(s, 0));
        assert!(!utf8_contains_codepoint(s, -1));
        assert!(!utf8_contains_codepoint(s, 0xD800));
        assert!(!utf8_contains_codepoint(b"", i32::from(b'a')));

        let is_ascii_fname = |b: u8| b.is_ascii_alphanumeric() || b == b'.' || b == b'_';
        assert!(super::is_valid_spellfile_entry(
            b"en.utf8.add",
            is_ascii_fname
        ));
        assert!(!super::is_valid_spellfile_entry(b"en.txt", is_ascii_fname));
        assert!(!super::is_valid_spellfile_entry(b"a.a", is_ascii_fname));
        assert!(!super::is_valid_spellfile_entry(
            b"bad name.add",
            is_ascii_fname
        ));
    }
}
