//! Buffered file input for Vimscript `:source`.

use std::io::{BufRead, ErrorKind};

/// Reads up to `dest.len() - 1` bytes from `reader` (stopping after `\n` or EOF) into `dest`,
/// NUL-terminating the slice like C `fgets`, without snapshotting unread parts of the file.
/// Returns `None` on EOF or I/O error when no bytes were read; otherwise returns the byte count
/// up to the first NUL byte (matching `fgets` + `strlen`).
pub(super) fn script_read_line(reader: &mut impl BufRead, dest: &mut [u8]) -> Option<usize> {
    let max_read = dest.len().checked_sub(1)?;
    if max_read == 0 {
        dest[0] = 0;
        return None;
    }
    let mut written = 0;
    while written < max_read {
        let avail = match reader.fill_buf() {
            Ok([]) => break,
            Ok(buf) => buf,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let limit = avail.len().min(max_read - written);
        let newline = memchr::memchr(b'\n', &avail[..limit]);
        let take = newline.map_or(limit, |at| at + 1);
        dest[written..written + take].copy_from_slice(&avail[..take]);
        reader.consume(take);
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
        let mut reader = Cursor::new(b"echo 1\nlong_line_here\ntail".as_slice());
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

        let mut nul_reader = Cursor::new(b"ab\0cd\n".as_slice());
        assert_eq!(script_read_line(&mut nul_reader, &mut buf), Some(2));
        assert_eq!(&buf[..7], b"ab\0cd\n\0");
    }
}
