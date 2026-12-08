//! Manage the main-thread runtime search cache and its locked worker-thread copy.
use crate::message;
use core::{
    ptr,
    sync::atomic::{AtomicI8, AtomicU64, Ordering},
};
use std::sync::{Arc, LazyLock, Mutex};

/// Owned runtime search path entry with NUL-terminated path bytes and lock-free lazy `has_lua` flag.
pub(super) struct Item {
    /// NUL-terminated directory path bytes.
    path: Box<[u8]>,
    pub(super) after: bool,
    pub(super) pack_inserted: bool,
    has_lua: AtomicI8,
    pub(super) position: usize,
}

impl Clone for Item {
    fn clone(&self) -> Self {
        Self {
            path: self.path.clone(),
            after: self.after,
            pack_inserted: self.pack_inserted,
            has_lua: AtomicI8::new(self.has_lua.load(Ordering::Relaxed)),
            position: self.position,
        }
    }
}

impl Item {
    pub(super) fn new(path: &[u8], after: bool, pack_inserted: bool, position: usize) -> Self {
        let mut nul = Vec::with_capacity(path.len() + 1);
        nul.extend_from_slice(path);
        nul.push(0);
        Self {
            path: nul.into_boxed_slice(),
            after,
            pack_inserted,
            has_lua: AtomicI8::new(-1),
            position,
        }
    }

    #[inline]
    pub(super) fn path_bytes(&self) -> &[u8] {
        &self.path[..self.path.len().saturating_sub(1)]
    }

    #[inline]
    pub(super) fn as_c_ptr(&self) -> *const u8 {
        self.path.as_ptr()
    }

    #[inline]
    pub(super) fn as_mut_c_ptr(&self) -> *mut u8 {
        self.path.as_ptr().cast_mut()
    }

    #[inline]
    pub(super) fn has_lua(&self) -> i8 {
        self.has_lua.load(Ordering::Relaxed)
    }

    #[inline]
    pub(super) fn set_has_lua(&self, value: bool) {
        self.has_lua.store(i8::from(value), Ordering::Relaxed);
    }
}

pub(super) type SearchPath = Arc<Vec<Item>>;

struct RuntimePathCache {
    main: SearchPath,
    thread: SearchPath,
    valid: bool,
    thread_valid: bool,
}

impl RuntimePathCache {
    fn new() -> Self {
        let empty = Arc::new(Vec::new());
        Self {
            main: Arc::clone(&empty),
            thread: empty,
            valid: false,
            thread_valid: false,
        }
    }

    fn update_thread(&mut self, force: bool) {
        if !force && (!self.valid || self.thread_valid) {
            return;
        }
        self.thread = Arc::clone(&self.main);
        self.thread_valid = true;
    }

    fn splice_pack_dir(
        &mut self,
        file: &[u8],
        after_dir: &[u8],
        first: usize,
        after_pos: usize,
        addlen: usize,
        afterlen: usize,
    ) {
        self.valid = true;
        self.thread_valid = false;
        let items = Arc::make_mut(&mut self.main);
        let mut end = items.len();
        if afterlen > 0 {
            while end > 0 && items[end - 1].position >= after_pos {
                end -= 1;
                items[end].position += addlen + afterlen;
            }
            items.insert(end, Item::new(after_dir, true, true, after_pos + addlen));
        }
        while end > 0 && items[end - 1].position >= first {
            end -= 1;
            items[end].position += addlen;
        }
        items.insert(end, Item::new(file, false, true, first));
    }
}

static CACHE: LazyLock<Mutex<RuntimePathCache>> =
    LazyLock::new(|| Mutex::new(RuntimePathCache::new()));

pub(crate) unsafe fn reovim_runtime_init() {
    // `CACHE` is lazily initialized via `LazyLock<Mutex<_>>`; no C mutex init is needed.
}

pub(super) fn reovim_update_runtime_search_path_thread(force: bool) {
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .update_thread(force);
}

static RTP_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Monotonic generation bumped whenever `&runtimepath` is revalidated/rebuilt.
pub fn rtp_generation() -> u64 {
    RTP_GENERATION.load(Ordering::Acquire)
}

pub(super) fn is_valid() -> bool {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).valid
}

pub(super) fn main_snapshot() -> SearchPath {
    Arc::clone(&CACHE.lock().unwrap_or_else(|e| e.into_inner()).main)
}

pub(super) fn thread_snapshot() -> SearchPath {
    Arc::clone(&CACHE.lock().unwrap_or_else(|e| e.into_inner()).thread)
}

pub(super) fn splice_pack_dir(
    file: &[u8],
    after_dir: &[u8],
    first: usize,
    after_pos: usize,
    addlen: usize,
    afterlen: usize,
) {
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .splice_pack_dir(file, after_dir, first, after_pos, addlen, afterlen);
}

pub unsafe fn reovim_runtime_search_path_validate() {
    if !crate::script::is_deferred_safe() || is_valid() {
        return;
    }
    // SAFETY: Main-thread UI flush and rebuild of runtime search path from global options.
    let rebuilt = unsafe {
        if Arc::strong_count(&CACHE.lock().unwrap_or_else(|e| e.into_inner()).main) <= 2 {
            message::reovim_msg_ext_ui_flush();
        }
        super::build::reovim_runtime_search_path_build()
    };
    {
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        cache.main = rebuilt;
        cache.valid = true;
        cache.update_thread(true);
    }
    RTP_GENERATION.fetch_add(1, Ordering::Release);
}

pub(super) unsafe fn reovim_runtime_search_path_get_cached() -> SearchPath {
    // SAFETY: Main-thread validation before taking an `Arc` snapshot of `cache.main`.
    unsafe { reovim_runtime_search_path_validate() };
    main_snapshot()
}

pub(super) unsafe fn reovim_did_set_runtimepackpath() -> *const u8 {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).valid = false;
    ptr::null()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_path_cache_splice_and_thread_snapshot() {
        let mut cache = RuntimePathCache::new();
        cache.main = Arc::new(vec![
            Item::new(b"/a", false, false, 0),
            Item::new(b"/a/after", true, false, 3),
        ]);
        cache.valid = true;
        cache.update_thread(true);
        assert!(cache.thread_valid);
        assert!(Arc::ptr_eq(&cache.main, &cache.thread));

        // Splicing while thread holds a snapshot copies-on-write without mutating thread's view.
        cache.splice_pack_dir(b"/pkg", b"/pkg/after", 3, 3, 5, 11);
        assert!(cache.valid);
        assert!(!cache.thread_valid);
        assert_eq!(cache.thread.len(), 2);
        assert_eq!(cache.main.len(), 4);
        assert_eq!(cache.main[0].path_bytes(), b"/a");
        assert_eq!(cache.main[1].path_bytes(), b"/pkg");
        assert_eq!(cache.main[1].position, 3);
        assert!(cache.main[1].pack_inserted);
        assert_eq!(cache.main[2].path_bytes(), b"/pkg/after");
        assert!(cache.main[2].after);
        assert_eq!(cache.main[2].position, 8);
        assert_eq!(cache.main[3].path_bytes(), b"/a/after");
        assert_eq!(cache.main[3].position, 19);

        // Lock-free lazy has_lua caching.
        assert_eq!(cache.main[0].has_lua(), -1);
        cache.main[0].set_has_lua(true);
        assert_eq!(cache.main[0].has_lua(), 1);
    }
}
