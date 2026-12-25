//! Buffered file input for Vimscript `:source`.

use std::{
    fs::File,
    io::{BufRead, BufReader, ErrorKind, Read},
};

/// What stdio reads ahead: a script may change the part of its own file that is not read yet.
const READ_AHEAD: usize = 4096;

/// A script being sourced. Its end is final, as in stdio: what is written to the file after the
/// end was seen, by the last lines of the script itself or by another process, is not executed.
pub(super) struct ScriptReader<R = File> {
    input: BufReader<R>,
    at_end: bool,
}

impl<R: Read> ScriptReader<R> {
    pub(super) fn new(input: R) -> Self {
        Self {
            input: BufReader::with_capacity(READ_AHEAD, input),
            at_end: false,
        }
    }
}

/// Reads up to `dest.len() - 1` bytes from `reader` (stopping after `\n` or EOF) into `dest`,
/// NUL-terminating the slice like C `fgets`, without snapshotting unread parts of the file.
/// Returns `None` on EOF or I/O error when no bytes were read; otherwise returns the byte count
/// up to the first NUL byte (matching `fgets` + `strlen`).
pub(super) fn script_read_line<R: Read>(
    reader: &mut ScriptReader<R>,
    dest: &mut [u8],
) -> Option<usize> {
    let max_read = dest.len().checked_sub(1)?;
    if max_read == 0 {
        dest[0] = 0;
        return None;
    }
    let mut written = 0;
    while written < max_read && !reader.at_end {
        let avail = match reader.input.fill_buf() {
            Ok([]) => {
                reader.at_end = true;
                break;
            }
            Ok(buf) => buf,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let limit = avail.len().min(max_read - written);
        let newline = memchr::memchr(b'\n', &avail[..limit]);
        let take = newline.map_or(limit, |at| at + 1);
        dest[written..written + take].copy_from_slice(&avail[..take]);
        reader.input.consume(take);
        written += take;
        if newline.is_some() {
            break;
        }
    }
    if written == 0 {
        return None;
    }
    dest[written] = 0;
    Some(memchr::memchr(0, &dest[..written]).unwrap_or(written))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn script_read_line_matches_fgets_chunking_eof_and_nul() {
        let mut reader = ScriptReader::new(Cursor::new(b"echo 1\nlong_line_here\ntail".as_slice()));
        let mut buf = [0xffu8; 10];

        assert_eq!(script_read_line(&mut reader, &mut buf), Some(7));
        assert_eq!(&buf[..8], b"echo 1\n\0");

        assert_eq!(script_read_line(&mut reader, &mut buf), Some(9));
        assert_eq!(&buf[..10], b"long_line\0");

        assert_eq!(script_read_line(&mut reader, &mut buf), Some(6));
        assert_eq!(&buf[..7], b"_here\n\0");

        assert_eq!(script_read_line(&mut reader, &mut buf), Some(4));
        assert_eq!(&buf[..5], b"tail\0");

        assert_eq!(script_read_line(&mut reader, &mut buf), None);

        let mut nul_reader = ScriptReader::new(Cursor::new(b"ab\0cd\n".as_slice()));
        assert_eq!(script_read_line(&mut nul_reader, &mut buf), Some(2));
        assert_eq!(&buf[..7], b"ab\0cd\n\0");
    }

    /// A file that got more text each time its end was read.
    struct Growing(Vec<&'static [u8]>);

    impl Read for Growing {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let next = self.0.remove(0);
            buf[..next.len()].copy_from_slice(next);
            Ok(next.len())
        }
    }

    #[test]
    fn text_added_after_the_end_was_seen_is_not_read() {
        let mut buf = [0u8; 20];
        // The end is seen after a last line without a newline, or by the read after it.
        for (text, len) in [(b"last".as_slice(), 4), (b"last\n".as_slice(), 5)] {
            let mut reader = ScriptReader::new(Growing(vec![text, b"", b"added\n"]));
            assert_eq!(script_read_line(&mut reader, &mut buf), Some(len));
            assert_eq!(script_read_line(&mut reader, &mut buf), None);
            assert_eq!(script_read_line(&mut reader, &mut buf), None);
        }
    }
}
