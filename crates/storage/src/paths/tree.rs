//! Recursive directory scans for wildcard path components.
use super::compare::fnamencmp;
use super::retired::{MAXPATHL, os_isdir, path_breakcheck, sort_added};
#[cfg(not(unix))]
use super::retired::{os_file_is_readable, os_scandir};
use super::wildcard::{add_file_known, file_exists};
use super::{UNIX, WINDOWS, separator, wild_bytes};
use core::{
    ffi::CStr,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};
use reovim_base::found_names::FoundNames;
use reovim_base::grapheme::cluster_len_slice;
use reovim_base::text::halve_in_place;
use reovim_base::utf8::decode_with_length_slice;
use reovim_base::utf8proc::grapheme_break_stateful;

const ICASE: i32 = 0x100;
const NOERROR: i32 = 0x200;
const NOTWILD: i32 = 0x400;
const DODOT: i32 = 0x4000;
const NOBREAK: i32 = 0x40000;

// Nested scans and editor events share both counters in the original editor.
static STAR_DEPTH: AtomicUsize = AtomicUsize::new(0);

enum SimpleGlob<'a> {
    Exact(&'a [u8]),
    Any,
    Suffix(&'a [u8]),
    Prefix(&'a [u8]),
    PrefixSuffix(&'a [u8], &'a [u8]),
}

fn parse_simple_ascii_glob(pat: &[u8]) -> Option<SimpleGlob<'_>> {
    let mut star_pos = None;
    for (i, &b) in pat.iter().enumerate() {
        if b == b'*' {
            if star_pos.is_some() {
                return None;
            }
            star_pos = Some(i);
        } else if !(b.is_ascii_alphanumeric()
            || matches!(b, b'.' | b'_' | b'-' | b'+' | b'@' | b' '))
        {
            return None;
        }
    }
    Some(match star_pos {
        None => SimpleGlob::Exact(pat),
        Some(pos) => match (&pat[..pos], &pat[pos + 1..]) {
            (b"", b"") => SimpleGlob::Any,
            (b"", suf) => SimpleGlob::Suffix(suf),
            (pre, b"") => SimpleGlob::Prefix(pre),
            (pre, suf) => SimpleGlob::PrefixSuffix(pre, suf),
        },
    })
}

#[inline]
fn eq_bytes(a: &[u8], b: &[u8], ic: bool) -> bool {
    if ic {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

impl SimpleGlob<'_> {
    /// Returns `Some(matched)` for pure-ASCII boundaries, or `None` when a non-ASCII byte
    /// immediately follows `pre` so the caller lazily falls back to Neovim's regex matcher
    /// (preserving exact combining-character parity for both `a*` and `a*.txt`).
    #[inline]
    fn matches(&self, name: &[u8], ic: bool) -> Option<bool> {
        match *self {
            Self::Exact(lit) => Some(name.len() == lit.len() && eq_bytes(name, lit, ic)),
            Self::Any => Some(true),
            Self::Suffix(suf) => {
                Some(name.len() >= suf.len() && eq_bytes(&name[name.len() - suf.len()..], suf, ic))
            }
            Self::Prefix(pre) => {
                if name.len() < pre.len() || !eq_bytes(&name[..pre.len()], pre, ic) {
                    return Some(false);
                }
                if name.len() > pre.len() && name[pre.len()] >= 0x80 {
                    return None;
                }
                Some(true)
            }
            Self::PrefixSuffix(pre, suf) => {
                if name.len() < pre.len() + suf.len()
                    || !eq_bytes(&name[..pre.len()], pre, ic)
                    || !eq_bytes(&name[name.len() - suf.len()..], suf, ic)
                {
                    return Some(false);
                }
                if name.len() > pre.len() && name[pre.len()] >= 0x80 {
                    return None;
                }
                Some(true)
            }
        }
    }
}

/// Returns `true` when a directory entry name should be skipped under Neovim's dot-file rules.
#[inline]
fn should_skip_dot_entry(name: &[u8], starts_dot: bool, flags: i32) -> bool {
    name.first() == Some(&b'.')
        && !starts_dot
        && (flags & DODOT == 0 || name == b"." || name == b"..")
}

/// Returns `true` when ASCII case-insensitive matching could fold to a non-ASCII Unicode codepoint
/// (`k`/`K` -> Kelvin U+212A, `s`/`S` -> long s U+017F).
#[inline]
fn has_unicode_ic_fold(bytes: &[u8], ic: bool) -> bool {
    ic && bytes
        .iter()
        .any(|&b| matches!(b, b'k' | b'K' | b's' | b'S'))
}

#[derive(Clone, Copy)]
struct ComponentOpts {
    platform: u32,
    flags: i32,
    arabic: bool,
    ic_global: bool,
}

fn expand_component(
    path_with_nul: &[u8],
    offset: usize,
    buf: &mut [u8],
    opts: ComponentOpts,
    mut rem_backslash: impl FnMut(&[u8]) -> bool,
    mut mb_isalpha: impl FnMut(i32) -> bool,
) -> (usize, usize, usize) {
    let mut index = 0;
    let mut start = 0;
    let mut wild = false;
    while path_with_nul[index] != 0 {
        let c = path_with_nul[index];
        if index >= offset && rem_backslash(&path_with_nul[index..]) {
            buf[index] = c;
            index += 1;
        } else if separator(c.into(), opts.platform, true) {
            if wild {
                break;
            }
            start = index + 1;
        } else if index >= offset {
            wild |= b"*?[".contains(&c)
                || (opts.platform & WINDOWS == 0
                    && (b"{~$".contains(&c)
                        || (!opts.ic_global
                            && opts.flags & ICASE != 0
                            && mb_isalpha(decode_with_length_slice(&path_with_nul[index..]).1))));
        }
        let n = cluster_len_slice::<false>(&path_with_nul[index..], opts.arabic, |c1, c2, st| {
            grapheme_break_stateful(c1, c2, Some(st))
        });
        buf[index..index + n].copy_from_slice(&path_with_nul[index..index + n]);
        index += n;
    }
    buf[index] = 0;
    let tail_offset = index;
    let mut i = offset;
    while i < start {
        if rem_backslash(&buf[i..=index]) {
            buf.copy_within(i + 1..=index, i);
            index -= 1;
            start -= 1;
        }
        i += 1;
    }
    (start, index, tail_offset)
}

/// Puts `parts` after the first `len` bytes of `text`, as far as they fit in `cap` bytes with the NUL.
fn with_rest<'t>(text: &'t mut Vec<u8>, len: usize, parts: &[&[u8]], cap: usize) -> &'t CStr {
    text.truncate(len);
    for part in parts {
        let room = cap - 1 - text.len();
        text.extend_from_slice(&part[..part.len().min(room)]);
    }
    text.push(0);
    CStr::from_bytes_until_nul(text).unwrap_or_default()
}

struct Expansion<'a> {
    found: &'a mut FoundNames,
    flags: i32,
    platform: u32,
}

impl Expansion<'_> {
    fn descend(&mut self, path: &CStr, offset: usize, did_star: bool) {
        STAR_DEPTH.fetch_add(1, Relaxed);
        self.do_path_expand(path, offset, did_star);
        STAR_DEPTH.fetch_sub(1, Relaxed);
    }

    fn do_path_expand(&mut self, path: &CStr, offset: usize, did_star: bool) -> usize {
        let path_bytes = path.to_bytes();
        let path_with_nul = path.to_bytes_with_nul();
        let cap = path_bytes.len() + MAXPATHL;
        let before = self.found.len();
        if STAR_DEPTH.load(Relaxed) > 0 && self.flags & NOBREAK == 0 {
            path_breakcheck();
            if reovim_base::editor_globals::got_int() {
                return 0;
            }
        }

        let mut buf = vec![0u8; cap];
        let arabic = crate::upcalls::arabic_shaping();
        let ic_global = super::compare::ignore_case();
        let (start, end, tail_offset) = expand_component(
            path_with_nul,
            offset,
            &mut buf,
            ComponentOpts {
                platform: self.platform,
                flags: self.flags,
                arabic,
                ic_global,
            },
            reovim_base::text::rem_backslash,
            |c| crate::upcalls::reovim_upcall_l2_path_mb_isalpha(c),
        );
        let tail = &path_bytes[tail_offset..];
        let (prefix, component) = buf[..end].split_at(start);
        let size = component.len();
        let starstar = component.windows(2).any(|w| w == b"**");
        let starts_dot = component.first() == Some(&b'.');
        let ic = self.platform & UNIX == 0 || self.flags & ICASE != 0 || ic_global;
        let simple_glob = if starstar || has_unicode_ic_fold(component, ic) {
            None
        } else {
            parse_simple_ascii_glob(component)
        };
        // The program for the component; `None` when it has none or is not a pattern.
        let compile = |flags: i32| {
            let component = CStr::from_bytes_until_nul(&buf[start..]).ok()?;
            let pat = crate::fileio_patterns::file_pattern(component, Some(size))?;
            let silent = i32::from(flags & (NOERROR | NOTWILD) != 0);
            reovim_base::editor_globals::adjust_emsg_silent(silent);
            let prog = crate::upcalls::reovim_upcall_l2_path_pattern(
                &pat,
                1 | if flags & NOBREAK != 0 { 16 } else { 0 },
            );
            reovim_base::editor_globals::adjust_emsg_silent(-silent);
            Some(prog)
        };
        let mut prog = if simple_glob.is_some() {
            None
        } else {
            let Some(prog) = compile(self.flags) else {
                return 0;
            };
            if prog.is_none() && self.flags & NOTWILD == 0 {
                return 0;
            }
            prog
        };

        // The path of the entry in hand: the prefix, its name and what follows.
        let mut full = prefix.to_vec();
        if !did_star
            && STAR_DEPTH.load(Relaxed) < 100
            && starstar
            && size == 2
            && tail.first() == Some(&b'/')
        {
            self.descend(with_rest(&mut full, start, &[&tail[1..]], cap), start, true);
        }
        let dir: &[u8] = if prefix.is_empty() { b"." } else { prefix };
        let mut lazy_prog_failed = false;
        let mut handle_entry = |name: &[u8], known_dir: Option<bool>| {
            if name.is_empty() || should_skip_dot_entry(name, starts_dot, self.flags) {
                return;
            }
            let len = start + name.len();
            if len + 1 >= cap {
                return;
            }
            with_rest(&mut full, start, &[name], cap);
            let glob_match = simple_glob.as_ref().and_then(|glob| glob.matches(name, ic));
            let matched = glob_match.unwrap_or_else(|| {
                if simple_glob.is_some() && prog.is_none() && !lazy_prog_failed {
                    prog = compile(self.flags).flatten();
                    lazy_prog_failed = prog.is_none();
                }
                let name = CStr::from_bytes_until_nul(&full[start..]).unwrap_or_default();
                prog.as_mut().is_some_and(|prog| prog.matches(name, ic))
            });
            if !matched
                && (self.flags & NOTWILD == 0
                    || fnamencmp(&path_bytes[start..], name, size, self.platform) != 0)
            {
                return;
            }
            if starstar && STAR_DEPTH.load(Relaxed) < 100 {
                self.descend(
                    with_rest(&mut full, len, &[b"/**", tail], cap),
                    len + 1,
                    true,
                );
            }
            let path = with_rest(&mut full, len, &[tail], cap);
            if wild_bytes(tail, self.platform, 1) {
                if STAR_DEPTH.load(Relaxed) < 100 {
                    self.descend(path, len + 1, false);
                }
            } else if tail.is_empty()
                && let Some(dir) = known_dir
            {
                add_file_known(self.found, path, self.flags, self.platform, dir);
            } else {
                if !tail.is_empty() {
                    halve_in_place(&mut full[len + 1..], reovim_base::text::rem_backslash);
                }
                let path = CStr::from_bytes_until_nul(&full).unwrap_or_default();
                if file_exists(path, self.flags) {
                    add_file_known(self.found, path, self.flags, self.platform, os_isdir(path));
                }
            }
        };
        #[cfg(unix)]
        {
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt;
            let dir_os = OsStr::from_bytes(dir);
            if let Ok(rd) = std::fs::read_dir(dir_os) {
                // Shared searchability check (`is_dir_searchable`): `read_dir` succeeds on
                // `0444` (readable, non-searchable) dirs, so verify `+x` once via `stat("<dir>/.")`.
                let dir_searchable = super::is_dir_searchable(std::path::Path::new(dir_os));
                if starts_dot {
                    handle_entry(b".", dir_searchable.then_some(true));
                    if !reovim_base::editor_globals::got_int() {
                        handle_entry(b"..", dir_searchable.then_some(true));
                    }
                }
                for entry in rd {
                    if reovim_base::editor_globals::got_int() {
                        break;
                    }
                    let Ok(entry) = entry else {
                        continue;
                    };
                    let fname = entry.file_name();
                    let known_dir = if dir_searchable {
                        match entry.file_type() {
                            Ok(ft) if ft.is_file() => Some(false),
                            Ok(ft) if ft.is_dir() => Some(true),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    handle_entry(fname.as_bytes(), known_dir);
                }
            }
        }
        #[cfg(not(unix))]
        if let Some(dir) = std::ffi::CString::new(dir)
            .ok()
            .filter(|dir| os_file_is_readable(dir))
        {
            // The scan leaves "." and ".." out.
            let mut names = vec![c".".to_owned(), c"..".to_owned()];
            let opened = os_scandir(&dir, &mut |name| {
                names.push(name.to_owned());
                true
            });
            if opened {
                for name in &names {
                    if reovim_base::editor_globals::got_int() {
                        break;
                    }
                    handle_entry(name.to_bytes(), None);
                }
            }
        }
        let count = self.found.len() - before;
        if count > 0 && !reovim_base::editor_globals::got_int() {
            sort_added(self.found, before);
        }
        count
    }
}

pub(super) fn reovim_path_expand(
    found: &mut FoundNames,
    path: &CStr,
    flags: i32,
    platform: u32,
) -> usize {
    Expansion {
        found,
        flags,
        platform,
    }
    .do_path_expand(path, 0, false)
}

#[cfg(test)]
mod tree_safe_tests {
    use super::{DODOT, has_unicode_ic_fold, parse_simple_ascii_glob, should_skip_dot_entry};

    #[test]
    fn simple_ascii_glob_and_dot_filters_cover_edge_cases() {
        let g = parse_simple_ascii_glob(b"*.rs").expect("suffix glob");
        assert_eq!(g.matches(b"main.rs", false), Some(true));
        assert_eq!(g.matches(b"main.RS", false), Some(false));
        assert_eq!(g.matches(b"main.RS", true), Some(true));
        assert_eq!(g.matches(b"main.txt", false), Some(false));

        let pre = parse_simple_ascii_glob(b"foo*").expect("prefix glob");
        assert_eq!(pre.matches(b"foobar", false), Some(true));
        assert_eq!(pre.matches("fooé".as_bytes(), false), None);

        assert!(parse_simple_ascii_glob(b"a*b*c").is_none());
        assert!(parse_simple_ascii_glob(b"foo?").is_none());

        assert!(should_skip_dot_entry(b".hidden", false, 0));
        assert!(!should_skip_dot_entry(b".hidden", false, DODOT));
        assert!(should_skip_dot_entry(b".", false, DODOT));
        assert!(should_skip_dot_entry(b"..", false, DODOT));
        assert!(!should_skip_dot_entry(b".hidden", true, 0));
        assert!(!should_skip_dot_entry(b"visible", false, 0));

        assert!(has_unicode_ic_fold(b"make", true));
        assert!(has_unicode_ic_fold(b"test", true));
        assert!(!has_unicode_ic_fold(b"make", false));
        assert!(!has_unicode_ic_fold(b"abcd", true));
    }

    #[test]
    fn expand_component_splits_prefix_component_and_unescapes() {
        use super::{ComponentOpts, UNIX, expand_component};

        let opts = ComponentOpts {
            platform: UNIX,
            flags: 0,
            arabic: false,
            ic_global: false,
        };
        let mut buf = [0u8; 64];
        let (start, end, tail_off) = expand_component(
            b"dir/sub/*.rs/rest\0",
            0,
            &mut buf,
            opts,
            |_| false,
            |_| false,
        );
        assert_eq!(&buf[..start], b"dir/sub/");
        assert_eq!(&buf[start..end], b"*.rs");
        assert_eq!(tail_off, 12);

        let mut buf2 = [0u8; 64];
        let (start2, end2, tail_off2) = expand_component(
            b"a\\ b/*.txt\0",
            0,
            &mut buf2,
            opts,
            |s| s.starts_with(b"\\ "),
            |_| false,
        );
        assert_eq!(&buf2[..start2], b"a b/");
        assert_eq!(&buf2[start2..end2], b"*.txt");
        assert_eq!(tail_off2, 10);
    }
}
