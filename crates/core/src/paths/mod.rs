//! Path byte operations (core primitives in `reovim-base`, path ops in `reovim-storage`) + editor path helpers.
use core::ptr;
pub mod file_search;
pub mod native;
pub use native::{
    add_pathsep, after_pathsep, full_name_save, is_pathsep, path_tail, path_tail_with_sep,
};
pub mod retired;

pub use reovim_base::paths::*;
pub use reovim_storage::paths::{
    compare, expand, generate, identity, is_dir_searchable, read_searchable_dir, resolve, search,
    tree, unique, wildcard,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_direct_path_helpers_match_platform_flags() {
        assert!(!separator(b'\\' as i32, UNIX, false));
        assert!(separator(b'\\' as i32, WINDOWS | BACKSLASH, false));
        assert!(!separator(b':' as i32, WINDOWS | BACKSLASH, true));
        assert!(separator(b':' as i32, WINDOWS | BACKSLASH, false));

        let is_alpha = |b: u8| b.is_ascii_alphabetic();
        assert_eq!(tail_bytes(b"a/b/c", UNIX, is_alpha), b"c");
        assert_eq!(
            tail_bytes(b"C:\\dir\\file", WINDOWS | BACKSLASH, is_alpha),
            b"file"
        );
        assert_eq!(tail_bytes(b"//", UNIX, is_alpha), b"");
        assert_eq!(tail_sep_bytes(b"a/b/c", UNIX, is_alpha), b"/c");
        assert_eq!(
            tail_sep_bytes(b"C:\\dir\\file", WINDOWS | BACKSLASH, is_alpha),
            b"\\file"
        );
    }

    #[test]
    fn path_abi_parity_all_platforms() {
        let is_alpha = |b: u8| b.is_ascii_alphabetic();

        assert_eq!(tail_bytes(b"", UNIX, is_alpha), b"");
        assert_eq!(shorten_offset(b"a", b"/dir", UNIX, is_alpha), None);

        for flags in [UNIX, 0, BACKSLASH, WINDOWS | BACKSLASH] {
            let is_win = (flags & WINDOWS) != 0;
            let has_bs = (flags & BACKSLASH) != 0;
            let is_unix = (flags & UNIX) != 0;

            // Separator & list-separator contracts across [-100, 512).
            for c in -100..512 {
                let sep = reovim_path_separator(c, flags, false);
                let sep_nc = reovim_path_separator(c, flags, true);
                let list_sep = reovim_path_list_separator(c, flags);
                if c == i32::from(b'/') {
                    assert!(sep && sep_nc);
                } else if c == i32::from(b'\\') {
                    assert_eq!(sep, has_bs);
                    assert_eq!(sep_nc, has_bs);
                } else if c == i32::from(b':') {
                    assert_eq!(sep, !is_unix);
                    assert_eq!(sep_nc, !is_unix && !has_bs);
                    assert_eq!(list_sep, is_unix);
                } else if c == i32::from(b';') {
                    assert_eq!(list_sep, !is_unix);
                } else {
                    assert!(!sep && !sep_nc && !list_sep);
                }
            }

            // Drive letter, URL, absolute, wildcards, append, shorten, past_head.
            assert!(drive_bytes(b"C:\\abc"));
            assert!(!drive_bytes(b"/abc"));
            assert!(url_bytes(b"://abc/path") != 0);
            assert!(with_url_bytes(b"http://abc/path") != 0);
            assert_eq!(url_bytes(b"/plain/path"), 0);
            assert!(is_absolute_bytes(b"/abs/path", flags));
            assert!(is_abs_name_bytes(b"/abs/path", flags));
            assert_eq!(has_head(b"C:\\abc", flags, is_alpha), is_win);
            assert!(wild_bytes(b"a*b", flags, 0));
            assert!(wild_bytes(b"a$HOME", flags, 2));
            assert!(special_wild_bytes(b"{x}", b"{`'", true));
            assert!(special_wild_bytes(b"a`b", b"{`'", false));

            // append_bytes + shorten_offset roundtrip.
            let mut buf = [0u8; 64];
            let base = b"/dir";
            buf[..base.len()].copy_from_slice(base);
            let ok = append_bytes(&mut buf, base.len(), b"leaf", flags, b"/");
            assert_eq!(ok, 1);
            let nul = buf.iter().position(|&b| b == 0).unwrap();
            assert_eq!(&buf[..nul], b"/dir/leaf");
            let off = shorten_offset(&buf[..nul], b"/dir", flags, is_alpha).unwrap();
            assert_eq!(&buf[off..nul], b"leaf");

            // next_offset & past_head_offset on representative paths.
            let sample = b"a/b/c";
            assert_eq!(&sample[next_offset(sample, flags)..], b"b/c");
            assert_eq!(
                &b"/dir/file"[past_head_offset(b"/dir/file", flags, is_alpha)..],
                b"dir/file"
            );
        }
    }

    #[test]
    fn host_path_flags_match_retired_platform_and_native_is_pathsep() {
        assert_eq!(HOST_PATH_FLAGS, retired::PLATFORM);
        assert_eq!(HOST_PATH_FLAGS, crate::value::abi_types::PATH_FLAGS);
        for c in [b'/', b'\\', b':', b';', b'a', b'.', 0] {
            assert_eq!(
                reovim_base::paths::is_pathsep(i32::from(c)),
                native::is_pathsep(i32::from(c)),
                "mismatch for byte {c:?}"
            );
        }
        #[cfg(unix)]
        {
            assert!(!reovim_base::paths::is_pathsep(i32::from(b':')));
            assert_eq!(
                tail_bytes(b"/tmp/a:b", HOST_PATH_FLAGS, |b| b.is_ascii_alphabetic()),
                b"a:b"
            );
        }
    }
}
