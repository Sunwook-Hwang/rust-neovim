//! Neovim dictionary lookup using the existing C-owned array and tombstone.

use std::ffi::{c_char, c_int};

/// C layout of `hashitem_T` from Neovim's `hashtab_defs.h`.
#[repr(C)]
pub struct HashItem {
    pub hash: usize,
    pub key: *const u8,
}

/// C layout of `hashtab_T`; allocation and resizing remain owned by Neovim.
#[repr(C)]
pub struct HashTable {
    pub mask: usize,
    pub used: usize,
    pub filled: usize,
    pub changed: c_int,
    pub locked: c_int,
    pub array: *mut HashItem,
    pub smallarray: [HashItem; 16],
}

/// Initialize a table with its embedded 16-slot array.
///
/// # Safety
/// `table` must point to writable, aligned storage for one C `hashtab_T`.
/// Any previously owned allocations must have been released by the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_init(table: *mut HashTable) {
    // SAFETY: the caller provides writable storage; zero is valid for all fields.
    unsafe {
        table.write_bytes(0, 1);
        (*table).array = std::ptr::addr_of_mut!((*table).smallarray).cast();
        (*table).mask = 15;
    }
}

/// Populate a previously looked-up empty slot and update table counters.
///
/// # Safety
/// `table` must be writable and initialized. `item` must be its NULL/tombstone
/// slot, and `key` a live NUL-terminated key with the given hash. After this
/// call, C must run `hash_may_resize` before another lookup.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_add_item(
    table: *mut HashTable,
    item: *mut HashItem,
    key: *const u8,
    hash: usize,
) {
    // SAFETY: all storage is supplied by C, including any aliased embedded slot.
    unsafe {
        (*table).used += 1;
        (*table).changed = (*table).changed.wrapping_add(1);
        if (*item).key.is_null() {
            (*table).filled += 1;
        }
        (*item).key = key;
        (*item).hash = hash;
    }
}

/// Mark a live slot deleted without freeing its key.
///
/// # Safety
/// `table` must be writable and initialized with `item` as a live slot.
/// `removed` must be its tombstone. C must run `hash_may_resize` afterwards;
/// key/value ownership and cleanup remain the caller's responsibility.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_remove(
    table: *mut HashTable,
    item: *mut HashItem,
    removed: *const u8,
) {
    // SAFETY: the caller supplies a live slot and the table's tombstone.
    unsafe {
        (*table).used -= 1;
        (*table).changed = (*table).changed.wrapping_add(1);
        (*item).key = removed;
    }
}

/// Increment the table's nested resize lock.
///
/// # Safety
/// `table` must point to a writable, initialized C hash table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_lock(table: *mut HashTable) {
    // SAFETY: the caller guarantees writable initialized storage.
    unsafe { (*table).locked = (*table).locked.wrapping_add(1) }
}

/// Release one resize lock. C performs deferred resizing after this call.
///
/// # Safety
/// `table` must point to a writable initialized table with a matching lock call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_unlock(table: *mut HashTable) {
    // SAFETY: the caller guarantees a balanced lock and writable storage.
    unsafe { (*table).locked -= 1 }
}

unsafe extern "C" {
    fn strncmp(left: *const c_char, right: *const c_char, len: usize) -> c_int;
}

/// Find a key or the upstream-selected slot for inserting it.
///
/// # Safety
/// `array` must address a stable, initialized Neovim hash table with `mask + 1`
/// slots, a power-of-two capacity, and at least one NULL key. Every live slot
/// must contain a readable NUL-terminated key and its correct hash. `removed`
/// must be the table's non-NULL tombstone address. `key` and `len` must obey
/// Neovim's `hash_lookup` string contract; `hash` must be its precomputed hash.
/// The returned pointer is valid only until the C-owned table changes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_lookup(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    len: usize,
    hash: usize,
    removed: *const u8,
) -> *mut HashItem {
    // SAFETY: the caller supplies the array, live strings and tombstone.
    // Use raw pointers throughout; the table's ownership remains in C.
    unsafe {
        let mut index = hash & mask;
        let mut item = array.add(index);
        if (*item).key.is_null() {
            return item;
        }

        let mut free_item = std::ptr::null_mut();
        if (*item).key == removed {
            free_item = item;
        } else if (*item).hash == hash
            && strncmp((*item).key.cast(), key.cast(), len) == 0
            && *(*item).key.add(len) == 0
        {
            return item;
        }

        let mut perturb = hash;
        loop {
            index = index.wrapping_mul(5).wrapping_add(perturb).wrapping_add(1);
            item = array.add(index & mask);
            if (*item).key.is_null() {
                return if free_item.is_null() { item } else { free_item };
            }
            if (*item).hash == hash
                && (*item).key != removed
                && strncmp((*item).key.cast(), key.cast(), len) == 0
                && *(*item).key.add(len) == 0
            {
                return item;
            }
            if (*item).key == removed && free_item.is_null() {
                free_item = item;
            }
            perturb >>= 5;
        }
    }
}

/// Find a NUL-terminated key, computing its length and hash in one scan.
///
/// # Safety
/// The table arguments must satisfy `reovim_hash_lookup`'s contract, and `key`
/// must point to a readable NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_find(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    removed: *const u8,
) -> *mut HashItem {
    // SAFETY: the caller guarantees a NUL-terminated string and a valid table.
    unsafe {
        let mut hash = *key as usize;
        let mut len = usize::from(hash != 0);
        if hash != 0 {
            while *key.add(len) != 0 {
                hash = hash.wrapping_mul(101).wrapping_add(*key.add(len) as usize);
                len += 1;
            }
        }
        reovim_hash_lookup(array, mask, key, len, hash, removed)
    }
}

/// Find a length-delimited key, using all bytes for its hash.
///
/// # Safety
/// All arguments must satisfy `reovim_hash_lookup`'s contract and `key` must
/// point to at least `len` readable bytes (no terminator is required).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_find_len(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    len: usize,
    removed: *const u8,
) -> *mut HashItem {
    // SAFETY: the caller guarantees readable key bytes and a valid table.
    unsafe {
        let hash = crate::reovim_hash_hash_len(key, len);
        reovim_hash_lookup(array, mask, key, len, hash, removed)
    }
}
