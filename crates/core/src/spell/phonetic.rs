//! SAL/SOFO phonetic rules retain dictionary ordering and Native output bounds.
use super::{
    characters,
    dictionary::DictionaryHost,
    models::{Language, SalItem, Slang},
};
use crate::{allocation, text, text_unicode, unicode};
use core::{ffi::c_void, ptr};
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn window(h: &DictionaryHost) -> *mut c_void {
    unsafe { *(*h.characters).window }
}
unsafe fn class(h: &DictionaryHost, c: i32) -> i32 {
    unsafe { characters::class(&*h.characters, c) }
}
unsafe fn word_wide(h: &DictionaryHost, p: *const i32) -> bool {
    unsafe { characters::reovim_spell_isword_wide(p, window(h), h.characters) }
}
unsafe fn char_advance(p: &mut *const u8) -> i32 {
    unsafe {
        let (length, code) = crate::utf8::decode_with_length(*p);
        let length = if **p == 0 { 0 } else { length };
        *p = (*p).add(length);
        code
    }
}
unsafe fn sofo(h: &DictionaryHost, p: *mut Slang, input: *const u8, res: *mut u8) {
    unsafe {
        let mut ri = 0;
        let mut previous = 0;
        let mut s = input;
        while *s != 0 {
            let mut c = char_advance(&mut s);
            if class(h, c) == 0 {
                c = 32;
            } else if c < 256 {
                c = (*p).sl_sal_first[c as usize];
            } else {
                let mut list = *(*p)
                    .sl_sal
                    .data
                    .cast::<*const i32>()
                    .add((c & 255) as usize);
                if list.is_null() {
                    c = 0;
                } else {
                    loop {
                        if *list == 0 {
                            c = 0;
                            break;
                        }
                        if *list == c {
                            c = *list.add(1);
                            break;
                        }
                        list = list.add(2);
                    }
                }
            }
            if c != 0 && c != previous {
                ri += unicode::reovim_utf_char2bytes(c, res.add(ri)) as usize;
                if ri + 21 > 254 {
                    break;
                }
                previous = c;
            }
        }
        *res.add(ri) = 0;
    }
}
unsafe extern "C" {
    fn strstr(a: *const u8, b: *const u8) -> *mut u8;
}
// Both rule searches compare the same two leading scalars before the remaining tail.
#[inline]
unsafe fn lead_matches(word: *const i32, lead: *const i32, len: usize) -> bool {
    unsafe {
        if len > 1 && *word.add(1) != *lead.add(1) {
            return false;
        }
        for j in 2..len {
            if *word.add(j) != *lead.add(j) {
                return false;
            }
        }
        true
    }
}
unsafe fn sal(h: &DictionaryHost, slang: *mut Slang, input: *const u8, res: *mut u8) {
    unsafe {
        let mut wide = [0i32; 254];
        let word = wide.as_mut_ptr();
        let mut white = false;
        let mut wordlen = 0usize;
        let mut source = input;
        while *source != 0 {
            let start = source;
            let mut c = char_advance(&mut source);
            if (*slang).sl_rem_accents {
                if class(h, c) == 0 {
                    if white {
                        continue;
                    }
                    c = 32;
                    white = true;
                } else {
                    white = false;
                    if !characters::reovim_spell_isword_nmw(start, window(h), h.characters) {
                        continue;
                    }
                }
            }
            *word.add(wordlen) = c;
            wordlen += 1;
        }
        *word.add(wordlen) = 0;
        let rules = (*slang).sl_sal.data.cast::<SalItem>();
        let mut output = [0i32; 254];
        let wres = output.as_mut_ptr();
        let mut k = 0usize;
        let mut p0 = -333i32;
        let mut i = 0usize;
        let mut reslen = 0usize;
        let mut z = 0;
        while *word.add(i) != 0 {
            let mut c = *word.add(i);
            let first = (*slang).sl_sal_first[(c & 255) as usize];
            let mut z0 = 0;
            if first >= 0 {
                for n in first as usize.. {
                    let rule = rules.add(n);
                    let mut ws = (*rule).sm_lead_w;
                    if (*ws & 255) != (c & 255) || *ws == 0 {
                        break;
                    }
                    if c != *ws {
                        continue;
                    }
                    k = (*rule).sm_leadlen as usize;
                    if !lead_matches(word.add(i), ws, k) {
                        continue;
                    }
                    let mut pf = (*rule).sm_oneof_w;
                    if !pf.is_null() {
                        while *pf != 0 && *pf != *word.add(i + k) {
                            pf = pf.add(1);
                        }
                        if *pf == 0 {
                            continue;
                        }
                        k += 1;
                    }
                    let mut s = (*rule).sm_rules;
                    let mut priority = 5;
                    p0 = i32::from(*s);
                    let mut k0 = k;
                    while *s == b'-' && k > 1 {
                        k -= 1;
                        s = s.add(1);
                    }
                    if *s == b'<' {
                        s = s.add(1);
                    }
                    if (*s).is_ascii_digit() {
                        priority = i32::from(*s) - 48;
                        s = s.add(1);
                    }
                    if *s == b'^' && *s.add(1) == b'^' {
                        s = s.add(1);
                    }
                    let applies = *s == 0
                        || (*s == b'^'
                            && (i == 0
                                || !(*word.add(i - 1) == 32 || word_wide(h, word.add(i - 1))))
                            && (*s.add(1) != b'$' || !word_wide(h, word.add(i + k0))))
                        || (*s == b'$'
                            && i > 0
                            && word_wide(h, word.add(i - 1))
                            && !word_wide(h, word.add(i + k0)));
                    if !applies {
                        continue;
                    }
                    let c0 = *word.add(i + k - 1);
                    let mut n0 = (*slang).sl_sal_first[(c0 & 255) as usize];
                    if (*slang).sl_followup && k > 1 && n0 >= 0 && p0 != 45 && *word.add(i + k) != 0
                    {
                        for next_index in n0 as usize.. {
                            n0 = next_index as i32;
                            let next = rules.add(next_index);
                            ws = (*next).sm_lead_w;
                            if (*ws & 255) != (c0 & 255) {
                                break;
                            }
                            if c0 != *ws {
                                continue;
                            }
                            k0 = (*next).sm_leadlen as usize;
                            if !lead_matches(word.add(i + k - 1), ws, k0) {
                                continue;
                            }
                            k0 += k - 1;
                            pf = (*next).sm_oneof_w;
                            if !pf.is_null() {
                                while *pf != 0 && *pf != *word.add(i + k0) {
                                    pf = pf.add(1);
                                }
                                if *pf == 0 {
                                    continue;
                                }
                                k0 += 1;
                            }
                            p0 = 5;
                            s = (*next).sm_rules;
                            while *s == b'-' {
                                s = s.add(1);
                            }
                            if *s == b'<' {
                                s = s.add(1);
                            }
                            if (*s).is_ascii_digit() {
                                p0 = i32::from(*s) - 48;
                                s = s.add(1);
                            }
                            if (*s == 0 || (*s == b'$' && !word_wide(h, word.add(i + k0))))
                                && k0 != k
                                && p0 >= priority
                            {
                                break;
                            }
                        }
                        if p0 >= priority
                            && (*(*rules.add(n0 as usize)).sm_lead_w & 255) == (c0 & 255)
                        {
                            continue;
                        }
                    }
                    ws = (*rule).sm_to_w;
                    s = (*rule).sm_rules;
                    p0 = i32::from(!text_unicode::reovim_text_strchr(s, 60).is_null());
                    if p0 == 1 && z == 0 {
                        if reslen > 0
                            && !ws.is_null()
                            && *ws != 0
                            && (*wres.add(reslen - 1) == c || *wres.add(reslen - 1) == *ws)
                        {
                            reslen -= 1;
                        }
                        z0 = 1;
                        z = 1;
                        k0 = 0;
                        if !ws.is_null() {
                            while *ws != 0 && *word.add(i + k0) != 0 {
                                *word.add(i + k0) = *ws;
                                k0 += 1;
                                ws = ws.add(1);
                            }
                        }
                        // Overlap is intentional; wordlen remains the original Native bound.
                        if k > k0 {
                            ptr::copy(word.add(i + k), word.add(i + k0), wordlen - (i + k) + 1);
                        }
                        c = *word.add(i);
                    } else {
                        i += k - 1;
                        z = 0;
                        if !ws.is_null() {
                            while *ws != 0 && *ws.add(1) != 0 && reslen < 254 {
                                if reslen == 0 || *wres.add(reslen - 1) != *ws {
                                    *wres.add(reslen) = *ws;
                                    reslen += 1;
                                }
                                ws = ws.add(1);
                            }
                        }
                        c = if ws.is_null() { 0 } else { *ws };
                        if !strstr(s.cast(), c"^^".as_ptr().cast()).is_null() {
                            if c != 0 && reslen < 254 {
                                *wres.add(reslen) = c;
                                reslen += 1;
                            }
                            ptr::copy(word.add(i + 1), word, wordlen - (i + 1) + 1);
                            i = 0;
                            z0 = 1;
                        }
                    }
                    break;
                }
            } else if matches!(c, 9 | 32) {
                c = 32;
                k = 1;
            }
            if z0 == 0 {
                if k != 0
                    && p0 == 0
                    && reslen < 254
                    && c != 0
                    && (!(*slang).sl_collapse || reslen == 0 || *wres.add(reslen - 1) != c)
                {
                    *wres.add(reslen) = c;
                    reslen += 1;
                }
                i += 1;
                z = 0;
                k = 0;
            }
        }
        let mut len = 0;
        for n in 0..reslen {
            len += unicode::reovim_utf_char2bytes(*wres.add(n), res.add(len)) as usize;
            if len + 21 > 254 {
                break;
            }
        }
        *res.add(len) = 0;
    }
}
unsafe fn fold(h: &DictionaryHost, p: *mut Slang, input: *mut u8, folded: bool, res: *mut u8) {
    unsafe {
        if (*p).sl_sofo {
            sofo(h, p, input, res);
        } else {
            let mut scratch = [0u8; 254];
            let word = if folded {
                input
            } else {
                characters::reovim_spell_casefold(
                    window(h),
                    input,
                    text::length(input) as i32,
                    scratch.as_mut_ptr(),
                    254,
                    h.characters,
                );
                scratch.as_mut_ptr()
            };
            sal(h, p, word, res);
        }
    }
}
unsafe fn eval(h: &DictionaryHost, word: *const u8) -> *mut u8 {
    unsafe {
        let c = &*h.characters;
        let w = window(h);
        let syn = characters::syntax(c, w);
        if *field::<i32>(w, c.offsets[1]) != 0 && **field::<*const u8>(syn, c.offsets[2]) != 0 {
            let languages = field::<crate::garray::GArray>(syn, c.offsets[3]);
            let mut i = 0;
            while i < (*languages).len {
                let language = (*languages).data.cast::<Language>().add(i as usize);
                let p = (*language).lp_slang;
                if (*p).sl_sal.len > 0 {
                    let mut sound = [0u8; 254];
                    fold(h, p, word.cast_mut(), false, sound.as_mut_ptr());
                    return allocation::reovim_xstrdup(sound.as_ptr(), h.allocation);
                }
                i += 1;
            }
        }
        allocation::reovim_xstrdup(word, h.allocation)
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Input dictionary/rule records and buffers obey the original Native spell contract.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const DictionaryHost)->$r{unsafe{$inner(&*host,$($a),*)}}
};}
export!(reovim_spell_phonetic_sofo,sofo,(p:*mut Slang,w:*const u8,r:*mut u8)->());
export!(reovim_spell_phonetic_sal,sal,(p:*mut Slang,w:*const u8,r:*mut u8)->());
export!(reovim_spell_phonetic_fold,fold,(p:*mut Slang,w:*mut u8,f:bool,r:*mut u8)->());
export!(reovim_spell_phonetic_eval,eval,(w:*const u8)->*mut u8);
