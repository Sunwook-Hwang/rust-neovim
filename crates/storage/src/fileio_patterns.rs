//! Translate filename wildcards and match the full, short or tail name.
use crate::upcalls::{
    reovim_upcall_l2_path_regexec_ic, reovim_upcall_l3_regex_free_program,
    reovim_upcall_l3_vim_regcomp, reovim_upcall_l4e_t_chartab,
};
use core::{
    ffi::{CStr, c_void},
    ptr, slice,
};
use reovim_base::{
    allocation::reovim_xstrdup,
    paths::{BACKSLASH, HOST_PATH_FLAGS, UNIX, WINDOWS, separator, tail_start_offset},
    text::{copy_option_part_bytes, reovim_text_chartab, skip_to_option_part_offset},
};
use std::ffi::CString;

/// Translates a filename wildcard pattern (`full[..limit_len]`) into a Vim regex byte string.
///
/// `full` is the NUL-free slice up to the NUL terminator so that trailing escapes can inspect
/// one byte past a caller-specified prefix limit, matching Neovim's `file_pat_to_reg_pat`.
fn translate_pattern_bytes(
    full: &[u8],
    limit_len: usize,
    windows: bool,
    no_backslash: bool,
    is_fname_char: impl Fn(u8) -> bool,
) -> Result<(Vec<u8>, bool), &'static core::ffi::CStr> {
    if limit_len == 0 {
        return Ok((b"^$".to_vec(), false));
    }
    let prefix = &full[..limit_len.min(full.len())];
    let cap = 4 + prefix
        .iter()
        .map(|&b| match b {
            b'/' | b'\\' if windows => 4,
            b'*' | b'.' | b',' | b'{' | b'}' | b'~' => 2,
            _ => 1,
        })
        .sum::<usize>();
    let mut out = Vec::with_capacity(cap);
    let mut has_dirs = false;
    let sep_flags = if windows { BACKSLASH | WINDOWS } else { UNIX };

    let mut i = 0usize;
    let mut last = limit_len - 1;
    if full.first() == Some(&b'*') {
        while i < last && full.get(i) == Some(&b'*') {
            i += 1;
        }
    } else {
        out.push(b'^');
    }
    let dollar = full.get(last) != Some(&b'*');
    if !dollar {
        while last > i && full.get(last) == Some(&b'*') {
            last -= 1;
        }
    }

    let mut nested = 0i32;
    while i <= last && nested >= 0 {
        let Some(&byte) = full.get(i) else {
            break;
        };
        if byte == 0 {
            break;
        }
        match byte {
            b'*' => {
                out.extend_from_slice(b".*");
                while full.get(i + 1) == Some(&b'*') {
                    i += 1;
                }
            }
            b'.' | b'~' => {
                out.push(b'\\');
                out.push(byte);
            }
            b'?' => out.push(b'.'),
            b'\\' => {
                let next = full.get(i + 1).copied().unwrap_or(0);
                if next != 0 {
                    let is_dir = windows
                        && !no_backslash
                        && next != b'+'
                        && (matches!(next, b'*' | b'?') || is_fname_char(next));
                    if is_dir {
                        out.extend_from_slice(b"[\\/]");
                        has_dirs = true;
                    } else {
                        i += 1;
                        if (next == b'?' && (!windows || no_backslash))
                            || matches!(next, b',' | b'%' | b'#' | b' ' | 9..=13 | b'{' | b'}')
                        {
                            out.push(next);
                        } else if next == b'\\'
                            && full.get(i + 1) == Some(&b'\\')
                            && full.get(i + 2) == Some(&b'{')
                        {
                            out.extend_from_slice(b"\\{");
                            i += 2;
                        } else {
                            if separator(i32::from(next), sep_flags, false)
                                && (!windows || !no_backslash || next != b'\\')
                            {
                                has_dirs = true;
                            }
                            out.push(b'\\');
                            out.push(next);
                        }
                    }
                }
            }
            b'/' if windows => {
                out.extend_from_slice(b"[\\/]");
                has_dirs = true;
            }
            b'{' => {
                out.extend_from_slice(b"\\(");
                nested += 1;
            }
            b'}' => {
                out.extend_from_slice(b"\\)");
                nested -= 1;
            }
            b',' if nested != 0 => out.extend_from_slice(b"\\|"),
            _ => {
                if separator(i32::from(byte), sep_flags, false) {
                    has_dirs = true;
                }
                out.push(byte);
            }
        }
        i += 1;
    }
    if dollar {
        out.push(b'$');
    }
    if nested != 0 {
        return Err(if nested < 0 {
            c"E219: Missing {."
        } else {
            c"E220: Missing }."
        });
    }
    Ok((out, has_dirs))
}

/// Translates `full[..limit_len]` into a Vim regex byte vector, invoking `on_error` on
/// unmatched braces.
fn translate_or_report(
    full: &[u8],
    limit_len: usize,
    no_backslash: bool,
    is_fname_char: impl Fn(u8) -> bool,
    on_error: impl FnOnce(&'static core::ffi::CStr),
) -> Option<(Vec<u8>, bool)> {
    match translate_pattern_bytes(full, limit_len, cfg!(windows), no_backslash, is_fname_char) {
        Ok(res) => Some(res),
        Err(msg) => {
            on_error(msg);
            None
        }
    }
}

/// Copies the next comma-separated option part from `list[offset..]` into `scratch`,
/// returning `(part_len, next_offset)` or `None` when `offset >= list.len()`.
fn next_option_part(list: &[u8], offset: usize, scratch: &mut [u8]) -> Option<(usize, usize)> {
    if offset >= list.len() {
        return None;
    }
    let rest = &list[offset..];
    let (part_len, consumed) = copy_option_part_bytes(rest, b",", scratch);
    let next_offset = offset + consumed + skip_to_option_part_offset(&rest[consumed..]);
    Some((part_len, next_offset))
}

/// The wildcard pattern in the first `limit` bytes of `full` as a regular expression, and whether it is
/// for whole paths.
fn regex_for(full: &[u8], limit: usize, no_backslash: bool) -> Option<(CString, bool)> {
    let is_fname_char = |next| {
        // SAFETY: the table of the current buffer is live and has an entry for every byte.
        unsafe {
            reovim_text_chartab(
                i32::from(next),
                reovim_upcall_l4e_t_chartab(),
                0x40, /* CT_FNAME_CHAR */
                true,
            )
        }
    };
    let report = reovim_base::upcalls::emsg_cstr;
    let (regex, has_dirs) = translate_or_report(full, limit, no_backslash, is_fname_char, report)?;
    Some((CString::new(regex).ok()?, has_dirs))
}

/// nvim's `file_pat_to_reg_pat()`: the wildcard pattern in the first `limit` bytes of `pattern`, or in all
/// of it, as a regular expression. `None` when it has an error, which has been reported.
pub fn file_pattern(pattern: &CStr, limit: Option<usize>) -> Option<CString> {
    let full = pattern.to_bytes();
    regex_for(full, limit.unwrap_or(full.len()), false).map(|(regex, _)| regex)
}

/// # Safety
/// `p` ends with a NUL, `limit` is null or in `p`, and `dirs` is null or writable. The caller frees the
/// result.
pub unsafe fn translate(
    p: *const u8,
    limit: *const u8,
    dirs: *mut u8,
    no_backslash: i32,
) -> *mut u8 {
    // SAFETY: the caller promises it.
    unsafe {
        let full = CStr::from_ptr(p.cast()).to_bytes();
        let limit = if limit.is_null() {
            full.len()
        } else {
            limit.offset_from(p) as usize
        };
        let translated = regex_for(full, limit, no_backslash != 0);
        if let Some(dirs) = dirs.as_mut() {
            *dirs = u8::from(translated.as_ref().is_some_and(|(_, has_dirs)| *has_dirs));
        }
        translated.map_or(ptr::null_mut(), |(regex, _)| {
            reovim_xstrdup(regex.as_ptr().cast())
        })
    }
}
/// Returns the path tail (after the last path separator), or `c""` when `path` is `None`.
fn tail_cstr(path: Option<&CStr>) -> &CStr {
    let Some(path) = path else {
        return c"";
    };
    let bytes = path.to_bytes();
    let offset = tail_start_offset(bytes, HOST_PATH_FLAGS, |b| b.is_ascii_alphabetic());
    CStr::from_bytes_with_nul(&path.to_bytes_with_nul()[offset..])
        .expect("subslice of CStr with trailing NUL is a valid CStr")
}

/// # Safety
/// Caller passes valid NUL-terminated option list, optional file paths, and writable `scratch[..cap]`.
pub unsafe fn matches_list(
    list: *mut u8,
    short: *mut u8,
    full: *mut u8,
    scratch: *mut u8,
    cap: usize,
) -> bool {
    // SAFETY: Caller passes valid NUL-terminated option list, optional file paths, and writable `scratch[..cap]`.
    unsafe {
        let short = (!short.is_null()).then(|| CStr::from_ptr(short.cast()));
        let full = (!full.is_null()).then(|| CStr::from_ptr(full.cast()));
        let tail = tail_cstr(short);
        let key = CStr::from_ptr(list.cast()).to_bytes();
        let scratch_buf = if cap == 0 {
            &mut []
        } else {
            slice::from_raw_parts_mut(scratch, cap)
        };
        let compile_opts = reovim_base::globals_retired::regex_compile_options_key();
        FILEPAT_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            cache.retain(|e| !e.single_call);
            let pos = match cache
                .iter()
                .position(|e| e.key == key && e.compile_opts == compile_opts)
            {
                Some(pos) => pos,
                None => {
                    if cache.len() >= FILEPAT_CACHE_SLOTS {
                        cache.remove(0);
                    }
                    cache.push(FilePatList {
                        key: key.to_vec(),
                        compile_opts,
                        progs: Vec::new(),
                        pending: 0,
                        failed: false,
                        single_call: false,
                    });
                    cache.len() - 1
                }
            };
            let entry = &mut cache[pos];
            for compiled in &mut entry.progs {
                let (hit, replaced) = compiled.matches(full, short, tail);
                entry.single_call |= replaced;
                if hit {
                    return true;
                }
            }
            // Parts past the compiled prefix run in order like upstream `match_file_list`:
            // stop at the first match, and once a part fails, never cache it or anything
            // after it, so its error is raised again on every call.
            let mut offset = entry.pending;
            while let Some((part_len, next_offset)) = next_option_part(key, offset, scratch_buf) {
                let Some((mut pat, has_dirs)) = translate_or_report(
                    &scratch_buf[..part_len],
                    part_len,
                    false,
                    |next| {
                        reovim_text_chartab(
                            i32::from(next),
                            reovim_upcall_l4e_t_chartab(),
                            0x40, /* CT_FNAME_CHAR */
                            true,
                        )
                    },
                    reovim_base::upcalls::emsg_cstr,
                ) else {
                    if !entry.failed {
                        entry.failed = true;
                        entry.pending = offset;
                    }
                    return false;
                };
                pat.push(0);
                let hit = if entry.failed {
                    let prog = reovim_upcall_l3_vim_regcomp(pat.as_mut_ptr(), 1);
                    !prog.is_null()
                        && CompiledProg {
                            prog,
                            dirs: has_dirs,
                        }
                        .matches(full, short, tail)
                        .0
                } else {
                    let prog = reovim_upcall_l3_vim_regcomp(pat.as_mut_ptr(), 1);
                    entry.single_call |= reovim_base::globals_retired::regex_program_embeds_state();
                    if prog.is_null() {
                        entry.failed = true;
                        entry.pending = offset;
                        false
                    } else {
                        entry.progs.push(CompiledProg {
                            prog,
                            dirs: has_dirs,
                        });
                        entry.pending = next_offset;
                        let last = entry.progs.last_mut().unwrap();
                        let (hit, replaced) = last.matches(full, short, tail);
                        entry.single_call |= replaced;
                        hit
                    }
                };
                offset = next_offset;
                if hit {
                    return true;
                }
            }
            false
        })
    }
}

struct CompiledProg {
    prog: *mut c_void,
    dirs: bool,
}

impl CompiledProg {
    /// Matches this compiled pattern against the full/short path (`dirs == true`) or tail.
    /// Returns `(matched, program_replaced)`.
    fn matches(&mut self, full: Option<&CStr>, short: Option<&CStr>, tail: &CStr) -> (bool, bool) {
        if self.prog.is_null() {
            return (false, false);
        }
        let before = self.prog;
        let ic = reovim_base::option_values::FILEIGNORECASE.get();
        // SAFETY: `self.prog` is owned by `CompiledProg`; path args are valid `&CStr`s.
        let matched = unsafe {
            let exec = |prog: &mut *mut c_void, s: &CStr| {
                reovim_upcall_l2_path_regexec_ic(prog, ic, s.as_ptr().cast_mut().cast())
            };
            if self.dirs {
                full.is_some_and(|f| exec(&mut self.prog, f))
                    || (!self.prog.is_null() && short.is_some_and(|s| exec(&mut self.prog, s)))
            } else {
                exec(&mut self.prog, tail)
            }
        };
        (matched, self.prog != before)
    }
}

impl Drop for CompiledProg {
    fn drop(&mut self) {
        if !self.prog.is_null() {
            // SAFETY: `self.prog` was compiled by `reovim_upcall_l3_vim_regcomp` and is owned by `CompiledProg`.
            unsafe { reovim_upcall_l3_regex_free_program(self.prog) };
        }
    }
}

/// Compiled `'wildignore'`/`'backupskip'`-style lists, keyed by the exact option text (`RS-217`).
/// Parts are compiled lazily in list order; `pending` is the byte offset of the first part not in
/// `progs`, and `failed` marks that part as malformed, so it and later parts are never cached.
struct FilePatList {
    key: Vec<u8>,
    compile_opts: reovim_base::globals_retired::RegexCompileKey,
    /// Dropped before the next call, as upstream compiles on every call: a program holds editor
    /// state besides `compile_opts`, or gave up with E363 and was replaced by the other engine's.
    single_call: bool,
    progs: Vec<CompiledProg>,
    pending: usize,
    failed: bool,
}

const FILEPAT_CACHE_SLOTS: usize = 4;

thread_local! {
    static FILEPAT_CACHE: core::cell::RefCell<Vec<FilePatList>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
mod tests {
    use super::{tail_cstr, translate_pattern_bytes};

    #[test]
    fn tail_cstr_extracts_tail_and_handles_none() {
        assert_eq!(tail_cstr(None), c"");
        assert_eq!(tail_cstr(Some(c"foo.rs")), c"foo.rs");
        assert_eq!(tail_cstr(Some(c"/a/b/foo.rs")), c"foo.rs");
    }

    #[test]
    fn rs_217_matches_list_caches_compiled_patterns() {
        let src = include_str!("fileio_patterns.rs")
            .split("mod tests {")
            .next()
            .unwrap();
        assert!(
            src.contains("FILEPAT_CACHE"),
            "RS-217: matches_list must reuse compiled patterns until the option text changes"
        );
    }

    #[test]
    fn translate_pattern_bytes_handles_globs_braces_and_errors() {
        let (pat, dirs) = translate_pattern_bytes(b"*.rs", 4, false, false, |_| false).unwrap();
        assert_eq!(pat, b"\\.rs$");
        assert!(!dirs);
        let (pat, _) = translate_pattern_bytes(b"a*", 2, false, false, |_| false).unwrap();
        assert_eq!(pat, b"^a");
        let (pat, _) = translate_pattern_bytes(b"*", 1, false, false, |_| false).unwrap();
        assert_eq!(pat, b".*");

        let (pat, dirs) =
            translate_pattern_bytes(b"src/{a,b}.txt", 13, false, false, |_| false).unwrap();
        assert_eq!(pat, b"^src/\\(a\\|b\\)\\.txt$");
        assert!(dirs);

        assert_eq!(
            translate_pattern_bytes(b"{a,b", 4, false, false, |_| false).unwrap_err(),
            c"E220: Missing }."
        );
        assert_eq!(
            translate_pattern_bytes(b"a}", 2, false, false, |_| false).unwrap_err(),
            c"E219: Missing {."
        );
    }
}
