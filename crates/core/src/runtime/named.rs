//! Inspect the runtimepath cache and resolve named files for the API and Lua workers.
use super::cache::{
    SearchPath, reovim_runtime_cache, reovim_runtime_search_path_get_cached,
    reovim_runtime_search_path_unref, uv_mutex_lock, uv_mutex_unlock,
};
use super::search::path_limit;
use crate::{
    allocation::Arena,
    api::{
        helpers::{arena_array, arena_dict, arena_string, borrowed, reovim_api_helpers_host},
        vim::{append, boolean, dictionary, integer, put, string},
    },
    decoration::ApiArray as Array,
    filesystem::{reovim_os_file_is_readable, reovim_os_isdir},
};
use core::ptr;

unsafe extern "C" {
    fn snprintf(buf: *mut u8, size: usize, fmt: *const u8, ...) -> i32;
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_runtime_inspect(arena: *mut Arena) -> Array {
    unsafe {
        let path = *reovim_runtime_cache.main;
        let api = &reovim_api_helpers_host;
        let mut result = arena_array(api, arena, path.size);
        for i in 0..path.size {
            let item = *path.items.add(i);
            let mut info = arena_dict(api, arena, 5);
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_runtime_get_named_common(
    lua: bool,
    patterns: Array,
    all: bool,
    path: SearchPath,
    buf: *mut u8,
    limit: usize,
    arena: *mut Arena,
) -> Array {
    unsafe {
        let api = &reovim_api_helpers_host;
        let mut found = arena_array(api, arena, path.size * patterns.size);
        for i in 0..path.size {
            let item = &mut *path.items.add(i);
            if lua && item.has_lua == -1 {
                let length = snprintf(buf.cast(), limit, c"%s/lua/".as_ptr().cast(), item.path);
                item.has_lua = i32::from((length as usize) < limit && reovim_os_isdir(buf));
            }
            if lua && item.has_lua == 0 {
                continue;
            }
            for j in 0..patterns.size {
                let pattern = *patterns.items.add(j);
                if pattern.kind != 4 {
                    continue;
                }
                let length = snprintf(
                    buf.cast(),
                    limit,
                    c"%s/%s".as_ptr().cast(),
                    item.path,
                    pattern.data.string.data,
                );
                if (length as usize) < limit && reovim_os_file_is_readable(buf) {
                    append(&mut found, string(arena_string(api, arena, borrowed(buf))));
                    if !all {
                        return found;
                    }
                }
            }
        }
        found
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_runtime_get_named(
    lua: bool,
    patterns: Array,
    all: bool,
    arena: *mut Arena,
) -> Array {
    unsafe {
        let mut reference = 0;
        let path = reovim_runtime_search_path_get_cached(&mut reference);
        let mut scratch = vec![0; path_limit()];
        let result = reovim_runtime_get_named_common(
            lua,
            patterns,
            all,
            path,
            scratch.as_mut_ptr(),
            scratch.len(),
            arena,
        );
        reovim_runtime_search_path_unref(path, &reference);
        result
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_runtime_get_named_thread(
    lua: bool,
    patterns: Array,
    all: bool,
) -> Array {
    unsafe {
        let cache = &reovim_runtime_cache;
        let mut scratch = vec![0; path_limit()];
        uv_mutex_lock(cache.mutex);
        let result = reovim_runtime_get_named_common(
            lua,
            patterns,
            all,
            *cache.thread,
            scratch.as_mut_ptr(),
            scratch.len(),
            ptr::null_mut(),
        );
        uv_mutex_unlock(cache.mutex);
        result
    }
}
