//! The clipboard of the tests: a file for each selection, and one that lists every write.
use crate::{Clipboard, EMPTY_STAMP, Look, Selection, encode_stamp};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub(crate) struct Files(PathBuf);

impl Files {
    pub(crate) fn new(directory: PathBuf) -> Self {
        Self(directory)
    }

    fn file(&self, selection: Selection) -> PathBuf {
        self.0.join(match selection {
            Selection::Clipboard => "clipboard",
            Selection::Primary => "primary",
        })
    }
}

/// FNV-1a 64-bit step over `bytes`.
fn fnv1a_extend(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x1000_0000_01b3);
    }
    hash
}

/// Metadata-only look for the test-folder clipboard file (never reads file contents).
pub(crate) fn look_in(directory: &Path) -> Look {
    let path = directory.join("clipboard");
    let Ok(meta) = fs::metadata(&path) else {
        return Look {
            stamp: EMPTY_STAMP,
            has_text: false,
        };
    };
    let len = meta.len();
    if len == 0 {
        return Look {
            stamp: EMPTY_STAMP,
            has_text: false,
        };
    }
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    hash = fnv1a_extend(hash, &len.to_le_bytes());
    if let Ok(modified) = meta.modified()
        && let Ok(since) = modified.duration_since(UNIX_EPOCH)
    {
        hash = fnv1a_extend(hash, &since.as_secs().to_le_bytes());
        hash = fnv1a_extend(hash, &since.subsec_nanos().to_le_bytes());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        hash = fnv1a_extend(hash, &meta.ino().to_le_bytes());
        hash = fnv1a_extend(hash, &meta.ctime().to_le_bytes());
        hash = fnv1a_extend(hash, &meta.ctime_nsec().to_le_bytes());
    }
    Look {
        stamp: encode_stamp(hash),
        has_text: true,
    }
}

impl Clipboard for Files {
    fn write(&mut self, selection: Selection, text: &str) -> Result<(), String> {
        let written = || {
            fs::create_dir_all(&self.0)?;
            fs::write(self.file(selection), text)?;
            let mut log = fs::File::options()
                .create(true)
                .append(true)
                .open(self.0.join("writes"))?;
            writeln!(log, "{selection:?} {}", text.len())
        };
        written().map_err(|error| error.to_string())
    }

    fn read(&mut self, selection: Selection) -> Result<Option<String>, String> {
        Ok(fs::read_to_string(self.file(selection)).ok())
    }

    fn look(&mut self) -> Option<Look> {
        Some(look_in(&self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_look_tracks_empty_and_overwrites_without_reading_text() {
        let dir = std::env::temp_dir().join(format!("rvim-clip-stamp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            look_in(&dir),
            Look {
                stamp: EMPTY_STAMP,
                has_text: false
            }
        );

        let mut files = Files::new(dir.clone());
        files.write(Selection::Clipboard, "abc").unwrap();
        let s1 = look_in(&dir);
        assert!(s1.has_text && s1.stamp != EMPTY_STAMP);
        assert_eq!(look_in(&dir), s1);

        fs::write(dir.join("clipboard"), "wxyz").unwrap();
        let s2 = look_in(&dir);
        assert!(s2.has_text && s2.stamp != s1.stamp);

        fs::write(dir.join("clipboard"), "").unwrap();
        assert_eq!(
            look_in(&dir),
            Look {
                stamp: EMPTY_STAMP,
                has_text: false
            }
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
