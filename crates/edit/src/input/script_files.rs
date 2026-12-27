//! The files that keys are read from: `nvim -s file` and `:source! file`.

use core::cell::RefCell;
use std::{
    fs::File,
    io::{BufRead, BufReader, ErrorKind},
};

/// nvim's `NSCRIPT`.
pub(crate) const MAXIMUM: usize = 15;

thread_local! {
    /// The files that are being read, the one that is read now is the last.
    static OPEN: RefCell<Vec<BufReader<File>>> = const { RefCell::new(Vec::new()) };
}

/// How many files are open.
pub(crate) fn count() -> usize {
    OPEN.with_borrow(Vec::len)
}

pub(crate) fn is_open() -> bool {
    count() != 0
}

/// Reads the next keys from `file`, then goes on with the file that is read now.
pub(super) fn push(file: File) {
    OPEN.with_borrow_mut(|open| open.push(BufReader::new(file)));
}

/// Closes the file that is read now. False when there is none.
pub(super) fn pop() -> bool {
    OPEN.with_borrow_mut(Vec::pop).is_some()
}

/// The next byte of the file that is read now, `None` at its end and after an error.
pub(super) fn read_byte() -> Option<u8> {
    OPEN.with_borrow_mut(|open| {
        let file = open.last_mut()?;
        let byte = loop {
            match file.fill_buf() {
                Ok(bytes) => break *bytes.first()?,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => return None,
            }
        };
        file.consume(1);
        Some(byte)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_file_is_read_first() {
        let path = std::env::temp_dir().join(format!("script_files_{}", std::process::id()));
        std::fs::write(&path, b"a\0b").expect("a file");
        let open = || push(File::open(&path).expect("the file"));
        assert_eq!(read_byte(), None);
        open();
        assert_eq!(read_byte(), Some(b'a'));
        open();
        assert_eq!(count(), 2);
        assert_eq!([read_byte(), read_byte()], [Some(b'a'), Some(0)]);
        assert!(pop());
        assert_eq!(
            [read_byte(), read_byte(), read_byte()],
            [Some(0), Some(b'b'), None]
        );
        assert!(pop() && !pop() && !is_open());
        std::fs::remove_file(&path).expect("the file");
    }
}
