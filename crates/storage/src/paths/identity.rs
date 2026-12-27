//! Path comparisons and rewrites that depend on filesystem identity.
use super::compare::fnamecmp_cstr;
use super::resolve::full_name_into;
use super::retired::{MAXPATHL, expand_env_save_opt, os_fileid, os_scandir, path_link_id};
use super::{BACKSLASH, UNIX, ends_with_separator, next_offset, separator};
use core::ffi::CStr;
use reovim_base::grapheme::cluster_len_slice;
use reovim_base::utf8proc::grapheme_break_stateful;
use std::ffi::CString;

/// Which file a path leads to: equal for two names of the same file.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct FileId {
    pub inode: u64,
    pub device: u64,
}
type Stat = fn(&CStr) -> Option<FileId>;
fn prefix_identity(name: &mut [u8], end: usize, stat: Stat) -> Option<FileId> {
    let saved = name[end];
    name[end] = 0;
    let cstr = CStr::from_bytes_until_nul(&name[..=end]).expect("prefix is NUL-terminated");
    let id = stat(cstr);
    name[end] = saved;
    id
}

/// Classifies two optional filesystem identities into Neovim's `fullpathcmp` return codes:
/// `1` (same file), `2` (different files), `4` (neither exists, names differ),
/// `6` (only one exists), `7` (neither exists, normalized full names match).
#[inline]
fn classify_file_ids(
    a: Option<&FileId>,
    b: Option<&FileId>,
    check_name: bool,
    same_full_name: impl FnOnce() -> bool,
) -> i32 {
    match (a, b) {
        (Some(a), Some(b)) => {
            if a == b {
                1
            } else {
                2
            }
        }
        (None, None) => {
            if check_name && same_full_name() {
                7
            } else {
                4
            }
        }
        _ => 6,
    }
}

/// Returns the byte length of a Windows drive prefix (`X:`) when `BACKSLASH` is enabled.
#[inline]
fn drive_prefix_len(head: &[u8], flags: u32) -> usize {
    if flags & BACKSLASH != 0 && head.len() >= 2 && head[1] == b':' {
        2
    } else {
        0
    }
}

/// Removes `[from, to)` from a NUL-terminated buffer `buf[..=*end]`, shifting the trailing
/// bytes and NUL terminator left and updating `*end`.
#[inline]
fn remove_range(buf: &mut [u8], end: &mut usize, from: usize, to: usize) {
    buf.copy_within(to..=*end, from);
    *end -= to - from;
}

/// nvim's `path_full_compare()`: whether `a`, with its variables replaced when `expand`, and `b` are
/// the same file. `check_name` compares the full names when neither of them exists.
pub fn full_compare(a: &CStr, b: &CStr, check_name: bool, expand: bool, flags: u32) -> i32 {
    let expanded = if expand {
        expand_env_save_opt(a, false)
    } else {
        a.to_bytes()[..a.count_bytes().min(MAXPATHL - 1)].to_vec()
    };
    let expanded = &*CString::new(expanded).expect("a path holds no NUL");
    classify_file_ids(
        os_fileid(expanded).as_ref(),
        os_fileid(b).as_ref(),
        check_name,
        || {
            let (mut full_a, mut full_b) = ([0u8; MAXPATHL], [0u8; MAXPATHL]);
            full_name_into(expanded, &mut full_a, false, flags);
            full_name_into(b, &mut full_b, false, flags);
            let full = |name| CStr::from_bytes_until_nul(name).unwrap_or_default();
            fnamecmp_cstr(full(&full_a), full(&full_b), flags) == 0
        },
    )
}

/// `name` with its last component written as its directory has it; `None` when nothing there is the same
/// file under that name in another case.
pub fn fix_case(name: &CStr) -> Option<CString> {
    let id = path_link_id(name)?;
    let bytes = name.to_bytes();
    let offset = bytes.iter().rposition(|&c| c == b'/').map_or(0, |i| i + 1);
    let directory = match offset {
        0 => c".".to_owned(),
        _ => CString::new(&bytes[..offset - 1]).expect("C strings hold no NUL"),
    };
    let mut fixed = None;
    os_scandir(&directory, &mut |entry| {
        if entry.to_bytes().eq_ignore_ascii_case(&bytes[offset..]) {
            let candidate = CString::new([&bytes[..offset], entry.to_bytes()].concat())
                .expect("C strings hold no NUL");
            if path_link_id(&candidate) == Some(id) {
                fixed = Some(candidate);
            }
        }
        fixed.is_none()
    });
    fixed
}

/// nvim's `simplify_filename()`: takes `.`, `..` and double separators out of the path that ends at
/// the first NUL of `name`, and gives its new length.
pub fn simplify(name: &mut [u8], flags: u32) -> usize {
    {
        let arabic = crate::upcalls::arabic_shaping();
        let mut end = memchr::memchr(0, name).expect("the path ends with a NUL");
        let buf = &mut name[..=end];
        let sep = |b: &[u8], i: usize| separator(i32::from(b[i]), flags, false);
        let skip_separators = |b: &[u8], end: usize, mut i: usize| {
            while sep(b, i) {
                i += cluster_len_slice::<false>(&b[i..=end], arabic, |a, b, state| {
                    grapheme_break_stateful(a, b, Some(state))
                });
            }
            i
        };
        let mut p = drive_prefix_len(&buf[..end], flags);
        let relative = !sep(buf, p);
        while sep(buf, p) {
            p += 1;
        }
        if flags & UNIX != 0 && p > 2 {
            remove_range(buf, &mut end, 1, p);
            p = 1;
        }
        let start = p;
        let mut components = 0;
        let mut disabled = false;
        while buf[p] != 0 {
            if sep(buf, p) {
                remove_range(buf, &mut end, p, p + 1);
            } else if buf[p] == b'.' && (buf[p + 1] == 0 || sep(buf, p + 1)) {
                let next = p + 1;
                if p == start && relative {
                    p = next + usize::from(buf[next] != 0);
                } else {
                    let tail = skip_separators(buf, end, next);
                    if buf[next] == 0 && p > start {
                        p -= 1;
                    }
                    remove_range(buf, &mut end, p, tail);
                }
            } else if buf[p] == b'.' && buf[p + 1] == b'.' && (buf[p + 2] == 0 || sep(buf, p + 2)) {
                let mut tail = skip_separators(buf, end, p + 2);
                if components == 0 {
                    if p == start && !relative {
                        remove_range(buf, &mut end, p, tail);
                    } else {
                        if p == start + 2 && buf[start] == b'.' {
                            remove_range(buf, &mut end, p - 2, p);
                            tail -= 2;
                        }
                        p = tail;
                    }
                    continue;
                }
                // A combining mark can join the separator to its left during
                // backward traversal. Two counted components may then have
                // been removed together, leaving a parent at the path head.
                let mut strip = !disabled && p == start;
                if !disabled && p > start {
                    let existed = prefix_identity(buf, p - 1, path_link_id).is_some();
                    p -= 1;
                    while p > start && !ends_with_separator(&buf[start..p], flags) {
                        p -= 1;
                        p -= crate::memline::head_offset(&buf[start..], p - start) as usize;
                    }
                    if !existed {
                        strip = true;
                    } else if let Some(parent) = prefix_identity(buf, tail, os_fileid) {
                        let stripped = if p == start && relative {
                            os_fileid(c".")
                        } else {
                            prefix_identity(buf, p, os_fileid)
                        };
                        strip = stripped.as_ref() == Some(&parent);
                    } else {
                        disabled = true;
                    }
                }
                if !strip {
                    p = tail;
                    components = 0;
                    continue;
                }
                if p == start && relative && buf[tail - 1] == b'.' {
                    // Preserve the original returned end even when "dir/.." becomes ".".
                    buf[p] = b'.';
                    p += 1;
                    buf[p] = 0;
                } else {
                    if p > start && buf[tail - 1] == b'.' {
                        p -= 1;
                    }
                    remove_range(buf, &mut end, p, tail);
                }
                components -= 1;
            } else {
                components += 1;
                p += next_offset(&buf[p..end], flags);
            }
        }
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_range_shifts_tail_and_nul_terminator() {
        let mut buf = *b"a//b/c\0";
        let mut end = 6;
        remove_range(&mut buf, &mut end, 1, 2);
        assert_eq!(end, 5);
        assert_eq!(&buf[..=end], b"a/b/c\0");

        remove_range(&mut buf, &mut end, 1, 5);
        assert_eq!(end, 1);
        assert_eq!(&buf[..=end], b"a\0");
    }

    #[test]
    fn classify_file_ids_covers_all_fullpathcmp_codes() {
        let a = FileId {
            inode: 1,
            device: 2,
        };
        let b = FileId {
            inode: 3,
            device: 2,
        };
        assert_eq!(classify_file_ids(Some(&a), Some(&a), false, || false), 1);
        assert_eq!(classify_file_ids(Some(&a), Some(&b), false, || false), 2);
        assert_eq!(classify_file_ids(Some(&a), None, true, || true), 6);
        assert_eq!(classify_file_ids(None, Some(&b), true, || true), 6);
        assert_eq!(classify_file_ids(None, None, false, || true), 4);
        assert_eq!(classify_file_ids(None, None, true, || false), 4);
        assert_eq!(classify_file_ids(None, None, true, || true), 7);
    }

    #[test]
    fn drive_prefix_len_checks_backslash_flag_and_colon() {
        assert_eq!(drive_prefix_len(b"C:\\foo", BACKSLASH), 2);
        assert_eq!(drive_prefix_len(b"C:/foo", UNIX), 0);
        assert_eq!(drive_prefix_len(b"C", BACKSLASH), 0);
        assert_eq!(drive_prefix_len(b"/tmp", BACKSLASH), 0);
    }
}
