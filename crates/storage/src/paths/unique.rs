//! Remove duplicate search results and shorten each match against the others.
use super::compare::{reovim_path_fnamecmp, reovim_path_fnamencmp};
use super::directory::reovim_path_directory_end;
use super::file_search::CBytes;
use super::identity::reovim_path_simplify;
use super::retired::{MAXPATHL, PATHSEP_BYTE, os_dirname, path_breakcheck};
use super::search::{cutoff_offset, expand_option, is_unique_suffix, previous_separator};
use super::{is_absolute_bytes, separator, shorten_offset};
use core::{ffi::CStr, ptr};
use reovim_base::found_names::FoundNames;

fn build_prefixed_pattern(pattern: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pattern.len() + 2);
    out.push(b'*');
    out.extend_from_slice(pattern);
    out.push(0);
    out
}

pub(super) fn reovim_path_uniquefy(
    found: &mut FoundNames,
    pattern_bytes: &[u8],
    option_bytes: &[u8],
    platform: u32,
    file_opt: Option<&[u8]>,
) {
    found.sort_unique_files();
    // SAFETY: the regex and path calls get text that ends with a NUL, and the program is freed
    // before returning.
    unsafe {
        let prefixed = build_prefixed_pattern(pattern_bytes);
        let Some(regex_pattern) = CStr::from_bytes_until_nul(&prefixed)
            .ok()
            .and_then(|prefixed| crate::fileio_patterns::file_pattern(prefixed, None))
        else {
            return;
        };
        let mut prog = crate::upcalls::reovim_upcall_l3_vim_regcomp(
            regex_pattern.as_ptr().cast_mut().cast(),
            3,
        );
        if prog.is_null() {
            return;
        }
        let mut cwd_buf = vec![0u8; MAXPATHL];
        let cwd = os_dirname(&mut cwd_buf).unwrap_or_else(|why| why);
        let dirs = expand_option(
            cwd.to_bytes(),
            option_bytes,
            file_opt,
            platform,
            PATHSEP_BYTE,
            |b| b.is_ascii_alphabetic(),
            |buf| reovim_path_simplify(buf.as_mut_ptr(), platform, ptr::null()),
        );
        let mut paths: Vec<CBytes> = found
            .names()
            .map(|name| CBytes::from_bytes(name.to_bytes()))
            .collect();
        let mut current: Vec<Option<CBytes>> = vec![None; paths.len()];
        let mut sort = false;
        let recursive_pattern = pattern_bytes.len() >= 3
            && pattern_bytes.starts_with(b"**")
            && separator(i32::from(pattern_bytes[2]), platform, true);
        let arabic = crate::upcalls::arabic_shaping();
        let mut cmp_eq = |a: &CStr, b: &CStr| {
            reovim_path_fnamecmp(a.as_ptr().cast(), b.as_ptr().cast(), platform) == 0
        };

        for (i, current_slot) in current.iter_mut().enumerate() {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            let dir_len = reovim_path_directory_end(paths[i].as_ptr(), platform, arabic)
                .offset_from(paths[i].as_ptr()) as usize;
            if dir_len == cwd.count_bytes()
                && reovim_path_fnamencmp(cwd.as_ptr().cast(), paths[i].as_ptr(), dir_len, platform)
                    == 0
            {
                *current_slot = Some(paths[i].clone());
            }
            let cutoff = cutoff_offset(paths[i].as_bytes(), &dirs, platform, arabic);
            if recursive_pattern && let Some(cut_off) = cutoff {
                let matched = !prog.is_null()
                    && crate::upcalls::reovim_upcall_l2_path_regexec_ic(
                        &mut prog,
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
                    let matched = !prog.is_null()
                        && crate::upcalls::reovim_upcall_l2_path_regexec_ic(
                            &mut prog,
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
                && reovim_path_fnamencmp(
                    cwd.as_ptr().cast(),
                    paths[i].as_ptr(),
                    cwd.to_bytes().len(),
                    super::retired::PLATFORM,
                ) == 0
                && let Some(short_off) =
                    shorten_offset(paths[i].as_bytes(), cwd.to_bytes(), platform, |b| {
                        b.is_ascii_alphabetic()
                    })
                && short_off > 1
            {
                let short_bytes = &paths[i].as_bytes()[short_off..];
                let size = short_bytes.len().min(MAXPATHL - 3);
                let mut rel = Vec::with_capacity(size + 2);
                rel.push(b'.');
                rel.push(PATHSEP_BYTE);
                rel.extend_from_slice(&short_bytes[..size]);
                paths[i] = CBytes::from_bytes(&rel);
            }
            path_breakcheck();
        }

        // A previous shortening can change whether a later basename is unique.
        for (i, slot) in current.iter().enumerate() {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            let Some(saved) = slot.as_ref() else {
                continue;
            };
            let short_off = if reovim_path_fnamencmp(
                cwd.as_ptr().cast(),
                saved.as_ptr(),
                cwd.to_bytes().len(),
                super::retired::PLATFORM,
            ) == 0
            {
                shorten_offset(saved.as_bytes(), cwd.to_bytes(), platform, |b| {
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
            rel.push(PATHSEP_BYTE);
            rel.extend_from_slice(short_bytes);
            paths[i] = CBytes::from_bytes(&rel);
            sort = true;
            path_breakcheck();
        }
        crate::upcalls::reovim_upcall_l3_regex_free_program(prog);
        *found = FoundNames::with_room(paths.len());
        for path in &paths {
            found.push(path.as_bytes());
        }
        if sort {
            found.sort_unique_files();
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
