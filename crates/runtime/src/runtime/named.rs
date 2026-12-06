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
use core::ptr;

use crate::ffi::libc_ext::snprintf;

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
    buf: *mut u8,
    limit: usize,
    arena: *mut Arena,
) -> Array {
    // SAFETY: `path` and `patterns` hold valid items, `buf` has `limit` bytes, and `arena` is null or valid.
    unsafe {
        let mut found = arena_array(arena, path.size * patterns.size);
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
                    append(&mut found, string(arena_string(arena, borrowed(buf))));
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
            scratch.as_mut_ptr(),
            scratch.len(),
            ptr::null_mut(),
        );
        os::mutex_unlock(cache.mutex);
        result
    }
}
