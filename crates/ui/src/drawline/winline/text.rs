//! The text of a drawn line: that of the buffer, and what is drawn in its place.
use reovim_state::typed_refs::LiveBuffer;
use std::cell::RefCell;

/// The memory of the last drawn line, for the next one.
#[derive(Default)]
struct Scratch {
    line: Vec<u8>,
    extra: Vec<u8>,
}

std::thread_local! {
    static SCRATCH: RefCell<Scratch> = const {
        RefCell::new(Scratch { line: Vec::new(), extra: Vec::new() })
    };
}

/// A longer text is not kept for the next line.
const KEPT: usize = 1 << 16;

fn keep(slot: impl FnOnce(&mut Scratch) -> &mut Vec<u8>, bytes: Vec<u8>) {
    if (1..=KEPT).contains(&bytes.capacity()) {
        // During the exit of the thread there is no next line.
        let _ = SCRATCH.try_with(|scratch| *slot(&mut scratch.borrow_mut()) = bytes);
    }
}

/// Gives the memory of the last drawn line back.
pub(crate) fn free_scratch() {
    drop(SCRATCH.take());
}

/// The text of the drawn line, copied out of the buffer: what runs while the line is drawn
/// (syntax, search, 'statuscolumn', providers) can read other lines and does not move it.
///
/// Of a long line only the part up to some way behind the drawn position is held, so a redraw costs
/// what it shows and not the length of the line.
pub(crate) struct LineText<'b> {
    /// `None` for a row without text: virtual lines below the last line, or of a concealed one.
    source: Option<(LiveBuffer<'b>, i32)>,
    /// What is held, and a NUL.
    held: Vec<u8>,
    len: usize,
}

/// How much of the line is held behind the position that is drawn.
const AHEAD: usize = 1024;

/// The longest run of characters that is drawn at once. What is held goes far enough behind it for
/// the composing characters of the last one.
pub(crate) const RUN: i32 = 512;

impl<'b> LineText<'b> {
    pub(crate) fn empty() -> Self {
        Self {
            source: None,
            held: Self::memory(),
            len: 0,
        }
    }

    /// The memory of the last line, with the NUL of an empty one.
    fn memory() -> Vec<u8> {
        let mut held = SCRATCH.with_borrow_mut(|scratch| core::mem::take(&mut scratch.line));
        held.clear();
        held.push(0);
        held
    }

    /// Line `n` of `buffer`, held from the start to some way behind `at`.
    pub(crate) fn of_line(buffer: LiveBuffer<'b>, n: i32, at: i32) -> Self {
        let mut text = Self {
            source: Some((buffer, n)),
            held: Self::memory(),
            len: usize::MAX,
        };
        text.extend(at, 4 * AHEAD);
        text
    }

    /// Holds the line up to `ahead` bytes behind `at`, or to its end.
    fn extend(&mut self, at: i32, ahead: usize) {
        let Some((buffer, n)) = self.source else {
            return;
        };
        let held = &mut self.held;
        self.len = crate::storage::memline::with_buf_line(buffer, n, |line| {
            let end = usize::try_from(at)
                .unwrap_or(0)
                .saturating_add(ahead)
                .min(line.len());
            held.pop();
            if let Some(more) = line.get(held.len()..end) {
                held.extend_from_slice(more);
            }
            held.push(0);
            line.len()
        });
    }

    fn is_whole(&self) -> bool {
        self.held.len() > self.len
    }

    /// Has the text behind `at` ready that drawing one character looks at.
    #[inline(always)]
    pub(crate) fn hold(&mut self, at: i32) {
        let at = at.max(0);
        if !self.is_whole() && at as usize + AHEAD >= self.held.len() {
            // As much again as was passed: a line that is passed to its end is copied once or twice.
            self.extend(at, at as usize + 4 * AHEAD);
        }
    }

    /// Has the whole line ready, for what looks at more than one character.
    pub(crate) fn hold_all(&mut self) {
        if !self.is_whole() {
            self.extend(0, usize::MAX);
        }
    }

    /// The held text from `at` on, with a NUL behind it.
    #[inline(always)]
    pub(crate) fn tail(&self, at: i32) -> &[u8] {
        self.held.get(at as usize..).unwrap_or(&[0])
    }

    /// The byte at `at`, 0 behind the end of the line.
    #[inline(always)]
    pub(crate) fn byte(&self, at: i32) -> u8 {
        self.held.get(at as usize).copied().unwrap_or(0)
    }

    /// The held text with a NUL behind it.
    pub(crate) fn held(&self) -> &[u8] {
        &self.held
    }

    /// The character at `at`: `measure` gives it for the text from there on, with its length second.
    /// One whose composing characters go on behind the held text is looked at again in the whole line.
    #[inline(always)]
    pub(crate) fn character(
        &mut self,
        at: i32,
        measure: impl Fn(&[u8]) -> (u32, i32, i32),
    ) -> (u32, i32, i32) {
        let found = measure(self.tail(at));
        if found.1 as usize >= AHEAD / 2 && !self.is_whole() {
            self.hold_all();
            return measure(self.tail(at));
        }
        found
    }
}

impl Drop for LineText<'_> {
    fn drop(&mut self) {
        keep(|scratch| &mut scratch.line, core::mem::take(&mut self.held));
    }
}

/// Text that is drawn between or instead of the characters of the line (`p_extra`): an expanded tab,
/// a special character written out, a chunk of virtual text, the text of a closed fold. It stays,
/// with the position in it, until the next one comes.
#[derive(Default)]
pub struct ExtraText {
    bytes: Vec<u8>,
    at: usize,
}

impl ExtraText {
    /// An empty text to append to.
    pub(crate) fn start(&mut self) -> &mut Vec<u8> {
        if self.bytes.capacity() == 0 {
            self.bytes = SCRATCH.with_borrow_mut(|scratch| core::mem::take(&mut scratch.extra));
        }
        self.bytes.clear();
        self.at = 0;
        &mut self.bytes
    }

    pub(crate) fn set(&mut self, text: &[u8]) {
        self.start().extend_from_slice(text);
    }

    /// What is still to be drawn.
    #[inline(always)]
    pub(crate) fn rest(&self) -> &[u8] {
        self.bytes.get(self.at..).unwrap_or(&[])
    }

    #[inline(always)]
    pub(crate) fn is_done(&self) -> bool {
        self.rest().first().is_none_or(|&byte| byte == 0)
    }

    #[inline(always)]
    pub(crate) fn advance(&mut self, bytes: usize) {
        self.at += bytes;
    }
}

impl Drop for ExtraText {
    fn drop(&mut self) {
        keep(
            |scratch| &mut scratch.extra,
            core::mem::take(&mut self.bytes),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_without_text_has_a_nul_everywhere() {
        let mut text = LineText::empty();
        text.hold(0);
        text.hold_all();
        assert_eq!(text.tail(0), [0]);
        assert_eq!(text.tail(7), [0]);
        assert_eq!((text.byte(0), text.byte(9)), (0, 0));
    }

    #[test]
    fn extra_text_is_drawn_from_its_position_on() {
        let mut extra = ExtraText::default();
        assert!(extra.is_done());
        extra.set(b"<ff>");
        extra.advance(1);
        assert_eq!(extra.rest(), b"ff>");
        extra.advance(9);
        assert!(extra.is_done());
        extra.set(b"ab");
        assert_eq!(extra.rest(), b"ab");
        extra.set(b"");
        assert!(extra.is_done());
    }
}
