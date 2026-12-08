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

impl MapHash {
    #[inline]
    fn needs_rehash(&self) -> bool {
        self.occupied >= self.upper
    }

    #[inline]
    fn reset_buckets_in_place(&mut self, buckets: &mut [u32]) {
        buckets.fill(0);
        self.size = 0;
        self.occupied = 0;
    }

    #[inline]
    fn finish_rehash(&mut self, num_keys: u32) {
        self.occupied = num_keys;
        self.size = num_keys;
    }

    #[inline]
    fn next_key_capacity(&self) -> u32 {
        self.capacity.wrapping_mul(2).max(8)
    }

    #[inline]
    fn next_glyph_capacity(&self) -> u32 {
        self.capacity.wrapping_mul(2).max(64).max(self.keys)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InlineKind {
    U32,
    U64,
    Bytes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IndirectKind {
    CStrPtr,
    ApiStr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyKind {
    Inline(InlineKind),
    Indirect(IndirectKind),
}

impl KeyKind {
    #[inline]
    const fn from_raw(kind: u32, size: usize) -> Self {
        match kind {
            0 if size == 4 => Self::Inline(InlineKind::U32),
            1 if size == 8 => Self::Inline(InlineKind::U64),
            2 => Self::Indirect(IndirectKind::CStrPtr),
            3 => Self::Indirect(IndirectKind::ApiStr),
            _ => Self::Inline(InlineKind::Bytes),
        }
    }
}

#[inline]
fn slot_slice(buffer: &[u8], index: u32, size: usize) -> &[u8] {
    let start = index as usize * size;
    &buffer[start..start + size]
}

/// Copies one key or value slot between non-overlapping slices.
#[inline(always)]
fn copy_slot_bytes(source: &[u8], target: &mut [u8]) {
    match source.len() {
        8 => target[..8].copy_from_slice(&source[..8]),
        4 => target[..4].copy_from_slice(&source[..4]),
        n => target[..n].copy_from_slice(source),
    }
}

#[inline]
fn move_slot_within(buffer: &mut [u8], from_index: u32, to_index: u32, size: usize) {
    let src_start = from_index as usize * size;
    let dst_start = to_index as usize * size;
    buffer.copy_within(src_start..src_start + size, dst_start);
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
fn hash_inline_key(slot: &[u8], kind: InlineKind) -> u32 {
    match kind {
        InlineKind::U32 => hash_u32(u32::from_ne_bytes(slot[..4].try_into().unwrap())),
        InlineKind::U64 => hash_u64(u64::from_ne_bytes(slot[..8].try_into().unwrap())),
        InlineKind::Bytes => {
            if slot.is_empty() {
                0
            } else {
                hash_bytes_slice(slot)
            }
        }
    }
}

#[inline]
fn equal_inline_key(a: &[u8], b: &[u8], kind: InlineKind) -> bool {
    match kind {
        InlineKind::U32 => a[..4] == b[..4],
        InlineKind::U64 => a[..8] == b[..8],
        InlineKind::Bytes => a == b,
    }
}

/// # Safety
/// `slot` must hold a valid `CStrPtr` (`*const u8` to a NUL-terminated C string)
/// or `ApiStr` (`ApiString` with `data` valid for `size` bytes when `size > 0`).
#[inline]
unsafe fn indirect_key_bytes<'a>(slot: &[u8], kind: IndirectKind) -> &'a [u8] {
    // SAFETY: Caller guarantees `slot` contains a valid pointer/slice representation for `kind`.
    unsafe {
        match kind {
            IndirectKind::CStrPtr => {
                let ptr = ptr::read_unaligned(slot.as_ptr().cast::<*const u8>());
                CStr::from_ptr(ptr.cast()).to_bytes()
            }
            IndirectKind::ApiStr => {
                let text = ptr::read_unaligned(slot.as_ptr().cast::<ApiString>());
                if text.size == 0 {
                    &[]
                } else {
                    core::slice::from_raw_parts(text.data, text.size)
                }
            }
        }
    }
}

#[inline]
fn find_bucket_with<'a>(
    buckets: &[u32],
    keys: &'a [u8],
    key: &'a [u8],
    size: usize,
    kind: KeyKind,
    put: bool,
    mut indirect: impl FnMut(&'a [u8], IndirectKind) -> &'a [u8],
) -> Result<Option<u32>, TableFull> {
    match kind {
        KeyKind::Inline(inline) => {
            let h = hash_inline_key(key, inline);
            probe_find_bucket(buckets, h, put, |entry| {
                equal_inline_key(slot_slice(keys, entry, size), key, inline)
            })
        }
        KeyKind::Indirect(ind) => {
            let query_bytes = indirect(key, ind);
            let h = hash_bytes_slice(query_bytes);
            probe_find_bucket(buckets, h, put, |entry| {
                let candidate = slot_slice(keys, entry, size);
                // Borrowed C-string/ApiString keys may be queried through their exact stored slot.
                candidate == key || indirect(candidate, ind) == query_bytes
            })
        }
    }
}

#[inline]
fn get_entry_with<'a>(
    buckets: &[u32],
    keys: &'a [u8],
    key: &'a [u8],
    size: usize,
    kind: KeyKind,
    mut indirect: impl FnMut(&'a [u8], IndirectKind) -> &'a [u8],
) -> Result<Option<u32>, TableFull> {
    if buckets.is_empty() {
        return Ok(None);
    }
    match kind {
        KeyKind::Inline(InlineKind::U32) => probe_get_u32(
            buckets,
            keys,
            u32::from_ne_bytes(key[..4].try_into().unwrap()),
        ),
        KeyKind::Inline(InlineKind::U64) => probe_get_u64(
            buckets,
            keys,
            u64::from_ne_bytes(key[..8].try_into().unwrap()),
        ),
        KeyKind::Inline(InlineKind::Bytes) => {
            let h = hash_inline_key(key, InlineKind::Bytes);
            probe_get_entry(buckets, h, |entry| slot_slice(keys, entry, size) == key)
        }
        KeyKind::Indirect(ind) => {
            let query_bytes = indirect(key, ind);
            let h = hash_bytes_slice(query_bytes);
            probe_get_entry(buckets, h, |entry| {
                let candidate = slot_slice(keys, entry, size);
                candidate == key || indirect(candidate, ind) == query_bytes
            })
        }
    }
}

fn rehash_with(
    buckets: &mut [u32],
    keys: &[u8],
    num_keys: u32,
    size: usize,
    kind: KeyKind,
    mut indirect: impl FnMut(&[u8], IndirectKind) -> &[u8],
) -> Result<(), TableFull> {
    match kind {
        KeyKind::Inline(InlineKind::U32) => rehash_u32(buckets, keys, num_keys),
        KeyKind::Inline(InlineKind::U64) => rehash_u64(buckets, keys, num_keys),
        KeyKind::Inline(InlineKind::Bytes) | KeyKind::Indirect(_) => {
            for key_idx in 0..num_keys {
                let key = slot_slice(keys, key_idx, size);
                let index = find_bucket_with(buckets, keys, key, size, kind, true, &mut indirect)?
                    .ok_or(TableFull)? as usize;
                if buckets[index] != 0 {
                    return Err(TableFull);
                }
                buckets[index] = key_idx + 1;
            }
            Ok(())
        }
    }
}

enum DeleteTarget<'a> {
    External(&'a mut [u8]),
    StoredAt(usize),
    Empty,
}

fn delete_in_slices(
    hash: &mut MapHash,
    buckets: &mut [u32],
    keys: &mut [u8],
    index: u32,
    (size, kind): (usize, KeyKind),
    target: DeleteTarget<'_>,
    mut indirect: impl FnMut(&[u8], IndirectKind) -> &[u8],
) -> Result<u32, TableFull> {
    let position = buckets[index as usize] - 1;
    buckets[index as usize] = TOMBSTONE;
    hash.keys -= 1;
    let last = hash.keys;
    match target {
        DeleteTarget::External(out) => copy_slot_bytes(slot_slice(keys, position, size), out),
        DeleteTarget::StoredAt(offset) => {
            // Native callers may pass the stored key itself as the deletion query.
            let pos_start = position as usize * size;
            if offset != pos_start {
                keys.copy_within(pos_start..pos_start + size, offset);
            }
        }
        DeleteTarget::Empty => {}
    }
    hash.size -= 1;
    if last != position {
        let replacement = find_bucket_with(
            buckets,
            keys,
            slot_slice(keys, last, size),
            size,
            kind,
            false,
            &mut indirect,
        )?
        .ok_or(TableFull)?;
        if buckets[replacement as usize] != last + 1 {
            return Err(TableFull);
        }
        buckets[replacement as usize] = position + 1;
        move_slot_within(keys, last, position, size);
    }
    Ok(position)
}

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_mh_realloc(hash: *mut MapHash, minimum: u32) {
    let buckets = next_bucket_count(minimum);
    // SAFETY: Caller grants exclusive access to `hash` and owns its previous bucket allocation.
    unsafe {
        let hash_ref = &mut *hash;
        crate::array_host::free(hash_ref.hash.cast());
        let ptr =
            crate::array_host::alloc(buckets as usize * core::mem::size_of::<u32>()).cast::<u32>();
        core::slice::from_raw_parts_mut(ptr, buckets as usize).fill(0);
        hash_ref.hash = ptr;
        hash_ref.occupied = 0;
        hash_ref.size = 0;
        hash_ref.buckets = buckets;
        hash_ref.upper = upper_bound(buckets);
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
    let key_kind = KeyKind::from_raw(kind, size);
    // SAFETY: Caller upholds `Set` layout, `key` readability, and `host` validity.
    unsafe {
        let set_ref = &*set;
        let buckets = core::slice::from_raw_parts(set_ref.hash.hash, set_ref.hash.buckets as usize);
        let keys = if set_ref.hash.keys == 0 || size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(set_ref.keys, set_ref.hash.keys as usize * size)
        };
        let key_bytes = if size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(key, size)
        };
        match find_bucket_with(buckets, keys, key_bytes, size, key_kind, put, |s, ind| {
            indirect_key_bytes(s, ind)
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
    let key_kind = KeyKind::from_raw(kind, size);
    // SAFETY: Caller upholds `Set` layout and `key` readability for `kind` and `size`.
    unsafe {
        let set_ref = &*set;
        if set_ref.hash.buckets == 0 {
            return TOMBSTONE;
        }
        let buckets = core::slice::from_raw_parts(set_ref.hash.hash, set_ref.hash.buckets as usize);
        let keys = if set_ref.hash.keys == 0 || size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(set_ref.keys, set_ref.hash.keys as usize * size)
        };
        let key_bytes = if size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(key, size)
        };
        match get_entry_with(buckets, keys, key_bytes, size, key_kind, |s, ind| {
            indirect_key_bytes(s, ind)
        }) {
            Ok(Some(pos)) => pos,
            Ok(None) => TOMBSTONE,
            Err(TableFull) => abort(),
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_mh_rehash(set: *mut Set, size: usize, kind: u32) {
    let key_kind = KeyKind::from_raw(kind, size);
    // SAFETY: Caller grants exclusive access to `set` with a freshly zeroed `buckets` array.
    unsafe {
        let set_ref = &mut *set;
        let num_keys = set_ref.hash.keys;
        let buckets =
            core::slice::from_raw_parts_mut(set_ref.hash.hash, set_ref.hash.buckets as usize);
        let keys = if num_keys == 0 || size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(set_ref.keys, num_keys as usize * size)
        };
        if rehash_with(buckets, keys, num_keys, size, key_kind, |s, ind| {
            indirect_key_bytes(s, ind)
        })
        .is_err()
        {
            abort();
        }
        set_ref.hash.finish_rehash(num_keys);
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
    let key_kind = KeyKind::from_raw(kind, size);
    // SAFETY: Caller grants exclusive access to `set`, readable `key`, and writable `status`.
    unsafe {
        let set_ref = &mut *set;
        if set_ref.hash.needs_rehash() {
            if should_grow_on_rehash(set_ref.hash.size, set_ref.hash.upper) {
                reovim_mh_realloc(&raw mut set_ref.hash, set_ref.hash.buckets.wrapping_add(1));
            } else {
                let buckets = core::slice::from_raw_parts_mut(
                    set_ref.hash.hash,
                    set_ref.hash.buckets as usize,
                );
                set_ref.hash.reset_buckets_in_place(buckets);
            }
            reovim_mh_rehash(set, size, kind);
        }
        let buckets = core::slice::from_raw_parts(set_ref.hash.hash, set_ref.hash.buckets as usize);
        let keys = if set_ref.hash.keys == 0 || size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(set_ref.keys, set_ref.hash.keys as usize * size)
        };
        let key_bytes = if size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(key, size)
        };
        let index =
            match find_bucket_with(buckets, keys, key_bytes, size, key_kind, true, |s, i| {
                indirect_key_bytes(s, i)
            }) {
                Ok(Some(idx)) => idx,
                Ok(None) | Err(TableFull) => abort(),
            };
        let slot = buckets[index as usize];
        if slot.wrapping_add(1) <= 1 {
            set_ref.hash.size += 1;
            if slot == 0 {
                set_ref.hash.occupied += 1;
            }
            let position = set_ref.hash.keys;
            set_ref.hash.keys += 1;
            if position >= set_ref.hash.capacity {
                set_ref.hash.capacity = set_ref.hash.next_key_capacity();
                set_ref.keys = crate::array_host::realloc(
                    set_ref.keys.cast(),
                    set_ref.hash.capacity as usize * size,
                )
                .cast();
                *status = 2;
            } else {
                *status = 1;
            }
            if size > 0 {
                let target = core::slice::from_raw_parts_mut(
                    set_ref.keys.add(position as usize * size),
                    size,
                );
                copy_slot_bytes(key_bytes, target);
            }
            let buckets_mut =
                core::slice::from_raw_parts_mut(set_ref.hash.hash, set_ref.hash.buckets as usize);
            buckets_mut[index as usize] = position + 1;
            position
        } else {
            *status = 0;
            let position = slot - 1;
            let stored = slot_slice(keys, position, size);
            let matches = match key_kind {
                KeyKind::Inline(inline) => equal_inline_key(stored, key_bytes, inline),
                KeyKind::Indirect(ind) => {
                    stored == key_bytes
                        || indirect_key_bytes(stored, ind) == indirect_key_bytes(key_bytes, ind)
                }
            };
            if !matches {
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
    let key_kind = KeyKind::from_raw(kind, size);
    // SAFETY: Caller upholds `Set` layout, `key` readability, and `host` validity.
    unsafe {
        let set_ref = &mut *set;
        if set_ref.hash.size == 0 {
            return TOMBSTONE;
        }
        let keys_len = set_ref.hash.keys as usize * size;
        let keys_base = set_ref.keys as usize;
        let key_addr = key as usize;
        let key_stored_offset =
            if size > 0 && (keys_base..keys_base.saturating_add(keys_len)).contains(&key_addr) {
                Some(key_addr - keys_base)
            } else {
                None
            };

        let index = {
            let buckets =
                core::slice::from_raw_parts(set_ref.hash.hash, set_ref.hash.buckets as usize);
            let keys = if keys_len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(set_ref.keys, keys_len)
            };
            let query = match key_stored_offset {
                Some(offset) => &keys[offset..offset + size],
                None if size == 0 => &[],
                None => core::slice::from_raw_parts(key, size),
            };
            match find_bucket_with(buckets, keys, query, size, key_kind, false, |s, ind| {
                indirect_key_bytes(s, ind)
            }) {
                Ok(Some(idx)) => idx,
                Ok(None) => return TOMBSTONE,
                Err(TableFull) => abort(),
            }
        };

        let buckets_mut =
            core::slice::from_raw_parts_mut(set_ref.hash.hash, set_ref.hash.buckets as usize);
        let keys_mut = if keys_len == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(set_ref.keys, keys_len)
        };
        let target = match key_stored_offset {
            Some(offset) => DeleteTarget::StoredAt(offset),
            None if size > 0 => DeleteTarget::External(core::slice::from_raw_parts_mut(key, size)),
            None => DeleteTarget::Empty,
        };
        match delete_in_slices(
            &mut set_ref.hash,
            buckets_mut,
            keys_mut,
            index,
            (size, key_kind),
            target,
            |s, ind| indirect_key_bytes(s, ind),
        ) {
            Ok(position) => position,
            Err(TableFull) => abort(),
        }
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
        let map_ref = &mut *map;
        let position = reovim_mh_get(&raw mut map_ref.set, key, key_size, kind);
        if position == TOMBSTONE {
            return ptr::null_mut();
        }
        if !key_allocation.is_null() {
            *key_allocation = map_ref.set.keys.add(position as usize * key_size);
        }
        map_ref.values.add(position as usize * value_size)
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
        let map_ref = &mut *map;
        let mut status = 0;
        let position = reovim_mh_put(&raw mut map_ref.set, key, key_size, kind, &mut status);
        if status != 0 {
            if status == 2 {
                map_ref.values = crate::array_host::realloc(
                    map_ref.values.cast(),
                    map_ref.set.hash.capacity as usize * value_size,
                )
                .cast();
            }
            if value_size > 0 {
                let initial_slice = core::slice::from_raw_parts(initial, value_size);
                let target = core::slice::from_raw_parts_mut(
                    map_ref.values.add(position as usize * value_size),
                    value_size,
                );
                copy_slot_bytes(initial_slice, target);
            }
        }
        if !new_item.is_null() {
            *new_item = status != 0;
        }
        if !key_allocation.is_null() {
            *key_allocation = map_ref.set.keys.add(position as usize * key_size);
        }
        map_ref.values.add(position as usize * value_size)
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
    // SAFETY: Caller upholds `Map` layout, key/value buffers, and `host` validity.
    unsafe {
        let map_ref = &mut *map;
        let position = reovim_mh_delete(&raw mut map_ref.set, key, key_size, kind);
        if position == TOMBSTONE {
            return;
        }
        if !key_allocation.is_null() && key_size > 0 {
            let key_slice = core::slice::from_raw_parts(key, key_size);
            let alloc_slice = core::slice::from_raw_parts_mut(key_allocation, key_size);
            copy_slot_bytes(key_slice, alloc_slice);
        }
        if value_size > 0 {
            let last = map_ref.set.hash.keys;
            let values =
                core::slice::from_raw_parts_mut(map_ref.values, (last as usize + 1) * value_size);
            let result_slice = core::slice::from_raw_parts_mut(result, value_size);
            copy_slot_bytes(slot_slice(values, position, value_size), result_slice);
            if position != last {
                move_slot_within(values, last, position, value_size);
            }
        }
    }
}
pub use reovim_map_del as map_delete;

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_mh_put_glyph(set: *mut Set, key: ApiString, status: *mut i32) -> u32 {
    // SAFETY: Caller grants exclusive access to `set`, readable `key`, and writable `status`.
    unsafe {
        let set_ref = &mut *set;
        if set_ref.hash.needs_rehash() {
            reovim_mh_realloc(&raw mut set_ref.hash, set_ref.hash.buckets.wrapping_add(1));
            let buckets =
                core::slice::from_raw_parts_mut(set_ref.hash.hash, set_ref.hash.buckets as usize);
            let keys = if set_ref.hash.keys == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(set_ref.keys, set_ref.hash.keys as usize)
            };
            if rehash_glyph(buckets, keys).is_err() {
                abort();
            }
            set_ref.hash.finish_rehash(set_ref.hash.keys);
        }
        let buckets = core::slice::from_raw_parts(set_ref.hash.hash, set_ref.hash.buckets as usize);
        let keys = if set_ref.hash.keys == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(set_ref.keys, set_ref.hash.keys as usize)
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
        let slot = buckets[index as usize];
        if slot.wrapping_add(1) <= 1 {
            set_ref.hash.size += 1;
            set_ref.hash.occupied += 1;
            let position = set_ref.hash.keys;
            set_ref.hash.keys = set_ref
                .hash
                .keys
                .wrapping_add(key.size as u32)
                .wrapping_add(1);
            if set_ref.hash.keys > set_ref.hash.capacity {
                // Native grows once and can underallocate an unusually long key.
                set_ref.hash.capacity = set_ref.hash.next_glyph_capacity();
                set_ref.keys =
                    crate::array_host::realloc(set_ref.keys.cast(), set_ref.hash.capacity as usize)
                        .cast();
                *status = 2;
            } else {
                *status = 1;
            }
            let keys_mut =
                core::slice::from_raw_parts_mut(set_ref.keys, set_ref.hash.keys as usize);
            let pos = position as usize;
            keys_mut[pos..pos + query.len()].copy_from_slice(query);
            keys_mut[pos + query.len()] = 0;
            let buckets_mut =
                core::slice::from_raw_parts_mut(set_ref.hash.hash, set_ref.hash.buckets as usize);
            buckets_mut[index as usize] = position + 1;
            position
        } else {
            *status = 0;
            slot - 1
        }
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
        let map_ref = &*map;
        let set_ref = &map_ref.set;
        if set_ref.hash.buckets == 0 {
            return ptr::null_mut();
        }
        let buckets = core::slice::from_raw_parts(set_ref.hash.hash, set_ref.hash.buckets as usize);
        let keys = if set_ref.hash.keys == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(set_ref.keys, set_ref.hash.keys as usize * 4)
        };
        let values = if set_ref.hash.keys == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(
                map_ref.values.cast::<*mut c_void>(),
                set_ref.hash.keys as usize,
            )
        };
        match probe_get_u32(buckets, keys, key as u32) {
            Ok(Some(index)) => values[index as usize],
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
        let map_ref = &mut *map;
        let index = reovim_mh_get(&raw mut map_ref.set, key, key_size, kind);
        if index == TOMBSTONE {
            initial
        } else {
            map_ref.values.add(index as usize * value_size)
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_set_destroy(set: *mut Set) {
    // SAFETY: Caller grants exclusive ownership of `set` and its backing allocations.
    unsafe {
        let set_ref = &mut *set;
        crate::array_host::free(set_ref.keys.cast());
        crate::array_host::free(set_ref.hash.hash.cast());
        set.write_bytes(0, 1);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_map_destroy(map: *mut Map) {
    // SAFETY: Caller grants exclusive ownership of `map` and its backing allocations.
    unsafe {
        let map_ref = &mut *map;
        reovim_set_destroy(&raw mut map_ref.set);
        crate::array_host::free(map_ref.values.cast());
        map_ref.values = ptr::null_mut();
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
        let set_ref = &*set;
        if set_ref.hash.buckets == 0 {
            return TOMBSTONE;
        }
        let buckets = core::slice::from_raw_parts(set_ref.hash.hash, set_ref.hash.buckets as usize);
        let keys = if set_ref.hash.keys == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(set_ref.keys, set_ref.hash.keys as usize * 4)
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

    #[test]
    fn safe_inline_keys_rehash_lookup_and_delete() {
        let mut hash = MapHash {
            buckets: 16,
            size: 3,
            occupied: 3,
            upper: upper_bound(16),
            keys: 3,
            capacity: 4,
            hash: ptr::null_mut(),
        };
        let mut buckets = [0u32; 16];
        let mut keys = [
            10, 20, 30, // key 0
            40, 50, 60, // key 1
            70, 80, 90, // key 2
        ];
        let kind = KeyKind::from_raw(4, 3);
        rehash_with(&mut buckets, &keys, 3, 3, kind, |_, _| &[]).unwrap();

        assert_eq!(
            get_entry_with(&buckets, &keys, &[40, 50, 60], 3, kind, |_, _| &[]),
            Ok(Some(1))
        );
        assert_eq!(
            get_entry_with(&buckets, &keys, &[99, 99, 99], 3, kind, |_, _| &[]),
            Ok(None)
        );

        let idx0 = find_bucket_with(&buckets, &keys, &[10, 20, 30], 3, kind, false, |_, _| &[])
            .unwrap()
            .unwrap();
        let mut deleted = [0u8; 3];
        let pos = delete_in_slices(
            &mut hash,
            &mut buckets,
            &mut keys,
            idx0,
            (3, kind),
            DeleteTarget::External(&mut deleted),
            |_, _| &[],
        )
        .unwrap();
        assert_eq!(pos, 0);
        assert_eq!(deleted, [10, 20, 30]);
        assert_eq!(hash.size, 2);
        assert_eq!(hash.keys, 2);
        assert_eq!(
            get_entry_with(&buckets, &keys[..6], &[70, 80, 90], 3, kind, |_, _| &[]),
            Ok(Some(0))
        );
        assert_eq!(
            get_entry_with(&buckets, &keys[..6], &[10, 20, 30], 3, kind, |_, _| &[]),
            Ok(None)
        );
    }

    #[test]
    fn safe_slot_copy_and_hash_metadata() {
        let mut dst4 = [0u8; 4];
        copy_slot_bytes(&[1, 2, 3, 4], &mut dst4);
        assert_eq!(dst4, [1, 2, 3, 4]);

        let mut dst8 = [0u8; 8];
        copy_slot_bytes(&[1, 2, 3, 4, 5, 6, 7, 8], &mut dst8);
        assert_eq!(dst8, [1, 2, 3, 4, 5, 6, 7, 8]);

        let mut hash = MapHash {
            buckets: 16,
            size: 12,
            occupied: 12,
            upper: 12,
            keys: 12,
            capacity: 0,
            hash: ptr::null_mut(),
        };
        assert!(hash.needs_rehash());
        assert_eq!(hash.next_key_capacity(), 8);
        hash.keys = 100;
        assert_eq!(hash.next_glyph_capacity(), 100);

        let mut buckets = [1u32, 2, 3, 4];
        hash.reset_buckets_in_place(&mut buckets);
        assert_eq!(buckets, [0, 0, 0, 0]);
        assert_eq!(hash.size, 0);
        assert_eq!(hash.occupied, 0);
        hash.finish_rehash(7);
        assert_eq!(hash.size, 7);
        assert_eq!(hash.occupied, 7);
    }
}
