//! One look at a file: its text, if nobody writes it at the moment, and what that is for the buffer. For a worker.
#![forbid(unsafe_code)]

use super::{
    diff::{self, Change},
    text::{Decoded, Reading, Text, decode},
};
use std::{
    fs::{self, File, Metadata},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

/// A longer file is left to `:checktime`.
pub const MAX_BYTES: u64 = 256 << 20;

/// Which version of a file it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub seconds: i64,
    pub nanos: i64,
    pub size: u64,
    pub mode: u32,
    pub inode: u64,
}

pub struct Request {
    pub path: PathBuf,
    pub reading: Reading,
    /// What the buffer and the file last had in common.
    pub base: Option<Arc<Text>>,
    pub buffer: Arc<Text>,
}

/// How the text of the file, that of the buffer and the base belong together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relation {
    pub file_is_base: bool,
    pub file_is_buffer: bool,
    /// True without a base: nothing speaks against it.
    pub buffer_is_base: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// There is no such file.
    Missing,
    /// It was written while it was read.
    Unstable,
    /// Not a file that can be read, or too long.
    Unreadable,
    /// The system could not do it now, for example because too many files are open.
    Failed,
    /// It ends inside a character.
    Cut(Stamp),
    Text(Stamp, Relation),
    /// The editor has to read it into lines: see [`Look::of_lines`].
    Reader(Stamp),
    /// To be read again as if it were opened now.
    OtherFormat(Stamp),
    /// To be read again as it was read before.
    Whole(Stamp),
}

pub struct Look {
    pub found: Found,
    /// The text of the file, with [`Found::Text`].
    pub file: Option<Arc<Text>>,
    /// What makes the text of the file out of that of the buffer. `None` when it was not found out.
    pub changes: Option<Vec<Change>>,
}

impl Look {
    fn without_text(found: Found) -> Self {
        Self {
            found,
            file: None,
            changes: None,
        }
    }

    pub fn at(request: &Request) -> Self {
        let (stamp, bytes) = match read(&request.path) {
            Ok(read) => read,
            Err(found) => return Self::without_text(found),
        };
        Self::without_text(
            match decode(bytes, &request.reading, request.base.as_deref()) {
                Decoded::Lines(file) => {
                    return Self::of_lines(
                        stamp,
                        Text::Owned(file),
                        request.base.as_deref(),
                        &request.buffer,
                    );
                }
                Decoded::Cut => Found::Cut(stamp),
                Decoded::Reader => Found::Reader(stamp),
                Decoded::OtherFormat => Found::OtherFormat(stamp),
                Decoded::Whole => Found::Whole(stamp),
            },
        )
    }

    pub fn of_lines(stamp: Stamp, file: Text, base: Option<&Text>, buffer: &Text) -> Self {
        let relation = Relation {
            file_is_base: base.is_some_and(|base| base.is_same(&file)),
            file_is_buffer: buffer.is_same(&file),
            buffer_is_base: base.is_none_or(|base| base.is_same(buffer)),
        };
        let is_wanted = relation.buffer_is_base && !relation.file_is_buffer;
        let changes = is_wanted.then(|| diff::changes(buffer, &file)).flatten();
        Self {
            found: Found::Text(stamp, relation),
            file: Some(Arc::new(file)),
            changes,
        }
    }
}

/// The version that the file `path` has now.
pub fn stamp(path: &Path) -> io::Result<Stamp> {
    Ok(stamp_of(&fs::metadata(path)?))
}

#[cfg(unix)]
fn stamp_of(meta: &Metadata) -> Stamp {
    use std::os::unix::fs::MetadataExt;
    Stamp {
        seconds: meta.mtime(),
        nanos: meta.mtime_nsec(),
        size: meta.size(),
        mode: meta.mode(),
        inode: meta.ino(),
    }
}

#[cfg(not(unix))]
fn stamp_of(meta: &Metadata) -> Stamp {
    let since = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .unwrap_or_default();
    Stamp {
        seconds: since.as_secs().cast_signed(),
        nanos: since.subsec_nanos().into(),
        size: meta.len(),
        // As the C runtime of Windows gives it.
        mode: if meta.permissions().readonly() {
            0o100444
        } else {
            0o100666
        },
        inode: 0,
    }
}

fn read(path: &Path) -> Result<(Stamp, Vec<u8>), Found> {
    let failed = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Found::Missing,
        io::ErrorKind::PermissionDenied => Found::Unreadable,
        _ => Found::Failed,
    };
    // Not opened when it is something else: a FIFO would wait for its writer.
    let is_readable = |meta: &Metadata| meta.is_file() && meta.len() <= MAX_BYTES;
    if !is_readable(&fs::metadata(path).map_err(failed)?) {
        return Err(Found::Unreadable);
    }
    let mut file = File::open(path).map_err(failed)?;
    let before = file.metadata().map_err(failed)?;
    if !is_readable(&before) {
        return Err(Found::Unreadable);
    }
    let mut bytes = Vec::with_capacity(before.len() as usize + 1);
    (&mut file)
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    let was = stamp_of(&before);
    let is_still = |meta: io::Result<Metadata>| meta.is_ok_and(|meta| stamp_of(&meta) == was);
    if bytes.len() as u64 != was.size || !is_still(file.metadata()) || !is_still(fs::metadata(path))
    {
        return Err(Found::Unstable);
    }
    Ok((was, bytes))
}
