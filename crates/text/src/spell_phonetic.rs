//! SAL/SOFO phonetic rules retain dictionary ordering and Native output bounds.
use crate::spell_characters::class;
use crate::spell_dictionary::field;
use crate::spell_output::window;
use crate::{
    spell_characters::{self as characters, OFF_B_LANGP, OFF_B_P_SPL, OFF_W_P_SPELL},
    spell_models::{Language, SalTable, Slang},
};
use core::ffi::CStr;
use reovim_base::{allocation, garray::GArray, text, unicode, utf8};

/// Pure Safe Rust SOFO soundfolding from `input` into NUL-terminated `res`.
pub fn sofo_bytes(
    slang: &Slang,
    mut input: &[u8],
    res: &mut [u8; 254],
    char_class: impl Fn(i32) -> i32,
) {
    let sofo_map = match &slang.sl_sal {
        SalTable::Sofo(map) => Some(map),
        _ => None,
    };
    let mut ri = 0usize;
    let mut previous = 0i32;
    while !input.is_empty() {
        let (step, mut c) = utf8::decode_with_length_slice(input);
        input = &input[step.max(1).min(input.len())..];
        if char_class(c) == 0 {
            c = 32;
        } else if (0..256).contains(&c) {
            c = slang.sl_sal_first[c as usize];
        } else {
            c = sofo_map.and_then(|m| m.get(&c).copied()).unwrap_or(0);
        }
        if c != 0 && c != previous {
            ri += unicode::char2bytes_slice(c, &mut res[ri..]);
            if ri + 21 > 254 {
                break;
            }
            previous = c;
        }
    }
    res[ri] = 0;
}

unsafe fn sofo(p: *mut Slang, input: *const u8, res: *mut u8) {
    // SAFETY: Caller passes a live `Slang`, NUL-terminated `input`, and writable 254-byte `res`.
    unsafe {
        let slang = &*p;
        let bytes = CStr::from_ptr(input.cast()).to_bytes();
        let out = &mut *res.cast::<[u8; 254]>();
        sofo_bytes(slang, bytes, out, |c| class(c));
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
/// Pure Safe Rust SAL phonetic rule engine operating on a NUL-terminated wide-char buffer.
pub fn sal_wide(
    slang: &Slang,
    wide: &mut [i32; 254],
    wordlen: usize,
    res: &mut [u8; 254],
    is_word_wide: impl Fn(&[i32]) -> bool,
) {
    let SalTable::Rules(rules) = &slang.sl_sal else {
        res[0] = 0;
        return;
    };
    let rules = rules.as_slice();
    let mut output = [0i32; 254];
    let mut k = 0usize;
    let mut p0 = -333i32;
    let mut i = 0usize;
    let mut reslen = 0usize;
    let mut z = 0;
    while wide[i] != 0 {
        let mut c = wide[i];
        let first = slang.sl_sal_first[(c & 255) as usize];
        let mut z0 = 0;
        if first >= 0 {
            for rule in &rules[first as usize..] {
                let lead = rule.lead_w.as_slice();
                let lead0 = lead[0];
                if (lead0 & 255) != (c & 255) || lead0 == 0 {
                    break;
                }
                if c != lead0 {
                    continue;
                }
                k = rule.leadlen;
                if !sal_lead_tail_matches(&wide[i..], &lead[..k]) {
                    continue;
                }
                if !rule.oneof_w.is_empty() {
                    if !rule.oneof_w.contains(&wide[i + k]) {
                        continue;
                    }
                    k += 1;
                }
                let mut s = rule.rules.as_slice();
                let mut priority = 5;
                p0 = i32::from(s.first().copied().unwrap_or(0));
                let mut k0 = k;
                while s.first() == Some(&b'-') && k > 1 {
                    k -= 1;
                    s = &s[1..];
                }
                if s.first() == Some(&b'<') {
                    s = &s[1..];
                }
                if let Some(&d) = s.first().filter(|b| b.is_ascii_digit()) {
                    priority = i32::from(d) - 48;
                    s = &s[1..];
                }
                if s.starts_with(b"^^") {
                    s = &s[1..];
                }
                let s0 = s.first().copied().unwrap_or(0);
                let s1 = s.get(1).copied().unwrap_or(0);
                let applies = s0 == 0
                    || (s0 == b'^'
                        && (i == 0 || !(wide[i - 1] == 32 || is_word_wide(&wide[i - 1..])))
                        && (s1 != b'$' || !is_word_wide(&wide[i + k0..])))
                    || (s0 == b'$'
                        && i > 0
                        && is_word_wide(&wide[i - 1..])
                        && !is_word_wide(&wide[i + k0..]));
                if !applies {
                    continue;
                }
                let c0 = wide[i + k - 1];
                let mut n0 = slang.sl_sal_first[(c0 & 255) as usize];
                if slang.sl_followup && k > 1 && n0 >= 0 && p0 != 45 && wide[i + k] != 0 {
                    let start_idx = n0 as usize;
                    for (offset, next) in rules[start_idx..].iter().enumerate() {
                        n0 = (start_idx + offset) as i32;
                        let next_lead = next.lead_w.as_slice();
                        let next0 = next_lead[0];
                        if (next0 & 255) != (c0 & 255) {
                            break;
                        }
                        if c0 != next0 {
                            continue;
                        }
                        k0 = next.leadlen;
                        if !sal_lead_tail_matches(&wide[i + k - 1..], &next_lead[..k0]) {
                            continue;
                        }
                        k0 += k - 1;
                        if !next.oneof_w.is_empty() {
                            if !next.oneof_w.contains(&wide[i + k0]) {
                                continue;
                            }
                            k0 += 1;
                        }
                        p0 = 5;
                        let mut ns = next.rules.as_slice();
                        while ns.first() == Some(&b'-') {
                            ns = &ns[1..];
                        }
                        if ns.first() == Some(&b'<') {
                            ns = &ns[1..];
                        }
                        if let Some(&d) = ns.first().filter(|b| b.is_ascii_digit()) {
                            p0 = i32::from(d) - 48;
                            ns = &ns[1..];
                        }
                        let ns0 = ns.first().copied().unwrap_or(0);
                        if (ns0 == 0 || (ns0 == b'$' && !is_word_wide(&wide[i + k0..])))
                            && k0 != k
                            && p0 >= priority
                        {
                            break;
                        }
                    }
                    if p0 >= priority && (rules[n0 as usize].lead_w[0] & 255) == (c0 & 255) {
                        continue;
                    }
                }
                let to = rule.to_w.as_slice();
                p0 = i32::from(sal_rules_has_followup(&rule.rules));
                if p0 == 1 && z == 0 {
                    if reslen > 0
                        && let Some(&first_to) = to.first()
                        && first_to != 0
                        && (output[reslen - 1] == c || output[reslen - 1] == first_to)
                    {
                        reslen -= 1;
                    }
                    z0 = 1;
                    z = 1;
                    k0 = 0;
                    for &wc in to {
                        if wc == 0 || wide[i + k0] == 0 {
                            break;
                        }
                        wide[i + k0] = wc;
                        k0 += 1;
                    }
                    // Overlap is intentional; wordlen remains the original Native bound.
                    if k > k0 {
                        let count = wordlen - (i + k) + 1;
                        wide.copy_within(i + k..i + k + count, i + k0);
                    }
                    c = wide[i];
                } else {
                    i += k - 1;
                    z = 0;
                    c = if let Some((&last_to, head)) = to.split_last() {
                        for &wc in head {
                            if wc == 0 || reslen >= 254 {
                                break;
                            }
                            if reslen == 0 || output[reslen - 1] != wc {
                                output[reslen] = wc;
                                reslen += 1;
                            }
                        }
                        last_to
                    } else {
                        0
                    };
                    if contains_double_caret(&rule.rules) {
                        if c != 0 && reslen < 254 {
                            output[reslen] = c;
                            reslen += 1;
                        }
                        let count = wordlen - (i + 1) + 1;
                        wide.copy_within(i + 1..i + 1 + count, 0);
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
                && (!slang.sl_collapse || reslen == 0 || output[reslen - 1] != c)
            {
                output[reslen] = c;
                reslen += 1;
            }
            i += 1;
            z = 0;
            k = 0;
        }
    }
    let mut len = 0usize;
    for &wc in &output[..reslen] {
        len += unicode::char2bytes_slice(wc, &mut res[len..]);
        if len + 21 > 254 {
            break;
        }
    }
    res[len] = 0;
}

unsafe fn sal(slang: *mut Slang, input: *const u8, res: *mut u8) {
    // SAFETY: Caller passes a live `Slang`, NUL-terminated `input`, and writable 254-byte `res`.
    unsafe {
        let slang_ref = &*slang;
        let bytes = CStr::from_ptr(input.cast()).to_bytes();
        let w = window();
        let mut wide = [0i32; 254];
        let mut white = false;
        let mut wordlen = 0usize;
        let mut offset = 0usize;
        while offset < bytes.len() {
            let (step, mut c) = utf8::decode_with_length_slice(&bytes[offset..]);
            let start = input.add(offset);
            offset += step.max(1).min(bytes.len() - offset);
            if slang_ref.sl_rem_accents {
                if class(c) == 0 {
                    if white {
                        continue;
                    }
                    c = 32;
                    white = true;
                } else {
                    white = false;
                    if !characters::reovim_spell_isword_nmw(start, w) {
                        continue;
                    }
                }
            }
            wide[wordlen] = c;
            wordlen += 1;
        }
        wide[wordlen] = 0;
        let out = &mut *res.cast::<[u8; 254]>();
        sal_wide(slang_ref, &mut wide, wordlen, out, |slice| {
            characters::reovim_spell_isword_wide(slice.as_ptr(), w)
        });
    }
}
unsafe fn fold(p: *mut Slang, input: *mut u8, folded: bool, res: *mut u8) {
    unsafe {
        if (*p).sl_sal.is_sofo() {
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
                if (*p).sl_sal.has_rules() {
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

    #[test]
    fn sofo_bytes_maps_ascii_and_unicode_without_repeats() {
        let mut slang = crate::spell_models::Slang::new();
        let mut map = std::collections::HashMap::new();
        slang.sl_sal_first[b'a' as usize] = i32::from(b'1');
        slang.sl_sal_first[b'b' as usize] = i32::from(b'2');
        map.insert(0x0101, i32::from(b'1'));
        slang.sl_sal = crate::spell_models::SalTable::Sofo(map);
        let mut out = [0u8; 254];
        super::sofo_bytes(&slang, "aāb".as_bytes(), &mut out, |c| i32::from(c != 32));
        assert_eq!(&out[..3], b"12\0");
    }
}
