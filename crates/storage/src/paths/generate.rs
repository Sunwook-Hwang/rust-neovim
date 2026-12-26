//! Dispatch wildcard expansion across patterns and transfer the collected names to the caller.
use super::expand::reovim_path_expand_in;
#[cfg(unix)]
use super::retired::os_expand_wildcards;
use super::retired::{expand_env_save_opt, path_buffer_file, path_local_option};
use super::tree::reovim_path_expand;
use super::unique::reovim_path_uniquefy;
use super::wildcard::{add_file, expand_backtick, is_backtick_quoted};
use super::{UNIX, is_absolute_bytes, separator, special_wild_bytes, wild_bytes};
use core::{
    ffi::CStr,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};
use reovim_base::allocation::reovim_xfree;
use reovim_base::found_names::FoundNames;
use reovim_base::text::without_backslashes;
use std::{borrow::Cow, ffi::CString};

/// Returns `true` if `pat` starts with `./` or `../` (using platform path separators).
fn is_dot_relative(pat: &[u8], platform: u32) -> bool {
    pat.first() == Some(&b'.')
        && (pat
            .get(1)
            .is_some_and(|&b| separator(b.into(), platform, false))
            || (pat.get(1) == Some(&b'.')
                && pat
                    .get(2)
                    .is_some_and(|&b| separator(b.into(), platform, false))))
}

static RECURSIVE: AtomicBool = AtomicBool::new(false);
const NOTFOUND: i32 = 0x04;
const PATH: i32 = 0x80;
const ICASE: i32 = 0x100;
const KEEPDOLLAR: i32 = 0x800;
const EMPTYOK: i32 = 0x8000;
const NOTENV: i32 = 0x10000;
const CDPATH: i32 = 0x20000;

/// The names that `patterns` expand to, or `None` when there are none (unless `flags` has
/// `EW_EMPTYOK`) or the search fails.
pub fn generate(patterns: &[&CStr], flags: i32, platform: u32) -> Option<FoundNames> {
    #[cfg(unix)]
    let special: Option<&[u8]> = Some(b"`'{");
    #[cfg(not(unix))]
    let special: Option<&[u8]> = None;
    let shell = |flags| -> Option<FoundNames> {
        #[cfg(unix)]
        {
            os_expand_wildcards(patterns, flags)
        }
        #[cfg(not(unix))]
        {
            let _ = flags;
            None
        }
    };
    if RECURSIVE.load(Relaxed) {
        return special.and_then(|_| shell(flags));
    }
    if let Some(chars) = special {
        for pattern in patterns {
            let bytes = pattern.to_bytes();
            if special_wild_bytes(bytes, chars, flags & NOTFOUND != 0)
                && !(is_backtick_quoted(bytes) && bytes[1] == b'=')
            {
                return shell(flags);
            }
        }
    }

    // Expansion may run an expression or an editor event that replaces the
    // option. Shortening uses the value selected on entry throughout this call.
    let search_path = if flags & (PATH | CDPATH) != 0 {
        let local = path_local_option();
        if local.is_empty() {
            reovim_base::option_values::PATH.read().to_bytes().to_vec()
        } else {
            local
        }
    } else {
        Vec::new()
    };
    struct RecursiveGuard;
    impl Drop for RecursiveGuard {
        fn drop(&mut self) {
            RECURSIVE.store(false, Relaxed);
        }
    }
    RECURSIVE.store(true, Relaxed);
    let _recursive_guard = RecursiveGuard;
    let mut found = FoundNames::default();
    let mut expanded_in_path = false;
    for &pattern in patterns {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        let mut pattern = Cow::Borrowed(pattern);
        let mut added = None;
        if is_backtick_quoted(pattern.to_bytes()) {
            added = Some(expand_backtick(
                &mut found,
                pattern.to_bytes(),
                flags,
                platform,
            )?);
        } else {
            if (pattern.to_bytes().first() == Some(&b'~')
                || (wild_bytes(pattern.to_bytes(), platform, 2) && flags & NOTENV == 0))
                && let Some(expanded) = with_environment(&pattern)
            {
                pattern = Cow::Owned(expanded);
                if platform & UNIX != 0
                    && (wild_bytes(pattern.to_bytes(), platform, 2)
                        || pattern.to_bytes().first() == Some(&b'~'))
                {
                    return shell(flags | KEEPDOLLAR);
                }
            }
            if wild_bytes(pattern.to_bytes(), platform, 1) || flags & ICASE != 0 {
                let dotted = is_dot_relative(pattern.to_bytes(), platform);
                // These paths poll editor events, which may request another expansion.
                RECURSIVE.store(false, Relaxed);
                added = Some(
                    if flags & (PATH | CDPATH) != 0
                        && !is_absolute_bytes(pattern.to_bytes(), platform)
                        && !dotted
                    {
                        expanded_in_path = true;
                        reovim_path_expand_in(
                            &mut found,
                            &pattern,
                            flags,
                            platform,
                            &path_local_option(),
                            reovim_base::option_values::PATH.read().to_bytes(),
                            reovim_base::option_values::CDPATH.read().to_bytes(),
                            path_buffer_file().as_deref(),
                        )
                    } else {
                        reovim_path_expand(&mut found, &pattern, flags, platform)
                    },
                );
                RECURSIVE.store(true, Relaxed);
            }
        }

        if added.is_none() || (added == Some(0) && flags & NOTFOUND != 0) {
            let mut literal = without_backslashes(pattern.to_bytes());
            literal.push(0);
            let flags = if flags & NOTFOUND != 0 {
                flags | 3
            } else {
                flags
            };
            if let Ok(literal) = CStr::from_bytes_until_nul(&literal) {
                add_file(&mut found, literal, flags, platform);
            }
        }
        if expanded_in_path && !found.is_empty() && flags & (PATH | CDPATH) != 0 {
            RECURSIVE.store(false, Relaxed);
            reovim_path_uniquefy(
                &mut found,
                pattern.to_bytes(),
                &search_path,
                platform,
                path_buffer_file().as_deref(),
            );
            RECURSIVE.store(true, Relaxed);
        }
    }
    (flags & EMPTYOK != 0 || !found.is_empty()).then_some(found)
}

/// `pattern` with its environment variables and `~` replaced.
fn with_environment(pattern: &CStr) -> Option<CString> {
    // SAFETY: `pattern` ends with a NUL and is only read. The result is null or an allocated
    // string, which is freed after it was copied.
    unsafe {
        let expanded = expand_env_save_opt(pattern.as_ptr().cast_mut().cast(), true);
        let copy = (!expanded.is_null()).then(|| CStr::from_ptr(expanded.cast()).to_owned());
        reovim_xfree(expanded.cast());
        copy
    }
}
