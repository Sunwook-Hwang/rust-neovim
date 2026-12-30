//! The files that take the messages: `:redir > {file}` and 'verbosefile'.

use core::cell::RefCell;
use core::ffi::CStr;
use std::{
    fs::File,
    io::{BufWriter, Write},
    thread::LocalKey,
};

use crate::text_file::path_of;

/// An open file; the end of it writes what still waits.
pub type OutputFile = BufWriter<File>;

/// The place of one of the files, which is open or not.
pub struct OutputSlot(&'static LocalKey<RefCell<Option<OutputFile>>>);

thread_local! {
    static REDIRECTION_FILE: RefCell<Option<OutputFile>> = const { RefCell::new(None) };
    static VERBOSE_FILE: RefCell<Option<OutputFile>> = const { RefCell::new(None) };
}
/// The messages after `:redir > {file}`.
pub static REDIRECTION: OutputSlot = OutputSlot(&REDIRECTION_FILE);
/// The messages with 'verbosefile'.
pub static VERBOSE: OutputSlot = OutputSlot(&VERBOSE_FILE);

impl OutputSlot {
    pub fn is_open(&self) -> bool {
        self.0.with_borrow(Option::is_some)
    }

    /// Adds `bytes` to the file, when it is open. As in nvim nobody hears of a full disk.
    pub fn write(&self, bytes: &[u8]) {
        self.0.with_borrow_mut(|file| {
            if let Some(file) = file {
                let _ = file.write_all(bytes);
            }
        });
    }

    /// Puts `file` in the place of the one that is open, and gives that.
    pub fn replace(&self, file: Option<OutputFile>) -> Option<OutputFile> {
        self.0.replace(file)
    }

    pub fn close(&self) {
        drop(self.replace(None));
    }
}

/// Opens `name` to write at its end, or in the place of what it has.
pub fn open(name: &CStr, append: bool) -> std::io::Result<OutputFile> {
    let mut options = File::options();
    if append {
        options.append(true);
    } else {
        options.write(true).truncate(true);
    }
    options.create(true).open(path_of(name)).map(BufWriter::new)
}

/// Writes what still waits in the files: the process ends, and no file is closed then.
pub fn flush_all() {
    for slot in [&REDIRECTION, &VERBOSE] {
        slot.0.with_borrow_mut(|file| {
            if let Some(file) = file {
                let _ = file.flush();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{REDIRECTION, VERBOSE, flush_all, open};

    #[test]
    fn a_file_is_cut_or_continued_and_its_end_is_written() {
        let path = std::env::temp_dir().join(format!("rvim-output-{}", std::process::id()));
        let name = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        assert!(!VERBOSE.is_open());
        VERBOSE.write(b"lost");
        VERBOSE.replace(open(&name, false).ok());
        VERBOSE.write(b"one\0");
        flush_all();
        assert_eq!(std::fs::read(&path).unwrap(), b"one\0");
        VERBOSE.close();
        assert!(!VERBOSE.is_open());
        REDIRECTION.replace(open(&name, true).ok());
        REDIRECTION.write(b"two");
        REDIRECTION.close();
        assert_eq!(std::fs::read(&path).unwrap(), b"one\0two");
        drop(open(&name, false));
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        std::fs::remove_file(&path).unwrap();
        assert!(open(c"/", true).is_err());
    }
}
