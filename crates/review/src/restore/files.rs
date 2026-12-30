//! The files of a project: what is recorded of them, and how they are written back without losing anything that was
//! not recorded.

use super::{LARGEST, LeftOut, TOO_LARGE};
use crate::project::{failed, path_of};
use std::{
    collections::HashMap,
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
    time::SystemTime,
};

/// The object was only in the repository of the user, who has removed it.
pub(super) const GONE: &str = "its content is no longer in the repository";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    File,
    Link,
}

/// A recorded file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub kind: Kind,
    /// Always 0 for a link.
    pub permissions: u32,
    pub object: Vec<u8>,
}

/// Tells whether a file is still the one that was recorded.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Stamp {
    size: u64,
    modified: Option<SystemTime>,
    /// The inode, and when it changed.
    #[cfg(unix)]
    inode: (u64, i64, i64),
}

impl Stamp {
    pub fn of(data: &Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt as _;
        Self {
            size: data.len(),
            modified: data.modified().ok(),
            #[cfg(unix)]
            inode: (data.ino(), data.ctime(), data.ctime_nsec()),
        }
    }
}

/// Why a file is not recorded; None if it is.
pub(super) fn not_recorded(data: &Metadata) -> Option<&'static str> {
    if data.is_symlink() {
        None
    } else if !data.is_file() {
        Some("not a regular file, not recorded")
    } else if data.len() > LARGEST {
        Some(TOO_LARGE)
    } else if permissions(data) & 0o444 == 0 {
        Some("not readable, not recorded")
    } else {
        None
    }
}

pub(super) fn permissions(data: &Metadata) -> u32 {
    #[cfg(unix)]
    {
        std::os::unix::fs::PermissionsExt::mode(&data.permissions()) & 0o7777
    }
    #[cfg(not(unix))]
    {
        let _ = data;
        0o644
    }
}

fn set_mode(path: &Path, permissions: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        let permissions = std::os::unix::fs::PermissionsExt::from_mode(permissions);
        fs::set_permissions(path, permissions)
    }
    #[cfg(not(unix))]
    {
        let _ = (path, permissions);
        Ok(())
    }
}

/// Copies an index. Git compares its time with those of the files, to know which of them can have changed at the same
/// moment: with a newer time it would miss such a change.
pub(super) fn copy_with_time(from: &Path, to: &Path) -> Result<(), String> {
    let copy = || {
        let mut index = File::open(from)?;
        let time = index.metadata()?.modified()?;
        let mut content = Vec::new();
        index.read_to_end(&mut content)?;
        let mut copy = File::create_new(to)?;
        copy.write_all(&content)?;
        copy.set_modified(time)
    };
    copy().map_err(|error: io::Error| failed("cannot copy", from, &error))
}

pub(super) fn remove_scratch(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_name().as_encoded_bytes().starts_with(b"tmp-") {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The way back. What cannot be done is skipped, with the reason.
pub(super) struct Work<'s> {
    root: &'s Path,
    /// The files as they were recorded just before. Any other file is not touched.
    seen: &'s HashMap<Vec<u8>, Stamp>,
    pub written: Vec<Vec<u8>>,
    pub removed: Vec<Vec<u8>>,
    pub skipped: LeftOut,
}

impl<'s> Work<'s> {
    pub fn new(root: &'s Path, seen: &'s HashMap<Vec<u8>, Stamp>) -> Self {
        Self {
            root,
            seen,
            written: Vec::new(),
            removed: Vec::new(),
            skipped: LeftOut::new(),
        }
    }

    pub fn skip(&mut self, name: &[u8], reason: &str) {
        self.skipped.insert(name.to_vec(), reason.to_owned());
    }

    /// The path of a file. No folder on the way to it may be a link, which could lead out of the project.
    fn path(&self, name: &[u8], can_make: bool) -> Result<PathBuf, String> {
        let name = path_of(name)?;
        let mut path = self.root.to_path_buf();
        for part in name.parent().into_iter().flat_map(Path::components) {
            path.push(part);
            match path.symlink_metadata() {
                Ok(data) if data.is_dir() => (),
                Ok(_) => return Err("another file is in the place of its folder".to_owned()),
                Err(error) if error.kind() == io::ErrorKind::NotFound && can_make => {
                    fs::create_dir(&path).map_err(|error| failed("cannot make", &path, &error))?;
                }
                Err(error) => return Err(failed("cannot read", &path, &error)),
            }
        }
        Ok(self.root.join(name))
    }

    /// Whether the file is as it was recorded, also if that is not at all.
    fn check(&self, name: &[u8], path: &Path) -> Result<(), String> {
        let data = path.symlink_metadata().ok();
        let is_same = match (&data, self.seen.get(name)) {
            (None, None) => true,
            (Some(data), Some(seen)) => Stamp::of(data) == *seen,
            _ => false,
        };
        if is_same {
            return Ok(());
        }
        Err(match data {
            Some(data) if data.is_dir() => "a folder is in its place",
            Some(_) if !self.seen.contains_key(name) => {
                "a file that is not recorded is in its place"
            }
            _ => "it was changed at the same time",
        }
        .to_owned())
    }

    pub fn write(&mut self, name: &[u8], entry: &Entry, content: &[u8]) {
        let result = self.path(name, true).and_then(|path| {
            self.check(name, &path)?;
            replace(&path, entry, content).map_err(|error| format!("cannot write: {error}"))
        });
        match result {
            Ok(()) => self.written.push(name.to_vec()),
            Err(reason) => self.skip(name, &reason),
        }
    }

    pub fn set_permissions(&mut self, name: &[u8], permissions: u32) {
        let result = self.path(name, false).and_then(|path| {
            self.check(name, &path)?;
            set_mode(&path, permissions).map_err(|error| format!("cannot write: {error}"))
        });
        match result {
            Ok(()) => self.written.push(name.to_vec()),
            Err(reason) => self.skip(name, &reason),
        }
    }

    pub fn remove(&mut self, name: &[u8]) {
        let result = self.path(name, false).and_then(|path| {
            self.check(name, &path)?;
            fs::remove_file(&path).map_err(|error| format!("cannot remove: {error}"))?;
            Ok(path)
        });
        match result {
            Ok(path) => {
                self.removed.push(name.to_vec());
                // The folders that only this file needed.
                let folders = path.ancestors().skip(1);
                for folder in folders.take_while(|folder| *folder != self.root) {
                    if fs::remove_dir(folder).is_err() {
                        break;
                    }
                }
            }
            Err(reason) => self.skip(name, &reason),
        }
    }
}

/// Puts a file in its place at once: nobody sees a part of it, and when the disk is full the old one stays.
fn replace(path: &Path, entry: &Entry, content: &[u8]) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let new = folder.join(format!(".rvim-restore-{}", std::process::id()));
    let make = || {
        match entry.kind {
            Kind::Link => make_link(content, &new)?,
            Kind::File => {
                let mut file = OpenOptions::new().write(true).create_new(true).open(&new)?;
                // Before the content is in it: it may be a secret.
                set_mode(&new, entry.permissions & 0o7700)?;
                file.write_all(content)?;
                set_mode(&new, entry.permissions)?;
            }
        }
        fs::rename(&new, path)
    };
    let result = make();
    if result.is_err() {
        let _ = fs::remove_file(&new);
    }
    result
}

fn make_link(target: &[u8], path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        let target = path_of(target).map_err(io::Error::other)?;
        std::os::unix::fs::symlink(target, path)
    }
    #[cfg(not(unix))]
    {
        let _ = (target, path);
        Err(io::Error::other("symbolic links are not supported"))
    }
}
