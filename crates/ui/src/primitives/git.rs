//! Git porcelain, index cache keys and the native hunk worker for script callers.

pub use crate::runtime_rs::uv::work::flash::{GitMarks, compute_git_marks};

#[cfg(test)]
use std::borrow::Cow;

#[derive(Clone, Copy, Default)]
pub struct Status<'a> {
    pub branch: Option<&'a [u8]>,
    pub oid: Option<&'a [u8]>,
    pub xy: Option<&'a [u8]>,
}

/// Keep machine-readable bytes separate from the default statusline policy.
pub fn parse_status(output: &[u8]) -> Status<'_> {
    let mut status = Status::default();
    for record in output.split(|&byte| byte == 0) {
        if let Some(head) = record
            .strip_prefix(b"# branch.head ")
            .filter(|s| !s.is_empty())
        {
            status.branch = Some(head);
        } else if let Some(hash) = record.strip_prefix(b"# branch.oid ") {
            status.oid = Some(hash);
        } else if record.starts_with(b"? ") {
            status.xy = Some(b"??");
        } else if let [b'1' | b'2' | b'u', b' ', tail @ ..] = record
            && let Some(end) = tail.iter().position(|&byte| byte == b' ')
            && end > 0
        {
            status.xy = Some(&tail[..end]);
        }
    }
    status
}

#[cfg(test)]
fn status_text(status: Status<'_>) -> String {
    let Some(branch) = status.branch else {
        return String::new();
    };
    let branch = if branch == b"(detached)" {
        let oid = status.oid.unwrap_or_default();
        Cow::Owned(format!(
            "HEAD@{}",
            String::from_utf8_lossy(&oid[..oid.len().min(7)])
        ))
    } else {
        String::from_utf8_lossy(branch)
    };
    if let Some(xy) = status.xy {
        format!("[{branch} {}]", String::from_utf8_lossy(xy))
    } else {
        format!("[{branch}]")
    }
}

#[derive(Default)]
pub struct Blame<'a> {
    pub hash: &'a [u8],
    pub author: Option<&'a [u8]>,
    pub timestamp: Option<u64>,
    pub summary: Option<&'a [u8]>,
}

impl Blame<'_> {
    pub fn uncommitted(&self) -> bool {
        !self.hash.is_empty() && self.hash.iter().all(|&byte| byte == b'0')
    }
}

/// Parse one line from Git's blame porcelain format. Keep display policy in Lua.
pub fn parse_blame(output: &[u8]) -> Blame<'_> {
    let mut lines = output.split(|&byte| byte == b'\n');
    let header = lines.next().unwrap_or_default();
    let length = header
        .iter()
        .take_while(|byte| byte.is_ascii_hexdigit())
        .count();
    let mut result = Blame {
        hash: &header[..length],
        ..Blame::default()
    };
    for line in lines.take_while(|line| !line.starts_with(b"\t")) {
        if let Some(author) = line.strip_prefix(b"author ").filter(|s| !s.is_empty()) {
            result.author.get_or_insert(author);
        } else if let Some(time) = line.strip_prefix(b"author-time ")
            && result.timestamp.is_none()
        {
            let digits = time.iter().take_while(|byte| byte.is_ascii_digit()).count();
            result.timestamp = std::str::from_utf8(&time[..digits])
                .ok()
                .and_then(|time| time.parse().ok());
        } else if let Some(summary) = line.strip_prefix(b"summary ").filter(|s| !s.is_empty()) {
            result.summary.get_or_insert(summary);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(raw: &[u8]) -> String {
        status_text(parse_status(raw))
    }
    #[test]
    fn parsed_status_retains_fields_for_a_custom_formatter() {
        let raw = b"# branch.oid 9159cfa0\x00# branch.head (detached)\x001 M. other fields\0";
        let status = parse_status(raw);
        assert_eq!(status.branch, Some(b"(detached)".as_slice()));
        assert_eq!(status.oid, Some(b"9159cfa0".as_slice()));
        assert_eq!(status.xy, Some(b"M.".as_slice()));
        assert_eq!(status_text(status), "[HEAD@9159cfa M.]");
    }

    #[test]
    fn matches_clean_dirty_and_detached_status_text() {
        assert_eq!(
            label(b"# branch.oid 9159cfa0\0# branch.head trunk\0"),
            "[trunk]"
        );
        assert_eq!(
            label(b"# branch.oid 9159cfa0\0# branch.head (detached)\0? new\0"),
            "[HEAD@9159cfa ??]"
        );
        assert_eq!(
            label(b"# branch.oid (initial)\0# branch.head main\x001 .M other fields\0"),
            "[main .M]"
        );
        assert_eq!(label(b"unrecognized\0"), "");
    }
}

use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

/// Resolve .git directories and the indirection used by linked worktrees and submodules.
fn git_dir(root: &Path) -> Option<PathBuf> {
    let dot = root.join(".git");
    let metadata = fs::metadata(&dot).ok()?;
    if metadata.is_dir() {
        return Some(dot);
    }
    if !metadata.is_file() {
        return None;
    }
    let mut first = String::new();
    BufReader::new(File::open(dot).ok()?)
        .read_line(&mut first)
        .ok()?;
    let dir = first
        .trim_end_matches(['\r', '\n'])
        .strip_prefix("gitdir: ")?;
    (!dir.is_empty()).then(|| root.join(dir))
}

fn index_path(root: &Path, override_file: Option<&OsStr>) -> Option<PathBuf> {
    match override_file {
        Some(file) => Some(root.join(file)),
        None => {
            let dot = root.join(".git");
            let dir = if fs::metadata(&dot).is_ok_and(|metadata| metadata.is_file()) {
                git_dir(root)?
            } else {
                dot
            };
            Some(dir.join("index"))
        }
    }
}

/// Snapshot the Git index identity and timestamps for status and hunk caches.
/// Return None for an invalid worktree pointer, not merely a missing index.
pub fn index_stamp(
    root: &std::path::Path,
    override_file: Option<&std::ffi::OsStr>,
) -> Option<Vec<u8>> {
    use std::{ffi::CString, io::Write};
    let index = index_path(root, override_file)?;
    let path = index.as_os_str().as_encoded_bytes();
    let native = CString::new(path).ok()?;
    let mut stamp = path.to_vec();
    if let Ok(stat) = crate::runtime_rs::uv::fs::stat(&native) {
        let [mtime_s, mtime_ns] = stat.times[1];
        let [ctime_s, ctime_ns] = stat.times[2];
        write!(
            stamp,
            ":{}:{}:{}:{mtime_s}:{mtime_ns}:{ctime_s}:{ctime_ns}",
            stat.device, stat.inode, stat.size
        )
        .ok()?;
    } else {
        stamp.extend_from_slice(b":missing");
    }
    Some(stamp)
}
