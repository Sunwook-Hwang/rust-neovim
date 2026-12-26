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
    /// An unoccupied hash slot (`hash = 0, key = NULL`).
    pub const EMPTY: Self = Self {
        hash: 0,
        key: core::ptr::null(),
    };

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

/// Split `key` at its first NUL byte, returning `(prefix_before_nul, has_embedded_nul)`.
#[inline]
pub fn cstr_prefix(key: &[u8]) -> (&[u8], bool) {
    match key.iter().position(|&b| b == 0) {
        Some(z) => (&key[..z], true),
        None => (key, false),
    }
}

/// Match `item_bytes` against `key` using Neovim's
/// `strncmp(item, key, len) == 0 && item[len] == 0` semantics.
#[inline]
pub fn strncmp_key_matches(item_bytes: &[u8], key: &[u8]) -> bool {
    let (prefix, has_nul) = cstr_prefix(key);
    let (item_cstr, _) = cstr_prefix(item_bytes);
    if item_cstr != prefix {
        return false;
    }
    !has_nul || item_bytes.get(key.len()) == Some(&0)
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

impl HashTable {
    /// A table without slots; see [`Self::start`].
    pub const EMPTY: Self = Self {
        mask: 0,
        used: 0,
        filled: 0,
        changed: 0,
        locked: 0,
        array: core::ptr::null_mut(),
        smallarray: [HashItem::EMPTY; 16],
    };

    /// Makes this an empty table that uses its own 16 slots, and so has to stay where it is. What
    /// it had before is forgotten, not released.
    #[inline]
    pub fn start(&mut self) {
        *self = Self::EMPTY;
        self.use_own_slots();
    }

    /// Makes a table that is still [`Self::EMPTY`] use its own 16 slots, now that it is where it
    /// stays.
    #[inline]
    pub fn use_own_slots(&mut self) {
        self.array = self.smallarray.as_mut_ptr();
        self.mask = self.smallarray.len() - 1;
    }

    /// Returns `true` when `array` points to the inline `smallarray` buffer.
    #[inline]
    pub fn is_small(&self) -> bool {
        core::ptr::eq(self.array, self.smallarray.as_ptr())
    }

    /// Increment the table's nested resize lock.
    #[inline]
    pub fn lock(&mut self) {
        self.locked = self.locked.wrapping_add(1);
    }

    /// Release one resize lock.
    #[inline]
    pub fn unlock(&mut self) {
        self.locked -= 1;
    }

    /// Starts again without entries, once the entries and an array on the heap are released. Whoever
    /// walks over the table still has the lock and sees that the table changed.
    #[inline]
    pub fn start_again(&mut self) {
        if self.filled == 0 && self.is_small() {
            return;
        }
        self.smallarray.fill(HashItem::EMPTY);
        self.used = 0;
        let small_ptr = self.smallarray.as_mut_ptr();
        self.finish_resize(small_ptr, 16);
    }

    /// Update counters after writing a key into an empty (`was_empty`) or tombstone slot.
    #[inline]
    pub fn record_add(&mut self, was_empty: bool) {
        self.used += 1;
        self.changed = self.changed.wrapping_add(1);
        if was_empty {
            self.filled += 1;
        }
    }

    /// Update counters after replacing a live slot's key with the tombstone.
    #[inline]
    pub fn record_remove(&mut self) {
        self.used -= 1;
        self.changed = self.changed.wrapping_add(1);
    }

    /// Record the backing array and reset counters after rehashing into `new_size` slots.
    #[inline]
    pub fn finish_resize(&mut self, new_array: *mut HashItem, new_size: usize) {
        self.array = new_array;
        self.mask = new_size - 1;
        self.filled = self.used;
        self.changed = self.changed.wrapping_add(1);
    }

    /// Compact live entries in `smallarray` in place to clear tombstones.
    pub fn compact_small(&mut self, removed: *const u8) {
        let saved = self.smallarray;
        self.smallarray.fill(HashItem::EMPTY);
        rehash_into_slice(&saved, &mut self.smallarray, self.used, removed);
        let small_ptr = self.smallarray.as_mut_ptr();
        self.finish_resize(small_ptr, 16);
    }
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

/// Increment the table's nested resize lock.
///
/// # Safety
/// `table` must point to a writable, initialized C hash table.
pub unsafe fn reovim_hash_lock(table: *mut HashTable) {
    // SAFETY: the caller guarantees writable initialized storage.
    unsafe { (*table).lock() }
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
            let key_bytes = if len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(key, len)
            };
            let (prefix, has_nul) = cstr_prefix(key_bytes);
            // A key that is shorter ends at its NUL: no byte of `prefix` is one.
            let same = prefix
                .iter()
                .enumerate()
                .all(|(i, b)| *item_key.add(i) == *b);
            if !same || *item_key.add(prefix.len()) != 0 {
                return false;
            }
            !has_nul || *item_key.add(len) == 0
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
fn duplicate(key: Option<&[u8]>) {
    crate::upcalls::siemsg(&format_duplicate_key_msg(key));
}

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_hash_clear(table: *mut HashTable) {
    // SAFETY: `table` is an initialized `HashTable`; heap arrays are freed via `xfree`.
    unsafe {
        let table = &*table;
        if !table.is_small() {
            crate::allocation::xfree(table.array.cast());
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_hash_may_resize(table: *mut HashTable, minimum: usize) {
    // SAFETY: `table` is exclusively owned, initialized, and its backing array has `mask + 1` slots.
    unsafe {
        let table = &mut *table;
        if table.locked > 0 {
            return;
        }
        let old_size = table.mask + 1;
        let is_small = table.is_small();
        let Some(new_size) =
            compute_resize_target(old_size, table.used, table.filled, is_small, minimum)
        else {
            return;
        };
        if new_size == 16 {
            if is_small {
                table.compact_small(host::removed());
                return;
            }
            let old_array = table.array;
            let old_slots = core::slice::from_raw_parts(old_array, old_size);
            table.smallarray.fill(HashItem::EMPTY);
            rehash_into_slice(
                old_slots,
                &mut table.smallarray,
                table.used,
                host::removed(),
            );
            crate::allocation::xfree(old_array.cast());
            let small_ptr = table.smallarray.as_mut_ptr();
            table.finish_resize(small_ptr, 16);
            return;
        }
        let new_ptr = crate::allocation::xcalloc(new_size, core::mem::size_of::<HashItem>())
            .cast::<HashItem>();
        let new_slots = core::slice::from_raw_parts_mut(new_ptr, new_size);
        if is_small {
            rehash_into_slice(&table.smallarray, new_slots, table.used, host::removed());
        } else {
            let old_array = table.array;
            let old_slots = core::slice::from_raw_parts(old_array, old_size);
            rehash_into_slice(old_slots, new_slots, table.used, host::removed());
            crate::allocation::xfree(old_array.cast());
        }
        table.finish_resize(new_ptr, new_size);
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
    // SAFETY: caller upholds `table`/`item` validity and `reovim_hash_may_resize` contract;
    // slot writes finish before borrowing `&mut HashTable` so embedded `smallarray` slots never alias.
    unsafe {
        let was_empty = (*item).key.is_null();
        (*item).key = key;
        (*item).hash = hash;
        (*table).record_add(was_empty);
        reovim_hash_may_resize(table, 0);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_hash_remove_full(table: *mut HashTable, item: *mut HashItem) {
    // SAFETY: caller upholds `table`/`item` validity and `reovim_hash_may_resize` contract;
    // slot write finishes before borrowing `&mut HashTable` so embedded `smallarray` slots never alias.
    unsafe {
        (*item).key = host::removed();
        (*table).record_remove();
        reovim_hash_may_resize(table, 0);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_hash_unlock_full(table: *mut HashTable) {
    // SAFETY: caller guarantees a balanced lock, writable storage, and `reovim_hash_may_resize` contract.
    unsafe {
        (*table).unlock();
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
            duplicate(Some(bytes));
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

pub fn debug_results() {}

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
        let mut array = vec![HashItem::EMPTY; 16];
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
            let slot_idx = lookup_index_in_slice(&array, 15, hash, removed, |item_key| {
                let item_bytes = keys
                    .iter()
                    .find(|k| k.as_ptr() == item_key)
                    .expect("live test key");
                strncmp_key_matches(*item_bytes, &key[..len])
            });
            let found_key = array[slot_idx].key;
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
        let mut old = [HashItem::EMPTY; 16];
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

        let mut new = [HashItem::EMPTY; 32];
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

    #[test]
    fn strncmp_key_matches_handles_prefixes_and_embedded_nuls() {
        assert!(strncmp_key_matches(b"abc\0", b"abc"));
        assert!(!strncmp_key_matches(b"abcd\0", b"abc"));
        assert!(!strncmp_key_matches(b"ab\0", b"abc"));
        assert!(strncmp_key_matches(b"ab\0\0\0", b"ab\0x"));
        assert!(!strncmp_key_matches(b"ab\0\0y", b"ab\0x"));
        assert!(!strncmp_key_matches(b"ab\0", b"ab\0x"));
        assert!(strncmp_key_matches(b"\0", b""));
    }

    #[test]
    fn hashtable_lock_unlock_and_compact_small_are_safe() {
        let tombstone = 0u8;
        let removed = &raw const tombstone;
        let mut table = HashTable {
            mask: 15,
            used: 1,
            filled: 2,
            changed: 0,
            locked: 0,
            array: core::ptr::null_mut(),
            smallarray: [HashItem::EMPTY; 16],
        };
        table.array = table.smallarray.as_mut_ptr();
        assert!(table.is_small());

        table.lock();
        assert_eq!(table.locked, 1);
        table.unlock();
        assert_eq!(table.locked, 0);

        let key = b"alpha\0";
        table.smallarray[3] = HashItem {
            hash: 3,
            key: key.as_ptr(),
        };
        table.smallarray[4] = HashItem {
            hash: 4,
            key: removed,
        };
        table.compact_small(removed);

        assert!(table.is_small());
        assert_eq!(table.filled, 1);
        assert_eq!(table.changed, 1);
        assert_eq!(
            table
                .smallarray
                .iter()
                .filter(|it| it.is_removed(removed))
                .count(),
            0
        );
        assert_eq!(table.smallarray[3].key, key.as_ptr());

        table.record_add(true);
        assert_eq!((table.used, table.filled, table.changed), (2, 2, 2));
        table.record_add(false);
        assert_eq!((table.used, table.filled, table.changed), (3, 2, 3));
        table.record_remove();
        assert_eq!((table.used, table.filled, table.changed), (2, 2, 4));
    }
}
