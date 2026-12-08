//! Recursive directory scans for wildcard path components.
use super::compare::reovim_path_fnamencmp;
#[cfg(not(unix))]
use super::retired::{
    DirectoryStorage, os_closedir, os_file_is_readable, os_scandir, os_scandir_next,
};
use super::retired::{
    MAXPATHL, os_isdir, os_path_exists, path_breakcheck, path_link_exists, path_sort,
};
use super::wildcard::reovim_path_add_file_known;
use super::{UNIX, WINDOWS, separator, wild_bytes};
#[cfg(not(unix))]
use core::ffi::c_void;
use core::{
    ffi::CStr,
    ptr,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};
use reovim_base::allocation::reovim_xfree;
use reovim_base::garray::GArray;
use reovim_base::grapheme::cluster_len_slice;
use reovim_base::text::{halve_with, reovim_text_strlcat, reovim_text_strlcpy};
use reovim_base::utf8::decode_with_length_slice;
use reovim_base::utf8proc::grapheme_break_stateful;

const ICASE: i32 = 0x100;
const NOERROR: i32 = 0x200;
const NOTWILD: i32 = 0x400;
const ALLLINKS: i32 = 0x1000;
const DODOT: i32 = 0x4000;
const NOBREAK: i32 = 0x40000;

// Nested scans and editor events share both counters in the original editor.
static STAR_DEPTH: AtomicUsize = AtomicUsize::new(0);
#[cfg(not(unix))]
static DOT_COUNT: AtomicUsize = AtomicUsize::new(0);

#[cfg(not(unix))]
fn scandir_next_with_dots(dir: *mut c_void) -> *const u8 {
    if dir.is_null() {
        DOT_COUNT.store(0, Relaxed);
        return ptr::null();
    }
    match DOT_COUNT.fetch_add(1, Relaxed) {
        0 => c".".as_ptr().cast(),
        1 => c"..".as_ptr().cast(),
        // SAFETY: Caller passes a live `Directory` handle opened by `os_scandir`.
        _ => unsafe { os_scandir_next(dir) },
    }
}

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

struct Expansion<'a> {
    gap: &'a mut GArray,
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
        let path_ptr = path.as_ptr().cast::<u8>();
        let cap = path_bytes.len() + MAXPATHL;
        // SAFETY: `path_ptr` is a valid NUL-terminated CStr, `self.gap` is a live `GArray`, and `buf_vec` has `cap` bytes.
        unsafe {
            let before = self.gap.len;
            if STAR_DEPTH.load(Relaxed) > 0 && self.flags & NOBREAK == 0 {
                path_breakcheck();
                if crate::upcalls::reovim_upcall_l2_undo_global_ptr(20)
                    .cast::<bool>()
                    .read_volatile()
                {
                    return 0;
                }
            }

            let mut buf_vec = vec![0u8; cap];
            let arabic = crate::upcalls::arabic_shaping();
            let ic_global = super::compare::ignore_case();
            let (start, end, tail_offset) = expand_component(
                path_with_nul,
                offset,
                &mut buf_vec,
                ComponentOpts {
                    platform: self.platform,
                    flags: self.flags,
                    arabic,
                    ic_global,
                },
                |s| crate::upcalls::reovim_upcall_l4e_t_rem_backslash(s.as_ptr()),
                |c| crate::upcalls::reovim_upcall_l2_path_mb_isalpha(c),
            );
            let buf = buf_vec.as_mut_ptr();
            let tail = path_ptr.add(tail_offset);
            let tail_bytes = &path_bytes[tail_offset..];
            let component = buf.add(start);
            let size = end - start;
            let starstar = buf_vec[start..end].windows(2).any(|w| w == b"**");
            let starts_dot = buf_vec[start] == b'.';
            let ic = self.platform & UNIX == 0 || self.flags & ICASE != 0 || ic_global;
            let mut simple_buf = [0u8; 256];
            let simple_glob = if !starstar && size <= simple_buf.len() {
                simple_buf[..size].copy_from_slice(&buf_vec[start..end]);
                if has_unicode_ic_fold(&simple_buf[..size], ic) {
                    None
                } else {
                    parse_simple_ascii_glob(&simple_buf[..size])
                }
            } else {
                None
            };
            let mut prog = if simple_glob.is_some() {
                ptr::null_mut()
            } else {
                let pat =
                    crate::fileio_patterns::translate(component, buf.add(end), ptr::null_mut(), 0);
                if pat.is_null() {
                    return 0;
                }
                let silent = i32::from(self.flags & (NOERROR | NOTWILD) != 0);
                (*crate::upcalls::reovim_upcall_l2_undo_global_ptr(117).cast::<i32>()) += silent;
                let p = crate::upcalls::reovim_upcall_l3_vim_regcomp(
                    pat,
                    1 | if self.flags & NOBREAK != 0 { 16 } else { 0 },
                );
                (*crate::upcalls::reovim_upcall_l2_undo_global_ptr(117).cast::<i32>()) -= silent;
                reovim_xfree(pat.cast());
                if p.is_null() && self.flags & NOTWILD == 0 {
                    return 0;
                }
                p
            };

            if !did_star && STAR_DEPTH.load(Relaxed) < 100 && starstar && size == 2 && *tail == b'/'
            {
                reovim_text_strlcpy(component, tail.add(1), cap - start);
                self.descend(CStr::from_ptr(buf.cast()), start, true);
            }
            *component = 0;
            let dirpath = if *buf == 0 {
                c".".as_ptr().cast()
            } else {
                buf.cast_const()
            };
            let mut lazy_prog_failed = false;
            let mut handle_entry = |name_bytes: &[u8], known_dir: Option<bool>| {
                if name_bytes.is_empty()
                    || should_skip_dot_entry(name_bytes, starts_dot, self.flags)
                {
                    return;
                }
                let len = start + name_bytes.len();
                if len + 1 >= cap {
                    return;
                }
                ptr::copy_nonoverlapping(name_bytes.as_ptr(), component, name_bytes.len());
                *component.add(name_bytes.len()) = 0;
                let matched = if let Some(ref glob) = simple_glob {
                    if let Some(m) = glob.matches(name_bytes, ic) {
                        m
                    } else {
                        if prog.is_null() && !lazy_prog_failed {
                            let pat = crate::fileio_patterns::translate(
                                simple_buf.as_ptr(),
                                simple_buf.as_ptr().add(size),
                                ptr::null_mut(),
                                0,
                            );
                            if !pat.is_null() {
                                let silent = i32::from(self.flags & (NOERROR | NOTWILD) != 0);
                                (*crate::upcalls::reovim_upcall_l2_undo_global_ptr(117)
                                    .cast::<i32>()) += silent;
                                prog = crate::upcalls::reovim_upcall_l3_vim_regcomp(
                                    pat,
                                    1 | if self.flags & NOBREAK != 0 { 16 } else { 0 },
                                );
                                (*crate::upcalls::reovim_upcall_l2_undo_global_ptr(117)
                                    .cast::<i32>()) -= silent;
                                reovim_xfree(pat.cast());
                            }
                            if prog.is_null() {
                                lazy_prog_failed = true;
                            }
                        }
                        !prog.is_null()
                            && crate::upcalls::reovim_upcall_l2_path_regexec_ic(prog, ic, component)
                    }
                } else {
                    !prog.is_null()
                        && crate::upcalls::reovim_upcall_l2_path_regexec_ic(prog, ic, component)
                };
                if !matched
                    && (self.flags & NOTWILD == 0
                        || reovim_path_fnamencmp(
                            path_ptr.add(start),
                            component,
                            size,
                            self.platform,
                        ) != 0)
                {
                    return;
                }
                let rest = buf.add(len);
                if starstar && STAR_DEPTH.load(Relaxed) < 100 {
                    reovim_text_strlcpy(rest, c"/**".as_ptr().cast(), cap - len);
                    reovim_text_strlcat(rest, tail, cap - len);
                    self.descend(CStr::from_ptr(buf.cast()), len + 1, true);
                }
                reovim_text_strlcpy(rest, tail, cap - len);
                if wild_bytes(tail_bytes, self.platform, 1) {
                    if STAR_DEPTH.load(Relaxed) < 100 {
                        self.descend(CStr::from_ptr(buf.cast()), len + 1, false);
                    }
                } else if *tail == 0 {
                    if let Some(dir) = known_dir {
                        reovim_path_add_file_known(
                            self.gap,
                            CStr::from_ptr(buf.cast()),
                            self.flags,
                            self.platform,
                            dir,
                        );
                    } else {
                        let exists = if self.flags & ALLLINKS != 0 {
                            path_link_exists(buf)
                        } else {
                            os_path_exists(buf)
                        };
                        if exists {
                            let dir = os_isdir(buf);
                            reovim_path_add_file_known(
                                self.gap,
                                CStr::from_ptr(buf.cast()),
                                self.flags,
                                self.platform,
                                dir,
                            );
                        }
                    }
                } else {
                    halve_with(rest.add(1), |p| {
                        crate::upcalls::reovim_upcall_l4e_t_rem_backslash(p)
                    });
                    let exists = if self.flags & ALLLINKS != 0 {
                        path_link_exists(buf)
                    } else {
                        os_path_exists(buf)
                    };
                    if exists {
                        let dir = os_isdir(buf);
                        reovim_path_add_file_known(
                            self.gap,
                            CStr::from_ptr(buf.cast()),
                            self.flags,
                            self.platform,
                            dir,
                        );
                    }
                }
            };
            #[cfg(unix)]
            {
                use std::ffi::OsStr;
                use std::os::unix::ffi::OsStrExt;
                let dir_os = OsStr::from_bytes(CStr::from_ptr(dirpath.cast()).to_bytes());
                if let Ok(rd) = std::fs::read_dir(dir_os) {
                    // Shared searchability check (`is_dir_searchable`): `read_dir` succeeds on
                    // `0444` (readable, non-searchable) dirs, so verify `+x` once via `stat("<dir>/.")`.
                    let dir_searchable = super::is_dir_searchable(std::path::Path::new(dir_os));
                    if starts_dot {
                        handle_entry(b".", dir_searchable.then_some(true));
                        if !(crate::startup::globals_retired::got_int
                            .get()
                            .cast_const()
                            .cast::<bool>())
                        .read_volatile()
                        {
                            handle_entry(b"..", dir_searchable.then_some(true));
                        }
                    }
                    for entry in rd {
                        if (crate::startup::globals_retired::got_int
                            .get()
                            .cast_const()
                            .cast::<bool>())
                        .read_volatile()
                        {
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
            if os_file_is_readable(dirpath) {
                let mut dir = DirectoryStorage::zeroed();
                let dir_ptr = core::ptr::addr_of_mut!(dir).cast();
                if os_scandir(dir_ptr, dirpath) {
                    scandir_next_with_dots(ptr::null_mut());
                    while !(crate::startup::globals_retired::got_int
                        .get()
                        .cast_const()
                        .cast::<bool>())
                    .read_volatile()
                    {
                        let name = scandir_next_with_dots(dir_ptr);
                        if name.is_null() {
                            break;
                        }
                        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
                        handle_entry(name_bytes, None);
                    }
                    os_closedir(dir_ptr);
                }
            }
            if !prog.is_null() {
                crate::upcalls::reovim_upcall_l3_regex_free_program(prog);
            }
            let count = (self.gap.len - before) as usize;
            if count > 0
                && !(crate::startup::globals_retired::got_int
                    .get()
                    .cast_const()
                    .cast::<bool>())
                .read_volatile()
            {
                path_sort(core::slice::from_raw_parts_mut(
                    self.gap.data.cast::<*mut u8>().add(before as usize),
                    count,
                ));
            }
            count
        }
    }
}

pub unsafe extern "C-unwind" fn reovim_path_expand(
    gap: *mut GArray,
    path: *const u8,
    flags: i32,
    platform: u32,
) -> usize {
    // SAFETY: Caller passes a valid `GArray` and NUL-terminated `path`.
    unsafe {
        Expansion {
            gap: &mut *gap,
            flags,
            platform,
        }
        .do_path_expand(CStr::from_ptr(path.cast()), 0, false)
    }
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
