//! SAL/SOFO phonetic rules retain dictionary ordering and Native output bounds.
use crate::{
    spell_characters::{self as characters, OFF_B_LANGP, OFF_B_P_SPL, OFF_W_P_SPELL},
    spell_models::{Language, SalItem, Slang},
    upcalls::reovim_upcall_l3_curwin_ptr as curwin_ptr,
};
use core::{ffi::c_void, ptr};
use reovim_base::{allocation, garray::GArray, text, unicode, utf8};
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn window() -> *mut c_void {
    unsafe { *curwin_ptr() }
}
unsafe fn class(c: i32) -> i32 {
    unsafe { characters::class(c) }
}
unsafe fn word_wide(p: *const i32) -> bool {
    unsafe { characters::reovim_spell_isword_wide(p, window()) }
}
unsafe fn char_advance(p: &mut *const u8) -> i32 {
    unsafe {
        let (length, code) = utf8::decode_with_length(*p);
        let length = if **p == 0 { 0 } else { length };
        *p = (*p).add(length);
        code
    }
}
unsafe fn sofo(p: *mut Slang, input: *const u8, res: *mut u8) {
    unsafe {
        let mut ri = 0;
        let mut previous = 0;
        let mut s = input;
        while *s != 0 {
            let mut c = char_advance(&mut s);
            if class(c) == 0 {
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
/// Pure Safe Rust check for whether `bytes` contains the phonetic `"^^"` marker.
pub fn contains_double_caret(bytes: &[u8]) -> bool {
    bytes.windows(2).any(|w| w == b"^^")
}
// Both rule searches compare the same two leading scalars before the remaining tail.
/// Pure Safe Rust check that the trailing scalars (`[1..]`) of a SAL rule lead match `word`.
#[inline]
pub fn sal_lead_tail_matches(word: &[i32], lead: &[i32]) -> bool {
    word.len() >= lead.len() && (lead.len() <= 1 || word[1..lead.len()] == lead[1..])
}
unsafe fn sal(slang: *mut Slang, input: *const u8, res: *mut u8) {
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
                if class(c) == 0 {
                    if white {
                        continue;
                    }
                    c = 32;
                    white = true;
                } else {
                    white = false;
                    if !characters::reovim_spell_isword_nmw(start, window()) {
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
                    if !sal_lead_tail_matches(&wide[i..], core::slice::from_raw_parts(ws, k)) {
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
                            && (i == 0 || !(*word.add(i - 1) == 32 || word_wide(word.add(i - 1))))
                            && (*s.add(1) != b'$' || !word_wide(word.add(i + k0))))
                        || (*s == b'$'
                            && i > 0
                            && word_wide(word.add(i - 1))
                            && !word_wide(word.add(i + k0)));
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
                            if !sal_lead_tail_matches(
                                &wide[i + k - 1..],
                                core::slice::from_raw_parts(ws, k0),
                            ) {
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
                            if (*s == 0 || (*s == b'$' && !word_wide(word.add(i + k0))))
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
                    p0 = i32::from(sal_rules_has_followup(
                        core::ffi::CStr::from_ptr(s.cast()).to_bytes(),
                    ));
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
                        if contains_double_caret(core::ffi::CStr::from_ptr(s.cast()).to_bytes()) {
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
unsafe fn fold(p: *mut Slang, input: *mut u8, folded: bool, res: *mut u8) {
    unsafe {
        if (*p).sl_sofo {
            sofo(p, input, res);
        } else {
            let mut scratch = [0u8; 254];
            let word = if folded {
                input
            } else {
                characters::reovim_spell_casefold(
                    window(),
                    input,
                    text::length(input) as i32,
                    scratch.as_mut_ptr(),
                    254,
                );
                scratch.as_mut_ptr()
            };
            sal(p, word, res);
        }
    }
}
unsafe fn eval(word: *const u8) -> *mut u8 {
    unsafe {
        let w = window();
        let syn = characters::syntax(w);
        if *field::<i32>(w, OFF_W_P_SPELL) != 0 && **field::<*const u8>(syn, OFF_B_P_SPL) != 0 {
            let languages = field::<GArray>(syn, OFF_B_LANGP);
            let mut i = 0;
            while i < (*languages).len {
                let language = (*languages).data.cast::<Language>().add(i as usize);
                let p = (*language).lp_slang;
                if (*p).sl_sal.len > 0 {
                    let mut sound = [0u8; 254];
                    fold(p, word.cast_mut(), false, sound.as_mut_ptr());
                    return allocation::reovim_xstrdup(sound.as_ptr());
                }
                i += 1;
            }
        }
        allocation::reovim_xstrdup(word)
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Input dictionary/rule records and buffers obey the original Native spell contract.
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{unsafe{$inner($($a),*)}}
};}
export!(reovim_spell_phonetic_sofo,sofo,(p:*mut Slang,w:*const u8,r:*mut u8)->());
export!(reovim_spell_phonetic_sal,sal,(p:*mut Slang,w:*const u8,r:*mut u8)->());
export!(reovim_spell_phonetic_fold,fold,(p:*mut Slang,w:*mut u8,f:bool,r:*mut u8)->());
export!(reovim_spell_phonetic_eval,eval,(w:*const u8)->*mut u8);

/// Pure Safe Rust check for whether a SAL rule suffix contains the `<` follow-up directive.
pub fn sal_rules_has_followup(rules: &[u8]) -> bool {
    rules.contains(&b'<')
}

#[cfg(test)]
mod spell_phonetic_safe_tests {
    use super::{sal_lead_tail_matches, sal_rules_has_followup};

    #[test]
    fn sal_rules_has_followup_detects_angle_bracket() {
        assert!(sal_rules_has_followup(b"<"));
        assert!(sal_rules_has_followup(b"abc<def"));
        assert!(!sal_rules_has_followup(b"abc>def"));
        assert!(!sal_rules_has_followup(b""));
    }

    #[test]
    fn sal_lead_tail_matches_handles_lengths_and_mismatches() {
        assert!(sal_lead_tail_matches(&[1, 2, 3], &[]));
        assert!(sal_lead_tail_matches(&[99, 2, 3], &[1]));
        assert!(sal_lead_tail_matches(&[99, 2, 3, 4], &[1, 2, 3]));
        assert!(!sal_lead_tail_matches(&[1, 9, 3], &[1, 2, 3]));
        assert!(!sal_lead_tail_matches(&[1, 2, 9], &[1, 2, 3]));
        assert!(!sal_lead_tail_matches(&[1, 2], &[1, 2, 3]));
    }
}
