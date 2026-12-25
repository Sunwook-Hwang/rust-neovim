//! Wildcard entry points, result ordering and executable-path discovery.
use super::compare::has_listed_suffix;
use super::identity::reovim_path_simplify;
use super::resolve::save_full_name_bytes;
use super::retired::{MAXPATHL, PATHSEP_BYTE, globpath, os_can_exe, os_dirname};
use super::search::expand_option;
use super::{BACKSLASH, is_absolute_bytes};
use crate::upcalls::reovim_upcall_l4e_eval_filename as reovim_eval_filename;
use core::{ffi::CStr, ptr};
use reovim_base::allocation::reovim_xfree;
use reovim_base::found_names::FoundNames;
use reovim_base::text::strlcpy_bytes;
use std::ffi::CString;

const EW_KEEPALL: i32 = 0x10;

/// Maps `EW_*` expand flags to `WILD_*` globpath flags.
#[inline]
fn glob_flags_from_expand(expand: i32) -> i32 {
    let mut glob_flags = 0;
    if expand & 0x100 != 0 {
        glob_flags |= 0x100; // EW_ICASE -> WILD_ICASE
    }
    if expand & 0x08 != 0 {
        glob_flags |= 0x10; // EW_ADDSLASH -> WILD_ADD_SLASH
    }
    glob_flags
}

/// Adds the files that `pattern` matches in the directories of `'path'` or, with `EW_CDPATH`, of
/// `'cdpath'`. Returns the number of names in `found`.
#[allow(clippy::too_many_arguments)]
pub(super) fn reovim_path_expand_in(
    found: &mut FoundNames,
    pattern: &CStr,
    expand: i32,
    platform: u32,
    local: &[u8],
    global: &[u8],
    cdpath: &[u8],
    file: Option<&[u8]>,
) -> usize {
    let cd = expand & 0x20000 != 0; // EW_CDPATH
    let option_bytes = if cd {
        cdpath
    } else if local.is_empty() {
        global
    } else {
        local
    };
    let mut cwd = vec![0u8; MAXPATHL];
    let cwd = os_dirname(&mut cwd).unwrap_or_else(|why| why);
    let dirs = expand_option(
        cwd.to_bytes(),
        option_bytes,
        file,
        platform,
        PATHSEP_BYTE,
        |b| b.is_ascii_alphabetic(),
        // SAFETY: the buffer ends with a NUL, and simplifying a name only makes it shorter.
        |buf| unsafe { reovim_path_simplify(buf.as_mut_ptr(), platform, ptr::null()) },
    );
    if dirs.is_empty() {
        return 0;
    }
    let dirs: Vec<&[u8]> = dirs.iter().map(|dir| dir.as_bytes()).collect();
    let paths = dirs.join(&b',');
    globpath(
        &paths,
        pattern.to_bytes(),
        found,
        glob_flags_from_expand(expand),
        cd,
    );
    found.len()
}

/// The names that `patterns` expand to without those that `'wildignore'` matches, those with a
/// suffix of `'suffixes'` last. `None` when nothing is left or the search fails.
pub fn expand_wildcards(patterns: &[&CStr], expand: i32, platform: u32) -> Option<FoundNames> {
    let mut found = super::generate::generate(patterns, expand, super::retired::PLATFORM)?;
    if expand & EW_KEEPALL != 0 {
        return Some(found);
    }
    let wildignore = reovim_base::option_values::WILDIGNORE.read();
    if !wildignore.is_empty() {
        let mut scratch = vec![0u8; MAXPATHL];
        found.retain(|name| {
            let mut full = save_full_name_bytes(name, false, platform);
            // SAFETY: the option, the name and its full form end with a NUL and are only read;
            // `scratch` has the given size.
            unsafe {
                !crate::fileio_patterns::matches_list(
                    wildignore.as_ptr().cast_mut().cast(),
                    name.as_ptr().cast_mut().cast(),
                    full.as_mut_ptr(),
                    scratch.as_mut_ptr(),
                    MAXPATHL,
                )
            }
        });
    }
    if found.len() > 1 && !reovim_base::editor_globals::got_int() {
        let suffixes = reovim_base::option_values::SUFFIXES.read();
        let listed =
            |name: &CStr| has_listed_suffix(name.to_bytes(), suffixes.to_bytes(), platform);
        let (last, mut order): (Vec<_>, Vec<_>) =
            (0..found.len()).partition(|&position| found.get(position).is_some_and(listed));
        if !last.is_empty() {
            order.extend(last);
            found.arrange(order);
        }
    }
    (!found.is_empty()).then_some(found)
}

/// As [`expand_wildcards`] for one pattern that may start with `%`, `#` or `<cword>` and the like.
pub fn expand_eval(pattern: &CStr, expand: i32, platform: u32) -> Option<FoundNames> {
    let bytes = pattern.to_bytes();
    let filename = matches!(bytes.first(), Some(b'%' | b'#'));
    let evaluated = (filename || bytes.first() == Some(&b'<')).then(|| evaluated_start(pattern));
    let Some((name, used)) = evaluated.flatten() else {
        return expand_wildcards(&[pattern], expand, platform);
    };
    let rest = &bytes[used..];
    let text = [name.to_bytes(), rest, b"\0"].concat();
    let text = CStr::from_bytes_until_nul(&text).ok()?;
    let found = expand_wildcards(&[text], expand, platform);
    if filename && rest == b"*" && found.as_ref().is_none_or(FoundNames::is_empty) {
        let mut found = FoundNames::default();
        found.push(name.to_bytes());
        return Some(found);
    }
    found
}

/// What the special name at the start of `pattern` stands for, and the length of that name.
fn evaluated_start(pattern: &CStr) -> Option<(CString, usize)> {
    let start = pattern.as_ptr().cast_mut().cast::<u8>();
    let mut used = 0;
    let mut ignored = ptr::null();
    reovim_base::editor_globals::add_emsg_off(1);
    // SAFETY: `pattern` ends with a NUL and is only read. The result is null or an allocated
    // string, which is freed after it was copied.
    let name = unsafe {
        let name = reovim_eval_filename(
            start,
            start,
            &mut used,
            ptr::null_mut(),
            &mut ignored,
            ptr::null_mut(),
            true,
        );
        let copy = (!name.is_null()).then(|| CStr::from_ptr(name.cast()).to_owned());
        reovim_xfree(name.cast());
        copy
    };
    reovim_base::editor_globals::add_emsg_off(-1);
    Some((name?, used))
}

/// Writes to `buf` where the program `name` is likely to be: below the current directory when it has a
/// directory of its own, else in one of the directories `paths`, which `delim` separates. An absolute
/// name and one that is not found stay as they are.
pub fn guess_executable(
    name: &CStr,
    buf: &mut [u8],
    paths: Option<&[u8]>,
    delim: u8,
    platform: u32,
) {
    let bytes = name.to_bytes();
    let sep = if platform & BACKSLASH != 0 {
        b'\\'
    } else {
        b'/'
    };
    let below = |dir: &[u8]| [dir, &[sep], bytes].concat();
    let found = paths
        .filter(|_| !is_absolute_bytes(bytes, platform))
        .and_then(|paths| {
            if bytes.first() == Some(&b'.') || bytes.contains(&sep) {
                let mut cwd = vec![0u8; MAXPATHL];
                return Some(below(os_dirname(&mut cwd).unwrap_or(c"").to_bytes()));
            }
            paths
                .split(|&c| c == delim)
                .take_while(|dir| !dir.is_empty())
                .filter(|dir| dir.len() < MAXPATHL)
                .map(below)
                .find(|path| {
                    CString::new(path.as_slice()).is_ok_and(|path| os_can_exe(&path, false))
                })
        });
    strlcpy_bytes(buf, found.as_deref().unwrap_or(bytes));
}
