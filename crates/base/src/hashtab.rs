//! Neovim dictionary lookup using the existing C-owned array and tombstone.

use std::ffi::c_int;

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
pub unsafe extern "C" fn reovim_hash_lock(table: *mut HashTable) {
    // SAFETY: the caller guarantees writable initialized storage.
    unsafe { (*table).locked = (*table).locked.wrapping_add(1) }
}

/// Release one resize lock. C performs deferred resizing after this call.
///
/// # Safety
/// `table` must point to a writable initialized table with a matching lock call.
pub unsafe extern "C" fn reovim_hash_unlock(table: *mut HashTable) {
    // SAFETY: the caller guarantees a balanced lock and writable storage.
    unsafe { (*table).locked -= 1 }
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
pub unsafe extern "C" fn reovim_hash_lookup(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    len: usize,
    hash: usize,
    removed: *const u8,
) -> *mut HashItem {
    unsafe { lookup(array, mask, key, len, hash, removed) }
}

unsafe fn lookup(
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
        // `strncmp(item_key, key, len) == 0` without the libc call: equal up to `len` bytes or
        // up to a shared NUL. Keys are short identifiers, so an inline byte loop wins.
        let same_prefix = |item_key: *const u8| {
            for i in 0..len {
                let c = *item_key.add(i);
                if c != *key.add(i) {
                    return false;
                }
                if c == 0 {
                    return true;
                }
            }
            true
        };
        let mut index = hash & mask;
        let mut item = array.add(index);
        if (*item).key.is_null() {
            return item;
        }

        let mut free_item = std::ptr::null_mut();
        if (*item).key == removed {
            free_item = item;
        } else if (*item).hash == hash && same_prefix((*item).key) && *(*item).key.add(len) == 0 {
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
                && same_prefix((*item).key)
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

// Hash and length belong to the same observed key. Return them together rather
// than rescanning the bytes in insertion after computing the hash.
#[inline]
unsafe fn key_hash_len(key: *const u8) -> (usize, usize) {
    unsafe {
        let mut hash = *key as usize;
        let mut len = usize::from(hash != 0);
        if hash != 0 {
            while *key.add(len) != 0 {
                hash = hash.wrapping_mul(101).wrapping_add(*key.add(len) as usize);
                len += 1;
            }
        }
        (hash, len)
    }
}

/// Find a NUL-terminated key, computing its length and hash in one scan.
///
/// # Safety
/// The table arguments must satisfy `reovim_hash_lookup`'s contract, and `key`
/// must point to a readable NUL-terminated string.
pub unsafe extern "C" fn reovim_hash_find(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    removed: *const u8,
) -> *mut HashItem {
    // SAFETY: the caller guarantees a NUL-terminated string and a valid table.
    unsafe {
        let (hash, len) = key_hash_len(key);
        reovim_hash_lookup(array, mask, key, len, hash, removed)
    }
}

/// Find a length-delimited key, using all bytes for its hash.
///
/// # Safety
/// All arguments must satisfy `reovim_hash_lookup`'s contract and `key` must
/// point to at least `len` readable bytes (no terminator is required).
pub unsafe extern "C" fn reovim_hash_find_len(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    len: usize,
    removed: *const u8,
) -> *mut HashItem {
    // SAFETY: the caller guarantees readable key bytes and a valid table.
    unsafe {
        let hash = crate::hash::reovim_hash_hash_len(key, len);
        reovim_hash_lookup(array, mask, key, len, hash, removed)
    }
}

/// Tombstone of the native dictionary table. Allocation goes straight to
/// `crate::allocation`; the build has no `HT_DEBUG` counters.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct HashHost(pub u8);

impl HashHost {
    #[inline(always)]
    pub fn removed(&self) -> *const u8 {
        &raw const crate::foundations::hashtab_retired::HASH_REMOVED
    }
}

/// `hash_add()` duplicate-key internal error (`_()` is the identity in this build).
unsafe fn duplicate(key: *const u8) {
    let mut msg = b"E685: Internal error: hash_add(): duplicate key \"".to_vec();
    if !key.is_null() {
        msg.extend_from_slice(unsafe { core::ffi::CStr::from_ptr(key.cast()).to_bytes() });
    }
    msg.push(b'"');
    // SAFETY: `msg` is a valid UTF-8 byte slice passed across the link-time upcall boundary.
    unsafe { crate::upcalls::reovim_upcall_l0_siemsg_bytes(msg.as_ptr(), msg.len()) };
}

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_hash_clear(table: *mut HashTable, _host: *const HashHost) {
    unsafe {
        if (*table).array != core::ptr::addr_of_mut!((*table).smallarray).cast() {
            crate::allocation::xfree((*table).array.cast());
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_hash_clear_all(
    table: *mut HashTable,
    offset: u32,
    host: *const HashHost,
) {
    unsafe {
        let h = &*host;
        let mut remaining = (*table).used;
        let mut item = (*table).array;
        while remaining != 0 {
            let key = (*item).key;
            if !key.is_null() && key != h.removed() {
                crate::allocation::xfree(key.sub(offset as usize).cast_mut().cast());
                remaining -= 1;
            }
            item = item.add(1);
        }
        reovim_hash_clear(table, h);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_hash_may_resize(
    table: *mut HashTable,
    minimum: usize,
    host: *const HashHost,
) {
    unsafe {
        let h = &*host;
        if (*table).locked > 0 {
            return;
        }
        let small = core::ptr::addr_of_mut!((*table).smallarray).cast::<HashItem>();
        let old_size = (*table).mask + 1;
        let needed = if minimum == 0 {
            if (*table).filled < 15 && (*table).array == small {
                return;
            }
            if (*table).filled.wrapping_mul(3) < old_size.wrapping_mul(2)
                && (*table).used > old_size / 5
            {
                return;
            }
            (*table)
                .used
                .wrapping_mul(if (*table).used > 1000 { 2 } else { 4 })
        } else {
            minimum.max((*table).used).wrapping_mul(3).wrapping_add(1) / 2
        };
        let mut new_size = 16usize;
        while new_size < needed {
            new_size = new_size.wrapping_shl(1);
            assert_ne!(new_size, 0);
        }
        if new_size != 16
            && new_size == old_size
            && (*table).filled.wrapping_mul(3) < old_size.wrapping_mul(2)
        {
            return;
        }
        let mut saved = core::mem::MaybeUninit::<[HashItem; 16]>::uninit();
        let old = if new_size == 16 && (*table).array == small {
            let temporary = saved.as_mut_ptr().cast::<HashItem>();
            core::ptr::copy_nonoverlapping(small, temporary, 16);
            temporary
        } else {
            (*table).array
        };
        let new = if new_size == 16 {
            small.write_bytes(0, 16);
            small
        } else {
            crate::allocation::xcalloc(new_size, core::mem::size_of::<HashItem>())
                .cast::<HashItem>()
        };
        let mask = new_size - 1;
        let mut remaining = (*table).used;
        let mut item = old;
        while remaining != 0 {
            if !(*item).key.is_null() && (*item).key != h.removed() {
                let mut index = (*item).hash & mask;
                let mut destination = new.add(index);
                if !(*destination).key.is_null() {
                    let mut perturb = (*item).hash;
                    loop {
                        index = index.wrapping_mul(5).wrapping_add(perturb).wrapping_add(1);
                        destination = new.add(index & mask);
                        if (*destination).key.is_null() {
                            break;
                        }
                        perturb >>= 5;
                    }
                }
                core::ptr::copy_nonoverlapping(item, destination, 1);
                remaining -= 1;
            }
            item = item.add(1);
        }
        if (*table).array != small {
            crate::allocation::xfree((*table).array.cast());
        }
        (*table).array = new;
        (*table).mask = mask;
        (*table).filled = (*table).used;
        (*table).changed = (*table).changed.wrapping_add(1);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_hash_add_item_full(
    table: *mut HashTable,
    item: *mut HashItem,
    key: *const u8,
    hash: usize,
    host: *const HashHost,
) {
    unsafe {
        let h = &*host;
        reovim_hash_add_item(table, item, key, hash);
        reovim_hash_may_resize(table, 0, h);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_hash_remove_full(
    table: *mut HashTable,
    item: *mut HashItem,
    host: *const HashHost,
) {
    unsafe {
        let h = &*host;
        reovim_hash_remove(table, item, h.removed());
        reovim_hash_may_resize(table, 0, h);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_hash_unlock_full(table: *mut HashTable, host: *const HashHost) {
    unsafe {
        let h = &*host;
        reovim_hash_unlock(table);
        reovim_hash_may_resize(table, 0, h);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_hash_add(
    table: *mut HashTable,
    key: *mut u8,
    host: *const HashHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let (hash, length) = key_hash_len(key);
        let item = reovim_hash_lookup_host((*table).array, (*table).mask, key, length, hash, h);
        if !(*item).key.is_null() && (*item).key != h.removed() {
            duplicate(key);
            return 0;
        }
        reovim_hash_add_item_full(table, item, key, hash, h);
        1
    }
}

/// # Safety
/// Native table storage and key bytes are valid.
pub unsafe extern "C" fn reovim_hash_lookup_host(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    len: usize,
    hash: usize,
    host: *const HashHost,
) -> *mut HashItem {
    unsafe {
        let h = &*host;
        lookup(array, mask, key, len, hash, h.removed())
    }
}
/// # Safety
/// `hash_debug_results()`: a no-op, as in the C build without `HT_DEBUG`.
pub unsafe extern "C" fn reovim_hash_debug_results(_host: *const HashHost) {}

pub unsafe fn debug_results() {
    // SAFETY: `REOVIM_HASH_HOST` is a static zero-size host token.
    unsafe { reovim_hash_debug_results(&raw const crate::hashtab_retired::REOVIM_HASH_HOST) }
}
/// # Safety
/// Host is the native hash host with its stable tombstone address.
pub unsafe extern "C" fn reovim_hash_key_removed(host: *const HashHost) -> *const u8 {
    unsafe { (*host).removed() }
}

#[cfg(test)]
mod inline_compare_tests {
    use super::*;
    use crate::ffi::libc_ext::strncmp;

    /// Lookups match libc `strncmp(item, key, len) == 0 && item[len] == NUL` for keys that differ
    /// in length, share a prefix, or carry a NUL inside the probed `len` bytes.
    #[test]
    fn lookup_matches_strncmp_semantics() {
        // Item keys are NUL-terminated and padded, so reading `item[len]` stays in bounds.
        let keys: [&[u8; 8]; 6] = [
            b"abc\0\0\0\0\0",
            b"abcd\0\0\0\0",
            b"ab\0\0\0\0\0\0",
            b"abd\0\0\0\0\0",
            b"a\0\0\0\0\0\0\0",
            b"abcdef\0\0",
        ];
        let tombstone = [0u8; 1];
        let removed = tombstone.as_ptr();
        let hash = 7usize;
        let mut array: Vec<HashItem> = (0..16)
            .map(|_| HashItem {
                hash: 0,
                key: std::ptr::null(),
            })
            .collect();
        // Same hash everywhere: every lookup walks the probe chain and compares every key.
        let mut slot = hash & 15;
        let mut perturb = hash;
        let mut placed = 0;
        let mut tombstone_placed = false;
        while placed < keys.len() {
            if !array[slot].key.is_null() {
                // The probe sequence can revisit a slot; keep the first occupant.
            } else if !tombstone_placed && placed == 2 {
                array[slot] = HashItem { hash, key: removed };
                tombstone_placed = true;
            } else {
                array[slot] = HashItem {
                    hash,
                    key: keys[placed].as_ptr(),
                };
                placed += 1;
            }
            slot = (slot * 5 + perturb + 1) & 15;
            perturb >>= 5;
        }
        let lookups: [(&[u8], usize); 12] = [
            (b"abc\0", 3),
            (b"abcd\0", 4),
            (b"ab\0", 2),
            (b"abd\0", 3),
            (b"a\0", 1),
            (b"abcdef\0", 6),
            (b"abc\0", 2),
            (b"abcde\0", 5),
            (b"ab\0d\0", 4),
            (b"a\0bc\0", 3),
            (b"abx\0", 3),
            (b"zzzz\0", 4),
        ];
        for (key, len) in lookups {
            let expected = keys.iter().position(|item| unsafe {
                strncmp(item.as_ptr().cast(), key.as_ptr().cast(), len) == 0 && item[len] == 0
            });
            let found = unsafe {
                reovim_hash_lookup(array.as_mut_ptr(), 15, key.as_ptr(), len, hash, removed)
            };
            let found_key = unsafe { (*found).key };
            match expected {
                Some(index) => assert_eq!(found_key, keys[index].as_ptr(), "{key:?} len {len}"),
                None => assert!(
                    found_key.is_null() || found_key == removed,
                    "{key:?} len {len} must miss"
                ),
            }
        }
    }
}
