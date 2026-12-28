//! The text an expression is parsed from and the parser's place in it.
//!
//! The text is one NUL-terminated string for the whole parse, whoever owns it: a command line, a
//! script line, an `:execute` string, a lambda body. Line continuation never reaches this level:
//! the script reader joins `\` lines before the command runs, and nothing in the parser asks
//! `EvalArg` for another line. So a cursor only ever borrows, and no parser function writes to
//! the text.
use super::userfunc::Exarg;
use core::ffi::CStr;
use reovim_base::line_source::LineText;
use std::ffi::CString;

/// A place in the expression text. Reading at the end yields the terminating NUL, and the cursor
/// cannot move past it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cursor<'a> {
    /// The text with the terminating NUL.
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    #[inline]
    pub(super) fn new(text: impl Into<LineText<'a>>) -> Self {
        Self {
            bytes: text.into().to_bytes_with_nul(),
            pos: 0,
        }
    }

    /// Offset from the start of the text.
    #[inline]
    pub(super) const fn pos(&self) -> usize {
        self.pos
    }

    /// The byte under the cursor, `0` at the end.
    #[inline]
    pub(super) fn peek(&self) -> u8 {
        self.bytes[self.pos]
    }

    /// The byte `ahead` places after the cursor, `0` from the end on.
    #[inline]
    pub(super) fn peek_at(&self, ahead: usize) -> u8 {
        match self.bytes.get(self.pos + ahead) {
            Some(&byte) => byte,
            None => 0,
        }
    }

    /// The byte before the cursor, `0` at the start of the text.
    #[inline]
    pub(super) fn previous(&self) -> u8 {
        if self.pos == 0 {
            0
        } else {
            self.bytes[self.pos - 1]
        }
    }

    /// Moves `count` bytes on, at most to the end.
    #[inline]
    pub(super) fn advance(&mut self, count: usize) {
        let end = self.bytes.len() - 1;
        self.pos = if count < end - self.pos {
            self.pos + count
        } else {
            end
        };
    }

    /// Moves over spaces and tabs.
    #[inline]
    pub(super) fn skip_white(&mut self) {
        while matches!(self.bytes[self.pos], b' ' | b'\t') {
            self.pos += 1;
        }
    }

    /// Moves `count` bytes on and then over spaces and tabs.
    #[inline]
    pub(super) fn advance_white(&mut self, count: usize) {
        self.advance(count);
        self.skip_white();
    }

    /// The first byte at or after the cursor that is not a space or tab.
    #[inline]
    pub(super) fn peek_after_white(&self) -> u8 {
        let mut ahead = *self;
        ahead.skip_white();
        ahead.peek()
    }

    /// The text from the cursor on, as error messages quote it.
    #[inline]
    pub(super) fn rest(&self) -> LineText<'a> {
        LineText::new(&self.bytes[self.pos..])
    }

    /// The bytes from the cursor to the end.
    #[inline]
    pub(super) fn bytes(&self) -> &'a [u8] {
        &self.bytes[self.pos..self.bytes.len() - 1]
    }

    /// The bytes between an earlier place in the same text and the cursor.
    #[inline]
    pub(super) fn since(&self, start: Cursor<'a>) -> &'a [u8] {
        &self.bytes[start.pos..self.pos]
    }
}

/// The name of a variable or function in an expression.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Name<'a> {
    /// Spelled out in the source: the first `len` bytes of `text`.
    Source { text: LineText<'a>, len: usize },
    /// Built from a `name{expr}` in the source.
    Expanded(CString),
}

impl Name<'_> {
    /// The name in C form: a [`Name::Source`] goes on with the rest of the expression, so use it
    /// together with [`Name::len`].
    #[inline]
    pub(super) fn text(&self) -> LineText<'_> {
        match self {
            Self::Source { text, .. } => *text,
            Self::Expanded(name) => name.as_c_str().into(),
        }
    }

    #[inline]
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Source { len, .. } => *len,
            Self::Expanded(name) => name.as_bytes().len(),
        }
    }

    #[inline]
    pub(super) fn bytes(&self) -> &[u8] {
        &self.text().to_bytes_with_nul()[..self.len()]
    }

    #[inline]
    pub(super) fn is_expanded(&self) -> bool {
        matches!(self, Self::Expanded(_))
    }
}

/// Why no [`Name`] was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NameError {
    /// There is no name here.
    Missing,
    /// A `name{expr}` whose `{` is not closed or whose `expr` failed.
    Expansion,
}

/// The argument of `command`.
pub(super) fn command_argument(command: &Exarg) -> LineText<'_> {
    command.argument_text()
}

/// Runs `parse` on the text at `*arg` and moves `*arg` to where it stopped. The text may belong to
/// `command`.
///
/// # Safety
/// `*arg` points to a NUL-terminated string that nothing writes to or frees while `parse` runs.
#[inline]
pub(super) unsafe fn with_cursor<R>(
    arg: *mut *mut u8,
    command: Option<&Exarg>,
    parse: impl FnOnce(&mut Cursor<'_>) -> R,
) -> R {
    // SAFETY: the caller vouches for the string; the cursor stays inside it.
    unsafe {
        let start = *arg;
        let text = command.and_then(|command| command.text_at(start));
        let text = text.unwrap_or_else(|| CStr::from_ptr(start.cast()));
        let mut cursor = Cursor::new(text);
        let result = parse(&mut cursor);
        *arg = start.add(cursor.pos());
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_stops_at_the_terminator() {
        let mut c = Cursor::new(c"ab");
        assert_eq!(
            (c.previous(), c.peek(), c.peek_at(1), c.peek_at(2)),
            (0, b'a', b'b', 0)
        );
        c.advance(2);
        assert_eq!(
            (c.previous(), c.peek(), c.peek_at(5), c.pos()),
            (b'b', 0, 0, 2)
        );
        c.advance_white(9);
        assert_eq!((c.pos(), c.rest(), c.bytes()), (2, c"".into(), &b""[..]));
    }

    #[test]
    fn cursor_skips_only_spaces_and_tabs() {
        let mut c = Cursor::new(c" \t\n x");
        assert_eq!(c.peek_after_white(), b'\n');
        assert_eq!(c.pos(), 0);
        c.skip_white();
        assert_eq!((c.pos(), c.rest()), (2, c"\n x".into()));
        c.advance_white(1);
        assert_eq!(c.rest(), c"x".into());
    }

    #[test]
    fn since_is_the_text_between_two_places() {
        let start = Cursor::new(c"{x -> x + 1}");
        let mut end = start;
        end.advance(5);
        assert_eq!(end.since(start), b"{x ->");
        let empty = end;
        assert_eq!(end.since(empty), b"");
    }

    #[test]
    fn names_know_their_length() {
        let source = Name::Source {
            text: c"foo(1)".into(),
            len: 3,
        };
        assert_eq!(
            (source.len(), source.text(), source.is_expanded()),
            (3, c"foo(1)".into(), false)
        );
        let built = Name::Expanded(c"foobar".to_owned());
        assert_eq!(
            (built.len(), built.text(), built.is_expanded()),
            (6, c"foobar".into(), true)
        );
    }
}
