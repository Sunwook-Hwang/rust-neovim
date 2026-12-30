//! Where the spans read last are, so that reading around a few places does not search the tree.

use super::{PageId, SpanPath};

/// Where the lines of a span are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SpanText {
    /// In the file, from this line on.
    File(u32),
    Page(PageId),
}

#[derive(Clone, Copy)]
pub(super) struct Place {
    first: i32,
    last: i32,
    pub(super) path: SpanPath,
    pub(super) text: SpanText,
}

/// The line numbers, paths and text of a few spans. Paths stay valid while no span is inserted or
/// removed; [`clear`](Self::clear) it then.
#[derive(Default)]
pub(super) struct RecentSpans {
    places: [Option<Place>; 4],
    newest: usize,
}

impl RecentSpans {
    /// The span that holds `lnum`, and the 0-based line in it.
    #[inline]
    pub(super) fn find(&self, lnum: i32) -> Option<(&Place, usize)> {
        let holds = |place: &&Place| place.first <= lnum && lnum <= place.last;
        let place = self.places[self.newest]
            .as_ref()
            .filter(holds)
            .or_else(|| self.places.iter().flatten().find(holds))?;
        Some((place, (lnum - place.first) as usize))
    }

    /// Remembers a span [`find`](Self::find) does not know.
    pub(super) fn add(&mut self, first: i32, len: u32, path: SpanPath, text: SpanText) {
        self.newest = (self.newest + 1) % self.places.len();
        self.places[self.newest] = Some(Place {
            first,
            last: first + len as i32 - 1,
            path,
            text,
        });
    }

    /// The lines of the span that starts at line `first` are elsewhere now.
    pub(super) fn set_text(&mut self, first: i32, text: SpanText) {
        for place in self.places.iter_mut().flatten() {
            if place.first == first {
                place.text = text;
            }
        }
    }

    pub(super) fn clear(&mut self) {
        self.places = [None; 4];
    }

    /// The span that starts at line `first` got `change` more lines.
    pub(super) fn resized(&mut self, first: i32, change: i32) {
        for place in self.places.iter_mut().flatten() {
            if place.first > first {
                place.first += change;
            }
            if place.first >= first {
                place.last += change;
            }
        }
    }

    /// The span that started at line `from` now starts at line `to`; the one in front of it got or
    /// lost the lines between.
    pub(super) fn border_moved(&mut self, from: i32, to: i32) {
        for place in self.places.iter_mut().flatten() {
            if place.first == from {
                place.first = to;
            } else if place.last == from - 1 {
                place.last = to - 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_follow_the_lines() {
        let path = SpanPath::default();
        let mut recent = RecentSpans::default();
        assert!(recent.find(1).is_none());
        // Spans 1..=10, 11..=30 and 31..=35.
        recent.add(1, 10, path, SpanText::File(0));
        recent.add(31, 5, path, SpanText::File(30));
        recent.add(11, 20, path.behind(), SpanText::File(10));
        let line = |recent: &RecentSpans, lnum| recent.find(lnum).map(|(_, line)| line);
        assert_eq!(line(&recent, 10), Some(9));
        assert_eq!(line(&recent, 30), Some(19));
        recent.resized(11, -3);
        assert_eq!((line(&recent, 10), line(&recent, 27)), (Some(9), Some(16)));
        assert_eq!((line(&recent, 28), line(&recent, 32)), (Some(0), Some(4)));
        assert_eq!(line(&recent, 33), None);
        recent.border_moved(11, 12);
        assert_eq!((line(&recent, 11), line(&recent, 12)), (Some(10), Some(0)));
        recent.border_moved(28, 27);
        assert_eq!((line(&recent, 26), line(&recent, 27)), (Some(14), Some(0)));
        recent.set_text(12, SpanText::File(11));
        let text = |lnum| recent.find(lnum).map(|(place, _)| place.text);
        assert_eq!(text(12), Some(SpanText::File(11)));
        assert_eq!(text(11), Some(SpanText::File(0)));
        recent.clear();
        assert_eq!(line(&recent, 12), None);
    }
}
