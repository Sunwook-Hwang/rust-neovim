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
    unsafe { lookup::<false>(array, mask, key, len, hash, removed, core::ptr::null()) }
}

unsafe fn lookup<const DEBUG: bool>(
    array: *mut HashItem,
    mask: usize,
    key: *const u8,
    len: usize,
    hash: usize,
    removed: *const u8,
    debug: *const HashDebug,
) -> *mut HashItem {
    // SAFETY: the caller supplies the array, live strings and tombstone.
    // Use raw pointers throughout; the table's ownership remains in C.
    unsafe {
        if DEBUG {
            *(*debug).lookups = (*(*debug).lookups).wrapping_add(1);
        }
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
            if DEBUG {
                *(*debug).perturbs = (*(*debug).perturbs).wrapping_add(1);
            }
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
#[unsafe(no_mangle)]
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

/// Allocation and diagnostics for the native dictionary table.
#[repr(C)]
pub struct HashDebug {
    pub lookups: *mut u64,
    pub perturbs: *mut u64,
    pub diagnose: unsafe extern "C" fn(i32),
    pub print: unsafe extern "C" fn(i64, i64, i64),
}
#[repr(C)]
pub struct HashHost {
    pub calloc: unsafe extern "C" fn(usize, usize) -> *mut core::ffi::c_void,
    pub free: unsafe extern "C" fn(*mut core::ffi::c_void),
    pub duplicate: unsafe extern "C" fn(*const u8),
    pub removed: *const u8,
    pub debug: *const HashDebug,
}

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_clear(table: *mut HashTable, host: *const HashHost) {
    unsafe {
        let h = &*host;
        if (*table).array != core::ptr::addr_of_mut!((*table).smallarray).cast() {
            (h.free)((*table).array.cast());
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(no_mangle)]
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
            if !key.is_null() && key != h.removed {
                (h.free)(key.sub(offset as usize).cast_mut().cast());
                remaining -= 1;
            }
            item = item.add(1);
        }
        reovim_hash_clear(table, h);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(no_mangle)]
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
        if !h.debug.is_null() {
            let d = &*h.debug;
            if (*table).used > (*table).filled {
                (d.diagnose)(0);
            }
            if (*table).filled > (*table).mask {
                (d.diagnose)(1);
            }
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
            (h.calloc)(new_size, core::mem::size_of::<HashItem>()).cast::<HashItem>()
        };
        let mask = new_size - 1;
        let mut remaining = (*table).used;
        let mut item = old;
        while remaining != 0 {
            if !(*item).key.is_null() && (*item).key != h.removed {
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
            (h.free)((*table).array.cast());
        }
        (*table).array = new;
        (*table).mask = mask;
        (*table).filled = (*table).used;
        (*table).changed = (*table).changed.wrapping_add(1);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_remove_full(
    table: *mut HashTable,
    item: *mut HashItem,
    host: *const HashHost,
) {
    unsafe {
        let h = &*host;
        reovim_hash_remove(table, item, h.removed);
        reovim_hash_may_resize(table, 0, h);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_unlock_full(table: *mut HashTable, host: *const HashHost) {
    unsafe {
        let h = &*host;
        reovim_hash_unlock(table);
        reovim_hash_may_resize(table, 0, h);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_add(
    table: *mut HashTable,
    key: *mut u8,
    host: *const HashHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let (hash, length) = key_hash_len(key);
        let item = reovim_hash_lookup_host((*table).array, (*table).mask, key, length, hash, h);
        if !(*item).key.is_null() && (*item).key != h.removed {
            (h.duplicate)(key);
            return 0;
        }
        reovim_hash_add_item_full(table, item, key, hash, h);
        1
    }
}

/// # Safety
/// Native table storage, key bytes and optional exclusive debug counters are valid.
#[unsafe(no_mangle)]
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
        if h.debug.is_null() {
            lookup::<false>(array, mask, key, len, hash, h.removed, h.debug)
        } else {
            lookup::<true>(array, mask, key, len, hash, h.removed, h.debug)
        }
    }
}
/// # Safety
/// The optional debug state contains exclusive initialized counters and output service.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_debug_results(host: *const HashHost) {
    unsafe {
        let d = (*host).debug;
        if d.is_null() {
            return;
        }
        let d = &*d;
        let lookups = *d.lookups;
        let perturbs = *d.perturbs;
        (d.print)(
            lookups as i64,
            perturbs as i64,
            perturbs.wrapping_mul(100).checked_div(lookups).unwrap_or(0) as i64,
        );
    }
}

pub(crate) unsafe fn debug_results() {
    unsafe { reovim_hash_debug_results((*crate::diff::var_runtime_host()).hash) }
}
/// # Safety
/// Host is the native hash host with its stable tombstone address.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_key_removed(host: *const HashHost) -> *const u8 {
    unsafe { (*host).removed }
}

crate::foundations::layout!(
    reovim_foundations_hashtab_layout,
    HashHost {
        calloc,
        free,
        duplicate,
        removed,
        debug
    },
    HashDebug {
        lookups,
        perturbs,
        diagnose,
        print
    },
    HashTable {
        mask,
        used,
        filled,
        changed,
        locked,
        array,
        smallarray
    },
    HashItem { hash, key }
);
