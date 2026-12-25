//! Pure-Rust port of `utf8proc_grapheme_break_stateful` / `utf8proc_grapheme_break`
//! (utf8proc 2.11.3, `grapheme_break_simple` + `grapheme_break_extended`), built on the U1
//! property tables. Same state encoding as C: byte 0 = bound class, bits 8.. = Indic conjunct
//! break; `0` means "uninitialised".

use super::{
    BOUNDCLASS_CONTROL, BOUNDCLASS_CR, BOUNDCLASS_E_ZWG, BOUNDCLASS_EXTEND,
    BOUNDCLASS_EXTENDED_PICTOGRAPHIC, BOUNDCLASS_L, BOUNDCLASS_LF, BOUNDCLASS_LV, BOUNDCLASS_LVT,
    BOUNDCLASS_OTHER, BOUNDCLASS_PREPEND, BOUNDCLASS_REGIONAL_INDICATOR, BOUNDCLASS_SPACINGMARK,
    BOUNDCLASS_START, BOUNDCLASS_T, BOUNDCLASS_V, BOUNDCLASS_ZWJ, INDIC_CONJUNCT_BREAK_CONSONANT,
    INDIC_CONJUNCT_BREAK_EXTEND, INDIC_CONJUNCT_BREAK_LINKER, INDIC_CONJUNCT_BREAK_NONE,
    get_property,
};

const START: i32 = BOUNDCLASS_START as i32;
const OTHER: i32 = BOUNDCLASS_OTHER as i32;
const CR: i32 = BOUNDCLASS_CR as i32;
const LF: i32 = BOUNDCLASS_LF as i32;
const CONTROL: i32 = BOUNDCLASS_CONTROL as i32;
const EXTEND: i32 = BOUNDCLASS_EXTEND as i32;
const L: i32 = BOUNDCLASS_L as i32;
const V: i32 = BOUNDCLASS_V as i32;
const T: i32 = BOUNDCLASS_T as i32;
const LV: i32 = BOUNDCLASS_LV as i32;
const LVT: i32 = BOUNDCLASS_LVT as i32;
const RI: i32 = BOUNDCLASS_REGIONAL_INDICATOR as i32;
const SPACINGMARK: i32 = BOUNDCLASS_SPACINGMARK as i32;
const PREPEND: i32 = BOUNDCLASS_PREPEND as i32;
const ZWJ: i32 = BOUNDCLASS_ZWJ as i32;
const EXT_PICT: i32 = BOUNDCLASS_EXTENDED_PICTOGRAPHIC as i32;
const E_ZWG: i32 = BOUNDCLASS_E_ZWG as i32;
const ICB_NONE: i32 = INDIC_CONJUNCT_BREAK_NONE as i32;
const ICB_LINKER: i32 = INDIC_CONJUNCT_BREAK_LINKER as i32;
const ICB_CONSONANT: i32 = INDIC_CONJUNCT_BREAK_CONSONANT as i32;
const ICB_EXTEND: i32 = INDIC_CONJUNCT_BREAK_EXTEND as i32;

/// Number of bound classes (`START..=E_ZWG`); every table value is below this.
const CLASSES: usize = BOUNDCLASS_E_ZWG as usize + 1;

/// `grapheme_break_simple` from utf8proc 2.11.3, rule for rule (TR29 numbering as in C).
const fn break_simple_rules(lbc: i32, tbc: i32) -> bool {
    match (lbc, tbc) {
        (START, _) => true,                                      // GB1
        (CR, LF) => false,                                       // GB3
        (CR..=CONTROL, _) | (_, CR..=CONTROL) => true,           // GB4, GB5
        (L, L | V | LV | LVT) => false,                          // GB6
        (LV | V, V | T) => false,                                // GB7
        (LVT | T, T) => false,                                   // GB8
        (_, EXTEND | ZWJ | SPACINGMARK) | (PREPEND, _) => false, // GB9, GB9a, GB9b
        (E_ZWG, EXT_PICT) => false, // GB11 (state handled by the caller)
        (RI, RI) => false,          // GB12/13 (state handled by the caller)
        _ => true,                  // GB999
    }
}

/// `SIMPLE[lbc]` bit `tbc` = `break_simple_rules(lbc, tbc)` for in-range classes.
const SIMPLE: [u32; CLASSES] = {
    let mut table = [0u32; CLASSES];
    let mut l = 0;
    while l < CLASSES {
        let mut t = 0;
        while t < CLASSES {
            if break_simple_rules(l as i32, t as i32) {
                table[l] |= 1 << t;
            }
            t += 1;
        }
        l += 1;
    }
    table
};

#[inline(always)]
fn break_simple(lbc: i32, tbc: i32) -> bool {
    match (usize::try_from(lbc), usize::try_from(tbc)) {
        (Ok(l), Ok(t)) if l < CLASSES && t < CLASSES => (SIMPLE[l] >> t) & 1 != 0,
        // Only reachable with a caller-forged state byte; keep C's rule chain semantics.
        _ => break_simple_rules(lbc, tbc),
    }
}

/// `grapheme_break_extended` from utf8proc 2.11.3.
#[inline(always)]
fn break_extended(lbc: i32, tbc: i32, licb: i32, ticb: i32, state: Option<&mut i32>) -> bool {
    let Some(state) = state else {
        return break_simple(lbc, tbc);
    };
    let (mut state_bc, mut state_icb) = if *state == 0 {
        (
            lbc,
            if licb == ICB_CONSONANT {
                licb
            } else {
                ICB_NONE
            },
        )
    } else {
        (*state & 0xff, *state >> 8)
    };

    // GB9c: no break between consonants joined by 1+ linkers and 0+ extends.
    let break_permitted =
        break_simple(state_bc, tbc) && !(state_icb == ICB_LINKER && ticb == ICB_CONSONANT);

    if ticb == ICB_CONSONANT || state_icb == ICB_CONSONANT || state_icb == ICB_EXTEND {
        state_icb = ticb;
    } else if state_icb == ICB_LINKER {
        state_icb = if ticb == ICB_EXTEND { ICB_LINKER } else { ticb };
    }

    // GB12/13: after an RI pair, demote to OTHER so GB999 breaks after it.
    if state_bc == tbc && tbc == RI {
        state_bc = OTHER;
    } else if state_bc == EXT_PICT {
        // GB11: fold Extend into the emoji, record emoji+ZWJ as E_ZWG.
        state_bc = match tbc {
            EXTEND => EXT_PICT,
            ZWJ => E_ZWG,
            _ => tbc,
        };
    } else {
        state_bc = tbc;
    }

    // Wrapping matches C's arithmetic for out-of-domain states (never produced by utf8proc).
    *state = state_bc.wrapping_add(state_icb.wrapping_shl(8));
    break_permitted
}

/// Matches `utf8proc_grapheme_break_stateful(c1, c2, state)`; `None` is C's `NULL` state.
#[inline]
pub fn grapheme_break_stateful(c1: i32, c2: i32, state: Option<&mut i32>) -> bool {
    let p1 = get_property(c1);
    let p2 = get_property(c2);
    break_extended(
        p1.boundclass() as i32,
        p2.boundclass() as i32,
        p1.indic_conjunct_break() as i32,
        p2.indic_conjunct_break() as i32,
        state,
    )
}

/// Matches `utf8proc_grapheme_break(c1, c2)`.
#[inline]
pub fn grapheme_break(c1: i32, c2: i32) -> bool {
    grapheme_break_stateful(c1, c2, None)
}

/// `grapheme_break(' ', c)` without a look at the properties of the space: it is of class Other,
/// outside every Indic conjunct.
#[inline]
pub fn grapheme_break_after_space(c: i32) -> bool {
    break_simple(OTHER, get_property(c).boundclass() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Break offsets (positions `i` where a break precedes `cps[i]`) for one stateful walk.
    fn breaks(cps: &[i32]) -> Vec<usize> {
        let mut state = 0;
        (1..cps.len())
            .filter(|&i| grapheme_break_stateful(cps[i - 1], cps[i], Some(&mut state)))
            .collect()
    }

    #[test]
    fn break_after_space_is_the_break_of_the_pair() {
        for c in -2..0x11_0002 {
            assert_eq!(
                grapheme_break_after_space(c),
                grapheme_break(32, c),
                "{c:#x}"
            );
        }
    }

    #[test]
    fn table_matches_rule_chain() {
        for l in -2..300 {
            for t in -2..300 {
                assert_eq!(break_simple(l, t), break_simple_rules(l, t), "({l},{t})");
            }
        }
    }

    #[test]
    fn everyday_clusters() {
        // CR LF, ASCII, combining acute.
        assert_eq!(breaks(&[0x0D, 0x0A, 0x41]), vec![2]);
        assert_eq!(breaks(&[0x61, 0x0301, 0x62]), vec![2]);
        // Hangul L V T + LV T + LVT.
        assert_eq!(
            breaks(&[0x1100, 0x1161, 0x11A8, 0xAC00, 0x11A8, 0xAC01]),
            vec![3, 5]
        );
        // Flags: 4 RIs = 2 clusters, 3 RIs = 2 clusters.
        assert_eq!(breaks(&[0x1F1F0, 0x1F1F7, 0x1F1FA, 0x1F1F8]), vec![2]);
        assert_eq!(breaks(&[0x1F1F0, 0x1F1F7, 0x1F1FA]), vec![2]);
        // ZWJ family, skin tone, VS16.
        assert_eq!(
            breaks(&[0x1F468, 0x200D, 0x1F469, 0x200D, 0x1F467]),
            Vec::<usize>::new()
        );
        assert_eq!(breaks(&[0x1F44D, 0x1F3FD, 0x41]), vec![2]);
        assert_eq!(breaks(&[0x2764, 0xFE0F, 0x41]), vec![2]);
        // Devanagari conjunct क्ष (KA VIRAMA SSA) stays one cluster (GB9c).
        assert_eq!(breaks(&[0x0915, 0x094D, 0x0937, 0x0915]), vec![3]);
        // Stateless predicate breaks between RIs only via state; NULL never forces it.
        assert!(!grapheme_break(0x1F1F0, 0x1F1F7));
        assert!(grapheme_break(0x20, 0x41));
        assert!(!grapheme_break(0x20, 0x0301));
    }

    struct Reader<'a>(&'a [u8]);

    impl Reader<'_> {
        fn u8(&mut self) -> u8 {
            let (v, rest) = self.0.split_first().expect("oracle dump truncated");
            self.0 = rest;
            *v
        }
        fn i32(&mut self) -> i32 {
            let (v, rest) = self.0.split_at(4);
            self.0 = rest;
            i32::from_le_bytes(v.try_into().unwrap())
        }
        fn list(&mut self) -> Vec<i32> {
            let n = self.i32() as usize;
            (0..n).map(|_| self.i32()).collect()
        }
    }

    /// Replays the dump written by `tests/utf8proc_grapheme_oracle.c` (C utf8proc 2.11.3).
    /// Run by `tests/utf8proc_parity_verify.py` with `REOVIM_UTF8PROC_U2_ORACLE=<dump>`.
    #[test]
    #[ignore = "needs the C utf8proc 2.11.3 dump from tests/utf8proc_parity_verify.py"]
    fn c_oracle_dump_matches() {
        let path = std::env::var("REOVIM_UTF8PROC_U2_ORACLE").expect("REOVIM_UTF8PROC_U2_ORACLE");
        let data = std::fs::read(path).expect("read oracle dump");
        assert_eq!(&data[..4], b"U2G1");
        let mut r = Reader(&data[4..]);
        let reps = r.list();
        let states = r.list();
        assert!(
            reps.len() >= 16,
            "too few class representatives: {}",
            reps.len()
        );

        for &a in &reps {
            for &b in &reps {
                assert_eq!(grapheme_break(a, b), r.u8() != 0, "NULL ({a:#x},{b:#x})");
            }
        }
        for &s in &states {
            for &a in &reps {
                for &b in &reps {
                    let mut st = s;
                    let brk = grapheme_break_stateful(a, b, Some(&mut st));
                    let (cbrk, cst) = (r.u8() != 0, r.i32());
                    assert_eq!((brk, st), (cbrk, cst), "state {s:#x} ({a:#x},{b:#x})");
                }
            }
        }

        let extras = [-1, -100, 0x11_0000, i32::MAX];
        for cp in (0..0x11_0000).chain(extras) {
            let mut st = 0;
            let bits = u8::from(grapheme_break(32, cp))
                | u8::from(grapheme_break(cp, 32)) << 1
                | u8::from(grapheme_break_stateful(cp, cp, Some(&mut st))) << 2;
            assert_eq!((bits, st), (r.u8(), r.i32()), "codepoint {cp:#x}");
        }

        let nseq = r.i32();
        for n in 0..nseq {
            let cps = r.list();
            let mut st = 0;
            for i in 1..cps.len() {
                let brk = grapheme_break_stateful(cps[i - 1], cps[i], Some(&mut st));
                let (cbrk, cst) = (r.u8() != 0, r.i32());
                assert_eq!((brk, st), (cbrk, cst), "sequence {n} index {i}");
            }
        }
        assert!(r.0.is_empty(), "trailing oracle bytes");
    }
}
