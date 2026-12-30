//! Text files that are read line by line into a buffer of a fixed size.

use core::ffi::CStr;
use std::{
    borrow::Cow,
    fs::File,
    io::{self, BufRead, BufReader, ErrorKind, Seek, SeekFrom},
    path::Path,
};

/// `name` as a path of the operating system.
pub fn path_of(name: &CStr) -> Cow<'_, Path> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Cow::Borrowed(Path::new(std::ffi::OsStr::from_bytes(name.to_bytes())))
    }
    #[cfg(not(unix))]
    {
        match name.to_string_lossy() {
            Cow::Borrowed(name) => Cow::Borrowed(Path::new(name)),
            Cow::Owned(name) => Cow::Owned(name.into()),
        }
    }
}

/// An open text file with the place it was read to.
pub struct LineReader {
    file: BufReader<File>,
    position: u64,
}

impl LineReader {
    pub fn open(name: &CStr) -> Option<Self> {
        let file = File::open(path_of(name)).ok()?;
        Some(Self {
            file: BufReader::new(file),
            position: 0,
        })
    }

    /// Reads `file` from byte `position` on.
    pub fn at(mut file: File, position: u64) -> io::Result<Self> {
        file.seek(SeekFrom::Start(position))?;
        Ok(Self {
            file: BufReader::new(file),
            position,
        })
    }

    /// Where the next line starts.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// `vim_fgets()`: reads a line with its newline and a NUL into `buf`. What does not fit is thrown
    /// away. True at the end of the file, also when that comes right after a line that fills `buf`.
    pub fn read_line(&mut self, buf: &mut [u8]) -> bool {
        let size = buf.len();
        buf[size - 2] = 0;
        let mut found = self.read_part(buf);
        if !matches!(buf[size - 2], 0 | b'\n') {
            buf[size - 1] = 0;
            let mut rest = [0u8; 200];
            loop {
                rest[198] = 0;
                found = self.read_part(&mut rest);
                if !found || matches!(rest[198], 0 | b'\n') {
                    break;
                }
            }
        }
        !found
    }

    /// `fgets()`: false when nothing was read, `buf` is unchanged then.
    fn read_part(&mut self, buf: &mut [u8]) -> bool {
        let room = buf.len() - 1;
        let mut copied = 0;
        while copied < room {
            let rest = match self.file.fill_buf() {
                Ok(rest) => rest,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return false,
            };
            if rest.is_empty() {
                break;
            }
            let rest = &rest[..rest.len().min(room - copied)];
            let newline = memchr::memchr(b'\n', rest);
            let len = newline.map_or(rest.len(), |at| at + 1);
            buf[copied..copied + len].copy_from_slice(&rest[..len]);
            copied += len;
            self.file.consume(len);
            self.position += len as u64;
            if newline.is_some() {
                break;
            }
        }
        if copied > 0 {
            buf[copied] = 0;
        }
        copied > 0
    }
}

impl io::Read for LineReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = self.file.read(buf)?;
        self.position += len as u64;
        Ok(len)
    }
}

#[cfg(test)]
mod tests {
    use super::LineReader;
    use std::io::Write;

    fn lines(name: &str, content: &[u8], size: usize) -> Vec<(Vec<u8>, u64)> {
        let path = std::env::temp_dir().join(format!("rvim-{name}-{}", std::process::id()));
        std::fs::File::create(&path)
            .and_then(|mut file| file.write_all(content))
            .expect("the file is written");
        let file = std::fs::File::open(&path).expect("the file is there");
        let mut reader = LineReader::at(file, 0).expect("a file can seek");
        let mut found = Vec::new();
        let mut buf = vec![0u8; size];
        while !reader.read_line(&mut buf) {
            let len = buf.iter().position(|&b| b == 0).expect("a NUL at the end");
            found.push((buf[..len].to_vec(), reader.position()));
        }
        std::fs::remove_file(&path).expect("the file is removed");
        found
    }

    #[test]
    fn reads_lines_like_vim_fgets() {
        assert_eq!(
            lines("short", b"ab\n\ncd", 10),
            [
                (b"ab\n".to_vec(), 3),
                (b"\n".to_vec(), 4),
                (b"cd".to_vec(), 6)
            ]
        );
        // Four bytes fit in five; the rest of the line is skipped.
        assert_eq!(
            lines("long", b"abcdefgh\nij\n", 5),
            [(b"abcd".to_vec(), 9), (b"ij\n".to_vec(), 12)]
        );
        // A last line without a newline is given when a rest of it was skipped, but it is lost when it
        // just fits: the look for its rest finds the end of the file.
        assert_eq!(
            lines("last", b"ab\ncdefgh", 5),
            [(b"ab\n".to_vec(), 3), (b"cdef".to_vec(), 9)]
        );
        assert_eq!(lines("fits", b"ab\ncdef", 5), [(b"ab\n".to_vec(), 3)]);
        assert_eq!(lines("empty", b"", 5), []);
    }
}
