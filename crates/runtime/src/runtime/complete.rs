//! Completion of runtime, colorscheme, compiler, filetype and optional package names.
use super::source::{NO_RTP, OPT, START};
use crate::{
    allocation::{xfree, xstrdup},
    completion::reovim_globpath,
    garray::{GArray, ga_grow, ga_remove_duplicate_strings},
};
use core::{ffi::CStr, ptr};
use std::ffi::CString;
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

fn scan_rt_dir_into(dir: &Path, ignore_case: bool, stems: &mut Vec<CString>) {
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
        if let Ok(c) = CString::new(&bytes[..bytes.len() - 4]) {
            stems.push(c);
        }
    }
}

fn scan_pack_subdir(
    base: &Path,
    subdir: &str,
    rt_dir: &str,
    ignore_case: bool,
    stems: &mut Vec<CString>,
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
fn fast_empty_rt_dir_matches(flags: i32, names: &[&CStr]) -> Option<GArray> {
    // SAFETY: Main-thread read of global `p_wig` (`'wildignore'`).
    let wig = unsafe {
        *crate::startup::globals_retired::p_wig
            .get()
            .cast_const()
            .cast::<*const u8>()
    };
    // SAFETY: `wig` is either null or a NUL-terminated C string.
    if !wig.is_null() && unsafe { *wig } != 0 {
        return None;
    }
    // SAFETY: Main-thread read of global `p_fic` (`'fileignorecase'`).
    // Note: upstream `globpath()` honors `'fileignorecase'`, not `'wildignorecase'`.
    let ignore_case = unsafe {
        *crate::startup::globals_retired::p_fic
            .get()
            .cast_const()
            .cast::<i32>()
    } != 0;
    let mut dir_names = Vec::with_capacity(names.len());
    for &name in names {
        let dir = name.to_str().ok()?;
        if dir.is_empty() {
            return None;
        }
        dir_names.push(dir);
    }
    let rtp_entries = if flags & NO_RTP == 0 {
        // SAFETY: Main-thread read of global `p_rtp`.
        let rtp_bytes = unsafe {
            let raw = *crate::startup::globals_retired::p_rtp
                .get()
                .cast_const()
                .cast::<*const u8>();
            if raw.is_null() {
                &[][..]
            } else {
                CStr::from_ptr(raw.cast()).to_bytes()
            }
        };
        split_option_paths(rtp_bytes)?
    } else {
        Vec::new()
    };
    let pp_entries = if flags & (START | OPT) != 0 {
        // SAFETY: Main-thread read of global `p_pp`.
        let pp_bytes = unsafe {
            let raw = *crate::startup::globals_retired::p_pp
                .get()
                .cast_const()
                .cast::<*const u8>();
            if raw.is_null() {
                &[][..]
            } else {
                CStr::from_ptr(raw.cast()).to_bytes()
            }
        };
        split_option_paths(pp_bytes)?
    } else {
        Vec::new()
    };

    let mut stems = Vec::with_capacity(96);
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

    let mut output = new_matches();
    push_cstr_matches(&mut output, stems.iter().map(CString::as_c_str), true);
    Some(output)
}
fn push_cstr_matches<'a>(
    output: &mut GArray,
    items: impl ExactSizeIterator<Item = &'a CStr>,
    dedup: bool,
) {
    let count = items.len();
    if count == 0 {
        return;
    }
    // SAFETY: `output` is a valid `GArray` of `*mut u8` and each item is NUL-terminated.
    unsafe {
        ga_grow(output, count as i32);
        let base = output.len as usize;
        for (i, item) in items.enumerate() {
            *output.data.cast::<*mut u8>().add(base + i) = xstrdup(item.as_ptr().cast());
        }
        output.len += count as i32;
        if dedup {
            ga_remove_duplicate_strings(output);
        }
    }
}
fn new_matches() -> GArray {
    GArray {
        len: 0,
        maxlen: 0,
        itemsize: size_of::<*mut u8>() as i32,
        growsize: 10,
        data: ptr::null_mut(),
    }
}
fn collect(
    output: &mut GArray,
    path: Option<&CStr>,
    prefix: &[u8],
    base: &[u8],
    suffix: &[u8],
    dirs: bool,
    flags: i32,
) {
    let mut pat = [prefix, base, suffix, b"\0"].concat();
    let path_ptr = path.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    // SAFETY: `output` is a valid `GArray`, `path_ptr` is null or a valid C string, and `pat` is NUL-terminated.
    unsafe {
        reovim_globpath(path_ptr, pat.as_mut_ptr(), output, flags, dirs);
    }
}
fn finish(output: GArray, count: &mut i32, files: &mut *mut *mut u8) -> i32 {
    *count = output.len;
    *files = output.data.cast();
    i32::from(output.len > 0)
}
fn runtime_matches(pattern: &[u8], flags: i32, keep_ext: bool, names: &[&CStr]) -> GArray {
    if pattern.is_empty()
        && !keep_ext
        && let Some(fast) = fast_empty_rt_dir_matches(flags, names)
    {
        return fast;
    }
    let mut output = new_matches();
    // SAFETY: Main-thread read of `p_rtp`/`p_pp` and mutation of glob-expanded match `GArray`.
    unsafe {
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
                    let rtp = *crate::startup::globals_retired::p_rtp
                        .get()
                        .cast_const()
                        .cast::<*mut u8>();
                    collect(
                        &mut output,
                        (!rtp.is_null()).then(|| CStr::from_ptr(rtp.cast())),
                        b"",
                        &base,
                        suffix,
                        dirs,
                        glob_flags,
                    );
                }
                for (flag, prefix) in [
                    (START, &b"pack/*/start/*/"[..]),
                    (START, b"start/*/"),
                    (OPT, b"pack/*/opt/*/"),
                    (OPT, b"opt/*/"),
                ] {
                    if flags & flag != 0 {
                        let pp = *crate::startup::globals_retired::p_pp
                            .get()
                            .cast_const()
                            .cast::<*mut u8>();
                        collect(
                            &mut output,
                            (!pp.is_null()).then(|| CStr::from_ptr(pp.cast())),
                            prefix,
                            &base,
                            suffix,
                            dirs,
                            glob_flags,
                        );
                    }
                }
            }
        }
        let sep_count = pattern
            .iter()
            .filter(|&&b| crate::paths::native::is_separator(b))
            .count();
        let mut write = 0usize;
        for i in 0..output.len as usize {
            let p = *output.data.cast::<*mut u8>().add(i);
            let raw = CStr::from_ptr(p.cast()).to_bytes();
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
            if start <= len {
                let buf = core::slice::from_raw_parts_mut(p, len + 1);
                buf.copy_within(start..len, 0);
                buf[len - start] = 0;
            }
            *output.data.cast::<*mut u8>().add(write) = p;
            write += 1;
        }
        output.len = write as i32;
        if output.len != 0 {
            ga_remove_duplicate_strings(&mut output);
        }
    }
    output
}
pub(crate) fn reovim_expand_rt_dir(
    pat: *const u8,
    flags: i32,
    count: *mut i32,
    files: *mut *mut *mut u8,
    names: *const *const u8,
) -> i32 {
    // SAFETY: `pat` is a NUL-terminated C string, `names` is a NULL-terminated array of C strings,
    // and `count`/`files` are valid output pointers on the main thread.
    unsafe {
        let mut dir_names = Vec::new();
        let mut cur = names;
        while !(*cur).is_null() {
            dir_names.push(CStr::from_ptr((*cur).cast()));
            cur = cur.add(1);
        }
        let output = runtime_matches(
            CStr::from_ptr(pat.cast()).to_bytes(),
            flags,
            false,
            &dir_names,
        );
        finish(output, &mut *count, &mut *files)
    }
}
pub(super) fn reovim_expand_runtime_cmd(
    pat: &CStr,
    flags: i32,
    count: &mut i32,
    files: &mut *mut *mut u8,
) -> i32 {
    let prefix = pat.to_bytes();
    let mut output = runtime_matches(prefix, flags, true, &[c""]);
    if flags == 0 {
        let cmds: Vec<&CStr> = [c"START", c"OPT", c"PACK", c"ALL"]
            .into_iter()
            .filter(|value| value.to_bytes().starts_with(prefix))
            .collect();
        push_cstr_matches(&mut output, cmds.into_iter(), false);
    }
    finish(output, count, files)
}
pub(crate) fn reovim_expand_packadd_dir(
    pat: *const u8,
    count: *mut i32,
    files: *mut *mut *mut u8,
) -> i32 {
    // SAFETY: `pat` is a NUL-terminated C string and `count`/`files` are valid output pointers.
    unsafe {
        let mut output = new_matches();
        let prefix = CStr::from_ptr(pat.cast()).to_bytes();
        for folder in [b"pack/*/opt/".as_slice(), b"opt/"] {
            let pp = *crate::startup::globals_retired::p_pp
                .get()
                .cast_const()
                .cast::<*mut u8>();
            collect(
                &mut output,
                (!pp.is_null()).then(|| CStr::from_ptr(pp.cast())),
                folder,
                prefix,
                b"*",
                true,
                0,
            );
        }
        for i in 0..output.len as usize {
            let name = *output.data.cast::<*mut u8>().add(i);
            let tail = crate::paths::native::tail(name);
            let n = CStr::from_ptr(tail.cast()).to_bytes_with_nul().len();
            ptr::copy(tail, name, n);
        }
        if output.len != 0 {
            ga_remove_duplicate_strings(&mut output);
        }
        finish(output, &mut *count, &mut *files)
    }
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
}
