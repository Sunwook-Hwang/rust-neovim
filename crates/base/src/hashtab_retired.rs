//! Rust home of `hashtab.c`, which is no longer compiled under `REOVIM_RUST_CORE`.
//!
//! The C file only kept the `hash_*` entry points (thin wrappers around the
//! `crate::hashtab` implementation), the `hash_removed` tombstone global and the
//! `reovim_hash_host` table that `spell.c`, `tag.c`, `eval/vars.c` and
//! `eval/userfunc.c` still pass to Rust. They are defined here with the exact C
//! symbol names and ABI.
use crate::hashtab::{self, HashItem, HashTable};

/// `char hash_removed;`: its address (`HI_KEY_REMOVED`) marks removed hashtable items.
pub static HASH_REMOVED: u8 = 0;

/// # Safety
/// Retains Neovim's `hash_clear` C entry point contract.
pub unsafe fn entry_hash_clear(table: *mut HashTable) {
    // SAFETY: Caller upholds `reovim_hash_clear`'s table ownership contract.
    unsafe { hashtab::reovim_hash_clear(table) }
}

/// # Safety
/// Retains Neovim's `hash_add` C entry point contract.
pub unsafe fn entry_hash_add(table: *mut HashTable, key: *mut u8) -> i32 {
    // SAFETY: Caller upholds `reovim_hash_add`'s table and NUL-terminated key contract.
    unsafe { hashtab::reovim_hash_add(table, key) }
}

/// # Safety
/// Retains Neovim's `hash_remove` C entry point contract.
pub unsafe fn entry_hash_remove(table: *mut HashTable, item: *mut HashItem) {
    // SAFETY: Caller upholds `reovim_hash_remove_full`'s table and live slot contract.
    unsafe { hashtab::reovim_hash_remove_full(table, item) }
}

/// # Safety
/// Retains Neovim's `hash_unlock` C entry point contract.
pub unsafe fn entry_hash_unlock(table: *mut HashTable) {
    // SAFETY: Caller upholds `reovim_hash_unlock_full`'s balanced lock contract.
    unsafe { hashtab::reovim_hash_unlock_full(table) }
}
