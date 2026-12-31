//! The file of the comments of one project. It only grows: every change is one more line, so that two processes
//! never overwrite each other.
//!
//! A line that was not written to its end counts for nothing, and what is written later still does.

use crate::{
    project::{LOCK_TIME, failed, lock, private_file, private_folder},
    records::{Record, decode, encode},
};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read as _, Seek as _, SeekFrom, Write as _},
    path::{Path, PathBuf},
};

pub(super) struct Log {
    path: PathBuf,
}

impl Log {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every record; none if there is no file yet. Does not wait for a writer.
    pub fn read(&self) -> Result<Vec<Record>, String> {
        match fs::read(&self.path) {
            Ok(bytes) => Ok(decode(&bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(failed("cannot read", &self.path, &error)),
        }
    }

    /// Adds what `decide` makes of the records there are. No other process writes in between.
    pub fn update<T>(
        &self,
        decide: impl FnOnce(Vec<Record>) -> Result<(Vec<Record>, T), String>,
    ) -> Result<T, String> {
        private_folder(self.path.parent().unwrap_or(Path::new(".")))?;
        // A file of its own: on Windows nobody could read a file that is locked.
        let _lock = lock(&self.path.with_extension("lock"), LOCK_TIME)?;
        let mut file = private_file(&self.path, OpenOptions::new().read(true).append(true))?;
        let mut old = Vec::new();
        let error = |error| failed("cannot write", &self.path, &error);
        file.read_to_end(&mut old).map_err(error)?;
        let (records, result) = decide(decode(&old))?;
        if records.is_empty() {
            return Ok(result);
        }
        let mut new = Vec::new();
        if old.last().is_some_and(|&byte| byte != b'\n') {
            new.push(b'\n');
        }
        for record in &records {
            encode(record, &mut new);
        }
        file.seek(SeekFrom::End(0)).map_err(error)?;
        if let Err(cause) = file.write_all(&new).and_then(|()| file.sync_data()) {
            // All or nothing. What stays in spite of this has no right checksum.
            let _ = file.set_len(old.len() as u64);
            return Err(error(cause));
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Sandbox;

    fn record(fields: &[&[u8]]) -> Record {
        fields.iter().map(|field| field.to_vec()).collect()
    }

    fn add(log: &Log, fields: &[&[u8]]) {
        log.update(|_| Ok((vec![record(fields)], ()))).unwrap();
    }

    #[test]
    fn any_bytes_come_back() {
        let sandbox = Sandbox::new();
        let log = Log::new(sandbox.path("a/b.log"));
        assert_eq!(log.read().unwrap(), Vec::<Record>::new());
        let all: Vec<u8> = (0..=255).collect();
        add(&log, &[b"new", &all, b"", b"\\t\\\\n\\"]);
        add(&log, &[b""]);
        let want = [record(&[b"new", &all, b"", b"\\t\\\\n\\"]), record(&[b""])];
        assert_eq!(log.read().unwrap(), want);
    }

    #[test]
    fn a_line_cut_at_any_byte_loses_only_itself() {
        let sandbox = Sandbox::new();
        let log = Log::new(sandbox.path("x.log"));
        add(&log, &[b"first", b"1"]);
        let one = fs::read(log.path()).unwrap();
        add(&log, &[b"second", b"text of \\ two\nlines"]);
        let two = fs::read(log.path()).unwrap();
        for end in one.len() + 1..two.len() {
            fs::write(log.path(), &two[..end]).unwrap();
            assert_eq!(log.read().unwrap(), [record(&[b"first", b"1"])], "{end}");
            add(&log, &[b"third"]);
            let left = log.read().unwrap();
            // Only the end of the line was missing: with one, the record is whole.
            let second =
                (end == two.len() - 1).then(|| record(&[b"second", b"text of \\ two\nlines"]));
            let want: Vec<_> = [
                Some(record(&[b"first", b"1"])),
                second,
                Some(record(&[b"third"])),
            ]
            .into_iter()
            .flatten()
            .collect();
            assert_eq!(left, want, "{end}");
        }
    }

    #[test]
    fn a_change_that_is_refused_writes_nothing() {
        let sandbox = Sandbox::new();
        let log = Log::new(sandbox.path("x.log"));
        add(&log, &[b"first"]);
        let refused: Result<(), _> = log.update(|_| Err("no".to_owned()));
        assert_eq!(refused, Err("no".to_owned()));
        assert_eq!(log.read().unwrap().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_read_it() {
        use std::os::unix::fs::PermissionsExt as _;
        let sandbox = Sandbox::new();
        let log = Log::new(sandbox.path("state/x.log"));
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
        add(&log, &[b"1"]);
        assert_eq!(
            (mode(log.path()), mode(&sandbox.path("state"))),
            (0o600, 0o700)
        );
        fs::set_permissions(log.path(), fs::Permissions::from_mode(0o644)).unwrap();
        add(&log, &[b"2"]);
        assert_eq!(mode(log.path()), 0o600);
    }

    #[test]
    fn writers_at_the_same_time_lose_nothing() {
        let sandbox = Sandbox::new();
        let path = sandbox.path("x.log");
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..25 {
                        let log = Log::new(path.clone());
                        // The number depends on the records that are there, as the number of a comment does.
                        log.update(|old| {
                            let number = old.len().to_string().into_bytes();
                            Ok((vec![vec![number]], ()))
                        })
                        .unwrap();
                    }
                });
            }
        });
        let numbers: Vec<_> = Log::new(path)
            .read()
            .unwrap()
            .into_iter()
            .flatten()
            .collect();
        let want: Vec<_> = (0..100).map(|n: u32| n.to_string().into_bytes()).collect();
        assert_eq!(numbers, want);
    }
}
