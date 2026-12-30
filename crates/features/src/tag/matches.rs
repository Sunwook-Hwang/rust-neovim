//! What one search for a tag found: one text, and the place of each match in it.
use core::ffi::CStr;
use reovim_base::{found_names::FoundNames, hash::hash_bytes};

/// Stands between the tags file and the line of a match while they are collected. One that is a
/// part of the file name or of the line ends that part, as it does in Nvim.
const SEPARATOR: u8 = 2;

/// The matches are sorted by their bucket: the kinds of match in the order of their priority.
#[derive(Debug, Clone, Copy)]
struct Place {
    bucket: u8,
    /// How far a help tag is from what was asked; 0 for other tags.
    rank: i32,
    start: usize,
    /// Where the line of the tags file starts, or the name when there is only that.
    line: usize,
}

/// The matches of a search, best kind first.
#[derive(Debug, Default)]
pub(crate) struct TagMatches {
    text: Vec<u8>,
    places: Vec<Place>,
}

/// One match: the tags file it is in and the line there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TagMatch<'a> {
    /// The kind of match, from 0 for the best one to 15.
    pub bucket: u8,
    pub tags_file: &'a CStr,
    pub line: &'a CStr,
}

impl TagMatch<'_> {
    /// Whether the name has other upper and lower case letters than the one searched for.
    pub(super) fn other_case(&self) -> bool {
        self.bucket & 4 != 0
    }
}

impl TagMatches {
    pub(super) fn len(&self) -> usize {
        self.places.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    fn at(&self, start: usize) -> &CStr {
        CStr::from_bytes_until_nul(&self.text[start..]).expect("a NUL ends every part")
    }

    pub(super) fn get(&self, index: usize) -> Option<TagMatch<'_>> {
        self.places.get(index).map(|place| self.at_place(place))
    }

    pub(super) fn iter(&self) -> impl ExactSizeIterator<Item = TagMatch<'_>> {
        self.places.iter().map(|place| self.at_place(place))
    }

    fn at_place(&self, place: &Place) -> TagMatch<'_> {
        TagMatch {
            bucket: place.bucket,
            tags_file: self.at(place.start),
            line: self.at(place.line),
        }
    }

    /// The matches of a search for names only.
    pub(super) fn into_names(self) -> FoundNames {
        let mut names = FoundNames::with_room(self.len());
        for place in &self.places {
            names.push_text(self.at(place.line));
        }
        names
    }

    /// The names of help tags with their ranks.
    pub(super) fn help_names(&self) -> impl ExactSizeIterator<Item = (i32, &CStr)> {
        self.places
            .iter()
            .map(|place| (place.rank, self.at(place.line)))
    }

    /// Puts the matches whose line `old` has too first, in the order of `old`.
    pub(super) fn keep_order_of(&mut self, old: &Self) {
        let mut kept = 0;
        for known in old.iter() {
            let same = |place: &Place| self.at(place.line) == known.line;
            if let Some(found) = self.places[kept..].iter().position(same) {
                self.places[kept..=kept + found].rotate_right(1);
                kept += 1;
            }
        }
    }
}

/// An index of the matches by hash, with open addressing: a hash and one more than the index.
#[derive(Default)]
struct Seen(Vec<(u32, u32)>);

impl Seen {
    fn slot(hash: u32, slots: usize) -> usize {
        // The low bits of the hash are those of the last bytes: mix the others in.
        (hash.wrapping_mul(0x9e37_79b9) >> 7) as usize & (slots - 1)
    }

    /// The index of the match that `same` accepts, or None after adding `index` for a new one.
    fn find_or_add(
        &mut self,
        hash: u32,
        index: usize,
        same: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        if (index + 1) * 2 > self.0.len() {
            self.grow();
        }
        let slots = self.0.len();
        let mut slot = Self::slot(hash, slots);
        loop {
            match self.0[slot] {
                (_, 0) => break,
                (other, found) if other == hash && same(found as usize - 1) => {
                    return Some(found as usize - 1);
                }
                _ => slot = (slot + 1) & (slots - 1),
            }
        }
        self.0[slot] = (hash, index as u32 + 1);
        None
    }

    fn grow(&mut self) {
        let slots = (self.0.len() * 2).max(16);
        let old = core::mem::replace(&mut self.0, vec![(0, 0); slots]);
        for entry in old.into_iter().filter(|&(_, found)| found != 0) {
            let mut slot = Self::slot(entry.0, slots);
            while self.0[slot].1 != 0 {
                slot = (slot + 1) & (slots - 1);
            }
            self.0[slot] = entry;
        }
    }
}

/// Collects matches while the tags files are read.
#[derive(Default)]
pub(super) struct Collector {
    text: Vec<u8>,
    places: Vec<Place>,
    seen: Seen,
}

impl Collector {
    pub(super) fn len(&self) -> usize {
        self.places.len()
    }

    /// Adds a match of which only the name counts.
    pub(super) fn push_name(&mut self, name: &[u8]) {
        let start = self.text.len();
        self.text.extend_from_slice(name);
        self.end_place(0, 0, start, start);
    }

    /// Adds a match that is not looked up among the others.
    pub(super) fn push_line(&mut self, bucket: u8, tags_file: &[u8], line: &[u8]) {
        let (start, line) = self.write(tags_file, line);
        self.end_place(bucket, 0, start, line);
    }

    /// Adds a match unless its bucket has the same line of the same file.
    pub(super) fn add_line(&mut self, bucket: u8, tags_file: &[u8], line: &[u8]) {
        let (start, line) = self.write(tags_file, line);
        self.add_new(bucket, 0, start, line);
    }

    /// Adds the name that `parts` make unless its bucket has it.
    pub(super) fn add_name(&mut self, bucket: u8, rank: i32, parts: &[&[u8]]) {
        let start = self.text.len();
        for part in parts {
            self.text.extend_from_slice(part);
        }
        self.add_new(bucket, rank, start, start);
    }

    fn write(&mut self, tags_file: &[u8], line: &[u8]) -> (usize, usize) {
        let start = self.text.len();
        self.text.reserve(tags_file.len() + line.len() + 2);
        self.text.extend_from_slice(tags_file);
        self.text.push(SEPARATOR);
        let file = memchr::memchr(SEPARATOR, tags_file).unwrap_or(tags_file.len());
        self.text.extend_from_slice(line);
        (start, start + file + 1)
    }

    fn add_new(&mut self, bucket: u8, rank: i32, start: usize, line: usize) {
        let (known, new) = self.text.split_at(start);
        let same = |index: usize| {
            let place = self.places[index];
            let rest = &known[place.start..];
            // Only the NUL after an equal text ends it: no part has one inside.
            place.bucket == bucket && rest.starts_with(new) && rest.get(new.len()) == Some(&0)
        };
        let hash = hash_bytes(new) as u32 ^ u32::from(bucket);
        if self
            .seen
            .find_or_add(hash, self.places.len(), same)
            .is_some()
        {
            self.text.truncate(start);
        } else {
            self.end_place(bucket, rank, start, line);
        }
    }

    fn end_place(&mut self, bucket: u8, rank: i32, start: usize, line: usize) {
        self.text.push(0);
        self.places.push(Place {
            bucket,
            rank,
            start,
            line,
        });
    }

    /// The matches found, best kind first. `lines`: they are lines of tags files, not names.
    pub(super) fn finish(mut self, lines: bool) -> TagMatches {
        if lines {
            let mut at = 0;
            while let Some(found) = memchr::memchr(SEPARATOR, &self.text[at..]) {
                at += found;
                self.text[at] = 0;
            }
        }
        self.places.sort_by_key(|place| place.bucket);
        TagMatches {
            text: self.text,
            places: self.places,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(matches: &TagMatches) -> Vec<(u8, &[u8], &[u8])> {
        let parts = |found: TagMatch<'_>| {
            let (file, line) = (found.tags_file.to_bytes(), found.line.to_bytes());
            // The borrow is of `matches`, not of the closure's argument.
            (found.bucket, file.len(), line.len())
        };
        matches
            .places
            .iter()
            .map(|place| {
                let (bucket, file, line) = parts(matches.at_place(place));
                (
                    bucket,
                    &matches.text[place.start..place.start + file],
                    &matches.text[place.line..place.line + line],
                )
            })
            .collect()
    }

    #[test]
    fn matches_are_sorted_by_bucket_and_repeats_are_dropped_in_their_bucket() {
        let mut found = Collector::default();
        found.add_line(2, b"tags", b"b\tf\t1");
        found.add_line(0, b"tags", b"a\tf\t1");
        found.add_line(2, b"tags", b"b\tf\t1");
        found.add_line(1, b"tags", b"b\tf\t1");
        found.add_line(2, b"tags2", b"b\tf\t1");
        assert_eq!(found.len(), 4);
        let found = found.finish(true);
        let expected: [(u8, &[u8], &[u8]); 4] = [
            (0, b"tags", b"a\tf\t1"),
            (1, b"tags", b"b\tf\t1"),
            (2, b"tags", b"b\tf\t1"),
            (2, b"tags2", b"b\tf\t1"),
        ];
        assert_eq!(lines(&found), expected);
    }

    #[test]
    fn a_separator_inside_a_part_cuts_it() {
        let mut found = Collector::default();
        found.add_line(0, b"t", b"a\tf\tx\x02y");
        found.add_line(0, b"t", b"a\tf\tx\x02z");
        found.add_line(0, b"t\x02u", b"a\tf\t1");
        let found = found.finish(true);
        let expected: [(u8, &[u8], &[u8]); 3] = [
            (0, b"t", b"a\tf\tx"),
            (0, b"t", b"a\tf\tx"),
            (0, b"t", b"u"),
        ];
        assert_eq!(lines(&found), expected);
    }

    #[test]
    fn many_names_are_found_again_after_the_index_grew() {
        let mut found = Collector::default();
        for _ in 0..2 {
            for n in 0..5000u32 {
                found.add_name(0, 0, &[b"name", n.to_string().as_bytes()]);
            }
        }
        found.add_name(0, 0, &[b""]);
        found.add_name(0, 0, &[b"nam"]);
        assert_eq!(found.len(), 5002);
        assert_eq!(found.finish(false).into_names().len(), 5002);
    }

    #[test]
    fn known_lines_keep_their_order_at_the_front() {
        let all = |names: &[&[u8]]| {
            let mut found = Collector::default();
            for name in names {
                found.push_line(0, b"tags", name);
            }
            found.finish(true)
        };
        let mut new = all(&[b"a", b"b", b"c", b"d"]);
        new.keep_order_of(&all(&[b"d", b"x", b"b"]));
        let order: Vec<&[u8]> = new.iter().map(|found| found.line.to_bytes()).collect();
        let expected: [&[u8]; 4] = [b"d", b"b", b"a", b"c"];
        assert_eq!(order, expected);
    }
}
