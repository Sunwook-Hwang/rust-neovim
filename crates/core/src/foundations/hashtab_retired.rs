//! Rust home of `hashtab.c`, which is no longer compiled under `REOVIM_RUST_CORE`.
//!
//! The C file only kept the `hash_*` entry points (thin wrappers around the
//! `crate::hashtab` implementation), the `hash_removed` tombstone global and the
//! `reovim_hash_host` table that `spell.c`, `tag.c`, `eval/vars.c` and
//! `eval/userfunc.c` still pass to Rust. They are defined here with the exact C
//! symbol names and ABI.
use crate::hashtab::{self, HashHost, HashItem, HashTable};
use core::ffi::c_void;

unsafe extern "C" {
    fn xcalloc(count: usize, size: usize) -> *mut c_void;
    fn xfree(ptr: *mut c_void);
}

/// `char hash_removed;`: its address (`HI_KEY_REMOVED`) marks removed hashtable items.
#[unsafe(export_name = "hash_removed")]
pub static mut HASH_REMOVED: u8 = 0;

#[inline(always)]
fn removed() -> *const u8 {
    &raw const HASH_REMOVED
}

/// `reovim_hash_duplicate` of hashtab.c (`_()` is the identity in this build).
unsafe extern "C" fn duplicate(key: *const u8) {
    let mut msg = b"E685: Internal error: hash_add(): duplicate key \"".to_vec();
    if !key.is_null() {
        msg.extend_from_slice(unsafe { core::ffi::CStr::from_ptr(key.cast()).to_bytes() });
    }
    msg.push(b'"');
    unsafe { crate::message::siemsg_bytes(&msg) };
}

#[repr(transparent)]
pub struct SyncHashHost(pub HashHost);
unsafe impl Sync for SyncHashHost {}

/// `reovim_hash_host` (built without `HT_DEBUG`, so `debug` is NULL).
#[unsafe(export_name = "reovim_hash_host")]
pub static REOVIM_HASH_HOST: SyncHashHost = SyncHashHost(HashHost {
    calloc: xcalloc,
    free: xfree,
    duplicate,
    removed: &raw const HASH_REMOVED,
    debug: core::ptr::null(),
});

#[inline(always)]
fn host() -> *const HashHost {
    &raw const REOVIM_HASH_HOST.0
}

/// # Safety
/// Retains Neovim's `hash_init` C entry point contract.
#[unsafe(export_name = "hash_init")]
pub unsafe extern "C" fn entry_hash_init(table: *mut HashTable) {
    unsafe { hashtab::reovim_hash_init(table) }
}

/// # Safety
/// Retains Neovim's `hash_clear` C entry point contract.
#[unsafe(export_name = "hash_clear")]
pub unsafe extern "C" fn entry_hash_clear(table: *mut HashTable) {
    unsafe { hashtab::reovim_hash_clear(table, host()) }
}

/// # Safety
/// Retains Neovim's `hash_clear_all` C entry point contract.
#[unsafe(export_name = "hash_clear_all")]
pub unsafe extern "C" fn entry_hash_clear_all(table: *mut HashTable, offset: u32) {
    unsafe { hashtab::reovim_hash_clear_all(table, offset, host()) }
}

/// # Safety
/// Retains Neovim's `hash_find` C entry point contract.
#[unsafe(export_name = "hash_find")]
pub unsafe extern "C" fn entry_hash_find(table: *const HashTable, key: *const u8) -> *mut HashItem {
    unsafe { hashtab::reovim_hash_find((*table).array, (*table).mask, key, removed()) }
}

/// # Safety
/// Retains Neovim's `hash_find_len` C entry point contract.
#[unsafe(export_name = "hash_find_len")]
pub unsafe extern "C" fn entry_hash_find_len(
    table: *const HashTable,
    key: *const u8,
    len: usize,
) -> *mut HashItem {
    unsafe { hashtab::reovim_hash_find_len((*table).array, (*table).mask, key, len, removed()) }
}

/// # Safety
/// Retains Neovim's `hash_lookup` C entry point contract.
#[unsafe(export_name = "hash_lookup")]
pub unsafe extern "C" fn entry_hash_lookup(
    table: *const HashTable,
    key: *const u8,
    len: usize,
    hash: usize,
) -> *mut HashItem {
    unsafe { hashtab::reovim_hash_lookup((*table).array, (*table).mask, key, len, hash, removed()) }
}

/// # Safety
/// Retains Neovim's `hash_debug_results` C entry point contract.
#[unsafe(export_name = "hash_debug_results")]
pub unsafe extern "C" fn entry_hash_debug_results() {
    unsafe { hashtab::reovim_hash_debug_results(host()) }
}

/// # Safety
/// Retains Neovim's `hash_add` C entry point contract.
#[unsafe(export_name = "hash_add")]
pub unsafe extern "C" fn entry_hash_add(table: *mut HashTable, key: *mut u8) -> i32 {
    unsafe { hashtab::reovim_hash_add(table, key, host()) }
}

/// # Safety
/// Retains Neovim's `hash_add_item` C entry point contract.
#[unsafe(export_name = "hash_add_item")]
pub unsafe extern "C" fn entry_hash_add_item(
    table: *mut HashTable,
    item: *mut HashItem,
    key: *mut u8,
    hash: usize,
) {
    unsafe { hashtab::reovim_hash_add_item_full(table, item, key, hash, host()) }
}

/// # Safety
/// Retains Neovim's `hash_remove` C entry point contract.
#[unsafe(export_name = "hash_remove")]
pub unsafe extern "C" fn entry_hash_remove(table: *mut HashTable, item: *mut HashItem) {
    unsafe { hashtab::reovim_hash_remove_full(table, item, host()) }
}

/// # Safety
/// Retains Neovim's `hash_lock` C entry point contract.
#[unsafe(export_name = "hash_lock")]
pub unsafe extern "C" fn entry_hash_lock(table: *mut HashTable) {
    unsafe { hashtab::reovim_hash_lock(table) }
}

/// # Safety
/// Retains Neovim's `hash_unlock` C entry point contract.
#[unsafe(export_name = "hash_unlock")]
pub unsafe extern "C" fn entry_hash_unlock(table: *mut HashTable) {
    unsafe { hashtab::reovim_hash_unlock_full(table, host()) }
}

/// # Safety
/// Retains Neovim's `hash_hash` C entry point contract.
#[unsafe(export_name = "hash_hash")]
pub unsafe extern "C" fn entry_hash_hash(key: *const u8) -> usize {
    unsafe { crate::reovim_hash_hash(key) }
}

/// # Safety
/// Retains Neovim's `hash_hash_len` C entry point contract.
#[unsafe(export_name = "hash_hash_len")]
pub unsafe extern "C" fn entry_hash_hash_len(key: *const u8, len: usize) -> usize {
    unsafe { crate::reovim_hash_hash_len(key, len) }
}

/// Retains Neovim's `_hash_key_removed` C entry point (used by the unit tests' FFI).
#[unsafe(export_name = "_hash_key_removed")]
pub extern "C" fn entry_hash_key_removed() -> *const u8 {
    removed()
}
