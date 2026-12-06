//! Rust home of `hashtab.c`, which is no longer compiled under `REOVIM_RUST_CORE`.
//!
//! The C file only kept the `hash_*` entry points (thin wrappers around the
//! `crate::hashtab` implementation), the `hash_removed` tombstone global and the
//! `reovim_hash_host` table that `spell.c`, `tag.c`, `eval/vars.c` and
//! `eval/userfunc.c` still pass to Rust. They are defined here with the exact C
//! symbol names and ABI.
use crate::hashtab::{self, HashItem, HashTable};

/// `char hash_removed;`: its address (`HI_KEY_REMOVED`) marks removed hashtable items.
#[unsafe(export_name = "hash_removed")]
pub static HASH_REMOVED: u8 = 0;

#[inline(always)]
fn removed() -> *const u8 {
    &raw const HASH_REMOVED
}

/// # Safety
/// Retains Neovim's `hash_clear` C entry point contract.
#[allow(dead_code)]
pub unsafe fn entry_hash_clear(table: *mut HashTable) {
    unsafe { hashtab::reovim_hash_clear(table) }
}

/// # Safety
/// Retains Neovim's `hash_add` C entry point contract.
#[allow(dead_code)]
pub unsafe fn entry_hash_add(table: *mut HashTable, key: *mut u8) -> i32 {
    unsafe { hashtab::reovim_hash_add(table, key) }
}

/// # Safety
/// Retains Neovim's `hash_remove` C entry point contract.
#[allow(dead_code)]
pub unsafe fn entry_hash_remove(table: *mut HashTable, item: *mut HashItem) {
    unsafe { hashtab::reovim_hash_remove_full(table, item) }
}

/// # Safety
/// Retains Neovim's `hash_unlock` C entry point contract.
#[allow(dead_code)]
pub unsafe fn entry_hash_unlock(table: *mut HashTable) {
    unsafe { hashtab::reovim_hash_unlock_full(table) }
}

/// Retains Neovim's `_hash_key_removed` C entry point (used by the unit tests' FFI).
#[unsafe(export_name = "_hash_key_removed")]
pub extern "C" fn entry_hash_key_removed() -> *const u8 {
    removed()
}
