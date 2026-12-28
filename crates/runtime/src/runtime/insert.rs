//! Insert an optional package in runtimepath and splice its entries into a live search cache.
use super::{
    pack::reovim_pack_has_entries,
    search::{path_limit, runtime_option},
};
use crate::{
    filesystem::os_isdir,
    options::{GivenValue, set_value_or_report},
};
use core::ffi::CStr;
use reovim_base::text::{copy_option_part_bytes, skip_to_option_part_offset};
use std::ffi::CString;
fn pack_root_prefix_len(path: &[u8]) -> usize {
    let head =
        reovim_base::paths::past_head_offset(path, reovim_base::paths::HOST_PATH_FLAGS, |b| {
            b.is_ascii_alphabetic()
        });
    let mut separators = [head; 4];
    for (idx, &byte) in path.iter().enumerate().skip(head) {
        if crate::paths::native::is_separator_no_colon(byte) {
            separators.rotate_left(1);
            separators[3] = idx;
        }
    }
    (separators[0] + 1).min(path.len())
}

/// The full name of the directory that holds the package `fname`.
fn roots(fname: &CStr) -> CString {
    let keep = pack_root_prefix_len(fname.to_bytes());
    let prefix = CString::new(&fname.to_bytes()[..keep]).expect("a part of a name has no NUL");
    crate::paths::native::fix_name_text(&prefix)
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
    let mut scratch = vec![0; path_limit()];
    super::retired::with_rtp(|rtp_cstr| {
        let rtp = rtp_cstr.to_bytes();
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
                crate::paths::native::add_pathsep(&mut scratch);
                let entry = CStr::from_bytes_until_nul(&scratch).unwrap_or_default();
                let full = crate::paths::native::fix_name_text(entry);
                if crate::paths::native::fnamencmp(&full, root, root.count_bytes()) == 0 {
                    insertion = Some(offset);
                }
            }
        }
        Some((insertion.unwrap_or(offset), None))
    })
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
    let Some((keep, after_insert)) = positions(&roots(fname)) else {
        return 0;
    };
    let afterdir = crate::paths::native::join(fname, c"after");
    let has_after = if is_pack {
        reovim_pack_has_entries(&afterdir)
    } else {
        os_isdir(&afterdir)
    };
    let old_rtp = super::retired::rtp_cstring();
    let file = fname.to_bytes();
    let ad = afterdir.to_bytes();
    let addlen = file.len() + 1;
    let afterlen = if has_after { ad.len() + 1 } else { 0 };
    let (new_rtp, first, after_pos) = build_rtp_with_pack_dir(
        old_rtp.as_bytes(),
        file,
        has_after.then_some(ad),
        keep,
        after_insert,
    );
    let new_rtp = CStr::from_bytes_with_nul(&new_rtp).expect("one NUL ends the new value");
    let valid = super::cache::is_valid();
    set_value_or_report(runtime_option(), GivenValue::Text(new_rtp), 0);
    if valid && !is_pack {
        super::cache::splice_pack_dir(file, ad, first, after_pos, addlen, afterlen);
    }
    1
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

    #[test]
    fn pack_root_prefix_len_keeps_up_to_fourth_separator_from_end() {
        let path = b"/home/user/.local/share/nvim/site/pack/dist/start/foo";
        assert_eq!(
            &path[..pack_root_prefix_len(path)],
            b"/home/user/.local/share/nvim/site/"
        );
        assert_eq!(&b"a/b"[..pack_root_prefix_len(b"a/b")], b"a");
        assert_eq!(pack_root_prefix_len(b""), 0);
    }
}
