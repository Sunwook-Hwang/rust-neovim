//! Neovim dictionary lookup using the existing C-owned array and tombstone.

use std::ffi::c_int;

/// C layout of `hashitem_T` from Neovim's `hashtab_defs.h`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HashItem {
    pub hash: usize,
    pub key: *const u8,
}

impl HashItem {
    /// Returns `true` if this slot has never been occupied (`key == NULL`).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.key.is_null()
    }

    /// Returns `true` if this slot holds the table's tombstone pointer.
    #[inline]
    pub fn is_removed(&self, removed: *const u8) -> bool {
        self.key == removed
    }

    /// Returns `true` if this slot holds a live (non-null, non-tombstone) entry.
    #[inline]
    pub fn is_live(&self, removed: *const u8) -> bool {
        !self.key.is_null() && self.key != removed
    }
}

/// Compute the next probe index and perturbation in Neovim's open-addressing sequence.
#[inline]
pub fn next_probe(index: usize, perturb: usize) -> (usize, usize) {
    (
        index.wrapping_mul(5).wrapping_add(perturb).wrapping_add(1),
        perturb >> 5,
    )
}

/// Open-addressing lookup over a power-of-two `slots` slice (`slots.len() == mask + 1`).
///
/// Returns the matching live slot index, or the first tombstone / empty slot for insertion.
#[inline]
pub fn lookup_index_in_slice<F>(
    slots: &[HashItem],
    mask: usize,
    hash: usize,
    removed: *const u8,
    mut key_matches: F,
) -> usize
where
    F: FnMut(*const u8) -> bool,
{
    let mut index = hash & mask;
    let first = &slots[index];
    if first.is_empty() {
        return index;
    }

    let mut free_index = None;
    if first.is_removed(removed) {
        free_index = Some(index);
    } else if first.hash == hash && key_matches(first.key) {
        return index;
    }

    let mut perturb = hash;
    loop {
        (index, perturb) = next_probe(index, perturb);
        let slot_idx = index & mask;
        let item = &slots[slot_idx];
        if item.is_empty() {
            return free_index.unwrap_or(slot_idx);
        }
        if item.hash == hash && !item.is_removed(removed) && key_matches(item.key) {
            return slot_idx;
        }
        if item.is_removed(removed) && free_index.is_none() {
            free_index = Some(slot_idx);
        }
    }
}

/// Compute the target power-of-two table size for `hash_may_resize`, or `None` if no resize is needed.
pub fn compute_resize_target(
    old_size: usize,
    used: usize,
    filled: usize,
    is_small: bool,
    minimum: usize,
) -> Option<usize> {
    let needed = if minimum == 0 {
        if filled < 15 && is_small {
            return None;
        }
        if filled.wrapping_mul(3) < old_size.wrapping_mul(2) && used > old_size / 5 {
            return None;
        }
        used.wrapping_mul(if used > 1000 { 2 } else { 4 })
    } else {
        minimum.max(used).wrapping_mul(3).wrapping_add(1) / 2
    };
    let mut new_size = 16usize;
    while new_size < needed {
        new_size = new_size.wrapping_shl(1);
        assert_ne!(new_size, 0);
    }
    if new_size != 16 && new_size == old_size && filled.wrapping_mul(3) < old_size.wrapping_mul(2) {
        return None;
    }
    Some(new_size)
}

/// Rehash `used` live entries from `old_slots` into a zeroed power-of-two `new_slots` slice.
pub fn rehash_into_slice(
    old_slots: &[HashItem],
    new_slots: &mut [HashItem],
    used: usize,
    removed: *const u8,
) {
    let mask = new_slots.len() - 1;
    let mut remaining = used;
    for &item in old_slots {
        if remaining == 0 {
            break;
        }
        if item.is_live(removed) {
            let mut index = item.hash & mask;
            if !new_slots[index].is_empty() {
                let mut perturb = item.hash;
                loop {
                    (index, perturb) = next_probe(index, perturb);
                    if new_slots[index & mask].is_empty() {
                        index &= mask;
                        break;
                    }
                }
            }
            new_slots[index] = item;
            remaining -= 1;
        }
    }
}

/// Format the `E685` duplicate-key error message for `hash_add()`.
pub fn format_duplicate_key_msg(key: Option<&[u8]>) -> Vec<u8> {
    let mut msg = b"E685: Internal error: hash_add(): duplicate key \"".to_vec();
    if let Some(bytes) = key {
        msg.extend_from_slice(bytes);
    }
    msg.push(b'"');
    msg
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
pub unsafe fn reovim_hash_init(table: *mut HashTable) {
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
pub unsafe fn reovim_hash_add_item(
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
pub unsafe fn reovim_hash_remove(table: *mut HashTable, item: *mut HashItem, removed: *const u8) {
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
pub unsafe fn reovim_hash_lock(table: *mut HashTable) {
    // SAFETY: the caller guarantees writable initialized storage.
    unsafe { (*table).locked = (*table).locked.wrapping_add(1) }
}

/// Release one resize lock. C performs deferred resizing after this call.
///
/// # Safety
/// `table` must point to a writable initialized table with a matching lock call.
pub unsafe fn reovim_hash_unlock(table: *mut HashTable) {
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
pub unsafe fn reovim_hash_lookup(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    len: usize,
    hash: usize,
    removed: *const u8,
) -> *mut HashItem {
    // SAFETY: `array` points to `mask + 1` initialized `HashItem` slots for this lookup.
    let slots = unsafe { core::slice::from_raw_parts(array, mask + 1) };
    // `strncmp(item_key, key, len) == 0 && item_key[len] == 0` without the libc call:
    // equal up to `len` bytes or up to a shared NUL, plus NUL at `item_key[len]`.
    let slot_idx = lookup_index_in_slice(slots, mask, hash, removed, |item_key| {
        // SAFETY: `item_key` is a live NUL-terminated table key and `key` has `len` readable bytes.
        unsafe {
            for i in 0..len {
                let c = *item_key.add(i);
                if c != *key.add(i) {
                    return false;
                }
                if c == 0 {
                    return *item_key.add(len) == 0;
                }
            }
            *item_key.add(len) == 0
        }
    });
    // SAFETY: `slot_idx <= mask`, so `array.add(slot_idx)` stays within the C-owned array.
    unsafe { array.add(slot_idx) }
}

/// Find a NUL-terminated key, computing its length and hash in one scan.
///
/// # Safety
/// The table arguments must satisfy `reovim_hash_lookup`'s contract, and `key`
/// must point to a readable NUL-terminated string.
pub unsafe fn reovim_hash_find(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    removed: *const u8,
) -> *mut HashItem {
    // SAFETY: the caller guarantees a NUL-terminated string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(key.cast()).to_bytes() };
    let hash = crate::hash::hash_bytes(bytes);
    // SAFETY: the caller guarantees a valid table and `bytes.len()` matches `key`.
    unsafe { reovim_hash_lookup(array, mask, key, bytes.len(), hash, removed) }
}

/// Find a length-delimited key, using all bytes for its hash.
///
/// # Safety
/// All arguments must satisfy `reovim_hash_lookup`'s contract and `key` must
/// point to at least `len` readable bytes (no terminator is required).
pub unsafe fn reovim_hash_find_len(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    len: usize,
    removed: *const u8,
) -> *mut HashItem {
    let hash = if len == 0 {
        0
    } else {
        // SAFETY: the caller guarantees `len` readable bytes at `key`.
        let bytes = unsafe { core::slice::from_raw_parts(key, len) };
        crate::hash::hash_bytes(bytes)
    };
    // SAFETY: the caller guarantees a valid table and `key` has `len` readable bytes.
    unsafe { reovim_hash_lookup(array, mask, key, len, hash, removed) }
}

/// Tombstone of the native dictionary table. Allocation goes straight to
/// `crate::allocation`; the build has no `HT_DEBUG` counters.
pub fn removed() -> *const u8 {
    host::removed()
}

mod host {
    #[inline(always)]
    pub(super) fn removed() -> *const u8 {
        &raw const crate::foundations::hashtab_retired::HASH_REMOVED
    }
}

/// `hash_add()` duplicate-key internal error (`_()` is the identity in this build).
unsafe fn duplicate(key: *const u8) {
    let key_bytes = if key.is_null() {
        None
    } else {
        // SAFETY: `key` is non-null and NUL-terminated per `hash_add` contract.
        Some(unsafe { core::ffi::CStr::from_ptr(key.cast()).to_bytes() })
    };
    let msg = format_duplicate_key_msg(key_bytes);
    // SAFETY: `msg` is a valid byte slice for `reovim_upcall_l0_siemsg_bytes`.
    unsafe {
        crate::upcalls::reovim_upcall_l0_siemsg_bytes(msg.as_ptr(), msg.len());
    }
}

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_hash_clear(table: *mut HashTable) {
    // SAFETY: `table` is an initialized `HashTable`; heap arrays are freed via `xfree`.
    unsafe {
        if (*table).array != core::ptr::addr_of_mut!((*table).smallarray).cast() {
            crate::allocation::xfree((*table).array.cast());
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_hash_clear_all(table: *mut HashTable, offset: u32) {
    // SAFETY: `table` is initialized and every live key sits `offset` bytes inside a heap allocation.
    unsafe {
        let slots = core::slice::from_raw_parts((*table).array, (*table).mask + 1);
        let removed = host::removed();
        let mut remaining = (*table).used;
        for item in slots {
            if remaining == 0 {
                break;
            }
            if item.is_live(removed) {
                crate::allocation::xfree(item.key.sub(offset as usize).cast_mut().cast());
                remaining -= 1;
            }
        }
        reovim_hash_clear(table);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_hash_may_resize(table: *mut HashTable, minimum: usize) {
    // SAFETY: `table` is exclusively owned, initialized, and its backing array has `mask + 1` slots.
    unsafe {
        if (*table).locked > 0 {
            return;
        }
        let small = core::ptr::addr_of_mut!((*table).smallarray).cast::<HashItem>();
        let old_size = (*table).mask + 1;
        let is_small = (*table).array == small;
        let Some(new_size) =
            compute_resize_target(old_size, (*table).used, (*table).filled, is_small, minimum)
        else {
            return;
        };
        let mut saved = [HashItem {
            hash: 0,
            key: core::ptr::null(),
        }; 16];
        let old_slots: &[HashItem] = if new_size == 16 && is_small {
            saved.copy_from_slice(core::slice::from_raw_parts(small, 16));
            &saved
        } else {
            core::slice::from_raw_parts((*table).array, old_size)
        };
        let new_ptr = if new_size == 16 {
            small.write_bytes(0, 16);
            small
        } else {
            crate::allocation::xcalloc(new_size, core::mem::size_of::<HashItem>())
                .cast::<HashItem>()
        };
        let new_slots = core::slice::from_raw_parts_mut(new_ptr, new_size);
        rehash_into_slice(old_slots, new_slots, (*table).used, host::removed());
        if !is_small {
            crate::allocation::xfree((*table).array.cast());
        }
        (*table).array = new_ptr;
        (*table).mask = new_size - 1;
        (*table).filled = (*table).used;
        (*table).changed = (*table).changed.wrapping_add(1);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_hash_add_item_full(
    table: *mut HashTable,
    item: *mut HashItem,
    key: *const u8,
    hash: usize,
) {
    // SAFETY: caller upholds `reovim_hash_add_item` and `reovim_hash_may_resize` contracts.
    unsafe {
        reovim_hash_add_item(table, item, key, hash);
        reovim_hash_may_resize(table, 0);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_hash_remove_full(table: *mut HashTable, item: *mut HashItem) {
    // SAFETY: caller upholds `reovim_hash_remove` and `reovim_hash_may_resize` contracts.
    unsafe {
        reovim_hash_remove(table, item, host::removed());
        reovim_hash_may_resize(table, 0);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_hash_unlock_full(table: *mut HashTable) {
    // SAFETY: caller upholds `reovim_hash_unlock` and `reovim_hash_may_resize` contracts.
    unsafe {
        reovim_hash_unlock(table);
        reovim_hash_may_resize(table, 0);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_hash_add(table: *mut HashTable, key: *mut u8) -> i32 {
    // SAFETY: `table` and `host` are valid; `key` is a NUL-terminated string.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(key.cast()).to_bytes();
        let hash = crate::hash::hash_bytes(bytes);
        let item = reovim_hash_lookup(
            (*table).array,
            (*table).mask,
            key,
            bytes.len(),
            hash,
            host::removed(),
        );
        if (*item).is_live(host::removed()) {
            duplicate(key);
            return 0;
        }
        reovim_hash_add_item_full(table, item, key, hash);
        1
    }
}

/// # Safety
/// Native table storage and key bytes are valid.
pub unsafe fn reovim_hash_lookup_host(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    len: usize,
    hash: usize,
) -> *mut HashItem {
    // SAFETY: `host` provides the tombstone address and caller upholds `reovim_hash_lookup`.
    unsafe { reovim_hash_lookup(array, mask, key, len, hash, host::removed()) }
}

pub unsafe fn debug_results() {}

#[cfg(test)]
mod inline_compare_tests {

    use super::*;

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
            let expected = keys.iter().position(|item| {
                let n = key[..len]
                    .iter()
                    .position(|&b| b == 0)
                    .map_or(len, |z| z + 1);
                item[..n] == key[..n] && item[len] == 0
            });
            // SAFETY: `array`, `key`, and `removed` are live test buffers matching `reovim_hash_lookup`'s contract.
            let found_key = unsafe {
                let found =
                    reovim_hash_lookup(array.as_mut_ptr(), 15, key.as_ptr(), len, hash, removed);
                (*found).key
            };
            match expected {
                Some(index) => assert_eq!(found_key, keys[index].as_ptr(), "{key:?} len {len}"),
                None => assert!(
                    found_key.is_null() || found_key == removed,
                    "{key:?} len {len} must miss"
                ),
            }
        }
    }

    #[test]
    fn compute_resize_target_matches_load_and_shrink_rules() {
        // Small table with room does not resize.
        assert_eq!(compute_resize_target(16, 10, 14, true, 0), None);
        // Small table at 15 filled grows to 64 (15 * 4 = 60 -> 64).
        assert_eq!(compute_resize_target(16, 15, 15, true, 0), Some(64));
        // Small table full of tombstones compacts in place at 16.
        assert_eq!(compute_resize_target(16, 2, 15, true, 0), Some(16));
        // Large table below 2/3 filled and above 1/5 used does not resize.
        assert_eq!(compute_resize_target(64, 20, 40, false, 0), None);
        // Large table with <= 1/5 used shrinks.
        assert_eq!(compute_resize_target(64, 4, 4, false, 0), Some(16));
        // Explicit minimum respects 1.5x headroom.
        assert_eq!(compute_resize_target(16, 0, 0, true, 100), Some(256));
    }

    #[test]
    fn rehash_into_slice_drops_tombstones_and_preserves_live_entries() {
        let tombstone = 0u8;
        let removed = &raw const tombstone;
        let keys = [b"alpha\0", b"beta\0\0", b"gamma\0"];
        let mut old = [HashItem {
            hash: 0,
            key: core::ptr::null(),
        }; 16];
        // Colliding hashes + tombstone.
        old[0] = HashItem {
            hash: 42,
            key: keys[0].as_ptr(),
        };
        old[1] = HashItem {
            hash: 42,
            key: removed,
        };
        old[2] = HashItem {
            hash: 42,
            key: keys[1].as_ptr(),
        };
        old[5] = HashItem {
            hash: 99,
            key: keys[2].as_ptr(),
        };

        let mut new = [HashItem {
            hash: 0,
            key: core::ptr::null(),
        }; 32];
        rehash_into_slice(&old, &mut new, 3, removed);

        assert_eq!(new.iter().filter(|it| it.is_live(removed)).count(), 3);
        assert_eq!(new.iter().filter(|it| it.is_removed(removed)).count(), 0);
        for (k, h) in [
            (keys[0].as_ptr(), 42),
            (keys[1].as_ptr(), 42),
            (keys[2].as_ptr(), 99),
        ] {
            let idx = lookup_index_in_slice(&new, 31, h, removed, |p| p == k);
            assert_eq!(new[idx].key, k);
        }
    }

    #[test]
    fn format_duplicate_key_msg_formats_some_and_none() {
        assert_eq!(
            format_duplicate_key_msg(Some(b"foo")),
            b"E685: Internal error: hash_add(): duplicate key \"foo\""
        );
        assert_eq!(
            format_duplicate_key_msg(None),
            b"E685: Internal error: hash_add(): duplicate key \"\""
        );
    }
}
