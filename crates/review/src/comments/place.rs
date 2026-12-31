//! Finds the code of a comment in a text again. Nothing is guessed: a place counts when only one place fits.

use std::{collections::HashMap, ops::Range};

/// How many lines before and after the code are remembered.
pub(super) const CONTEXT: usize = 3;

/// Lines of code as they were, and what was around them. Each line ends with `\n`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Anchor {
    pub code: Vec<u8>,
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Place {
    /// Counted from 0.
    pub lines: Range<usize>,
    /// The code there is the one of the anchor.
    pub is_same: bool,
}

/// The lines of a text whose last line may have no end. A `\r` before the end is not part of a line: a buffer has
/// none, and the file has one in each line if 'fileformat' is "dos".
fn lines_of(text: &[u8]) -> Vec<&[u8]> {
    let mut lines: Vec<&[u8]> = text.split(|&byte| byte == b'\n').collect();
    if lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    for line in &mut lines {
        *line = line.strip_suffix(b"\r").unwrap_or(line);
    }
    lines
}

/// A text and where each of its lines is.
pub(super) struct Text<'t> {
    lines: Vec<&'t [u8]>,
    places: HashMap<&'t [u8], Vec<usize>>,
}

impl<'t> Text<'t> {
    pub fn new(text: &'t [u8]) -> Self {
        let lines = lines_of(text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text));
        let mut places: HashMap<_, Vec<_>> = HashMap::new();
        for (at, &line) in lines.iter().enumerate() {
            places.entry(line).or_default().push(at);
        }
        Self { lines, places }
    }

    /// Where `wanted` begins. Looks at the places of its rarest line only.
    fn find(&self, wanted: &[&[u8]]) -> Vec<usize> {
        let places = wanted.iter().map(|line| self.places.get(line));
        let rarest = places
            .enumerate()
            .min_by_key(|(_, places)| places.map_or(0, Vec::len));
        let Some((offset, Some(rare))) = rarest else {
            return Vec::new();
        };
        rare.iter()
            .filter_map(|at| at.checked_sub(offset))
            .filter(|&at| self.lines[at..].starts_with(wanted))
            .collect()
    }

    /// Where the code is: the only place that has it, else the only one that also has the lines around it.
    fn same(&self, anchor: &Anchor) -> Option<Range<usize>> {
        let code = lines_of(&anchor.code);
        let (before, after) = (lines_of(&anchor.before), lines_of(&anchor.after));
        let mut places = self.find(&code);
        if places.len() > 1 {
            places.retain(|&at| {
                self.lines[..at].ends_with(&before)
                    && self.lines[at + code.len()..].starts_with(&after)
            });
        }
        match places[..] {
            [at] => Some(at..at + code.len()),
            _ => None,
        }
    }

    /// The lines that are now between the lines that were around the code. Both groups must be in the text once
    /// only, with something between them, so that nothing else can have taken the place of the code.
    fn between(&self, anchor: &Anchor) -> Option<Range<usize>> {
        let only = |around: &[u8]| {
            let lines = lines_of(around);
            let is_blank = lines.iter().all(|line| line.trim_ascii().is_empty());
            match self.find(&lines)[..] {
                [at] if !is_blank => Some(at..at + lines.len()),
                _ => None,
            }
        };
        let (before, after) = (only(&anchor.before)?, only(&anchor.after)?);
        (before.end < after.start).then_some(before.end..after.start)
    }

    /// The place of a comment. `last` is the code as it was seen the last time, `first` as it was when the user
    /// wrote about it.
    pub fn place(&self, last: &Anchor, first: &Anchor) -> Option<Place> {
        let found = |lines, is_same| Place { lines, is_same };
        self.same(last)
            .or_else(|| self.same(first))
            .map(|lines| found(lines, true))
            .or_else(|| self.between(last).map(|lines| found(lines, false)))
    }

    /// What to remember about `lines`.
    pub fn anchor(&self, lines: &Range<usize>) -> Anchor {
        let join = |range: Range<usize>| {
            let mut out = Vec::new();
            for line in &self.lines[range] {
                out.extend_from_slice(line);
                out.push(b'\n');
            }
            out
        };
        Anchor {
            code: join(lines.clone()),
            before: join(lines.start.saturating_sub(CONTEXT)..lines.start),
            after: join(lines.end..self.lines.len().min(lines.end + CONTEXT)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An anchor for the lines `lines` of `text`, whose lines are the words.
    fn anchor(text: &str, lines: Range<usize>) -> Anchor {
        let text = text.replace(' ', "\n");
        Text::new(text.as_bytes()).anchor(&lines)
    }

    fn place(text: &str, anchor: &Anchor) -> Option<(Range<usize>, bool)> {
        let text = text.replace(' ', "\n");
        Text::new(text.as_bytes())
            .place(anchor, anchor)
            .map(|place| (place.lines, place.is_same))
    }

    #[test]
    fn code_that_is_there_once_is_found_wherever_it_went() {
        let c = anchor("a b c d e", 2..3);
        assert_eq!(place("a b c d e", &c), Some((2..3, true)));
        assert_eq!(place("c", &c), Some((0..1, true)));
        assert_eq!(place("n n a b d e n c", &c), Some((7..8, true)));
        let cd = anchor("a b c d e", 2..4);
        assert_eq!(place("d c x c d d", &cd), Some((3..5, true)));
        assert_eq!(place("d c x d c d d c", &cd), Some((4..6, true)));
    }

    #[test]
    fn among_equal_places_the_lines_around_decide() {
        let c = anchor("1 2 3 c 4 5 6 c 7 8 9", 3..4);
        assert_eq!(place("n 1 2 3 c 4 5 6 c 7 8 9", &c), Some((4..5, true)));
        assert_eq!(place("c 1 2 3 c 4 5 6 c", &c), Some((4..5, true)));
        // Both have them, or none has all of them.
        assert_eq!(place("1 2 3 c 4 5 6 1 2 3 c 4 5 6", &c), None);
        assert_eq!(place("1 2 3 c 4 5 x c 7 8 9", &c), None);
        // The code between them is not another one either: they are there twice.
        assert_eq!(place("1 2 3 y 4 5 6 1 2 3 z 4 5 6", &c), None);
    }

    #[test]
    fn changed_code_is_found_between_the_lines_around_it() {
        let c = anchor("1 2 3 c 4 5 6", 3..4);
        assert_eq!(place("n 1 2 3 x y 4 5 6", &c), Some((4..6, false)));
        assert_eq!(place("1 2 3 4 5 6", &c), None, "it was deleted");
        assert_eq!(place("4 5 6 x 1 2 3", &c), None);
        assert_eq!(place("1 2 x 4 5 6", &c), None);
        assert_eq!(place("", &c), None);
        // Nothing or only empty lines on one side say nothing.
        assert_eq!(place("x 1 2 3", &anchor("c 1 2 3", 0..1)), None);
        let blank = anchor("  c 1 2 3", 2..3);
        assert_eq!(blank.before, b"\n\n");
        assert_eq!(place("  x 1 2 3", &blank), None);
    }

    #[test]
    fn the_first_code_counts_when_the_last_one_is_gone() {
        let (first, last) = (anchor("a c b", 1..2), anchor("a d b", 1..2));
        let text = Text::new(b"x\nc\ny\n");
        let place = text.place(&last, &first).unwrap();
        assert_eq!((place.lines, place.is_same), (1..2, true));
    }

    #[test]
    fn line_ends_and_a_byte_order_mark_do_not_count() {
        let c = anchor("a c b", 1..2);
        let text = Text::new(b"\xef\xbb\xbfa\r\nc\r\nb");
        assert_eq!(text.place(&c, &c).unwrap().lines, 1..2);
        assert_eq!(text.anchor(&(1..2)), c);
        assert_eq!(text.anchor(&(0..1)).code, b"a\n");
    }

    #[test]
    fn a_long_file_of_equal_lines_is_searched_in_time() {
        let text = "x\n".repeat(60_000) + "end\n";
        let text = Text::new(text.as_bytes());
        let code = text.anchor(&(59_000..59_010));
        for _ in 0..100 {
            assert_eq!(text.place(&code, &code), None);
        }
        let end = text.anchor(&(59_990..60_001));
        assert_eq!(text.place(&end, &end).unwrap().lines, 59_990..60_001);
    }
}
