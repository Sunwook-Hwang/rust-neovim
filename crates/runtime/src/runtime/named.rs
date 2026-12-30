//! Inspect the runtimepath cache and resolve named files for the API and Lua workers.
use super::cache::{
    SearchPath, main_snapshot, reovim_runtime_search_path_get_cached, thread_snapshot,
};
use super::search::path_limit;
use crate::{
    allocation::Arena,
    decoration::ApiArray as Array,
    filesystem::{file_is_readable, os_isdir},
    script::{
        api_build::{Slots, arena_bytes, pair},
        api_object::{boolean, dictionary, integer, string},
        api_value::{ApiValue, array_items, text_bytes},
    },
};
use core::{ffi::CStr, ptr, slice};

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

pub(crate) fn reovim_runtime_inspect(mut arena: Option<&mut Arena>) -> Array {
    let path = main_snapshot();
    let mut result = Slots::objects(arena.as_deref_mut(), path.len());
    for item in path.iter() {
        let mut info = Slots::pairs(arena.as_deref_mut(), 5);
        let name = arena_bytes(arena.as_deref_mut(), item.path_bytes());
        info.push(pair(c"path", string(name)));
        if item.after {
            info.push(pair(c"after", boolean(true)));
        }
        if item.pack_inserted {
            info.push(pair(c"pack_inserted", boolean(true)));
        }
        let has_lua = item.has_lua();
        if has_lua != -1 {
            info.push(pair(c"has_lua", boolean(has_lua == 1)));
        }
        info.push(pair(c"pos_in_rtp", integer(item.position as i64)));
        result.push(dictionary(info.into_dict()));
    }
    result.into_array()
}

fn reovim_runtime_get_named_common(
    lua: bool,
    patterns: &Array,
    all: bool,
    path: &SearchPath,
    mut arena: Option<&mut Arena>,
) -> Array {
    let mut scratch = vec![0; path_limit()];
    let patterns = array_items(patterns);
    let mut found = Slots::objects(arena.as_deref_mut(), path.len() * patterns.len());
    for item in path.iter() {
        let item_path = item.path_bytes();
        if lua && item.has_lua() == -1 {
            item.set_has_lua(
                format_cpath_with_suffix(&mut scratch, item_path, b"/lua/")
                    && CStr::from_bytes_until_nul(&scratch).is_ok_and(os_isdir),
            );
        }
        if lua && item.has_lua() == 0 {
            continue;
        }
        for pattern in patterns {
            let Some(ApiValue::String(pattern)) = ApiValue::decode(pattern) else {
                continue;
            };
            if !format_cpath_join(&mut scratch, item_path, text_bytes(pattern)) {
                continue;
            }
            if let Ok(name) = CStr::from_bytes_until_nul(&scratch)
                && file_is_readable(name)
            {
                found.push(string(arena_bytes(arena.as_deref_mut(), name.to_bytes())));
                if !all {
                    return found.into_array();
                }
            }
        }
    }
    found.into_array()
}

pub(crate) fn reovim_runtime_get_named(
    lua: bool,
    patterns: &Array,
    all: bool,
    arena: Option<&mut Arena>,
) -> Array {
    let path = reovim_runtime_search_path_get_cached();
    reovim_runtime_get_named_common(lua, patterns, all, &path, arena)
}

pub(crate) fn reovim_runtime_get_named_thread(
    lua: bool,
    patterns: &Array,
    all: bool,
    arena: Option<&mut Arena>,
) -> Array {
    let path = thread_snapshot();
    reovim_runtime_get_named_common(lua, patterns, all, &path, arena)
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
