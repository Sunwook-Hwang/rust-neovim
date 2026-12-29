//! The names one completion found: one text for all of them and the place of each in it.
use core::{cmp::Ordering, ffi::CStr, ops::Range};

/// Says whether a name matches what was typed.
pub type NameMatches<'m> = dyn FnMut(&CStr) -> bool + 'm;

/// The positions of `ranks` from the highest to the lowest; equal ranks keep their order.
pub fn highest_first<R: Ord>(ranks: &[R]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..ranks.len()).collect();
    order.sort_by(|&left, &right| ranks[right].cmp(&ranks[left]));
    order
}

/// Whether two file names are the same, with `'fileignorecase'`.
fn same_file_name(a: &CStr, b: &CStr) -> bool {
    a == b || crate::upcalls::reovim_upcall_l0_compare_names(a.to_bytes(), b.to_bytes()) == 0
}

/// Names in the order they are shown.
#[derive(Debug, Default)]
pub struct FoundNames {
    /// Every name with a NUL after it, which is not part of its place.
    text: Vec<u8>,
    places: Vec<Range<usize>>,
}

impl FoundNames {
    /// An empty list with room for `names` names of a usual length.
    pub fn with_room(names: usize) -> Self {
        Self {
            text: Vec::with_capacity(names * 16),
            places: Vec::with_capacity(names),
        }
    }

    pub fn len(&self) -> usize {
        self.places.len()
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    /// Adds `name` at the end.
    pub fn push(&mut self, name: &[u8]) {
        self.push_with(|text| text.extend_from_slice(name));
    }

    /// Adds `name` at the end; its NUL is copied with it.
    pub fn push_text(&mut self, name: &CStr) {
        let start = self.text.len();
        self.text.extend_from_slice(name.to_bytes_with_nul());
        self.places.push(start..start + name.count_bytes());
    }

    /// Adds what `write` puts at the end of the text as the last name.
    pub fn push_with(&mut self, write: impl FnOnce(&mut Vec<u8>)) {
        let start = self.text.len();
        write(&mut self.text);
        self.places.push(start..self.text.len());
        self.text.push(0);
    }

    /// Adds `name` at the end, with a backslash before each of its bytes that is in `special`.
    pub fn push_escaped(&mut self, name: &[u8], special: &[u8]) {
        self.push_with(|text| {
            text.reserve(name.len());
            for &byte in name {
                if special.contains(&byte) {
                    text.push(b'\\');
                }
                text.push(byte);
            }
        });
    }

    /// Adds all of `names` at the end.
    pub fn append(&mut self, names: Self) {
        if self.is_empty() {
            *self = names;
            return;
        }
        let start = self.text.len();
        self.text.extend_from_slice(&names.text);
        self.places.extend(
            names
                .places
                .iter()
                .map(|place| start + place.start..start + place.end),
        );
    }

    /// Replaces every name by what `write` puts at the end of the text it is given.
    pub fn rewrite(&mut self, mut write: impl FnMut(&[u8], &mut Vec<u8>)) {
        let mut changed = Self {
            text: Vec::with_capacity(self.text.len() + self.len()),
            places: Vec::with_capacity(self.len()),
        };
        for name in self.iter() {
            changed.push_with(|text| write(name, text));
        }
        *self = changed;
    }

    /// The name at `index`, up to its first NUL.
    pub fn get(&self, index: usize) -> Option<&CStr> {
        self.places.get(index).map(|place| self.name(place))
    }

    /// The names, each up to its first NUL.
    pub fn names(&self) -> impl ExactSizeIterator<Item = &CStr> {
        self.places.iter().map(|place| self.name(place))
    }

    /// The bytes of the names, each up to its first NUL. Cheaper than `names()`, which looks at
    /// every byte once more to make a C string.
    pub fn texts(&self) -> impl ExactSizeIterator<Item = &[u8]> {
        self.places.iter().map(|place| {
            let rest = &self.text[place.start..];
            &rest[..memchr::memchr(0, rest).unwrap_or(place.len())]
        })
    }

    fn name(&self, place: &Range<usize>) -> &CStr {
        CStr::from_bytes_until_nul(&self.text[place.start..=place.end])
            .expect("a NUL is after every name")
    }

    /// The last name, to change its bytes.
    pub fn last_mut(&mut self) -> Option<&mut [u8]> {
        let place = self.places.last()?.clone();
        Some(&mut self.text[place])
    }

    /// Every byte that was added for the name at `index`, NULs too.
    pub fn added(&self, index: usize) -> Option<&[u8]> {
        self.places
            .get(index)
            .map(|place| &self.text[place.clone()])
    }

    /// The names with every byte that was added, NULs too.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &[u8]> {
        self.places.iter().map(|place| &self.text[place.clone()])
    }

    /// The names with `between` between them.
    pub fn joined(&self, between: &[u8]) -> Vec<u8> {
        let mut joined = Vec::with_capacity(self.text.len() + self.len() * between.len());
        for (index, name) in self.iter().enumerate() {
            if index > 0 {
                joined.extend_from_slice(between);
            }
            joined.extend_from_slice(name);
        }
        joined
    }

    /// Sorts the names; the order of equal names is not kept.
    pub fn sort_by(&mut self, mut order: impl FnMut(&[u8], &[u8]) -> Ordering) {
        let Self { text, places } = self;
        places.sort_unstable_by(|left, right| order(&text[left.clone()], &text[right.clone()]));
    }

    /// Sorts the names from the position `first` on; the order of equal names is not kept.
    pub fn sort_from(&mut self, first: usize, mut order: impl FnMut(&[u8], &[u8]) -> Ordering) {
        let Self { text, places } = self;
        if let Some(places) = places.get_mut(first..) {
            places.sort_unstable_by(|left, right| order(&text[left.clone()], &text[right.clone()]));
        }
    }

    /// Keeps only the names for which `keep` says so, in their order.
    pub fn retain(&mut self, mut keep: impl FnMut(&CStr) -> bool) {
        let mut places = core::mem::take(&mut self.places);
        places.retain(|place| keep(self.name(place)));
        self.places = places;
    }

    /// Keeps only the first of names next to each other that are the `same`.
    pub fn drop_repeated(&mut self, mut same: impl FnMut(&CStr, &CStr) -> bool) {
        let mut places = core::mem::take(&mut self.places);
        places.dedup_by(|name, before| same(self.name(before), self.name(name)));
        self.places = places;
    }

    /// Sorts file names and keeps one of those that `'fileignorecase'` makes the same.
    pub fn sort_unique_files(&mut self) {
        self.sort_by(Ord::cmp);
        self.drop_repeated(same_file_name);
    }

    /// Changes each name to the part of it that `part` gives.
    pub fn shorten(&mut self, mut part: impl FnMut(&[u8]) -> Range<usize>) {
        for place in &mut self.places {
            let kept = part(&self.text[place.clone()]);
            let end = place.start + kept.end.min(place.len());
            *place = (place.start + kept.start).min(end)..end;
            self.text[end] = 0;
        }
    }

    /// Puts the names in the order in which `order` gives their positions.
    pub fn arrange(&mut self, order: impl IntoIterator<Item = usize>) {
        self.places = order
            .into_iter()
            .map(|position| self.places[position].clone())
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(names: &[&str]) -> FoundNames {
        let mut found = FoundNames::default();
        for name in names {
            found.push(name.as_bytes());
        }
        found
    }

    #[test]
    fn names_are_sorted_and_arranged_without_changing_them() {
        let mut names = found(&["set", "", "abs"]);
        names.sort_by(|left, right| left.cmp(right));
        assert_eq!(names.iter().collect::<Vec<_>>(), [&b""[..], b"abs", b"set"]);
        names.push_text(c"tab");
        assert_eq!(names.names().last(), Some(c"tab"));
        names.arrange([2, 0]);
        assert_eq!(names.iter().collect::<Vec<_>>(), [&b"set"[..], b""]);
        assert_eq!((names.len(), names.is_empty()), (2, false));
        assert_eq!(names.joined(b", "), b"set, ");
    }

    #[test]
    fn only_the_last_names_are_sorted_and_names_are_left_out() {
        let mut names = found(&["z", "c", "a", "b"]);
        names.sort_from(1, Ord::cmp);
        assert_eq!(names.joined(b" "), b"z a b c");
        names.sort_from(9, Ord::cmp);
        names.retain(|name| name != c"a");
        assert_eq!(names.joined(b" "), b"z b c");
        names.retain(|_| false);
        assert!(names.is_empty());
    }

    #[test]
    fn a_name_is_escaped_and_its_last_byte_can_be_changed() {
        let mut names = FoundNames::default();
        assert!(names.last_mut().is_none());
        names.push_escaped(b"a b\\c\x01", b" \\");
        *names.last_mut().unwrap().last_mut().unwrap() = b'.';
        assert_eq!(names.iter().next(), Some(&b"a\\ b\\\\c."[..]));
    }

    #[test]
    fn a_name_is_read_as_a_c_string_and_keeps_what_is_after_its_nul() {
        let mut names = found(&["tag\0f\0file", "b"]);
        names.arrange([1, 0]);
        assert_eq!(names.names().collect::<Vec<_>>(), [c"b", c"tag"]);
        assert_eq!((names.get(1), names.get(2)), (Some(c"tag"), None));
        assert_eq!(names.added(1), Some(&b"tag\0f\0file"[..]));
        assert_eq!(names.texts().collect::<Vec<_>>(), [&b"b"[..], b"tag"]);
    }

    #[test]
    fn lists_are_joined_and_repeated_names_are_dropped() {
        let mut names = FoundNames::default();
        names.append(found(&["b", "B", "a"]));
        names.append(found(&["", "b"]));
        assert_eq!(
            names.names().collect::<Vec<_>>(),
            [c"b", c"B", c"a", c"", c"b"]
        );
        names.drop_repeated(|before, name| before.to_bytes().eq_ignore_ascii_case(name.to_bytes()));
        assert_eq!(names.names().collect::<Vec<_>>(), [c"b", c"a", c"", c"b"]);
    }

    #[test]
    fn shortened_names_keep_a_nul_after_them() {
        let mut names = found(&["colors/a.vim", "b", ""]);
        names.shorten(|name| {
            if name.len() > 1 {
                7..name.len() - 4
            } else {
                0..9
            }
        });
        assert_eq!(names.names().collect::<Vec<_>>(), [c"a", c"b", c""]);
        assert_eq!(names.iter().collect::<Vec<_>>(), [&b"a"[..], b"b", b""]);
    }

    #[test]
    fn the_highest_rank_is_first_and_equal_ranks_keep_their_order() {
        assert_eq!(highest_first(&[5, 9, 5, 9]), [1, 3, 0, 2]);
        assert!(highest_first::<i32>(&[]).is_empty());
    }

    #[test]
    fn rewritten_names_keep_their_order() {
        let mut names = found(&["a", "", "b"]);
        names.arrange([2, 1, 0]);
        names.rewrite(|name, text| {
            text.push(b'+');
            text.extend_from_slice(name);
        });
        assert_eq!(names.names().collect::<Vec<_>>(), [c"+b", c"+", c"+a"]);
    }
}
