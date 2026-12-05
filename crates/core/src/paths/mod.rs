//! Path byte operations (core primitives in `reovim-base`, path ops in `reovim-storage`) + editor path helpers.
use core::ptr;
pub mod file_search;
mod native;
pub use native::NativePathHost;
pub use native::{
    add_pathsep, after_pathsep, full_name_save, is_pathsep, native_paths, path_tail,
    path_tail_with_sep,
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
    use core::ffi::CStr;

    unsafe extern "C" fn ascii_alpha(c: i32) -> i32 {
        i32::from(u8::try_from(c).is_ok_and(|b| b.is_ascii_alphabetic()))
    }

    #[test]
    fn test_direct_path_helpers_match_platform_flags() {
        assert!(!separator(b'\\' as i32, UNIX, false));
        assert!(separator(b'\\' as i32, WINDOWS | BACKSLASH, false));
        assert!(!separator(b':' as i32, WINDOWS | BACKSLASH, true));
        assert!(separator(b':' as i32, WINDOWS | BACKSLASH, false));

        let unix_host = NativePathHost::for_test(UNIX, ascii_alpha);
        let win_host = NativePathHost::for_test(WINDOWS | BACKSLASH, ascii_alpha);

        assert!(!unix_host.is_pathsep(i32::from(b'\\')));
        assert!(unix_host.is_pathsep(i32::from(b'/')));
        assert!(win_host.is_pathsep(i32::from(b'\\')));
        assert!(!win_host.is_pathsep_nocolon(i32::from(b':')));
        assert!(win_host.is_pathsep(i32::from(b':')));

        // SAFETY: all test byte slices are NUL-terminated static/stack buffers.
        unsafe {
            let unix_path = b"a/b/c\0";
            assert_eq!(
                CStr::from_ptr(tail(unix_path.as_ptr(), UNIX, ascii_alpha).cast()),
                c"c"
            );
            assert_eq!(
                CStr::from_ptr(unix_host.tail(unix_path.as_ptr()).cast()),
                c"c"
            );

            let win_path = b"C:\\dir\\file\0";
            assert_eq!(
                CStr::from_ptr(tail(win_path.as_ptr(), WINDOWS | BACKSLASH, ascii_alpha).cast()),
                c"file"
            );
            assert_eq!(
                CStr::from_ptr(win_host.tail(win_path.as_ptr()).cast()),
                c"file"
            );

            let root_slashes = b"//\0";
            assert_eq!(
                CStr::from_ptr(tail(root_slashes.as_ptr(), UNIX, ascii_alpha).cast()),
                c""
            );
            assert_eq!(
                CStr::from_ptr(unix_host.tail(root_slashes.as_ptr()).cast()),
                c""
            );

            let mut unix_sep_buf = *b"a/b/c\0";
            assert_eq!(
                CStr::from_ptr(unix_host.tail_with_sep(unix_sep_buf.as_mut_ptr()).cast()),
                c"/c"
            );
            let mut win_sep_buf = *b"C:\\dir\\file\0";
            assert_eq!(
                CStr::from_ptr(win_host.tail_with_sep(win_sep_buf.as_mut_ptr()).cast()),
                c"\\file"
            );
        }
    }

    #[test]
    fn path_abi_parity_all_platforms() {
        unsafe extern "C" fn cmp_prefix(a: *const u8, b: *const u8, n: usize) -> i32 {
            let sa = unsafe { core::slice::from_raw_parts(a, n) };
            let sb = unsafe { core::slice::from_raw_parts(b, n) };
            match sa.cmp(sb) {
                core::cmp::Ordering::Less => -1,
                core::cmp::Ordering::Equal => 0,
                core::cmp::Ordering::Greater => 1,
            }
        }

        // SAFETY: test inputs are valid NUL-terminated stack/literal buffers or documented NULL cases.
        unsafe {
            assert_eq!(
                CStr::from_ptr(reovim_path_tail(ptr::null(), UNIX, ascii_alpha).cast()),
                c""
            );
            assert!(
                reovim_path_shorten(
                    ptr::null_mut(),
                    c"/".as_ptr().cast::<u8>().cast_mut(),
                    UNIX,
                    ascii_alpha,
                    cmp_prefix
                )
                .is_null()
            );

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

                // Drive letter, URL, absolute, wildcards, append, shorten, after_pathsep.
                assert!(reovim_path_drive(c"C:\\abc".as_ptr().cast(), 6));
                assert!(!reovim_path_drive(c"/abc".as_ptr().cast(), 4));
                assert!(reovim_path_url(c"://abc/path".as_ptr().cast()) != 0);
                assert!(reovim_path_with_url(c"http://abc/path".as_ptr().cast()) != 0);
                assert_eq!(reovim_path_url(c"/plain/path".as_ptr().cast()), 0);
                assert!(reovim_path_absolute(c"/abs/path".as_ptr().cast(), flags));
                assert!(reovim_path_abs_name(c"/abs/path".as_ptr().cast(), flags));
                assert_eq!(
                    reovim_path_head(c"C:\\abc".as_ptr().cast(), flags, ascii_alpha),
                    is_win
                );
                assert!(reovim_path_wild(c"a*b".as_ptr().cast(), flags, 0));
                assert!(reovim_path_wild(c"a$HOME".as_ptr().cast(), flags, 2));
                assert!(reovim_path_special_wild(
                    c"{x}".as_ptr().cast(),
                    c"{`'".as_ptr().cast(),
                    true
                ));
                assert!(reovim_path_special_wild(
                    c"a`b".as_ptr().cast(),
                    c"{`'".as_ptr().cast(),
                    false
                ));

                // append_path + path_shorten_fname roundtrip.
                let mut buf = [0u8; 64];
                let base = b"/dir\0";
                buf[..base.len()].copy_from_slice(base);
                let ok = reovim_path_append(
                    buf.as_mut_ptr(),
                    c"leaf".as_ptr().cast(),
                    buf.len(),
                    flags,
                    c"/".as_ptr().cast(),
                );
                assert_eq!(ok, 1);
                assert_eq!(CStr::from_ptr(buf.as_ptr().cast()), c"/dir/leaf");
                let shortened = reovim_path_shorten(
                    buf.as_mut_ptr(),
                    c"/dir".as_ptr().cast::<u8>().cast_mut(),
                    flags,
                    ascii_alpha,
                    cmp_prefix,
                );
                assert_eq!(CStr::from_ptr(shortened.cast()), c"leaf");

                // after_pathsep & path_next_component on representative paths.
                let sample = b"a/b/c\0";
                assert_eq!(
                    reovim_path_after_separator(sample.as_ptr(), sample.as_ptr().add(2), flags),
                    1
                );
                assert_eq!(
                    CStr::from_ptr(reovim_path_next(sample.as_ptr(), flags).cast()),
                    c"b/c"
                );
                assert_eq!(
                    CStr::from_ptr(
                        reovim_path_past_head(c"/dir/file".as_ptr().cast(), flags, ascii_alpha)
                            .cast()
                    ),
                    c"dir/file"
                );
            }
        }
    }
}
