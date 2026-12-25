//! The bytes a match of a pattern can start with.
use super::*;

/// A set of byte values. The NUL stands for the end of the line.
#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
struct ByteSet([u64; 4]);

impl ByteSet {
    const NON_ASCII: Self = Self([0, 0, u64::MAX, u64::MAX]);

    fn of(wanted: impl Fn(u8) -> bool) -> Self {
        let mut set = Self::default();
        for byte in 0..=255 {
            if wanted(byte) {
                set.insert(byte);
            }
        }
        set
    }

    fn insert(&mut self, byte: u8) {
        self.0[usize::from(byte >> 6)] |= 1 << (byte & 63);
    }

    fn add(&mut self, other: &Self) {
        for (word, more) in self.0.iter_mut().zip(other.0) {
            *word |= more;
        }
    }

    #[inline(always)]
    fn contains(&self, byte: u8) -> bool {
        (self.0[usize::from(byte >> 6)] >> (byte & 63)) & 1 != 0
    }
}

/// A set in the form a search uses: up to three bytes are looked for with `memchr`.
#[derive(Copy, Clone, Default)]
struct Search {
    set: ByteSet,
    few: [u8; 3],
    /// How many bytes besides the NUL are in the set, 4 for more than three.
    count: u8,
    /// `count` leaves out the leads of overlong encodings, which `set` has.
    overlong: bool,
}

/// How far overlong encodings are looked for at once.
const AHEAD: usize = 128;

impl Search {
    fn new(mut set: ByteSet) -> Self {
        let mut few = [0; 3];
        let mut count = 0;
        for byte in (1..=255).filter(|&byte| set.contains(byte)) {
            if let Some(slot) = few.get_mut(count) {
                *slot = byte;
            }
            count += 1;
        }
        let overlong = (0..128).any(|byte| set.contains(byte));
        if overlong {
            utf8::OVERLONG_LEADS
                .iter()
                .for_each(|&lead| set.insert(lead));
        }
        Self {
            set,
            few,
            count: count.min(4) as u8,
            overlong: overlong && count < 4,
        }
    }

    fn find(&self, text: &[u8]) -> Option<usize> {
        let [a, b, c] = self.few;
        match self.count {
            0 => None,
            1 => memchr::memchr(a, text),
            2 => memchr::memchr2(a, b, text),
            3 => memchr::memchr3(a, b, c, text),
            _ => text.iter().position(|&byte| self.set.contains(byte)),
        }
    }

    /// The first look at a line, for the bytes of the set and overlong encodings in one pass: true
    /// when it has none of them. The two methods are not inlined for the sake of the many short
    /// searches that do not need them.
    #[inline(never)]
    fn is_absent(&self, text: &[u8], clean: &mut usize) -> bool {
        let part = &text[..text.len().min(AHEAD)];
        let [a, b, _] = self.few;
        let told = match self.count {
            1 | 2 => utf8::glance(part, [a, b]),
            count => utf8::glance(part, []).map(|told| utf8::Glance {
                wanted: count > 0,
                ..told
            }),
        };
        let Some(told) = told.filter(|told| !told.overlong) else {
            return false;
        };
        // The last byte can be the start of an encoding.
        *clean = part.len() - 1;
        part.len() == text.len() && !told.wanted
    }

    /// `found`, or the overlong encoding that is before it and after `clean`.
    #[inline(never)]
    fn before_overlong(
        &self,
        text: &[u8],
        found: Option<usize>,
        clean: &mut usize,
    ) -> Option<usize> {
        let end = found.unwrap_or(text.len());
        let to = text.len().min(end + AHEAD);
        match utf8::find_overlong(&text[*clean..to]) {
            Some(at) if *clean + at < end => return Some(*clean + at),
            Some(_) => {}
            None => *clean = to - 1,
        }
        found
    }
}

/// Every byte a match of the pattern can start with, perhaps with a few it can not; nothing is
/// known of a pattern that can match without text or depends on an option.
#[derive(Copy, Clone, Default)]
pub struct FirstBytes {
    known: bool,
    exact: Search,
    ignore_case: Search,
}

impl FirstBytes {
    pub(in crate::regex_engine) fn of(start: Option<&State>) -> Self {
        let mut set = ByteSet::default();
        // Enough for a long list of keywords; a loop that takes no text ends here too.
        if !collect(start, &mut 2000, &mut set) {
            return Self::default();
        }
        let mut folded = set;
        for byte in (1..128).filter(|&byte| set.contains(byte)) {
            folded.insert(byte.to_ascii_lowercase());
            folded.insert(byte.to_ascii_uppercase());
        }
        // U+212A and U+017F are the only characters that fold into ASCII.
        let has = |bytes: &[u8]| bytes.iter().any(|&byte| set.contains(byte));
        if has(b"kKsS") {
            folded.add(&ByteSet::NON_ASCII);
        }
        if has(&[0xe2, 0xc5]) {
            b"kKsS".iter().for_each(|&byte| folded.insert(byte));
        }
        Self {
            known: true,
            exact: Search::new(set),
            ignore_case: Search::new(folded),
        }
    }

    #[inline(always)]
    pub(in crate::regex_engine) fn known(&self) -> bool {
        self.known
    }

    #[inline(always)]
    fn search(&self, ignore_case: bool) -> &Search {
        if ignore_case {
            &self.ignore_case
        } else {
            &self.exact
        }
    }

    #[inline(always)]
    pub(in crate::regex_engine) fn contains(&self, byte: u8, ignore_case: bool) -> bool {
        self.search(ignore_case).set.contains(byte)
    }

    /// The first place in `text`, which may be its end, where a match can start. `text` is known
    /// to have no overlong encoding before `clean`, which grows: a line is looked at once.
    #[inline]
    pub(in crate::regex_engine) fn find(
        &self,
        text: &[u8],
        ignore_case: bool,
        clean: &mut usize,
    ) -> Option<usize> {
        let search = self.search(ignore_case);
        if search.overlong && *clean == 0 && search.is_absent(text, clean) {
            return search.set.contains(0).then_some(text.len());
        }
        let found = search
            .find(text)
            .or_else(|| search.set.contains(0).then_some(text.len()));
        if search.overlong && *clean < found.unwrap_or(text.len()) {
            search.before_overlong(text, found, clean)
        } else {
            found
        }
    }
}

/// The part of `CLASS_TAB` an atom like `\d` stands for, and whether it is the opposite, `\D`.
#[inline(always)]
pub(super) fn atom_class(c: i32) -> Option<(i16, bool)> {
    const ATOMS: [(i16, bool); (NFA_NUPPER_IC - NFA_WHITE + 1) as usize] = [
        (256, false),
        (256, true),
        (1, false),
        (1, true),
        (2, false),
        (2, true),
        (4, false),
        (4, true),
        (8, false),
        (8, true),
        (16, false),
        (16, true),
        (32, false),
        (32, true),
        (64, false),
        (64, true),
        (128, false),
        (128, true),
        (64, false),
        (64, true),
        (128, false),
        (128, true),
    ];
    ATOMS
        .get(c.wrapping_sub(NFA_WHITE) as u32 as usize)
        .copied()
}

fn literal(c: i32) -> ByteSet {
    if c < 128 {
        ByteSet::of(|byte| i32::from(byte) == c)
    } else {
        ByteSet::NON_ASCII
    }
}

/// The bytes a collection can match, or for a negated one not match; `None` for an item that is
/// not a plain character, range or class of ASCII characters.
fn collection(mut item: Option<&State>) -> Option<ByteSet> {
    let mut set = ByteSet::default();
    loop {
        let it = item?;
        let mut last = it;
        match it.c {
            NFA_END_COLL => return Some(set),
            NFA_RANGE_MIN => {
                last = it.next()?;
                set.add(&ByteSet::of(|byte| {
                    byte < 128 && (it.val..=last.val).contains(&i32::from(byte))
                }));
                if last.val >= 128 {
                    set.add(&ByteSet::NON_ASCII);
                }
            }
            c if c > 0 => set.add(&literal(c)),
            c => {
                check_ascii_nfa_char_class(c, 1)?;
                set.add(&ByteSet::of(|byte| {
                    byte != 0 && check_ascii_nfa_char_class(c, i32::from(byte)) == Some(true)
                }));
            }
        }
        item = last.next();
    }
}

/// Adds the bytes every path from `state` needs first to `set`; false when a path needs none.
fn collect(mut state: Option<&State>, budget: &mut u32, set: &mut ByteSet) -> bool {
    while let Some(st) = state {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        match st.c {
            NFA_SPLIT => {
                if !collect(st.next(), budget, set) {
                    return false;
                }
                state = st.other();
            }
            NFA_BOL | NFA_BOW | NFA_EOW | NFA_BOF | NFA_EMPTY | NFA_CURSOR | NFA_VISUAL => {
                state = st.next();
            }
            NFA_ZSTART..=NFA_NCLOSE | NFA_MOPEN..=NFA_ZCLOSE9 | NFA_LNUM..=NFA_MARK_LT => {
                state = st.next();
            }
            // What is looked for here also starts here.
            NFA_START_INVISIBLE | NFA_START_INVISIBLE_FIRST => {
                let before = *set;
                if collect(st.next(), budget, set) {
                    return true;
                }
                *set = before;
                state = st.other().and_then(State::next);
            }
            NFA_START_INVISIBLE_NEG..=NFA_START_INVISIBLE_BEFORE_NEG_FIRST => {
                state = st.other().and_then(State::next);
            }
            NFA_EOL | NFA_EOF => {
                set.insert(0);
                return true;
            }
            NFA_NEWL => {
                set.insert(0);
                set.insert(b'\n');
                return true;
            }
            NFA_START_COLL => {
                let Some(items) = collection(st.next()) else {
                    return false;
                };
                set.add(&items);
                return true;
            }
            NFA_START_NEG_COLL => {
                let Some(items) = collection(st.next()) else {
                    return false;
                };
                set.add(&ByteSet::of(|byte| {
                    byte >= 128 || (byte != 0 && !items.contains(byte))
                }));
                return true;
            }
            c if c > 0 => {
                set.add(&literal(c));
                return true;
            }
            c => {
                let Some((class, negated)) = atom_class(c) else {
                    return false;
                };
                set.add(&ByteSet::of(|byte| {
                    byte != 0 && class_tab_has(i32::from(byte), class) != negated
                }));
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_of(states: &[i32]) -> FirstBytes {
        // Each state is followed by the one after it; the last leads nowhere.
        let mut next = core::ptr::null_mut();
        for &c in states.iter().rev() {
            next = &raw mut *Box::leak(Box::new(State {
                c,
                out: next,
                out1: core::ptr::null_mut(),
                id: 0,
                last: [0; 2],
                val: 0,
            }));
        }
        let holder = State {
            c: NFA_EMPTY,
            out: next,
            out1: core::ptr::null_mut(),
            id: 0,
            last: [0; 2],
            val: 0,
        };
        FirstBytes::of(holder.next())
    }

    #[test]
    fn searches_find_few_and_many_bytes() {
        let digits = Search::new(ByteSet::of(|byte| byte.is_ascii_digit()));
        assert_eq!((digits.count, digits.find(b"ab7")), (4, Some(2)));
        let two = Search::new(ByteSet::of(|byte| matches!(byte, b'x' | b'y')));
        assert_eq!(
            (two.count, two.find(b"abyx"), two.find(b"ab")),
            (2, Some(2), None)
        );
        assert_eq!(Search::default().find(b"ab"), None);
    }

    #[test]
    fn atoms_follow_the_class_table() {
        for c in 1..256 {
            assert_eq!(
                atom_class(NFA_WHITE).map(|(f, _)| class_tab_has(c, f)),
                Some(matches!(c, 9 | 32))
            );
        }
        assert_eq!(atom_class(NFA_NUPPER_IC), Some((128, true)));
        assert_eq!(atom_class(NFA_WHITE - 1), None);
        assert_eq!(atom_class(NFA_CURSOR), None);
        assert_eq!(atom_class(b'a'.into()), None);
    }

    #[test]
    fn sets_of_single_states() {
        let end = set_of(&[NFA_EOL]);
        assert_eq!(end.find(b"abc", false, &mut 0), Some(3));
        assert_eq!(
            end.find("a\u{e9}\u{ac00}c".as_bytes(), false, &mut 0),
            Some(7)
        );
        for line in [
            &b"ab\xc0\x80c"[..],
            b"ab\xe0\x80\x80c",
            b"ab\xf0\x80\x80\x80c",
        ] {
            assert_eq!(end.find(line, false, &mut 0), Some(2));
        }
        let k = set_of(&[b'k'.into()]);
        assert_eq!(k.find("a\u{212a}K".as_bytes(), true, &mut 0), Some(1));
        assert_eq!(k.find("a\u{212a}Kk".as_bytes(), false, &mut 0), Some(5));
        assert_eq!(k.find(b"a\xc1\xabk", false, &mut 0), Some(1));
        let kelvin = set_of(&[0x212a]);
        assert_eq!(kelvin.find(b"ak", true, &mut 0), Some(1));
        assert_eq!(kelvin.find(b"ak", false, &mut 0), None);
        let not_digit = set_of(&[NFA_NDIGIT]);
        assert_eq!(not_digit.find(b"123", false, &mut 0), None);
        assert_eq!(
            not_digit.find("12\u{e9}".as_bytes(), false, &mut 0),
            Some(2)
        );
        assert!(!set_of(&[NFA_MATCH]).known());
        assert!(!set_of(&[NFA_KWORD]).known());
        assert!(!set_of(&[]).known());
    }
}
