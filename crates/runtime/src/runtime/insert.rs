//! Insert an optional package in runtimepath and splice its entries into a live search cache.
use super::{
    pack::reovim_pack_has_entries,
    search::{path_limit, runtime_option},
};
use crate::{
    allocation::xfree,
    filesystem::reovim_os_isdir,
    options::{OptionData, OptionString, OptionValue, reovim_set_option_value_give_err},
};
use core::ffi::CStr;
use reovim_base::text::{copy_option_part_bytes, skip_to_option_part_offset};
fn roots(fname: &CStr) -> *mut u8 {
    let mut buf = fname.to_bytes_with_nul().to_vec();
    // SAFETY: `buf` is an owned, mutable NUL-terminated copy of `fname`.
    unsafe {
        let mut cursor = crate::paths::native::past_head(buf.as_mut_ptr());
        let mut separators = [cursor; 4];
        while *cursor != 0 {
            if crate::paths::native::is_separator_no_colon(*cursor) {
                separators.rotate_left(1);
                separators[3] = cursor;
            }
            cursor = cursor.add(crate::paths::native::character_len(cursor));
        }
        let end = separators[0].add(1);
        *end = 0;
        crate::paths::native::fix_name(buf.as_mut_ptr())
    }
}
// Match the first occurrence of "after" using package-insertion separator rules.
fn after_component(buf: &[u8]) -> bool {
    let Some(index) = buf.windows(5).position(|s| s == b"after") else {
        return false;
    };
    index > 0
        && crate::paths::native::is_separator(buf[index - 1])
        && match buf.get(index + 5) {
            None | Some(b',') => true,
            Some(&b) => crate::paths::native::is_separator(b),
        }
}
fn positions(root: &CStr) -> Option<(usize, Option<usize>)> {
    // SAFETY: Walks global `p_rtp` on the main editor thread using Safe Rust option-part splitting.
    unsafe {
        let mut scratch = vec![0; path_limit()];
        let rtp = CStr::from_ptr(
            (*crate::startup::globals_retired::p_rtp
                .get()
                .cast_const()
                .cast::<*const u8>())
            .cast(),
        )
        .to_bytes();
        let mut offset = 0usize;
        let mut insertion = None;
        while offset < rtp.len() {
            let current = offset;
            let (n, consumed) = copy_option_part_bytes(&rtp[offset..], b",", &mut scratch);
            let skip = skip_to_option_part_offset(&rtp[offset + consumed..]);
            offset += consumed + skip;
            if after_component(&scratch[..n]) {
                return Some((insertion.unwrap_or(current), Some(current)));
            }
            if insertion.is_none() {
                crate::paths::native::add_pathsep(scratch.as_mut_ptr());
                let full = crate::paths::native::fix_name(scratch.as_ptr());
                if full.is_null() {
                    return None;
                }
                if crate::paths::native::fnamencmp(full, root.as_ptr().cast(), root.count_bytes())
                    == 0
                {
                    insertion = Some(offset);
                }
                xfree(full.cast());
            }
        }
        Some((insertion.unwrap_or(offset), None))
    }
}
/// Splices `file` (and optional `afterdir`) into `old` `'runtimepath'` bytes at `keep` / `after_insert`.
/// Returns `(nul_terminated_new_rtp, first_pos, after_pos)`.
fn build_rtp_with_pack_dir(
    old: &[u8],
    file: &[u8],
    afterdir: Option<&[u8]>,
    keep: usize,
    after_insert: Option<usize>,
) -> (Vec<u8>, usize, usize) {
    let addlen = file.len() + 1;
    let afterlen = afterdir.map_or(0, |ad| ad.len() + 1);
    let mut out = Vec::with_capacity(old.len() + addlen + afterlen + 1);
    out.extend_from_slice(&old[..keep]);
    let mut first = keep;
    if keep == old.len() {
        out.push(b',');
        first = out.len();
    }
    out.extend_from_slice(file);
    if keep != old.len() {
        out.push(b',');
    }
    let mut after_pos = 0;
    if let (Some(a), Some(ad)) = (after_insert, afterdir) {
        out.extend_from_slice(&old[keep..a]);
        out.extend_from_slice(ad);
        out.push(b',');
        out.extend_from_slice(&old[a..]);
        after_pos = a;
    } else {
        out.extend_from_slice(&old[keep..]);
        if let Some(ad) = afterdir {
            out.push(b',');
            after_pos = out.len();
            out.extend_from_slice(ad);
        }
    }
    out.push(0);
    (out, first, after_pos)
}

pub(super) fn reovim_add_pack_dir_to_rtp(fname: &CStr, is_pack: bool) -> i32 {
    let root = roots(fname);
    if root.is_null() {
        return 0;
    }
    // SAFETY: `root` and `afterdir` are NUL-terminated allocations and `p_rtp` is read on the main thread.
    unsafe {
        let insertion = positions(CStr::from_ptr(root.cast()));
        xfree(root.cast());
        let Some((keep, after_insert)) = insertion else {
            return 0;
        };
        let afterdir = crate::paths::native::concat_fnames(
            fname.as_ptr().cast_mut().cast(),
            c"after".as_ptr().cast(),
        );
        let ad_cstr = CStr::from_ptr(afterdir.cast());
        let has_after = if is_pack {
            reovim_pack_has_entries(ad_cstr)
        } else {
            reovim_os_isdir(afterdir)
        };
        let old = CStr::from_ptr(
            (*crate::startup::globals_retired::p_rtp
                .get()
                .cast_const()
                .cast::<*mut u8>())
            .cast(),
        )
        .to_bytes();
        let file = fname.to_bytes();
        let ad = ad_cstr.to_bytes();
        let addlen = file.len() + 1;
        let afterlen = if has_after { ad.len() + 1 } else { 0 };
        let (mut new_buf, first, after_pos) =
            build_rtp_with_pack_dir(old, file, has_after.then_some(ad), keep, after_insert);
        let new_len = new_buf.len() - 1;
        let valid = super::cache::is_valid();
        let value = OptionValue {
            kind: 2,
            data: OptionData {
                string: OptionString {
                    data: new_buf.as_mut_ptr(),
                    size: new_len,
                },
            },
        };
        reovim_set_option_value_give_err(runtime_option(), value, 0);
        if valid && !is_pack {
            super::cache::splice_pack_dir(file, ad, first, after_pos, addlen, afterlen);
        }
        xfree(afterdir.cast());
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_rtp_with_pack_dir_inserts_before_after_and_at_end() {
        let (out, first, after_pos) = build_rtp_with_pack_dir(
            b"/a,/b,/a/after",
            b"/p/foo",
            Some(b"/p/foo/after"),
            3,
            Some(6),
        );
        assert_eq!(&out[..out.len() - 1], b"/a,/p/foo,/b,/p/foo/after,/a/after");
        assert_eq!(out.last(), Some(&0));
        assert_eq!(first, 3);
        assert_eq!(after_pos, 6);

        let (out2, first2, after_pos2) =
            build_rtp_with_pack_dir(b"/a,/b", b"/p/bar", Some(b"/p/bar/after"), 5, None);
        assert_eq!(&out2[..out2.len() - 1], b"/a,/b,/p/bar,/p/bar/after");
        assert_eq!(first2, 6);
        assert_eq!(after_pos2, 13);

        let (out3, first3, after_pos3) =
            build_rtp_with_pack_dir(b"/a,/b", b"/p/baz", None, 0, None);
        assert_eq!(&out3[..out3.len() - 1], b"/p/baz,/a,/b");
        assert_eq!(first3, 0);
        assert_eq!(after_pos3, 0);
    }
}
