//! Native map layouts with probing, ownership and rehashing performed in Rust.
use crate::decoration::ApiString;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
const TOMBSTONE: u32 = u32::MAX;
#[repr(C)]
pub struct MapHash {
    pub buckets: u32,
    pub size: u32,
    pub occupied: u32,
    pub upper: u32,
    pub keys: u32,
    pub capacity: u32,
    pub hash: *mut u32,
}
#[repr(C)]
pub struct Set {
    pub hash: MapHash,
    pub keys: *mut u8,
}
#[repr(C)]
pub struct Map {
    pub set: Set,
    pub values: *mut u8,
}

use crate::ffi::libc_ext::abort;
/// Marker error returned when open-addressing probing visits every bucket without finding a slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableFull;

/// Copies one key or value slot. Integer and pointer slots are copied inline instead of
/// through an out-of-line `memmove`; the full slot is read before it is written.
#[inline(always)]
unsafe fn copy_slot(source: *const u8, target: *mut u8, size: usize) {
    // SAFETY: Caller guarantees `source` and `target` are valid for `size` bytes (may overlap).
    unsafe {
        match size {
            8 => target
                .cast::<u64>()
                .write_unaligned(source.cast::<u64>().read_unaligned()),
            4 => target
                .cast::<u32>()
                .write_unaligned(source.cast::<u32>().read_unaligned()),
            _ => ptr::copy(source, target, size),
        }
    }
}

/// Identity hash for 32-bit integer keys.
#[inline]
pub fn hash_u32(value: u32) -> u32 {
    value
}

/// Bit-mixing hash for 64-bit integer keys.
#[inline]
pub fn hash_u64(value: u64) -> u32 {
    ((value >> 33) ^ value ^ (value << 11)) as u32
}

/// Round `minimum` up to a power-of-two bucket count (at least 16).
#[inline]
pub fn next_bucket_count(minimum: u32) -> u32 {
    let mut buckets = minimum.max(16).wrapping_sub(1);
    buckets |= buckets >> 1;
    buckets |= buckets >> 2;
    buckets |= buckets >> 4;
    buckets |= buckets >> 8;
    buckets |= buckets >> 16;
    buckets.wrapping_add(1)
}

/// Maximum occupied bucket threshold (~77% load factor) for `buckets`.
#[inline]
pub fn upper_bound(buckets: u32) -> u32 {
    (buckets as f64 * 0.77 + 0.5) as u32
}

/// Returns `true` when rehashing should allocate a larger bucket array rather than compacting in place.
#[inline]
pub fn should_grow_on_rehash(size: u32, upper: u32) -> bool {
    (size as f64) >= (upper as f64) * 0.9
}

#[inline]
fn read_u32_slot(keys: &[u8], entry: u32) -> u32 {
    let start = entry as usize * 4;
    u32::from_ne_bytes(keys[start..start + 4].try_into().unwrap())
}

#[inline]
fn read_u64_slot(keys: &[u8], entry: u32) -> u64 {
    let start = entry as usize * 8;
    u64::from_ne_bytes(keys[start..start + 8].try_into().unwrap())
}

/// Quadratic-probing bucket search over a power-of-two `buckets` slice.
///
/// Bucket values: `0` = empty, `u32::MAX` (`TOMBSTONE`) = deleted, `entry + 1` = live key `entry`.
/// When `put` is `false`, returns `Ok(None)` on miss; when `put` is `true`, returns `Ok(Some(site))`
/// pointing to either the matching bucket or the insertion site (reusing the first tombstone).
#[inline]
pub fn probe_find_bucket(
    buckets: &[u32],
    hash: u32,
    put: bool,
    mut matches: impl FnMut(u32) -> bool,
) -> Result<Option<u32>, TableFull> {
    let mask = (buckets.len() as u32).wrapping_sub(1);
    let mut step = 0u32;
    let mut index = hash & mask;
    let last = index;
    let mut site = if put { last } else { TOMBSTONE };
    while buckets[index as usize] != 0 {
        let entry = buckets[index as usize];
        if entry == TOMBSTONE {
            if site == last {
                site = index;
            }
        } else if matches(entry - 1) {
            return Ok(Some(index));
        }
        step = step.wrapping_add(1);
        index = index.wrapping_add(step) & mask;
        if index == last {
            return Err(TableFull);
        }
    }
    if site == last {
        site = index;
    }
    if !put && site == TOMBSTONE {
        Ok(None)
    } else {
        Ok(Some(site))
    }
}

/// Quadratic-probing lookup returning the 0-based key entry index (`bucket_value - 1`), if present.
#[inline]
pub fn probe_get_entry(
    buckets: &[u32],
    hash: u32,
    mut matches: impl FnMut(u32) -> bool,
) -> Result<Option<u32>, TableFull> {
    let mask = (buckets.len() as u32).wrapping_sub(1);
    let mut step = 0u32;
    let mut index = hash & mask;
    let first = index;
    loop {
        let entry = buckets[index as usize];
        if entry == 0 {
            return Ok(None);
        }
        if entry != TOMBSTONE && matches(entry - 1) {
            return Ok(Some(entry - 1));
        }
        step = step.wrapping_add(1);
        index = index.wrapping_add(step) & mask;
        if index == first {
            return Err(TableFull);
        }
    }
}

/// Safe `u32` key lookup over bucket and key-byte slices.
#[inline]
pub fn probe_get_u32(buckets: &[u32], keys: &[u8], key: u32) -> Result<Option<u32>, TableFull> {
    probe_get_entry(buckets, hash_u32(key), |entry| {
        read_u32_slot(keys, entry) == key
    })
}

/// Safe `u64` key lookup over bucket and key-byte slices.
#[inline]
pub fn probe_get_u64(buckets: &[u32], keys: &[u8], key: u64) -> Result<Option<u32>, TableFull> {
    probe_get_entry(buckets, hash_u64(key), |entry| {
        read_u64_slot(keys, entry) == key
    })
}

/// Safe `u32` insertion-bucket search over bucket and key-byte slices.
#[inline]
pub fn probe_put_u32(buckets: &[u32], keys: &[u8], key: u32) -> Result<u32, TableFull> {
    probe_find_bucket(buckets, hash_u32(key), true, |entry| {
        read_u32_slot(keys, entry) == key
    })?
    .ok_or(TableFull)
}

/// Safe `u64` insertion-bucket search over bucket and key-byte slices.
#[inline]
pub fn probe_put_u64(buckets: &[u32], keys: &[u8], key: u64) -> Result<u32, TableFull> {
    probe_find_bucket(buckets, hash_u64(key), true, |entry| {
        read_u64_slot(keys, entry) == key
    })?
    .ok_or(TableFull)
}

/// Rehash `num_keys` tightly packed `u32` keys into a zeroed `buckets` slice.
pub fn rehash_u32(buckets: &mut [u32], keys: &[u8], num_keys: u32) -> Result<(), TableFull> {
    for key_idx in 0..num_keys {
        let k = read_u32_slot(keys, key_idx);
        let index = probe_put_u32(buckets, keys, k)? as usize;
        if buckets[index] != 0 {
            return Err(TableFull);
        }
        buckets[index] = key_idx + 1;
    }
    Ok(())
}

/// Rehash `num_keys` tightly packed `u64` keys into a zeroed `buckets` slice.
pub fn rehash_u64(buckets: &mut [u32], keys: &[u8], num_keys: u32) -> Result<(), TableFull> {
    for key_idx in 0..num_keys {
        let k = read_u64_slot(keys, key_idx);
        let index = probe_put_u64(buckets, keys, k)? as usize;
        if buckets[index] != 0 {
            return Err(TableFull);
        }
        buckets[index] = key_idx + 1;
    }
    Ok(())
}

/// Safe glyph-table bucket lookup over `buckets` and a flat NUL-terminated `keys` byte pool.
#[inline]
pub fn probe_glyph_bucket(
    buckets: &[u32],
    keys: &[u8],
    query: &[u8],
    put: bool,
) -> Result<Option<u32>, TableFull> {
    let hash = if query.is_empty() {
        0
    } else {
        hash_bytes_slice(query)
    };
    probe_find_bucket(buckets, hash, put, |offset| {
        let tail = &keys[offset as usize..];
        let stored_len = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
        stored_len == query.len() && &tail[..stored_len] == query
    })
}

/// Rehash all NUL-terminated glyph strings in `keys` into a zeroed `buckets` slice.
pub fn rehash_glyph(buckets: &mut [u32], keys: &[u8]) -> Result<(), TableFull> {
    let mut offset = 0usize;
    while offset < keys.len() {
        let tail = &keys[offset..];
        let length = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
        let query = &tail[..length];
        let index = probe_glyph_bucket(buckets, keys, query, true)?.ok_or(TableFull)? as usize;
        if buckets[index] != 0 {
            return Err(TableFull);
        }
        buckets[index] = offset as u32 + 1;
        offset = offset.wrapping_add(length).wrapping_add(1);
    }
    Ok(())
}
#[inline]
fn hash_bytes_slice(bytes: &[u8]) -> u32 {
    if bytes.len() < 4 {
        return match bytes.len() {
            0 => 0,
            1 => u32::from(bytes[0]),
            2 => u32::from(bytes[0])
                .wrapping_mul(31)
                .wrapping_add(u32::from(bytes[1])),
            _ => u32::from(bytes[0])
                .wrapping_mul(961)
                .wrapping_add(u32::from(bytes[1]).wrapping_mul(31))
                .wrapping_add(u32::from(bytes[2])),
        };
    }
    let mut hash = 0u32;
    let (chunks, tail) = bytes.as_chunks::<4>();
    for chunk in chunks {
        hash = hash
            .wrapping_mul(923521)
            .wrapping_add(u32::from(chunk[0]).wrapping_mul(29791))
            .wrapping_add(u32::from(chunk[1]).wrapping_mul(961))
            .wrapping_add(u32::from(chunk[2]).wrapping_mul(31))
            .wrapping_add(u32::from(chunk[3]));
    }
    for &b in tail {
        hash = hash.wrapping_mul(31).wrapping_add(u32::from(b));
    }
    hash
}
#[inline]
unsafe fn key_hash(key: *const u8, size: usize, kind: u32) -> u32 {
    // SAFETY: Caller guarantees `key` points to a valid key representation for `kind` and `size`.
    unsafe {
        match kind {
            0 => hash_u32(ptr::read_unaligned(key.cast::<u32>())),
            1 => hash_u64(ptr::read_unaligned(key.cast::<u64>())),
            2 => {
                let text = ptr::read_unaligned(key.cast::<*const u8>());
                hash_bytes_slice(CStr::from_ptr(text.cast()).to_bytes())
            }
            3 => {
                let text = ptr::read_unaligned(key.cast::<ApiString>());
                if text.size == 0 {
                    0
                } else {
                    hash_bytes_slice(core::slice::from_raw_parts(text.data, text.size))
                }
            }
            _ => {
                if size == 0 {
                    0
                } else {
                    hash_bytes_slice(core::slice::from_raw_parts(key, size))
                }
            }
        }
    }
}
#[inline]
unsafe fn key_equal(a: *const u8, b: *const u8, size: usize, kind: u32) -> bool {
    // SAFETY: Caller guarantees `a` and `b` point to valid key representations for `kind` and `size`.
    unsafe {
        if kind == 0 && size == 4 {
            return ptr::read_unaligned(a.cast::<u32>()) == ptr::read_unaligned(b.cast::<u32>());
        }
        if kind == 1 && size == 8 {
            return ptr::read_unaligned(a.cast::<u64>()) == ptr::read_unaligned(b.cast::<u64>());
        }
        let (left, right, length) = match kind {
            2 => {
                let left = ptr::read_unaligned(a.cast::<*const u8>());
                let right = ptr::read_unaligned(b.cast::<*const u8>());
                // Borrowed keys may be queried through their exact stored pointer.
                // This identity is checked only within the current lookup.
                if left == right {
                    return true;
                }
                return CStr::from_ptr(left.cast()) == CStr::from_ptr(right.cast());
            }
            3 => {
                let left = ptr::read_unaligned(a.cast::<ApiString>());
                let right = ptr::read_unaligned(b.cast::<ApiString>());
                if left.size != right.size {
                    return false;
                }
                (left.data.cast_const(), right.data.cast_const(), left.size)
            }
            _ => (a, b, size),
        };
        if length == 0 {
            return true;
        }
        core::slice::from_raw_parts(left, length) == core::slice::from_raw_parts(right, length)
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_mh_realloc(hash: *mut MapHash, minimum: u32) {
    let buckets = next_bucket_count(minimum);
    // SAFETY: Caller grants exclusive access to `hash` and owns its previous bucket allocation.
    unsafe {
        crate::array_host::free((*hash).hash.cast());
        (*hash).hash =
            crate::array_host::alloc(buckets as usize * core::mem::size_of::<u32>()).cast();
        (*hash).hash.write_bytes(0, buckets as usize);
        (*hash).occupied = 0;
        (*hash).size = 0;
        (*hash).buckets = buckets;
        (*hash).upper = upper_bound(buckets);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_mh_clear(hash: *mut MapHash) {
    // SAFETY: Caller grants exclusive access to `hash`; when non-null, `hash` has `buckets` entries.
    unsafe {
        if !(*hash).hash.is_null() {
            (*hash).hash.write_bytes(0, (*hash).buckets as usize);
            (*hash).size = 0;
            (*hash).occupied = 0;
            (*hash).keys = 0;
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[inline]
pub unsafe fn reovim_mh_find_bucket(
    set: *mut Set,
    key: *const u8,
    size: usize,
    kind: u32,
    put: bool,
) -> u32 {
    // SAFETY: caller upholds `Set` layout, `key` readability, and `host` validity.
    unsafe {
        let buckets = core::slice::from_raw_parts((*set).hash.hash, (*set).hash.buckets as usize);
        let h = key_hash(key, size, kind);
        match probe_find_bucket(buckets, h, put, |entry| {
            key_equal((*set).keys.add(entry as usize * size), key, size, kind)
        }) {
            Ok(Some(idx)) => idx,
            Ok(None) => TOMBSTONE,
            Err(TableFull) => abort(),
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_mh_get(set: *mut Set, key: *const u8, size: usize, kind: u32) -> u32 {
    // SAFETY: caller upholds `Set` layout and `key` readability for `kind` and `size`.
    unsafe {
        if (*set).hash.buckets == 0 {
            return TOMBSTONE;
        }
        let buckets = core::slice::from_raw_parts((*set).hash.hash, (*set).hash.buckets as usize);
        if kind == 0 && size == 4 {
            let keys = if (*set).hash.keys == 0 {
                &[]
            } else {
                core::slice::from_raw_parts((*set).keys, (*set).hash.keys as usize * 4)
            };
            return match probe_get_u32(buckets, keys, ptr::read_unaligned(key.cast::<u32>())) {
                Ok(Some(pos)) => pos,
                Ok(None) => TOMBSTONE,
                Err(TableFull) => abort(),
            };
        }
        if kind == 1 && size == 8 {
            let keys = if (*set).hash.keys == 0 {
                &[]
            } else {
                core::slice::from_raw_parts((*set).keys, (*set).hash.keys as usize * 8)
            };
            return match probe_get_u64(buckets, keys, ptr::read_unaligned(key.cast::<u64>())) {
                Ok(Some(pos)) => pos,
                Ok(None) => TOMBSTONE,
                Err(TableFull) => abort(),
            };
        }
        let index = reovim_mh_find_bucket(set, key, size, kind, false);
        if index == TOMBSTONE {
            TOMBSTONE
        } else {
            buckets[index as usize] - 1
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_mh_rehash(set: *mut Set, size: usize, kind: u32) {
    // SAFETY: caller grants exclusive access to `set` with a freshly zeroed `buckets` array.
    unsafe {
        let num_keys = (*set).hash.keys;
        if kind == 1 && size == 8 {
            let buckets =
                core::slice::from_raw_parts_mut((*set).hash.hash, (*set).hash.buckets as usize);
            let keys = if num_keys == 0 {
                &[]
            } else {
                core::slice::from_raw_parts((*set).keys, num_keys as usize * 8)
            };
            if rehash_u64(buckets, keys, num_keys).is_err() {
                abort();
            }
        } else if kind == 0 && size == 4 {
            let buckets =
                core::slice::from_raw_parts_mut((*set).hash.hash, (*set).hash.buckets as usize);
            let keys = if num_keys == 0 {
                &[]
            } else {
                core::slice::from_raw_parts((*set).keys, num_keys as usize * 4)
            };
            if rehash_u32(buckets, keys, num_keys).is_err() {
                abort();
            }
        } else {
            for key in 0..num_keys {
                let index = reovim_mh_find_bucket(
                    set,
                    (*set).keys.add(key as usize * size),
                    size,
                    kind,
                    true,
                );
                let slot = (*set).hash.hash.add(index as usize);
                if *slot != 0 {
                    abort();
                }
                *slot = key + 1;
            }
        }
        (*set).hash.occupied = num_keys;
        (*set).hash.size = num_keys;
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_mh_put(
    set: *mut Set,
    key: *const u8,
    size: usize,
    kind: u32,
    status: *mut i32,
) -> u32 {
    // SAFETY: caller grants exclusive access to `set`, readable `key`, and writable `status`.
    unsafe {
        let hash = ptr::addr_of_mut!((*set).hash);
        if (*hash).occupied >= (*hash).upper {
            if should_grow_on_rehash((*hash).size, (*hash).upper) {
                reovim_mh_realloc(hash, (*hash).buckets.wrapping_add(1));
            } else {
                (*hash).hash.write_bytes(0, (*hash).buckets as usize);
                (*hash).size = 0;
                (*hash).occupied = 0;
            }
            reovim_mh_rehash(set, size, kind);
        }
        let index = if kind == 1 && size == 8 {
            let buckets = core::slice::from_raw_parts((*hash).hash, (*hash).buckets as usize);
            let keys = if (*hash).keys == 0 {
                &[]
            } else {
                core::slice::from_raw_parts((*set).keys, (*hash).keys as usize * 8)
            };
            match probe_put_u64(buckets, keys, ptr::read_unaligned(key.cast::<u64>())) {
                Ok(idx) => idx,
                Err(TableFull) => abort(),
            }
        } else if kind == 0 && size == 4 {
            let buckets = core::slice::from_raw_parts((*hash).hash, (*hash).buckets as usize);
            let keys = if (*hash).keys == 0 {
                &[]
            } else {
                core::slice::from_raw_parts((*set).keys, (*hash).keys as usize * 4)
            };
            match probe_put_u32(buckets, keys, ptr::read_unaligned(key.cast::<u32>())) {
                Ok(idx) => idx,
                Err(TableFull) => abort(),
            }
        } else {
            reovim_mh_find_bucket(set, key, size, kind, true)
        };
        let slot = (*hash).hash.add(index as usize);
        if (*slot).wrapping_add(1) <= 1 {
            (*hash).size += 1;
            if *slot == 0 {
                (*hash).occupied += 1;
            }
            let position = (*hash).keys;
            (*hash).keys += 1;
            if position >= (*hash).capacity {
                (*hash).capacity = (*hash).capacity.wrapping_mul(2).max(8);
                (*set).keys = crate::array_host::realloc(
                    (*set).keys.cast(),
                    (*hash).capacity as usize * size,
                )
                .cast();
                *status = 2;
            } else {
                *status = 1;
            }
            copy_slot(key, (*set).keys.add(position as usize * size), size);
            *slot = position + 1;
            position
        } else {
            *status = 0;
            let position = *slot - 1;
            if !key_equal((*set).keys.add(position as usize * size), key, size, kind) {
                abort();
            }
            position
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[inline]
pub unsafe fn reovim_mh_delete(set: *mut Set, key: *mut u8, size: usize, kind: u32) -> u32 {
    // SAFETY: caller upholds `Set` layout, `key` readability, and `host` validity.
    unsafe {
        if (*set).hash.size == 0 {
            return TOMBSTONE;
        }
        let index = reovim_mh_find_bucket(set, key, size, kind, false);
        if index == TOMBSTONE {
            return TOMBSTONE;
        }
        let position = *(*set).hash.hash.add(index as usize) - 1;
        *(*set).hash.hash.add(index as usize) = TOMBSTONE;
        (*set).hash.keys -= 1;
        let last = (*set).hash.keys;
        // Native callers may pass the stored key itself as the deletion query.
        copy_slot((*set).keys.add(position as usize * size), key, size);
        (*set).hash.size -= 1;
        if last != position {
            let source = (*set).keys.add(last as usize * size);
            let replacement = reovim_mh_find_bucket(set, source, size, kind, false);
            let slot = (*set).hash.hash.add(replacement as usize);
            if *slot != last + 1 {
                abort();
            }
            *slot = position + 1;
            copy_slot(source, (*set).keys.add(position as usize * size), size);
        }
        position
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_map_ref(
    map: *mut Map,
    key: *const u8,
    key_size: usize,
    kind: u32,
    value_size: usize,
    key_allocation: *mut *mut u8,
) -> *mut u8 {
    // SAFETY: Caller upholds `Map` layout, key readability, and optional `key_allocation` writability.
    unsafe {
        let position = reovim_mh_get(ptr::addr_of_mut!((*map).set), key, key_size, kind);
        if position == TOMBSTONE {
            return ptr::null_mut();
        }
        if !key_allocation.is_null() {
            *key_allocation = (*map).set.keys.add(position as usize * key_size);
        }
        (*map).values.add(position as usize * value_size)
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[allow(clippy::too_many_arguments)]
pub unsafe fn reovim_map_put_ref(
    map: *mut Map,
    key: *const u8,
    key_size: usize,
    kind: u32,
    value_size: usize,
    initial: *const u8,
    key_allocation: *mut *mut u8,
    new_item: *mut bool,
) -> *mut u8 {
    // SAFETY: Caller grants exclusive access to `map` and valid key/value/output pointers.
    unsafe {
        let mut status = 0;
        let position = reovim_mh_put(
            ptr::addr_of_mut!((*map).set),
            key,
            key_size,
            kind,
            &mut status,
        );
        if status != 0 {
            if status == 2 {
                (*map).values = crate::array_host::realloc(
                    (*map).values.cast(),
                    (*map).set.hash.capacity as usize * value_size,
                )
                .cast();
            }
            copy_slot(
                initial,
                (*map).values.add(position as usize * value_size),
                value_size,
            );
        }
        if !new_item.is_null() {
            *new_item = status != 0;
        }
        if !key_allocation.is_null() {
            *key_allocation = (*map).set.keys.add(position as usize * key_size);
        }
        (*map).values.add(position as usize * value_size)
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[allow(clippy::too_many_arguments)]
#[inline]
pub unsafe fn reovim_map_del(
    map: *mut Map,
    key: *mut u8,
    key_size: usize,
    kind: u32,
    value_size: usize,
    result: *mut u8,
    key_allocation: *mut u8,
) {
    // SAFETY: caller upholds `Map` layout, key/value buffers, and `host` validity.
    unsafe {
        let position = reovim_mh_delete(ptr::addr_of_mut!((*map).set), key, key_size, kind);
        if position == TOMBSTONE {
            return;
        }
        if !key_allocation.is_null() {
            copy_slot(key, key_allocation, key_size);
        }
        copy_slot(
            (*map).values.add(position as usize * value_size),
            result,
            value_size,
        );
        if position != (*map).set.hash.keys {
            copy_slot(
                (*map)
                    .values
                    .add((*map).set.hash.keys as usize * value_size),
                (*map).values.add(position as usize * value_size),
                value_size,
            );
        }
    }
}
pub use reovim_map_del as map_delete;

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_mh_put_glyph(set: *mut Set, key: ApiString, status: *mut i32) -> u32 {
    // SAFETY: Caller grants exclusive access to `set`, readable `key`, and writable `status`.
    unsafe {
        let hash = ptr::addr_of_mut!((*set).hash);
        if (*hash).occupied >= (*hash).upper {
            reovim_mh_realloc(hash, (*hash).buckets.wrapping_add(1));
            let buckets = core::slice::from_raw_parts_mut((*hash).hash, (*hash).buckets as usize);
            let keys = if (*hash).keys == 0 {
                &[]
            } else {
                core::slice::from_raw_parts((*set).keys, (*hash).keys as usize)
            };
            if rehash_glyph(buckets, keys).is_err() {
                abort();
            }
            (*hash).occupied = (*hash).keys;
            (*hash).size = (*hash).keys;
        }
        let buckets = core::slice::from_raw_parts((*hash).hash, (*hash).buckets as usize);
        let keys = if (*hash).keys == 0 {
            &[]
        } else {
            core::slice::from_raw_parts((*set).keys, (*hash).keys as usize)
        };
        let query = if key.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(key.data, key.size)
        };
        let index = match probe_glyph_bucket(buckets, keys, query, true) {
            Ok(Some(idx)) => idx,
            Ok(None) | Err(TableFull) => abort(),
        };
        let slot = (*hash).hash.add(index as usize);
        if (*slot).wrapping_add(1) <= 1 {
            (*hash).size += 1;
            (*hash).occupied += 1;
            let position = (*hash).keys;
            (*hash).keys = (*hash).keys.wrapping_add(key.size as u32).wrapping_add(1);
            if (*hash).keys > (*hash).capacity {
                (*hash).capacity = (*hash).capacity.wrapping_mul(2).max(64);
                // Native grows once and can underallocate an unusually long key.
                (*hash).capacity = (*hash).capacity.max((*hash).keys);
                (*set).keys =
                    crate::array_host::realloc((*set).keys.cast(), (*hash).capacity as usize)
                        .cast();
                *status = 2;
            } else {
                *status = 1;
            }
            ptr::copy_nonoverlapping(key.data, (*set).keys.add(position as usize), key.size);
            *(*set).keys.add(position as usize + key.size) = 0;
            *slot = position + 1;
            position
        } else {
            *status = 0;

            *slot - 1
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_pmap_del2(map: *mut Map, key: *const u8) {
    // SAFETY: Caller grants exclusive access to `map` with heap-allocated pointer keys and values.
    unsafe {
        let mut key = key;
        let mut allocated = ptr::null_mut::<c_void>();
        let mut value = ptr::null_mut::<c_void>();
        reovim_map_del(
            map,
            ptr::addr_of_mut!(key).cast(),
            core::mem::size_of::<*const u8>(),
            2,
            core::mem::size_of::<*mut c_void>(),
            ptr::addr_of_mut!(value).cast(),
            ptr::addr_of_mut!(allocated).cast(),
        );
        crate::array_host::free(allocated);
        crate::array_host::free(value);
    }
}

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_set_put(
    set: *mut Set,
    key: *const u8,
    size: usize,
    kind: u32,
    key_alloc: *mut *mut u8,
) -> bool {
    // SAFETY: Caller grants exclusive access to `set`, readable `key`, and optional writable `key_alloc`.
    unsafe {
        let mut status = 0;
        let index = reovim_mh_put(set, key, size, kind, &mut status);
        if !key_alloc.is_null() {
            *key_alloc = (*set).keys.add(index as usize * size);
        }
        status != 0
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_set_has(set: *mut Set, key: *const u8, size: usize, kind: u32) -> bool {
    // SAFETY: Caller upholds `reovim_mh_get`'s table and key readability contract.
    unsafe { reovim_mh_get(set, key, size, kind) != TOMBSTONE }
}
/// Pointer lookup under an `int` key, as `pmap_get(int)` does through `reovim_map_get`.
///
/// # Safety
/// `map` is a live `PMap(int)`.
// Kept out of line so handle 0 (the current buffer, window or tab page) stays inlined in callers.
#[inline(never)]
pub unsafe fn pmap_get_int(map: *mut Map, key: i32) -> *mut c_void {
    // SAFETY: `map` is a live `PMap(int)` with valid `hash`, `keys`, and `values` arrays.
    unsafe {
        let set = ptr::addr_of!((*map).set);
        if (*set).hash.buckets == 0 {
            return ptr::null_mut();
        }
        let buckets = core::slice::from_raw_parts((*set).hash.hash, (*set).hash.buckets as usize);
        let keys = if (*set).hash.keys == 0 {
            &[]
        } else {
            core::slice::from_raw_parts((*set).keys, (*set).hash.keys as usize * 4)
        };
        match probe_get_u32(buckets, keys, key as u32) {
            Ok(Some(index)) => *(*map).values.cast::<*mut c_void>().add(index as usize),
            Ok(None) => ptr::null_mut(),
            Err(TableFull) => abort(),
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_map_get(
    map: *mut Map,
    key: *const u8,
    key_size: usize,
    kind: u32,
    value_size: usize,
    initial: *const u8,
) -> *const u8 {
    // SAFETY: Caller upholds `Map` layout and `key` readability.
    unsafe {
        let index = reovim_mh_get(ptr::addr_of_mut!((*map).set), key, key_size, kind);
        if index == TOMBSTONE {
            initial
        } else {
            (*map).values.add(index as usize * value_size)
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_set_destroy(set: *mut Set) {
    // SAFETY: Caller grants exclusive ownership of `set` and its backing allocations.
    unsafe {
        crate::array_host::free((*set).keys.cast());
        crate::array_host::free((*set).hash.hash.cast());
        set.write_bytes(0, 1);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_map_destroy(map: *mut Map) {
    // SAFETY: Caller grants exclusive ownership of `map` and its backing allocations.
    unsafe {
        reovim_set_destroy(ptr::addr_of_mut!((*map).set));
        crate::array_host::free((*map).values.cast());
        (*map).values = ptr::null_mut();
    }
}

crate::foundations::layout!(
    reovim_foundations_maps_layout,
    MapHash {
        buckets,
        size,
        occupied,
        upper,
        keys,
        capacity,
        hash
    },
    Set { hash, keys },
    Map { set, values }
);

/// # Safety
/// `set` has the Native uint32/int key layout and remains live for this lookup.
pub unsafe fn reovim_mh_get_u32(set: *const Set, key: u32) -> u32 {
    // SAFETY: `set` has valid power-of-two `buckets` and `keys` arrays for `u32` keys.
    unsafe {
        if (*set).hash.buckets == 0 {
            return TOMBSTONE;
        }
        let buckets = core::slice::from_raw_parts((*set).hash.hash, (*set).hash.buckets as usize);
        let keys = if (*set).hash.keys == 0 {
            &[]
        } else {
            core::slice::from_raw_parts((*set).keys, (*set).hash.keys as usize * 4)
        };
        match probe_get_u32(buckets, keys, key) {
            Ok(Some(pos)) => pos,
            Ok(None) => TOMBSTONE,
            Err(TableFull) => abort(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_sizing_and_load_thresholds() {
        assert_eq!(next_bucket_count(0), 16);
        assert_eq!(next_bucket_count(16), 16);
        assert_eq!(next_bucket_count(17), 32);
        assert_eq!(next_bucket_count(33), 64);
        assert_eq!(upper_bound(16), 12);
        assert!(should_grow_on_rehash(11, 12));
        assert!(!should_grow_on_rehash(10, 12));
    }

    #[test]
    fn probe_and_rehash_u32_and_u64() {
        let mut buckets = [0u32; 16];
        let vals32: [u32; 4] = [1, 17, 33, 49]; // all collide mod 16
        let mut keys32 = Vec::new();
        for &v in &vals32 {
            keys32.extend_from_slice(&v.to_ne_bytes());
        }
        rehash_u32(&mut buckets, &keys32, vals32.len() as u32).unwrap();
        for (i, &v) in vals32.iter().enumerate() {
            assert_eq!(probe_get_u32(&buckets, &keys32, v), Ok(Some(i as u32)));
        }
        assert_eq!(probe_get_u32(&buckets, &keys32, 65), Ok(None));

        // Tombstone reuse on put
        let b_idx = probe_put_u32(&buckets, &keys32, 17).unwrap() as usize;
        buckets[b_idx] = TOMBSTONE;
        assert_eq!(probe_get_u32(&buckets, &keys32, 33), Ok(Some(2)));
        assert_eq!(probe_put_u32(&buckets, &keys32, 65), Ok(b_idx as u32));

        // u64 rehash and lookup
        let mut buckets64 = [0u32; 16];
        let vals64: [u64; 3] = [0x1234_5678_9abc_def0, 42, u64::MAX];
        let mut keys64 = Vec::new();
        for &v in &vals64 {
            keys64.extend_from_slice(&v.to_ne_bytes());
        }
        rehash_u64(&mut buckets64, &keys64, vals64.len() as u32).unwrap();
        for (i, &v) in vals64.iter().enumerate() {
            assert_eq!(probe_get_u64(&buckets64, &keys64, v), Ok(Some(i as u32)));
        }
        assert_eq!(probe_get_u64(&buckets64, &keys64, 99), Ok(None));
    }

    #[test]
    fn glyph_rehash_and_lookup() {
        let pool = b"a\0\xe2\x9c\x93\0long-glyph-sequence\0";
        let mut buckets = [0u32; 16];
        rehash_glyph(&mut buckets, pool).unwrap();

        let idx_a = probe_glyph_bucket(&buckets, pool, b"a", false)
            .unwrap()
            .unwrap();
        assert_eq!(buckets[idx_a as usize] - 1, 0);

        let idx_check = probe_glyph_bucket(&buckets, pool, "\u{2713}".as_bytes(), false)
            .unwrap()
            .unwrap();
        assert_eq!(buckets[idx_check as usize] - 1, 2);

        let idx_long = probe_glyph_bucket(&buckets, pool, b"long-glyph-sequence", false)
            .unwrap()
            .unwrap();
        assert_eq!(buckets[idx_long as usize] - 1, 6);

        assert_eq!(
            probe_glyph_bucket(&buckets, pool, b"missing", false),
            Ok(None)
        );
        assert_eq!(probe_glyph_bucket(&buckets, pool, b"long", false), Ok(None));
    }
}
