//! Completion of runtime, colorscheme, compiler, filetype and optional package names.
use super::source::{NO_RTP, OPT, START};
use crate::completion::reovim_globpath;
use core::{ffi::CStr, ops::Range};
use reovim_base::found_names::FoundNames;
use std::path::{Path, PathBuf};

#[inline]
fn is_safe_option_path_byte(b: u8) -> bool {
    b >= 0x80
        || b.is_ascii_alphanumeric()
        || matches!(b, b'/' | b'.' | b'_' | b'-' | b'+' | b'@' | b':' | b' ')
}

fn split_option_paths(bytes: &[u8]) -> Option<Vec<PathBuf>> {
    let mut out = Vec::new();
    for part in bytes.split(|&b| b == b',') {
        if part.is_empty() {
            continue;
        }
        if !part.iter().all(|&b| is_safe_option_path_byte(b)) {
            return None;
        }
        let s = std::str::from_utf8(part).ok()?;
        out.push(PathBuf::from(s));
    }
    Some(out)
}

fn scan_rt_dir_into(dir: &Path, ignore_case: bool, stems: &mut FoundNames) {
    let Some(rd) = crate::paths::read_searchable_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let fname = entry.file_name();
        let Some(name) = fname.to_str() else {
            continue;
        };
        let bytes = name.as_bytes();
        if bytes.is_empty() || bytes[0] == b'.' || bytes.len() <= 4 {
            continue;
        }
        let ext = &bytes[bytes.len() - 4..];
        let ext_ok = if ignore_case {
            ext.eq_ignore_ascii_case(b".vim") || ext.eq_ignore_ascii_case(b".lua")
        } else {
            ext == b".vim" || ext == b".lua"
        };
        if !ext_ok {
            continue;
        }
        // Upstream's glob keeps only names that exist with symlinks followed, so a dangling
        // or looping link is dropped; other entries exist by construction.
        if entry.file_type().is_ok_and(|t| t.is_symlink())
            && std::fs::metadata(entry.path()).is_err()
        {
            continue;
        }
        stems.push(&bytes[..bytes.len() - 4]);
    }
}

fn scan_pack_subdir(
    base: &Path,
    subdir: &str,
    rt_dir: &str,
    ignore_case: bool,
    stems: &mut FoundNames,
) {
    let Some(rd) = crate::paths::read_searchable_dir(&base.join(subdir)) else {
        return;
    };
    for pkg in rd.flatten() {
        if pkg.file_name().to_str().is_none_or(|n| n.starts_with('.')) {
            continue;
        }
        scan_rt_dir_into(&pkg.path().join(rt_dir), ignore_case, stems);
    }
}

/// Single-pass `read_dir` fast path for empty-pattern runtime directory completion
/// (e.g. `getcompletion("", "color")`, `getcompletion("", "filetype")`).
/// Returns `None` if `'wildignore'` is non-empty or any `rtp`/`pp` entry uses glob
/// metacharacters so callers fall back to `reovim_globpath`.
fn fast_empty_rt_dir_matches(flags: i32, names: &[&CStr]) -> Option<FoundNames> {
    if !super::retired::wildignore_is_empty() {
        return None;
    }
    // Note: upstream `globpath()` honors `'fileignorecase'`, not `'wildignorecase'`.
    let ignore_case = super::retired::ignore_case_file();
    let mut dir_names = Vec::with_capacity(names.len());
    for &name in names {
        let dir = name.to_str().ok()?;
        if dir.is_empty() {
            return None;
        }
        dir_names.push(dir);
    }
    let rtp_entries = if flags & NO_RTP == 0 {
        super::retired::with_rtp(|s| split_option_paths(s.to_bytes()))?
    } else {
        Vec::new()
    };
    let pp_entries = if flags & (START | OPT) != 0 {
        super::retired::with_pp(|s| split_option_paths(s.to_bytes()))?
    } else {
        Vec::new()
    };

    let mut stems = FoundNames::with_room(96);
    for &rt_dir in &dir_names {
        for base in &rtp_entries {
            scan_rt_dir_into(&base.join(rt_dir), ignore_case, &mut stems);
        }
        for base in &pp_entries {
            if let Some(packs) = crate::paths::read_searchable_dir(&base.join("pack")) {
                for pack in packs.flatten() {
                    if pack.file_name().to_str().is_none_or(|n| n.starts_with('.')) {
                        continue;
                    }
                    let p = pack.path();
                    if flags & START != 0 {
                        scan_pack_subdir(&p, "start", rt_dir, ignore_case, &mut stems);
                    }
                    if flags & OPT != 0 {
                        scan_pack_subdir(&p, "opt", rt_dir, ignore_case, &mut stems);
                    }
                }
            }
            if flags & START != 0 {
                scan_pack_subdir(base, "start", rt_dir, ignore_case, &mut stems);
            }
            if flags & OPT != 0 {
                scan_pack_subdir(base, "opt", rt_dir, ignore_case, &mut stems);
            }
        }
    }

    stems.sort_unique_files();
    Some(stems)
}
/// Adds the files that `prefix`, `base` and `suffix` together match in each directory of `path`.
fn collect(
    found: &mut FoundNames,
    path: &CStr,
    [prefix, base, suffix]: [&[u8]; 3],
    dirs: bool,
    flags: i32,
) {
    let file = [prefix, base, suffix].concat();
    reovim_globpath(path.to_bytes(), &file, found, flags, dirs);
}
fn trimmed_match_range(raw: &[u8], sep_count: usize, keep_ext: bool) -> Range<usize> {
    let mut len = raw.len();
    if len > 4
        && !keep_ext
        && [b".vim", b".lua"]
            .iter()
            .any(|ext| raw[len - 4..].eq_ignore_ascii_case(*ext))
    {
        len -= 4;
    }
    let name = &raw[..len];
    let skip = sep_count + usize::from(name.ends_with(b"/"));
    // The original walks back to the start, then advances one byte.
    let start = (1..len)
        .rev()
        .filter(|&at| crate::paths::native::is_separator(name[at]))
        .nth(skip)
        .unwrap_or(0)
        + 1;
    start..len
}

fn runtime_matches(pattern: &[u8], flags: i32, keep_ext: bool, names: &[&CStr]) -> FoundNames {
    if pattern.is_empty()
        && !keep_ext
        && let Some(fast) = fast_empty_rt_dir_matches(flags, names)
    {
        return fast;
    }
    let mut found = FoundNames::with_room(32);
    for &name in names {
        let dir = name.to_bytes();
        let mut base = dir.to_vec();
        if !dir.is_empty() {
            base.push(b'/');
        }
        base.extend_from_slice(pattern);
        for &dirs in if dir.is_empty() {
            &[false, true][..]
        } else {
            &[false][..]
        } {
            let suffix = if dirs { &b"*"[..] } else { &b"*.{vim,lua}"[..] };
            let glob_flags = if dirs { 0x10 } else { 0 };
            if flags & NO_RTP == 0 {
                super::retired::with_rtp(|rtp| {
                    collect(&mut found, rtp, [b"", &base, suffix], dirs, glob_flags);
                });
            }
            for (flag, prefix) in [
                (START, &b"pack/*/start/*/"[..]),
                (START, b"start/*/"),
                (OPT, b"pack/*/opt/*/"),
                (OPT, b"opt/*/"),
            ] {
                if flags & flag != 0 {
                    super::retired::with_pp(|pp| {
                        collect(&mut found, pp, [prefix, &base, suffix], dirs, glob_flags);
                    });
                }
            }
        }
    }
    let sep_count = pattern
        .iter()
        .filter(|&&b| crate::paths::native::is_separator(b))
        .count();
    found.shorten(|raw| trimmed_match_range(raw, sep_count, keep_ext));
    found.sort_unique_files();
    found
}
/// The scripts in the runtime directories `names` that start with `pattern`.
pub(crate) fn expand_rt_dir(pattern: &CStr, flags: i32, names: &[&CStr]) -> Option<FoundNames> {
    let found = runtime_matches(pattern.to_bytes(), flags, false, names);
    (!found.is_empty()).then_some(found)
}
/// What the argument `pattern` of `:runtime` completes to; `flags` tell what is before it.
pub(super) fn expand_runtime_cmd(pattern: &CStr, flags: i32) -> Option<FoundNames> {
    let prefix = pattern.to_bytes();
    let mut found = runtime_matches(prefix, flags, true, &[c""]);
    if flags == 0 {
        for place in [&b"START"[..], b"OPT", b"PACK", b"ALL"] {
            if place.starts_with(prefix) {
                found.push(place);
            }
        }
    }
    (!found.is_empty()).then_some(found)
}
/// The optional packages that start with `pattern`.
pub(crate) fn expand_packadd_dir(pattern: &CStr) -> Option<FoundNames> {
    let mut found = FoundNames::with_room(32);
    for folder in [b"pack/*/opt/".as_slice(), b"opt/"] {
        super::retired::with_pp(|pp| {
            collect(&mut found, pp, [folder, pattern.to_bytes(), b"*"], true, 0);
        });
    }
    found.shorten(|raw| {
        reovim_base::paths::tail_start_offset(raw, reovim_base::paths::HOST_PATH_FLAGS, |byte| {
            byte.is_ascii_alphabetic()
        })..raw.len()
    });
    found.sort_unique_files();
    (!found.is_empty()).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_option_paths_filters_empty_and_rejects_globs() {
        assert_eq!(
            split_option_paths(b"/a,,/b/c,"),
            Some(vec![PathBuf::from("/a"), PathBuf::from("/b/c")])
        );
        assert_eq!(split_option_paths(b""), Some(Vec::new()));
        assert_eq!(split_option_paths(b"/a/*,/b"), None);
    }

    #[test]
    fn trimmed_match_range_strips_prefix_and_optional_ext() {
        let raw = b"/usr/share/nvim/runtime/colors/desert.vim";
        assert_eq!(&raw[trimmed_match_range(raw, 0, false)], b"desert");
        assert_eq!(
            &raw[trimmed_match_range(raw, 1, true)],
            b"colors/desert.vim"
        );
        assert!(trimmed_match_range(b"", 0, false).is_empty());
    }
}
