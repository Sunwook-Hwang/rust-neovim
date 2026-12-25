//! The text of a command line, for the crates that read what was entered.

use std::{cell::Cell, rc::Rc};

/// The buffer of a command line: the text, a NUL and room for typing.
pub type CommandText = Rc<[Cell<u8>]>;

/// What was entered on a command line, moved out of its record.
pub struct EnteredText {
    buffer: CommandText,
    length: usize,
}

impl EnteredText {
    /// The text in `buffer`, up to its first NUL.
    pub fn new(buffer: CommandText) -> Self {
        let length = buffer
            .iter()
            .position(|byte| byte.get() == 0)
            .unwrap_or(buffer.len());
        Self { buffer, length }
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn cells(&self) -> &[Cell<u8>] {
        &self.buffer[..self.length]
    }

    pub fn bytes(&self) -> impl ExactSizeIterator<Item = u8> + '_ {
        self.cells().iter().map(Cell::get)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(bytes: &[u8]) -> CommandText {
        bytes.iter().copied().map(Cell::new).collect()
    }

    #[test]
    fn entered_text_ends_at_the_first_nul() {
        let text = EnteredText::new(buffer(b"1+1\0rest\0"));
        assert!(text.bytes().eq(*b"1+1"));
        assert!(!text.is_empty());
        assert!(EnteredText::new(buffer(b"\0\0")).is_empty());
        assert_eq!(EnteredText::new(buffer(b"")).bytes().len(), 0);
    }
}
