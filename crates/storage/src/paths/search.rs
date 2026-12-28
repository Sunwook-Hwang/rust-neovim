//! Expand search directories and find the shortest distinguishing path suffix.
use super::compare::fnamencmp;
use super::file_search::CBytes;
use super::retired::MAXPATHL;
use super::{WINDOWS, is_absolute_bytes, separator, shorten_offset, tail_bytes, with_url_bytes};
use core::ffi::CStr;
use reovim_base::grapheme::cluster_len_slice;
use reovim_base::text::{copy_option_part_bytes, skip_to_option_part_offset};
use reovim_base::utf8proc::grapheme_break_stateful;

pub use super::reovim_path_head_length;

pub(super) fn previous_separator(
    bytes: &[u8],
    pos: &mut usize,
    flags: u32,
    mut head_off: impl FnMut(usize) -> usize,
) -> bool {
    let mut p = *pos;
    let is_sep = |idx: usize| separator(i32::from(bytes[idx]), flags, false);
    if p > 0 && is_sep(p) {
        p -= 1;
    }
    while p > 0 && !is_sep(p) {
        p -= 1;
        if bytes[p] >= 0x80 {
            p = p.saturating_sub(head_off(p));
        }
    }
    *pos = p;
    p > 0
}

pub(super) fn is_unique_suffix(
    candidate: &CStr,
    paths: &[CBytes],
    index: usize,
    flags: u32,
    mut cmp_eq: impl FnMut(&CStr, &CStr) -> bool,
) -> bool {
    let size = candidate.to_bytes().len();
    for (i, other) in paths.iter().enumerate() {
        if i == index {
            continue;
        }
        let other_bytes = other.as_c_str().to_bytes();
        let Some(start) = other_bytes.len().checked_sub(size) else {
            continue;
        };
        if (start == 0 || separator(i32::from(other_bytes[start - 1]), flags, false))
            && let Ok(suffix) = CStr::from_bytes_with_nul(&other.as_bytes_with_nul()[start..])
            && cmp_eq(candidate, suffix)
        {
            return false;
        }
    }
    true
}

/// Returns the length of the longest common prefix of `name` and `directory`,
/// treating `/` and `\` as equal on Windows.
fn common_prefix_len(name: &[u8], directory: &[u8], flags: u32) -> usize {
    let sep = |c: u8| separator(i32::from(c), flags, false);
    name.iter()
        .zip(directory.iter())
        .take_while(|&(&a, &b)| a == b || (flags & WINDOWS != 0 && sep(a) && sep(b)))
        .count()
}

pub(super) fn cutoff_offset(
    name: &[u8],
    dirs: &[CBytes],
    flags: u32,
    arabic: bool,
) -> Option<usize> {
    let longest = dirs
        .iter()
        .map(|dir| common_prefix_len(name, dir.as_bytes(), flags))
        .max()
        .unwrap_or(0);
    if longest == 0 {
        return None;
    }
    let mut p = longest;
    while p < name.len() && separator(i32::from(name[p]), flags, false) {
        p += cluster_len_slice::<false>(&name[p..], arabic, |c1, c2, st| {
            grapheme_break_stateful(c1, c2, Some(st))
        });
    }
    Some(p)
}

/// Where the name of `file` in the directory `dir` starts; `None` when the file is not in it.
pub fn offset_in_directory(file: &CStr, dir: &CStr, flags: u32) -> Option<usize> {
    let dir_bytes = dir.to_bytes();
    if fnamencmp(dir_bytes, file.to_bytes(), dir_bytes.len(), flags) != 0 {
        return None;
    }
    shorten_offset(file.to_bytes(), dir_bytes, flags, |b| {
        b.is_ascii_alphabetic()
    })
}

/// Where `file` starts as a name relative to the current directory; 0 when it has to stay as it is.
pub fn offset_in_current_directory(file: &CStr, flags: u32) -> usize {
    let mut dir = vec![0u8; MAXPATHL];
    super::retired::os_dirname(&mut dir)
        .ok()
        .and_then(|dir| offset_in_directory(file, dir, flags))
        .filter(|&start| start < file.count_bytes())
        .unwrap_or(0)
}

#[allow(clippy::too_many_arguments)]
#[derive(Debug, PartialEq, Eq)]
enum PathOptionAction {
    Skip,
    RelativeToFile { suffix_offset: Option<usize> },
    UseCwd,
    Absolute,
    RelativeToCwd,
}

fn classify_path_option_part(
    part: &[u8],
    flags: u32,
    has_url: bool,
    is_absolute: bool,
) -> PathOptionAction {
    if part.contains(&b'`') {
        return PathOptionAction::Skip;
    }
    if part.first() == Some(&b'.') {
        if part.len() == 1 {
            return PathOptionAction::RelativeToFile {
                suffix_offset: None,
            };
        }
        if separator(i32::from(part[1]), flags, false) {
            return PathOptionAction::RelativeToFile {
                suffix_offset: Some(2),
            };
        }
    }
    if part.is_empty() {
        return PathOptionAction::UseCwd;
    }
    if has_url {
        return PathOptionAction::Skip;
    }
    if is_absolute {
        return PathOptionAction::Absolute;
    }
    PathOptionAction::RelativeToCwd
}

fn apply_path_option_action(
    buf: &mut [u8],
    size: usize,
    action: PathOptionAction,
    cwd: &[u8],
    file_prefix: Option<&[u8]>,
    pathsep: u8,
) -> Option<(usize, bool)> {
    let cap = buf.len();
    match action {
        PathOptionAction::Skip => None,
        PathOptionAction::RelativeToFile { suffix_offset } => {
            let prefix = file_prefix?;
            if prefix.len() + size >= cap {
                return None;
            }
            let new_len = match suffix_offset {
                None => {
                    buf[..prefix.len()].copy_from_slice(prefix);
                    buf[prefix.len()] = 0;
                    prefix.len()
                }
                Some(off) => {
                    let tail_len = size - off;
                    buf.copy_within(off..size + 1, prefix.len());
                    buf[..prefix.len()].copy_from_slice(prefix);
                    prefix.len() + tail_len
                }
            };
            Some((new_len, true))
        }
        PathOptionAction::UseCwd => {
            if cwd.len() >= cap {
                return None;
            }
            buf[..cwd.len()].copy_from_slice(cwd);
            buf[cwd.len()] = 0;
            Some((cwd.len(), false))
        }
        PathOptionAction::Absolute => Some((size, false)),
        PathOptionAction::RelativeToCwd => {
            if cwd.len() + size + 3 > cap {
                return None;
            }
            buf.copy_within(0..size + 1, cwd.len() + 1);
            buf[..cwd.len()].copy_from_slice(cwd);
            buf[cwd.len()] = pathsep;
            Some((cwd.len() + 1 + size, true))
        }
    }
}

pub(super) fn expand_option(
    cwd: &[u8],
    option: &[u8],
    file: Option<&[u8]>,
    flags: u32,
    pathsep: u8,
    mut is_alpha: impl FnMut(u8) -> bool,
    mut simplify: impl FnMut(&mut [u8]) -> usize,
) -> Vec<CBytes> {
    let mut buf = vec![0u8; MAXPATHL];
    let file_prefix = file.map(|f| {
        let tail_len = tail_bytes(f, flags, &mut is_alpha).len();
        &f[..f.len() - tail_len]
    });
    let mut dirs = Vec::new();
    let mut pos = 0usize;
    while pos < option.len() {
        let (size, consumed) = copy_option_part_bytes(&option[pos..], b" ,", &mut buf);
        let skip = skip_to_option_part_offset(&option[pos + consumed..]);
        pos += consumed + skip;
        let part = &buf[..size];
        let action = classify_path_option_part(
            part,
            flags,
            with_url_bytes(part) != 0,
            is_absolute_bytes(part, flags),
        );
        let Some((next_size, needs_simplify)) =
            apply_path_option_action(&mut buf, size, action, cwd, file_prefix, pathsep)
        else {
            continue;
        };
        let final_size = if needs_simplify {
            simplify(&mut buf)
        } else {
            next_size
        };
        dirs.push(CBytes::from_bytes(&buf[..final_size]));
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_and_apply_path_option_parts() {
        assert_eq!(
            classify_path_option_part(b"`cmd`", 1, false, false),
            PathOptionAction::Skip
        );
        assert_eq!(
            classify_path_option_part(b".", 1, false, false),
            PathOptionAction::RelativeToFile {
                suffix_offset: None
            }
        );
        assert_eq!(
            classify_path_option_part(b"./sub", 1, false, false),
            PathOptionAction::RelativeToFile {
                suffix_offset: Some(2)
            }
        );
        assert_eq!(
            classify_path_option_part(b"", 1, false, false),
            PathOptionAction::UseCwd
        );
        assert_eq!(
            classify_path_option_part(b"http://a", 1, true, false),
            PathOptionAction::Skip
        );
        assert_eq!(
            classify_path_option_part(b"/abs", 1, false, true),
            PathOptionAction::Absolute
        );
        assert_eq!(
            classify_path_option_part(b"rel/dir", 1, false, false),
            PathOptionAction::RelativeToCwd
        );

        let mut buf = [0u8; 64];
        buf[..5].copy_from_slice(b"./sub");
        let (len, simplify) = apply_path_option_action(
            &mut buf,
            5,
            PathOptionAction::RelativeToFile {
                suffix_offset: Some(2),
            },
            b"/cwd",
            Some(b"/proj/"),
            b'/',
        )
        .unwrap();
        assert!(simplify);
        assert_eq!(&buf[..len], b"/proj/sub");

        let mut buf2 = [0u8; 64];
        buf2[..3].copy_from_slice(b"src");
        let (len2, simplify2) = apply_path_option_action(
            &mut buf2,
            3,
            PathOptionAction::RelativeToCwd,
            b"/work",
            None,
            b'/',
        )
        .unwrap();
        assert!(simplify2);
        assert_eq!(&buf2[..len2], b"/work/src");
    }

    #[test]
    fn safe_search_helpers_work_without_raw_pointers() {
        use crate::paths::UNIX;

        let path = b"a/bb/ccc";
        let mut pos = path.len() - 1;
        assert!(previous_separator(path, &mut pos, UNIX, |_| 0));
        assert_eq!(pos, 4);
        assert!(previous_separator(path, &mut pos, UNIX, |_| 0));
        assert_eq!(pos, 1);
        assert!(!previous_separator(path, &mut pos, UNIX, |_| 0));
        assert_eq!(pos, 0);

        let entries = [
            CBytes::from_bytes(b"/proj/src/lib.rs"),
            CBytes::from_bytes(b"/proj/tests/lib.rs"),
            CBytes::from_bytes(b"/proj/src/main.rs"),
        ];
        assert!(!is_unique_suffix(c"lib.rs", &entries, 0, UNIX, |a, b| a == b));
        assert!(is_unique_suffix(
            c"src/lib.rs",
            &entries,
            0,
            UNIX,
            |a, b| a == b
        ));
        assert!(is_unique_suffix(c"main.rs", &entries, 2, UNIX, |a, b| a == b));

        let dirs = [
            CBytes::from_bytes(b"/proj"),
            CBytes::from_bytes(b"/proj/src"),
        ];
        assert_eq!(
            cutoff_offset(b"/proj/src/lib.rs", &dirs, UNIX, false),
            Some(10)
        );
        // Like C `get_path_cutoff`, a shared leading "/" counts as a common prefix.
        assert_eq!(cutoff_offset(b"/other/lib.rs", &dirs, UNIX, false), Some(1));
        assert_eq!(cutoff_offset(b"other/lib.rs", &dirs, UNIX, false), None);

        let expanded = expand_option(
            b"/work",
            b".,./sub,,/abs,rel",
            Some(b"/proj/file.rs"),
            UNIX,
            b'/',
            |b| b.is_ascii_alphabetic(),
            |buf| CStr::from_bytes_until_nul(buf).map_or(0, |s| s.to_bytes().len()),
        );
        let strs: Vec<&[u8]> = expanded.iter().map(CBytes::as_bytes).collect();
        assert_eq!(
            strs,
            vec![
                b"/proj/".as_slice(),
                b"/proj/sub",
                b"/work",
                b"/abs",
                b"/work/rel",
            ]
        );
    }
}
