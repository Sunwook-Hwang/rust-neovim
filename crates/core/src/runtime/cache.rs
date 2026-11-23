//! Manage the main-thread runtime search cache and its locked worker-thread copy.
use super::reovim_allocation_host;
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrdup},
    decoration::NativeVec,
    lua::converter::executor,
    message,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Item {
    pub(super) path: *mut u8,
    pub(super) after: bool,
    pub(super) pack_inserted: bool,
    pub(super) has_lua: i32,
    pub(super) position: usize,
}
pub(super) type SearchPath = NativeVec<Item>;

#[repr(C)]
pub(super) struct Cache {
    pub(super) main: *mut SearchPath,
    pub(super) thread: *mut SearchPath,
    pub(super) valid: *mut bool,
    pub(super) thread_valid: *mut bool,
    pub(super) reference: *mut *mut i32,
    pub(super) mutex: *mut c_void,
}
unsafe extern "C" {
    pub(super) static reovim_runtime_cache: Cache;
    static reovim_lua_runtime_host: executor::RuntimeHost;
    static reovim_message_core_host: message::Host;
    fn uv_mutex_init(mutex: *mut c_void) -> i32;
    pub(super) fn uv_mutex_lock(mutex: *mut c_void);
    pub(super) fn uv_mutex_unlock(mutex: *mut c_void);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_runtime_init() {
    unsafe {
        uv_mutex_init(reovim_runtime_cache.mutex);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_copy_runtime_search_path(src: SearchPath) -> SearchPath {
    unsafe {
        let capacity = if src.size == 0 {
            0
        } else {
            src.size.next_power_of_two().max(8)
        };
        let items = if capacity == 0 {
            ptr::null_mut()
        } else {
            reovim_xmalloc(
                capacity * size_of::<Item>(),
                &raw const reovim_allocation_host,
            )
            .cast::<Item>()
        };
        for i in 0..src.size {
            let item = *src.items.add(i);
            items.add(i).write(Item {
                path: reovim_xstrdup(item.path, &raw const reovim_allocation_host),
                ..item
            });
        }
        SearchPath {
            size: src.size,
            capacity,
            items,
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_runtime_search_path_free(path: SearchPath) {
    unsafe {
        for i in 0..path.size {
            reovim_xfree(
                (*path.items.add(i)).path.cast(),
                &raw const reovim_allocation_host,
            );
        }
        reovim_xfree(path.items.cast(), &raw const reovim_allocation_host);
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_update_runtime_search_path_thread(force: bool) {
    unsafe {
        let c = &reovim_runtime_cache;
        if !force && (!*c.valid || *c.thread_valid) {
            return;
        }
        uv_mutex_lock(c.mutex);
        reovim_runtime_search_path_free(*c.thread);
        *c.thread = reovim_copy_runtime_search_path(*c.main);
        uv_mutex_unlock(c.mutex);
        *c.thread_valid = true;
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_runtime_search_path_validate() {
    unsafe {
        let c = &reovim_runtime_cache;
        if !executor::reovim_lua_deferred_safe(&raw const reovim_lua_runtime_host) || *c.valid {
            return;
        }
        if (*c.reference).is_null() {
            message::reovim_msg_ext_ui_flush(&raw const reovim_message_core_host);
            reovim_runtime_search_path_free(*c.main);
        }
        *c.main = super::build::reovim_runtime_search_path_build();
        *c.valid = true;
        *c.reference = ptr::null_mut();
        reovim_update_runtime_search_path_thread(true);
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_runtime_search_path_get_cached(
    reference: *mut i32,
) -> SearchPath {
    unsafe {
        let c = &reovim_runtime_cache;
        reovim_runtime_search_path_validate();
        *reference = 0;
        if (*c.reference).is_null() {
            *reference = 1;
            *c.reference = reference;
        }
        *c.main
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_runtime_search_path_unref(
    path: SearchPath,
    reference: *const i32,
) {
    unsafe {
        let c = &reovim_runtime_cache;
        if *reference != 0 {
            if (*c.reference).cast_const() == reference {
                *c.reference = ptr::null_mut();
            } else {
                reovim_runtime_search_path_free(path);
            }
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_did_set_runtimepackpath() -> *const u8 {
    unsafe {
        *reovim_runtime_cache.valid = false;
    }
    ptr::null()
}
