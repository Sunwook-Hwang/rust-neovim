//! Word characters, capitalization and spelling copies retain dictionary case tables.
use crate::{garray::GArray, grapheme, options, text, text_unicode, unicode, utf8, value::mbyte};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct Table {
    pub word: [bool; 256],
    pub upper: [bool; 256],
    pub fold: [u8; 256],
    pub capitals: [u8; 256],
}
#[repr(C)]
pub struct CharacterHost {
    pub mbyte: *const mbyte::MbyteHost,
    pub options: *const options::OptionHost,
    pub table: *mut Table,
    pub initialized: *mut bool,
    pub window: *mut *mut c_void,
    pub buffer: *mut *mut c_void,
    pub offsets: [usize; 8],
    pub encoding: *mut *mut u8,
    pub text: *const crate::value::expression::text::TextHost,
    pub arabic: *const i32,
    pub bidi: *const i32,
    pub breaks: grapheme::Break,
    pub property: unicode::Property,
    pub decomposition: text_unicode::Decompose,
    pub folding: i32,
}
unsafe fn field<T>(p: *const c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast_mut().cast() }
}
pub(super) unsafe fn syntax(h: &CharacterHost, w: *const c_void) -> *mut c_void {
    unsafe { *field(w, h.offsets[0]) }
}
pub(super) unsafe fn advance(h: &CharacterHost, p: *const u8) -> *const u8 {
    unsafe {
        p.add(
            grapheme::reovim_cluster_len(p, 0, false, h.breaks, *h.arabic != 0 && *h.bidi == 0)
                as usize,
        )
    }
}
pub(super) unsafe fn upper(h: &CharacterHost, c: i32) -> bool {
    unsafe {
        if c >= 128 {
            mbyte::reovim_mb_isupper(c, h.mbyte)
        } else {
            (*h.table).upper[c as usize]
        }
    }
}
unsafe fn fold(h: &CharacterHost, c: i32) -> i32 {
    unsafe {
        if c >= 128 {
            text_unicode::reovim_text_fold(c, h.folding, h.decomposition)
        } else {
            (*h.table).fold[c as usize].into()
        }
    }
}
pub(super) unsafe fn capital(h: &CharacterHost, c: i32) -> i32 {
    unsafe {
        if c >= 128 {
            mbyte::reovim_mb_toupper(c, h.mbyte)
        } else {
            (*h.table).capitals[c as usize].into()
        }
    }
}
unsafe fn character_type(h: &CharacterHost, c: i32) -> i32 {
    unsafe {
        if (48..=57).contains(&c) {
            2
        } else if upper(h, c) {
            1
        } else {
            0
        }
    }
}
unsafe fn word_class(h: &CharacterHost, class: i32, w: *const c_void) -> bool {
    unsafe {
        if *field::<i32>(syntax(h, w), h.offsets[6]) != 0 {
            class == 2 || class == 0x2800
        } else {
            class >= 2 && class != 0x2070 && class != 0x2080 && class != 3
        }
    }
}
pub(super) unsafe fn class(h: &CharacterHost, c: i32) -> i32 {
    unsafe { unicode::reovim_utf_class(c, field(*h.buffer, h.offsets[7]), h.property) }
}
unsafe fn is_word(h: &CharacterHost, p: *const u8, w: *const c_void) -> bool {
    unsafe {
        let s = syntax(h, w);
        let mid = field::<bool>(s, h.offsets[4]);
        if (*p).is_ascii() && !*mid.add(*p as usize) {
            return (*h.table).word[*p as usize];
        }
        let decoded = crate::render::decode_bounded(p, usize::MAX).unwrap();
        let l = if *p == 0 {
            0
        } else {
            grapheme::decoded_cluster::<false>(
                p,
                usize::MAX,
                decoded,
                h.breaks,
                *h.arabic != 0 && *h.bidi == 0,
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
                let m = *field::<*const u8>(s, h.offsets[5]);
                !m.is_null() && !text_unicode::reovim_text_strchr(m, c).is_null()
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
            word_class(h, class(h, c), w)
        } else {
            (*h.table).word[c as usize]
        }
    }
}
unsafe fn is_word_without_mid(h: &CharacterHost, p: *const u8, w: *const c_void) -> bool {
    unsafe {
        let c = utf8::reovim_utf_ptr2char(p);
        if c > 255 {
            word_class(h, class(h, c), w)
        } else {
            (*h.table).word[c as usize]
        }
    }
}
unsafe fn wide_word(h: &CharacterHost, p: *const i32, w: *const c_void) -> bool {
    unsafe {
        let s = syntax(h, w);
        let mid = if *p < 256 {
            *field::<bool>(s, h.offsets[4]).add(*p as usize)
        } else {
            let m = *field::<*const u8>(s, h.offsets[5]);
            !m.is_null() && !text_unicode::reovim_text_strchr(m, *p).is_null()
        };
        let next = if mid { p.add(1) } else { p };
        if *next > 255 {
            word_class(h, class(h, *next), w)
        } else {
            (*h.table).word[*next as usize]
        }
    }
}
unsafe fn camel(h: &CharacterHost, start: *mut u8, w: *mut c_void, result: *mut bool) -> *mut u8 {
    unsafe {
        *result = false;
        if *start == 0 {
            return start;
        }
        let c = utf8::reovim_utf_ptr2char(start);
        let mut end = advance(h, start);
        let mut previous = -1;
        let mut last = character_type(h, c);
        while *end != 0 && is_word(h, end, w) {
            let current = character_type(h, utf8::reovim_utf_ptr2char(end));
            if previous == 1 && last == 1 && current == 0 {
                *result = true;
                end = end.sub(mbyte::reovim_utf_head_off(start, end.sub(1), h.mbyte) as usize + 1);
                break;
            } else if (current == 1 && last == 0)
                || (current != last && (current == 2 || last == 2))
            {
                *result = true;
                break;
            }
            previous = last;
            last = current;
            end = advance(h, end);
        }
        end.cast_mut()
    }
}
pub(super) fn valid_case(word: i32, tree: i32) -> bool {
    (word == 4 && tree & 0x40 == 0) || (tree & (4 | 0x80) == 0 && (tree & 2 == 0 || word & 2 != 0))
}
unsafe fn check_window(h: &CharacterHost, w: *mut c_void) -> bool {
    unsafe {
        if *field::<i32>(w, h.offsets[1]) == 0 {
            return false;
        }
        let s = syntax(h, w);
        let language = *field::<*const u8>(s, h.offsets[2]);
        if *language == 0 {
            return false;
        }
        let a = &*field::<GArray>(s, h.offsets[3]);
        a.len > 0 && !a.data.cast::<*const c_void>().read().is_null()
    }
}
pub(crate) unsafe extern "C-unwind" fn no_spell_error() {
    unsafe {
        crate::message::emsg(c"E756: Spell checking is not possible".as_ptr().cast());
    }
}
unsafe fn no_spell(h: &CharacterHost, w: *mut c_void) -> bool {
    unsafe {
        if *field::<i32>(w, h.offsets[1]) == 0
            || **field::<*const u8>(syntax(h, w), h.offsets[2]) == 0
            || (*field::<GArray>(syntax(h, w), h.offsets[3])).len == 0
        {
            no_spell_error();
            true
        } else {
            false
        }
    }
}
unsafe fn cat_line(_h: &CharacterHost, buf: *mut u8, line: *mut u8, max: i32) {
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
pub(super) unsafe fn encoding(h: &CharacterHost) -> *mut u8 {
    unsafe {
        let p = *h.encoding;
        if text::length(p) < 60 && core::ffi::CStr::from_ptr(p.cast()).to_bytes() != b"iso-8859-15"
        {
            p
        } else {
            c"latin1".as_ptr().cast_mut().cast()
        }
    }
}
unsafe fn byte_in_string(_h: &CharacterHost, p: *mut u8, n: i32) -> bool {
    unsafe extern "C" {
        fn strchr(text: *const u8, byte: i32) -> *mut u8;
    }
    unsafe {
        let first = *p;
        first != 0
            && (i32::from(first) == n || ((1..=255).contains(&n) && !strchr(p.add(1), n).is_null()))
    }
}
unsafe fn clear_table(_h: &CharacterHost, t: *mut Table) {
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
unsafe fn initialize_table(h: &CharacterHost) {
    unsafe {
        *h.initialized = false;
        clear_table(h, h.table);
        for i in 128..256 {
            let f = fold(h, i as i32);
            let u = mbyte::reovim_mb_toupper(i as i32, h.mbyte);
            (*h.table).upper[i] = mbyte::reovim_mb_isupper(i as i32, h.mbyte);
            (*h.table).word[i] = (*h.table).upper[i] || mbyte::reovim_mb_islower(i as i32, h.mbyte);
            (*h.table).fold[i] = if f < 256 { f as u8 } else { i as u8 };
            (*h.table).capitals[i] = if u < 256 { u as u8 } else { i as u8 };
        }
    }
}
unsafe fn casefold(
    h: &CharacterHost,
    w: *const c_void,
    str: *const u8,
    len: i32,
    buf: *mut u8,
    capacity: i32,
) -> i32 {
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
                let folded = (*h.table).fold[*p as usize];
                if folded.is_ascii() {
                    *buf.add(out as usize) = folded;
                    out += 1;
                    p = p.add(1);
                    continue;
                }
            }
            let mut c = text_unicode::reovim_text_char_adv(&mut p);
            if c == 0x03a3 || c == 0x03c2 {
                c = if p == end || !is_word(h, p, w) {
                    0x03c2
                } else {
                    0x03c3
                };
            } else {
                c = fold(h, c);
            }
            out += unicode::reovim_utf_char2bytes(c, buf.add(out as usize));
        }
        *buf.add(out as usize) = 0;
        1
    }
}
unsafe fn caps(h: &CharacterHost, word: *const u8, end: *const u8) -> i32 {
    unsafe {
        let mut p = word;
        while !is_word_without_mid(h, p, *h.window) {
            if if end.is_null() { *p == 0 } else { p >= end } {
                return 0;
            }
            p = advance(h, p);
        }
        let c = utf8::reovim_utf_ptr2char(p);
        p = advance(h, p);
        let first = upper(h, c);
        let mut all = first;
        let mut second = false;
        while if end.is_null() { *p != 0 } else { p < end } {
            if is_word_without_mid(h, p, *h.window) {
                if !upper(h, utf8::reovim_utf_ptr2char(p)) {
                    if second && all {
                        return 0x80;
                    }
                    all = false;
                } else if !all {
                    return 0x80;
                }
                second = true;
            }
            p = advance(h, p);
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
unsafe fn one_cap(h: &CharacterHost, word: *const u8, output: *mut u8, up: bool) {
    unsafe {
        let mut p = word;
        let c = text_unicode::reovim_text_char_adv(&mut p);
        let c = if up { capital(h, c) } else { fold(h, c) };
        let n = unicode::reovim_utf_char2bytes(c, output);
        text::reovim_text_strlcpy(output.add(n as usize), p, (254 - n) as usize);
    }
}
unsafe fn all_cap(h: &CharacterHost, word: *const u8, output: *mut u8) {
    unsafe {
        let mut p = word;
        let mut dst = output;
        while *p != 0 {
            if (*p).is_ascii() {
                let mapped = (*h.table).capitals[*p as usize];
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
                c = capital(h, c);
            }
            if dst.offset_from(output) >= 254 - 21 {
                break;
            }
            dst = dst.add(unicode::reovim_utf_char2bytes(c, dst) as usize);
        }
        *dst = 0;
    }
}
unsafe fn nofold_length(h: &CharacterHost, folded: *mut u8, len: i32, word: *mut u8) -> i32 {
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
            p = advance(h, p).cast_mut();
        }
        p = original;
        while count > 0 {
            count -= 1;
            p = advance(h, p).cast_mut();
        }
        p.offset_from(word) as i32
    }
}
unsafe fn make_case(h: &CharacterHost, word: *mut u8, out: *mut u8, flags: i32) {
    unsafe {
        if flags & 4 != 0 {
            all_cap(h, word, out);
        } else if flags & 2 != 0 {
            one_cap(h, word, out, true);
        } else {
            let n = text::length(word) + 1;
            ptr::copy_nonoverlapping(word, out, n);
        }
    }
}
unsafe fn word_end(h: &CharacterHost, start: *mut u8, w: *mut c_void) -> *mut u8 {
    unsafe {
        let mut p = start;
        while *p != 0 && is_word(h, p, w) {
            p = advance(h, p).cast_mut();
        }
        p
    }
}
unsafe fn valid_language(h: &CharacterHost, value: *const u8) -> bool {
    unsafe { options::reovim_valid_name(value, c".-_,@".as_ptr().cast(), h.options) }
}
unsafe fn valid_file(h: &CharacterHost, value: *const u8) -> bool {
    unsafe {
        let mut name = [0; 4096];
        let mut p = value.cast_mut();
        while *p != 0 {
            let n = options::reovim_copy_option_part(
                &mut p,
                name.as_mut_ptr(),
                4096,
                c",".as_ptr().cast_mut().cast(),
                h.options,
            );
            if !(4..4092).contains(&n) || &name[n - 4..n] != b".add" {
                return false;
            }
            let mut s = name.as_ptr();
            while *s != 0 {
                if !text::reovim_text_fname((*s).into(), (*h.text).chartab) {
                    return false;
                }
                s = s.add(1);
            }
        }
        true
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const CharacterHost)->$r{unsafe{$inner(&*host,$($a),*)}}
};}
export!(reovim_spell_character_type,character_type,(c:i32)->i32);
export!(reovim_spell_camel,camel,(s:*mut u8,w:*mut c_void,r:*mut bool)->*mut u8);
/// # Safety
/// Flags obey the Native spelling bit layout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_valid_case(word: i32, tree: i32) -> bool {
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
crate::foundations::layout!(
    reovim_spell_character_layout,
    CharacterHost {
        mbyte,
        options,
        table,
        initialized,
        window,
        buffer,
        offsets,
        encoding,
        text,
        arabic,
        bidi,
        breaks,
        property,
        decomposition,
        folding
    },
    Table {
        word,
        upper,
        fold,
        capitals
    }
);
