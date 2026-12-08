//! Inspect the runtimepath cache and resolve named files for the API and Lua workers.
use super::cache::{
    SearchPath, main_snapshot, reovim_runtime_search_path_get_cached, thread_snapshot,
};
use super::search::path_limit;
use crate::{
    allocation::Arena,
    decoration::{ApiArray as Array, ApiObject},
    filesystem::{reovim_os_file_is_readable, reovim_os_isdir},
    script::api_object::{append, boolean, borrowed, dictionary, integer, put, string},
    upcalls_l6_api::reovim_upcall_l6a_arena_string as arena_string,
};
use core::{ffi::CStr, ptr, slice};
use reovim_ui::api::helpers::{arena_array, arena_dict};

fn format_cpath_with_suffix(buf: &mut [u8], base: &[u8], suffix: &[u8]) -> bool {
    let Some(total) = base.len().checked_add(suffix.len()) else {
        return false;
    };
    if total >= buf.len() {
        return false;
    }
    buf[..base.len()].copy_from_slice(base);
    buf[base.len()..total].copy_from_slice(suffix);
    buf[total] = 0;
    true
}

fn format_cpath_join(buf: &mut [u8], base: &[u8], rel: &[u8]) -> bool {
    let Some(total) = base
        .len()
        .checked_add(1)
        .and_then(|n| n.checked_add(rel.len()))
    else {
        return false;
    };
    if total >= buf.len() {
        return false;
    }
    buf[..base.len()].copy_from_slice(base);
    buf[base.len()] = b'/';
    buf[base.len() + 1..total].copy_from_slice(rel);
    buf[total] = 0;
    true
}

pub unsafe fn reovim_runtime_inspect(arena: *mut Arena) -> Array {
    // SAFETY: Main-thread read of the cached runtime search path into `arena`.
    unsafe {
        let path = main_snapshot();
        let mut result = arena_array(arena, path.len());
        for item in path.iter() {
            let mut info = arena_dict(arena, 5);
            put(&mut info, c"path", string(borrowed(item.as_c_ptr())));
            if item.after {
                put(&mut info, c"after", boolean(true));
            }
            if item.pack_inserted {
                put(&mut info, c"pack_inserted", boolean(true));
            }
            let has_lua = item.has_lua();
            if has_lua != -1 {
                put(&mut info, c"has_lua", boolean(has_lua == 1));
            }
            put(&mut info, c"pos_in_rtp", integer(item.position as i64));
            append(&mut result, dictionary(info));
        }
        result
    }
}

fn reovim_runtime_get_named_common(
    lua: bool,
    patterns: &[ApiObject],
    all: bool,
    path: &SearchPath,
    buf: &mut [u8],
    arena: Option<&mut Arena>,
) -> Array {
    let arena_ptr = arena.map_or(ptr::null_mut(), ptr::from_mut);
    // SAFETY: `patterns` holds valid `ApiObject` values and `arena_ptr` is null or valid.
    unsafe {
        let mut found = arena_array(arena_ptr, path.len() * patterns.len());
        for item in path.iter() {
            let item_path = item.path_bytes();
            if lua && item.has_lua() == -1 {
                item.set_has_lua(
                    format_cpath_with_suffix(buf, item_path, b"/lua/")
                        && reovim_os_isdir(buf.as_ptr()),
                );
            }
            if lua && item.has_lua() == 0 {
                continue;
            }
            for pattern in patterns {
                if pattern.kind != 4 {
                    continue;
                }
                let pat = CStr::from_ptr(pattern.data.string.data.cast()).to_bytes();
                if format_cpath_join(buf, item_path, pat)
                    && reovim_os_file_is_readable(buf.as_ptr())
                {
                    append(
                        &mut found,
                        string(arena_string(arena_ptr, borrowed(buf.as_ptr()))),
                    );
                    if !all {
                        return found;
                    }
                }
            }
        }
        found
    }
}

pub unsafe fn reovim_runtime_get_named(
    lua: bool,
    patterns: Array,
    all: bool,
    arena: *mut Arena,
) -> Array {
    // SAFETY: Main-thread lookup over the cached runtime search path with valid `patterns` and `arena`.
    unsafe {
        let path = reovim_runtime_search_path_get_cached();
        let mut scratch = vec![0; path_limit()];
        let slice = if patterns.size == 0 || patterns.items.is_null() {
            &[]
        } else {
            slice::from_raw_parts(patterns.items, patterns.size)
        };
        reovim_runtime_get_named_common(lua, slice, all, &path, &mut scratch, arena.as_mut())
    }
}

pub unsafe fn reovim_runtime_get_named_thread(lua: bool, patterns: Array, all: bool) -> Array {
    // SAFETY: Thread-safe lookup over an `Arc` snapshot of `cache.thread` with valid `patterns`.
    unsafe {
        let path = thread_snapshot();
        let mut scratch = vec![0; path_limit()];
        let slice = if patterns.size == 0 || patterns.items.is_null() {
            &[]
        } else {
            slice::from_raw_parts(patterns.items, patterns.size)
        };
        reovim_runtime_get_named_common(lua, slice, all, &path, &mut scratch, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_cpath_with_suffix_writes_nul_terminated_path() {
        let mut buf = [0xffu8; 32];
        assert!(format_cpath_with_suffix(
            &mut buf,
            b"/usr/share/nvim",
            b"/lua/"
        ));
        assert_eq!(&buf[..21], b"/usr/share/nvim/lua/\0");
    }

    #[test]
    fn format_cpath_with_suffix_rejects_exact_fit_without_nul_space() {
        let mut buf = [0u8; 8];
        // "abc" (3) + "/lua/" (5) = 8 bytes -> no room for NUL.
        assert!(!format_cpath_with_suffix(&mut buf, b"abc", b"/lua/"));
        let mut buf9 = [0xffu8; 9];
        assert!(format_cpath_with_suffix(&mut buf9, b"abc", b"/lua/"));
        assert_eq!(&buf9, b"abc/lua/\0");
    }

    #[test]
    fn format_cpath_join_joins_with_slash_and_checks_bounds() {
        let mut buf = [0xffu8; 32];
        assert!(format_cpath_join(&mut buf, b"/rtp", b"plugin/foo.lua"));
        assert_eq!(&buf[..20], b"/rtp/plugin/foo.lua\0");

        let mut small = [0u8; 6];
        assert!(!format_cpath_join(&mut small, b"ab", b"cde"));
        let mut exact = [0xffu8; 7];
        assert!(format_cpath_join(&mut exact, b"ab", b"cde"));
        assert_eq!(&exact, b"ab/cde\0");
    }

    #[test]
    fn format_cpath_helpers_handle_empty_segments_and_zero_buf() {
        let mut empty = [];
        assert!(!format_cpath_with_suffix(&mut empty, b"", b""));
        assert!(!format_cpath_join(&mut empty, b"", b""));

        let mut buf = [0xffu8; 4];
        assert!(format_cpath_join(&mut buf, b"", b"a"));
        assert_eq!(&buf[..3], b"/a\0");
    }
}
