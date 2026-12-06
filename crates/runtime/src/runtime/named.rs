//! Inspect the runtimepath cache and resolve named files for the API and Lua workers.
use super::cache::{
    SearchPath, reovim_runtime_search_path_get_cached, reovim_runtime_search_path_unref,
};
use super::search::path_limit;
use crate::runtime_rs::uv::os;
use crate::{
    allocation::Arena,
    decoration::ApiArray as Array,
    filesystem::{reovim_os_file_is_readable, reovim_os_isdir},
    script::api_object::{append, boolean, borrowed, dictionary, integer, put, string},
    upcalls_l6_api::{
        reovim_upcall_l6a_arena_array as arena_array, reovim_upcall_l6a_arena_dict as arena_dict,
        reovim_upcall_l6a_arena_string as arena_string,
    },
};
use core::{ffi::CStr, ptr};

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
        let path = *super::retired::cache_host().main;
        let mut result = arena_array(arena, path.size);
        for i in 0..path.size {
            let item = *path.items.add(i);
            let mut info = arena_dict(arena, 5);
            put(&mut info, c"path", string(borrowed(item.path)));
            if item.after {
                put(&mut info, c"after", boolean(true));
            }
            if item.pack_inserted {
                put(&mut info, c"pack_inserted", boolean(true));
            }
            if item.has_lua != -1 {
                put(&mut info, c"has_lua", boolean(item.has_lua == 1));
            }
            put(&mut info, c"pos_in_rtp", integer(item.position as i64));
            append(&mut result, dictionary(info));
        }
        result
    }
}

unsafe fn reovim_runtime_get_named_common(
    lua: bool,
    patterns: Array,
    all: bool,
    path: SearchPath,
    buf: &mut [u8],
    arena: *mut Arena,
) -> Array {
    // SAFETY: `path` and `patterns` hold valid items and `arena` is null or valid.
    unsafe {
        let mut found = arena_array(arena, path.size * patterns.size);
        for i in 0..path.size {
            let item = &mut *path.items.add(i);
            let item_path = CStr::from_ptr(item.path.cast()).to_bytes();
            if lua && item.has_lua == -1 {
                item.has_lua = i32::from(
                    format_cpath_with_suffix(buf, item_path, b"/lua/")
                        && reovim_os_isdir(buf.as_ptr()),
                );
            }
            if lua && item.has_lua == 0 {
                continue;
            }
            for j in 0..patterns.size {
                let pattern = *patterns.items.add(j);
                if pattern.kind != 4 {
                    continue;
                }
                let pat = CStr::from_ptr(pattern.data.string.data.cast()).to_bytes();
                if format_cpath_join(buf, item_path, pat)
                    && reovim_os_file_is_readable(buf.as_ptr())
                {
                    append(
                        &mut found,
                        string(arena_string(arena, borrowed(buf.as_ptr()))),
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
    // SAFETY: Main-thread lookup over the cached runtime search path.
    unsafe {
        let mut reference = 0;
        let path = reovim_runtime_search_path_get_cached(&mut reference);
        let mut scratch = vec![0; path_limit()];
        let result = reovim_runtime_get_named_common(lua, patterns, all, path, &mut scratch, arena);
        reovim_runtime_search_path_unref(path, &reference);
        result
    }
}

pub unsafe fn reovim_runtime_get_named_thread(lua: bool, patterns: Array, all: bool) -> Array {
    // SAFETY: Thread-safe lookup over `cache.thread` protected by `cache.mutex`.
    unsafe {
        let cache = super::retired::cache_host();
        let mut scratch = vec![0; path_limit()];
        os::mutex_lock(cache.mutex);
        let result = reovim_runtime_get_named_common(
            lua,
            patterns,
            all,
            *cache.thread,
            &mut scratch,
            ptr::null_mut(),
        );
        os::mutex_unlock(cache.mutex);
        result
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
