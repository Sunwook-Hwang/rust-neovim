//! Decoded-block storage shared by refill, encoding conversion and line insertion.
use reovim_base::allocation::{fallible, reovim_do_outofmem_msg};

/// The text at hand. The line that is not complete is `start..cursor`, what was read behind it is
/// `size` bytes from `cursor` on. One byte behind `cursor + capacity` is there for the end of a line.
#[derive(Default)]
pub struct Block {
    pub text: Vec<u8>,
    pub cursor: usize,
    pub start: usize,
    /// Below 0 after a failed read.
    pub size: isize,
    pub capacity: usize,
    pub linerest: usize,
    pub carry: [u8; 30],
    pub carry_len: usize,
    pub conv_error: i32,
    pub illegal: i32,
}

impl Block {
    /// Moves the incomplete line to the front and makes room for `size` bytes behind it, or for
    /// less when there is no memory for them. False when there is hardly any.
    pub(crate) fn make_room(&mut self) -> bool {
        let rest = self.linerest;
        self.text.copy_within(self.cursor - rest..self.cursor, 0);
        self.start = 0;
        self.cursor = rest;
        let least = 10.max(self.carry_len as isize + 1);
        while self.size >= least {
            let len = self.size as usize + rest + 1;
            let missing = len.saturating_sub(self.text.len());
            if fallible(|| self.text.try_reserve(missing)).is_ok() {
                self.grow_to(len);
                self.capacity = self.size as usize;
                return true;
            }
            reovim_do_outofmem_msg(len);
            self.size /= 2;
        }
        false
    }

    /// Ends a line that is too long for a line number and a column where it is.
    pub(crate) fn split_line(&mut self) {
        self.grow_to(self.cursor + self.capacity.max(1) + 1);
        self.text[self.cursor] = b'\n';
        self.size = 1;
    }

    /// Makes the text at least `len` bytes long.
    pub(crate) fn grow_to(&mut self, len: usize) {
        if self.text.len() < len {
            self.text.resize(len, 0);
        }
    }

    /// What was read and not yet made into lines.
    pub(crate) fn unread(&self) -> &[u8] {
        &self.text[self.cursor..self.cursor + self.size.max(0) as usize]
    }

    /// Puts the incomplete line in front of the text that now starts at `cursor`.
    pub(crate) fn join_rest(&mut self, cursor: usize) {
        let rest = self.start..self.start + self.linerest;
        self.cursor = cursor;
        self.start = cursor - self.linerest;
        self.text.copy_within(rest, self.start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_incomplete_line_moves_to_the_front_and_back_to_the_text() {
        let mut block = Block {
            text: b"one\ntwo\0".to_vec(),
            start: 4,
            cursor: 7,
            linerest: 3,
            size: 20,
            ..Block::default()
        };
        assert!(block.make_room());
        assert_eq!((block.start, block.cursor, block.capacity), (0, 3, 20));
        assert_eq!(&block.text[..3], b"two");
        assert_eq!(block.text.len(), 24);
        block.join_rest(10);
        assert_eq!((block.start, block.cursor), (7, 10));
        assert_eq!(&block.text[7..10], b"two");
    }

    #[test]
    fn a_split_line_ends_where_it_is() {
        let mut block = Block {
            text: b"abc\0".to_vec(),
            cursor: 3,
            linerest: 3,
            ..Block::default()
        };
        block.split_line();
        assert_eq!(block.unread(), b"\n");
        assert_eq!(&block.text[..4], b"abc\n");
        assert!(block.text.len() > 4);
    }
}
