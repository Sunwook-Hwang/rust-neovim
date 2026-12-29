//! The lines that an undo entry keeps.
use reovim_base::text_scan::until_nul;
use std::ffi::CStr;

/// A piece of this size takes no more lines: a list of a million lines is freed bit by bit while
/// undo puts it back, and never moved as a whole.
const PIECE: usize = 1 << 20;

/// Lines, each with the NUL that ends it. They are added at the end and read or taken from the front.
///
/// Most entries have one line, and many edits in one step make a long list of them: such an entry is
/// small, with one allocation.
#[derive(Debug)]
pub enum SavedLines {
    /// The text of one line; without its NUL there is none.
    One(Box<[u8]>),
    Many(Box<Pieces>),
}

/// Lines one behind the other.
#[derive(Debug, Default)]
pub struct Pieces {
    count: usize,
    full: Vec<Vec<u8>>,
    last: Vec<u8>,
}

impl Default for SavedLines {
    fn default() -> Self {
        Self::One(Box::default())
    }
}

impl SavedLines {
    pub fn len(&self) -> usize {
        match self {
            Self::One(text) => usize::from(!text.is_empty()),
            Self::Many(pieces) => pieces.count,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Adds `line` up to its first NUL. It is the first one of `coming` lines, for which memory is asked at
    /// once as if all were as long.
    pub fn push(&mut self, line: &[u8], coming: usize) {
        let line = until_nul(line);
        match self {
            Self::One(text) if text.is_empty() && coming <= 1 => {
                let mut only = Vec::with_capacity(line.len() + 1);
                only.extend_from_slice(line);
                only.push(0);
                *text = only.into_boxed_slice();
            }
            Self::One(text) => {
                let mut pieces = Pieces {
                    count: usize::from(!text.is_empty()),
                    full: Vec::new(),
                    last: core::mem::take(text).into_vec(),
                };
                pieces.push(line, coming);
                *self = Self::Many(Box::new(pieces));
            }
            Self::Many(pieces) => pieces.push(line, coming),
        }
    }

    /// Gives back memory that the guesses took too much. For who added the last line.
    pub fn finish(&mut self) {
        if let Self::Many(pieces) = self
            && pieces.last.capacity() - pieces.last.len() > pieces.last.len() / 4
        {
            pieces.last.shrink_to_fit();
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &CStr> {
        let (full, last) = match self {
            Self::One(text) => (&[][..], &**text),
            Self::Many(pieces) => (&pieces.full[..], &pieces.last[..]),
        };
        let pieces = full.iter().map(Vec::as_slice).chain([last]);
        pieces.flat_map(|piece| lines_of(piece))
    }

    /// The memory of the lines, in order: [`lines_of`] shows what is in a piece.
    pub fn into_pieces(self) -> impl Iterator<Item = Vec<u8>> {
        let (full, last) = match self {
            Self::One(text) => (Vec::new(), text.into_vec()),
            Self::Many(pieces) => (pieces.full, pieces.last),
        };
        full.into_iter().chain([last])
    }
}

impl Pieces {
    fn push(&mut self, line: &[u8], coming: usize) {
        let size = line.len() + 1;
        if self.last.len() >= PIECE {
            let mut piece = core::mem::take(&mut self.last);
            piece.shrink_to_fit();
            self.full.push(piece);
        }
        if self.last.capacity() - self.last.len() < size {
            let guess = size.saturating_mul(coming).min(PIECE).max(size);
            if self.last.is_empty() {
                self.last.reserve_exact(guess);
            } else {
                self.last.reserve(guess);
            }
        }
        self.last.extend_from_slice(line);
        self.last.push(0);
        self.count += 1;
    }
}

/// The lines in a piece of [`SavedLines`].
pub fn lines_of(mut piece: &[u8]) -> impl Iterator<Item = &CStr> {
    core::iter::from_fn(move || {
        let line = CStr::from_bytes_until_nul(piece).ok()?;
        piece = &piece[line.count_bytes() + 1..];
        Some(line)
    })
}

#[cfg(test)]
mod tests {
    use super::{PIECE, SavedLines, lines_of};

    #[test]
    fn an_entry_of_one_line_is_small() {
        assert_eq!(size_of::<SavedLines>(), 16);
    }

    #[test]
    fn lines_come_back_in_their_order() {
        for coming in [0, 1, 3, 1000] {
            let mut lines = SavedLines::default();
            assert!(lines.is_empty() && lines.iter().next().is_none());
            let texts = [
                &b"one"[..],
                b"",
                b"a longer line than the first one",
                b"cut\0off",
                b"",
            ];
            for text in texts {
                lines.push(text, coming);
            }
            lines.finish();
            let want = [
                &b"one"[..],
                b"",
                b"a longer line than the first one",
                b"cut",
                b"",
            ];
            assert_eq!(lines.len(), want.len());
            assert!(lines.iter().map(|line| line.to_bytes()).eq(want));
            let pieces: Vec<_> = lines.into_pieces().collect();
            assert!(
                pieces
                    .iter()
                    .flat_map(|piece| lines_of(piece))
                    .map(|line| line.to_bytes())
                    .eq(want)
            );
        }
    }

    #[test]
    fn one_line_and_equal_lines_take_their_size() {
        let mut lines = SavedLines::default();
        lines.push(b"some words", 1);
        assert!(matches!(&lines, SavedLines::One(text) if **text == *b"some words\0"));
        let mut lines = SavedLines::default();
        for left in (1..=40).rev() {
            lines.push(b"some words", left);
            let SavedLines::Many(pieces) = &lines else {
                panic!("more lines are coming");
            };
            assert_eq!(pieces.last.capacity(), 40 * 11);
        }
    }

    #[test]
    fn a_long_list_is_kept_in_pieces() {
        let mut lines = SavedLines::default();
        let text = |at: usize| vec![b'a' + (at % 26) as u8; at % 3000];
        let count = 4 * PIECE / 1500;
        for at in 0..count {
            lines.push(&text(at), count - at);
        }
        lines.push(&vec![b'x'; 3 * PIECE], 1);
        lines.push(b"end", 1);
        lines.finish();
        assert_eq!(lines.len(), count + 2);
        let SavedLines::Many(pieces) = &lines else {
            panic!("it has more than one line");
        };
        assert!(pieces.full.len() >= 4);
        assert!(pieces.full.iter().all(|piece| piece.len() < 5 * PIECE));
        let mut shown = lines.iter();
        for at in 0..count {
            assert_eq!(
                shown.next().map(|line| line.to_bytes()),
                Some(&text(at)[..])
            );
        }
        assert_eq!(shown.next().map(|line| line.count_bytes()), Some(3 * PIECE));
        assert_eq!(shown.next(), Some(c"end"));
        assert_eq!(shown.next(), None);
    }
}
