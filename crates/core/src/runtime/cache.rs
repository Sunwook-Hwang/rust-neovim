//! Manage the main-thread runtime search cache and its locked worker-thread copy.
use crate::{
    allocation::{xfree, xmalloc, xstrdup},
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
use crate::decoration_provider::reovim_message_core_host;
use crate::runtime_rs::uv::os;
pub(super) unsafe extern "C" fn reovim_runtime_init() {
    unsafe {
        os::mutex_init(super::retired::cache_host().mutex);
    }
}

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
            xmalloc(capacity * size_of::<Item>()).cast::<Item>()
        };
        for i in 0..src.size {
            let item = *src.items.add(i);
            items.add(i).write(Item {
                path: xstrdup(item.path),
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

unsafe extern "C" fn reovim_runtime_search_path_free(path: SearchPath) {
    unsafe {
        for i in 0..path.size {
            xfree((*path.items.add(i)).path.cast());
        }
        xfree(path.items.cast());
    }
}

pub(super) unsafe extern "C" fn reovim_update_runtime_search_path_thread(force: bool) {
    unsafe {
        let c = super::retired::cache_host();
        if !force && (!*c.valid || *c.thread_valid) {
            return;
        }
        os::mutex_lock(c.mutex);
        reovim_runtime_search_path_free(*c.thread);
        *c.thread = reovim_copy_runtime_search_path(*c.main);
        os::mutex_unlock(c.mutex);
        *c.thread_valid = true;
    }
}

static RTP_GENERATION: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

/// Monotonic generation bumped whenever `&runtimepath` is revalidated/rebuilt.
#[cfg_attr(any(test, not(feature = "steel")), allow(dead_code))]
pub(crate) fn rtp_generation() -> u64 {
    RTP_GENERATION.load(core::sync::atomic::Ordering::Acquire)
}

pub(crate) unsafe extern "C" fn reovim_runtime_search_path_validate() {
    unsafe {
        let c = super::retired::cache_host();
        if !executor::reovim_lua_deferred_safe(crate::host_tables::lua_runtime()) || *c.valid {
            return;
        }
        if (*c.reference).is_null() {
            message::reovim_msg_ext_ui_flush(&raw const reovim_message_core_host);
            reovim_runtime_search_path_free(*c.main);
        }
        *c.main = super::build::reovim_runtime_search_path_build();
        *c.valid = true;
        *c.reference = ptr::null_mut();
        RTP_GENERATION.fetch_add(1, core::sync::atomic::Ordering::Release);
        reovim_update_runtime_search_path_thread(true);
    }
}

pub(super) unsafe extern "C" fn reovim_runtime_search_path_get_cached(
    reference: *mut i32,
) -> SearchPath {
    unsafe {
        let c = super::retired::cache_host();
        reovim_runtime_search_path_validate();
        *reference = 0;
        if (*c.reference).is_null() {
            *reference = 1;
            *c.reference = reference;
        }
        *c.main
    }
}

pub(super) unsafe extern "C" fn reovim_runtime_search_path_unref(
    path: SearchPath,
    reference: *const i32,
) {
    unsafe {
        let c = super::retired::cache_host();
        if *reference != 0 {
            if (*c.reference).cast_const() == reference {
                *c.reference = ptr::null_mut();
            } else {
                reovim_runtime_search_path_free(path);
            }
        }
    }
}

pub(super) unsafe extern "C" fn reovim_did_set_runtimepackpath() -> *const u8 {
    unsafe {
        *super::retired::cache_host().valid = false;
    }
    ptr::null()
}

pub(crate) unsafe fn runtime_init() {
    unsafe { reovim_runtime_init() }
}
