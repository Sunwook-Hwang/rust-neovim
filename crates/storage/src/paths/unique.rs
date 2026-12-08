//! Remove duplicate search results and shorten each match against the others.
use super::compare::{reovim_path_fnamecmp, reovim_path_fnamencmp};
use super::directory::reovim_path_directory_end;
use super::file_search::CBytes;
use super::identity::reovim_path_simplify;
use super::retired::{
    MAXPATHL, PATHSEP_STR, os_dirname, path_breakcheck, utf8proc_grapheme_break_stateful,
};
use super::search::{cutoff_offset, expand_option, is_unique_suffix, previous_separator};
use super::{Compare, is_absolute_bytes, separator, shorten_offset};
use core::{ffi::CStr, ptr};
use reovim_base::allocation::{reovim_xfree, reovim_xmemdupz};
use reovim_base::garray::{GArray, reovim_ga_remove_duplicate_strings};

fn build_prefixed_pattern(pattern: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pattern.len() + 2);
    out.push(b'*');
    out.extend_from_slice(pattern);
    out.push(0);
    out
}

pub unsafe extern "C-unwind" fn reovim_path_uniquefy(
    gap: *mut GArray,
    pattern: *const u8,
    option: *mut u8,
    platform: u32,
    buffer_file: unsafe extern "C" fn() -> *const u8,
    cmp: Compare,
) {
    // SAFETY: Caller passes a valid `GArray` of owned NUL-terminated path strings, NUL-terminated `pattern`/`option`, and valid callbacks.
    unsafe {
        let names = (*gap).data.cast::<*mut u8>();
        reovim_ga_remove_duplicate_strings(gap);
        let pattern_bytes = CStr::from_ptr(pattern.cast()).to_bytes();
        let prefixed = build_prefixed_pattern(pattern_bytes);
        let regex_pattern =
            crate::fileio_patterns::translate(prefixed.as_ptr(), ptr::null(), ptr::null_mut(), 0);
        if regex_pattern.is_null() {
            return;
        }
        let prog = crate::upcalls::reovim_upcall_l3_vim_regcomp(regex_pattern, 3);
        reovim_xfree(regex_pattern.cast());
        if prog.is_null() {
            return;
        }
        let mut cwd_buf = vec![0u8; MAXPATHL];
        os_dirname(cwd_buf.as_mut_ptr(), MAXPATHL);
        let cwd_bytes = CStr::from_bytes_until_nul(&cwd_buf).map_or(&[][..], CStr::to_bytes);
        let option_bytes = CStr::from_ptr(option.cast()).to_bytes();
        let buf_file = buffer_file();
        let file_opt = (!buf_file.is_null()).then(|| CStr::from_ptr(buf_file.cast()).to_bytes());
        let dirs = expand_option(
            cwd_bytes,
            option_bytes,
            file_opt,
            platform,
            *PATHSEP_STR,
            |b| b.is_ascii_alphabetic(),
            |buf| reovim_path_simplify(buf.as_mut_ptr(), platform, ptr::null()),
        );
        let count = (*gap).len as usize;
        let mut paths: Vec<CBytes> = (0..count)
            .map(|i| CBytes::from_bytes(CStr::from_ptr((*names.add(i)).cast()).to_bytes()))
            .collect();
        let mut current: Vec<Option<CBytes>> = vec![None; count];
        let mut sort = false;
        let recursive_pattern = pattern_bytes.len() >= 3
            && pattern_bytes.starts_with(b"**")
            && separator(i32::from(pattern_bytes[2]), platform, true);
        let arabic = crate::upcalls::arabic_shaping();
        let mut cmp_eq = |a: &CStr, b: &CStr| {
            reovim_path_fnamecmp(a.as_ptr().cast(), b.as_ptr().cast(), platform) == 0
        };

        for (i, current_slot) in current.iter_mut().enumerate() {
            if (crate::startup::globals_retired::got_int
                .get()
                .cast_const()
                .cast::<bool>())
            .read_volatile()
            {
                break;
            }
            let dir_len = reovim_path_directory_end(
                paths[i].as_ptr(),
                platform,
                utf8proc_grapheme_break_stateful,
                arabic,
            )
            .offset_from(paths[i].as_ptr()) as usize;
            if reovim_path_fnamencmp(cwd_buf.as_ptr(), paths[i].as_ptr(), dir_len, platform) == 0
                && dir_len < MAXPATHL
                && cwd_buf[dir_len] == 0
            {
                *current_slot = Some(paths[i].clone());
            }
            let cutoff = cutoff_offset(paths[i].as_bytes(), &dirs, platform, arabic);
            if recursive_pattern && let Some(cut_off) = cutoff {
                let matched = crate::upcalls::reovim_upcall_l2_path_regexec_ic(
                    prog,
                    true,
                    paths[i].as_mut_ptr().add(cut_off),
                );
                let cand = CStr::from_bytes_until_nul(&paths[i].as_bytes_with_nul()[cut_off..])
                    .expect("CBytes suffix is NUL-terminated");
                if matched && is_unique_suffix(cand, &paths, i, platform, &mut cmp_eq) {
                    let shortened = paths[i].as_bytes()[cut_off..].to_vec();
                    paths[i] = CBytes::from_bytes(&shortened);
                    sort = true;
                }
            } else if !paths[i].is_empty() {
                let mut sep = paths[i].len() - 1;
                while previous_separator(paths[i].as_bytes(), &mut sep, platform, |pos| {
                    crate::upcalls::reovim_upcall_l3_utf_head_off(
                        paths[i].as_ptr(),
                        paths[i].as_ptr().add(pos),
                    ) as usize
                }) {
                    let name_off = sep + 1;
                    let matched = crate::upcalls::reovim_upcall_l2_path_regexec_ic(
                        prog,
                        true,
                        paths[i].as_mut_ptr().add(name_off),
                    );
                    let cand =
                        CStr::from_bytes_until_nul(&paths[i].as_bytes_with_nul()[name_off..])
                            .expect("CBytes suffix is NUL-terminated");
                    if matched
                        && is_unique_suffix(cand, &paths, i, platform, &mut cmp_eq)
                        && cutoff.is_some_and(|c| name_off >= c)
                    {
                        let shortened = paths[i].as_bytes()[name_off..].to_vec();
                        paths[i] = CBytes::from_bytes(&shortened);
                        sort = true;
                        break;
                    }
                }
            }
            if is_absolute_bytes(paths[i].as_bytes(), platform)
                && cmp(cwd_buf.as_ptr(), paths[i].as_ptr(), cwd_bytes.len()) == 0
                && let Some(short_off) =
                    shorten_offset(paths[i].as_bytes(), cwd_bytes, platform, |b| {
                        b.is_ascii_alphabetic()
                    })
                && short_off > 1
            {
                let short_bytes = &paths[i].as_bytes()[short_off..];
                let size = short_bytes.len().min(MAXPATHL - 3);
                let mut rel = Vec::with_capacity(size + 2);
                rel.push(b'.');
                rel.push(*PATHSEP_STR);
                rel.extend_from_slice(&short_bytes[..size]);
                paths[i] = CBytes::from_bytes(&rel);
            }
            path_breakcheck();
        }

        // A previous shortening can change whether a later basename is unique.
        for (i, slot) in current.iter().enumerate() {
            if (crate::startup::globals_retired::got_int
                .get()
                .cast_const()
                .cast::<bool>())
            .read_volatile()
            {
                break;
            }
            let Some(saved) = slot.as_ref() else {
                continue;
            };
            let short_off = if cmp(cwd_buf.as_ptr(), saved.as_ptr(), cwd_bytes.len()) == 0 {
                shorten_offset(saved.as_bytes(), cwd_bytes, platform, |b| {
                    b.is_ascii_alphabetic()
                })
                .unwrap_or(0)
            } else {
                0
            };
            let short_bytes = &saved.as_bytes()[short_off..];
            let short_cstr = CStr::from_bytes_until_nul(&saved.as_bytes_with_nul()[short_off..])
                .expect("CBytes suffix is NUL-terminated");
            if is_unique_suffix(short_cstr, &paths, i, platform, &mut cmp_eq) {
                paths[i] = CBytes::from_bytes(short_bytes);
                continue;
            }
            let mut rel = Vec::with_capacity(short_bytes.len() + 2);
            rel.push(b'.');
            rel.push(*PATHSEP_STR);
            rel.extend_from_slice(short_bytes);
            paths[i] = CBytes::from_bytes(&rel);
            sort = true;
            path_breakcheck();
        }
        for (i, entry) in paths.iter().enumerate() {
            reovim_xfree((*names.add(i)).cast());
            *names.add(i) = reovim_xmemdupz(entry.as_ptr().cast(), entry.len()).cast();
        }
        crate::upcalls::reovim_upcall_l3_regex_free_program(prog);
        if sort {
            reovim_ga_remove_duplicate_strings(gap);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_prefixed_pattern_prepends_star_and_nul() {
        assert_eq!(build_prefixed_pattern(b"foo.rs"), b"*foo.rs\0");
        assert_eq!(build_prefixed_pattern(b""), b"*\0");
    }
}
