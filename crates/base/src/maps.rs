//! Native map layouts with probing, ownership and rehashing performed in Rust.
use crate::cstr_arg::CStrArg;
use crate::decoration::ApiString;
use crate::heap_text::{Allocation, HeapSlice};
use core::{cell::Cell, ffi::c_void, marker::PhantomData, mem::MaybeUninit, ptr};
const TOMBSTONE: u32 = u32::MAX;
#[repr(C)]
pub struct MapHash {
    buckets: u32,
    size: u32,
    occupied: u32,
    upper: u32,
    keys: u32,
    capacity: u32,
    hash: Option<Allocation>,
}
#[repr(C)]
pub struct Set<K = u8> {
    hash: MapHash,
    keys: Option<Allocation>,
    of: PhantomData<K>,
}
#[repr(C)]
pub struct Map<K = u8, V = u8> {
    set: Set<K>,
    values: Option<Allocation>,
    of: PhantomData<V>,
}

/// `cstr_t` key: the table keeps the pointer, so the text has to stay. Safe Rust only has texts for that
/// which stay for good; a C caller keeps each one that it puts until it is deleted.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct CStrKey(pub CStrArg<'static>);

impl CStrKey {
    #[inline]
    fn as_bytes(&self) -> &[u8] {
        self.0.text().to_bytes()
    }
}

/// Validated `ApiString` key with the exact C ABI of `ApiString` (`{ *mut u8, usize }`).
///
/// Safe Rust can only construct keys backed by `'static` slices. A C caller hands over a `String`, which
/// has `size` readable bytes, and keeps each one that it puts until it is deleted.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct ValidApiString(ApiString);

impl ValidApiString {
    #[inline]
    pub const fn from_static(bytes: &'static [u8]) -> Self {
        Self(ApiString {
            data: bytes.as_ptr().cast_mut(),
            size: bytes.len(),
        })
    }

    #[inline]
    pub const fn into_raw(self) -> ApiString {
        self.0
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        if self.0.size == 0 {
            &[]
        } else {
            // SAFETY: `ValidApiString` invariants guarantee `data` is readable for `size` bytes.
            unsafe { core::slice::from_raw_parts(self.0.data, self.0.size) }
        }
    }
}

/// Typed key hashing and equality matching Neovim's `map_defs.h` `REOVIM_KEY_KIND` classes.
pub trait MapKey: Copy {
    fn hash_key(&self) -> u32;
    fn eq_key(&self, other: &Self) -> bool;
}

impl MapKey for i32 {
    #[inline]
    fn hash_key(&self) -> u32 {
        hash_u32(*self as u32)
    }

    #[inline]
    fn eq_key(&self, other: &Self) -> bool {
        *self == *other
    }
}

impl MapKey for u32 {
    #[inline]
    fn hash_key(&self) -> u32 {
        hash_u32(*self)
    }

    #[inline]
    fn eq_key(&self, other: &Self) -> bool {
        *self == *other
    }
}

impl MapKey for u64 {
    #[inline]
    fn hash_key(&self) -> u32 {
        hash_u64(*self)
    }

    #[inline]
    fn eq_key(&self, other: &Self) -> bool {
        *self == *other
    }
}

impl MapKey for i64 {
    #[inline]
    fn hash_key(&self) -> u32 {
        hash_u64(*self as u64)
    }

    #[inline]
    fn eq_key(&self, other: &Self) -> bool {
        *self == *other
    }
}

impl MapKey for *mut c_void {
    #[inline]
    fn hash_key(&self) -> u32 {
        #[cfg(target_pointer_width = "64")]
        {
            hash_u64(self.addr() as u64)
        }
        #[cfg(not(target_pointer_width = "64"))]
        {
            hash_u32(self.addr() as u32)
        }
    }

    #[inline]
    fn eq_key(&self, other: &Self) -> bool {
        ptr::eq(*self, *other)
    }
}

impl MapKey for CStrKey {
    #[inline]
    fn hash_key(&self) -> u32 {
        hash_bytes_slice(self.as_bytes())
    }

    #[inline]
    fn eq_key(&self, other: &Self) -> bool {
        ptr::eq(self.0.as_ptr(), other.0.as_ptr()) || self.as_bytes() == other.as_bytes()
    }
}

impl MapKey for ValidApiString {
    #[inline]
    fn hash_key(&self) -> u32 {
        hash_bytes_slice(self.as_bytes())
    }

    #[inline]
    fn eq_key(&self, other: &Self) -> bool {
        (ptr::eq(self.0.data, other.0.data) && self.0.size == other.0.size)
            || self.as_bytes() == other.as_bytes()
    }
}

/// Borrowed lookup query for a `Set<K>`/`Map<K, V>` (e.g. `CStrArg<'_>` for `CStrKey`).
pub trait MapQuery<K: MapKey> {
    fn hash_query(&self) -> u32;
    fn matches_stored(&self, stored: &K) -> bool;
}

impl<K: MapKey> MapQuery<K> for K {
    #[inline]
    fn hash_query(&self) -> u32 {
        self.hash_key()
    }

    #[inline]
    fn matches_stored(&self, stored: &K) -> bool {
        stored.eq_key(self)
    }
}

impl MapQuery<CStrKey> for CStrArg<'_> {
    #[inline]
    fn hash_query(&self) -> u32 {
        hash_bytes_slice(self.text().to_bytes())
    }

    #[inline]
    fn matches_stored(&self, stored: &CStrKey) -> bool {
        ptr::eq(stored.0.as_ptr(), self.as_ptr()) || stored.as_bytes() == self.text().to_bytes()
    }
}

use std::process::abort;
/// Marker error returned when open-addressing probing visits every bucket without finding a slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableFull;

impl MapHash {
    #[inline]
    fn needs_rehash(&self) -> bool {
        self.occupied >= self.upper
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

    fn realloc_buckets(&mut self, minimum: u32) {
        let count = next_bucket_count(minimum);
        let mut buckets: HeapSlice<u32> = HeapSlice::NONE;
        buckets.append(count as usize, |spare| spare.fill_with(0));
        self.hash = buckets.into_allocation();
        self.occupied = 0;
        self.size = 0;
        self.buckets = count;
        self.upper = upper_bound(count);
    }

    /// Runs `call` with the buckets, which are out of the record meanwhile.
    #[inline]
    fn with_buckets<R>(&mut self, call: impl FnOnce(&mut Self, &mut [u32]) -> R) -> R {
        // SAFETY: the table has memory for `buckets` of them, all written when it was made.
        let mut buckets = unsafe { HeapSlice::from_parts(self.hash.take(), self.buckets as usize) };
        let result = call(self, buckets.as_mut_slice());
        self.hash = buckets.into_allocation();
        result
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
pub fn hash_bytes_slice(bytes: &[u8]) -> u32 {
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
fn find_bucket_typed<K: MapKey>(
    buckets: &[u32],
    keys: &[Cell<K>],
    query: &impl MapQuery<K>,
    put: bool,
) -> Result<Option<u32>, TableFull> {
    if buckets.is_empty() {
        return Ok(None);
    }
    let h = query.hash_query();
    probe_find_bucket(buckets, h, put, |entry| {
        query.matches_stored(&keys[entry as usize].get())
    })
}

#[inline]
fn get_entry_typed<K: MapKey>(
    buckets: &[u32],
    keys: &[Cell<K>],
    query: &impl MapQuery<K>,
) -> Result<Option<u32>, TableFull> {
    if buckets.is_empty() {
        return Ok(None);
    }
    let h = query.hash_query();
    probe_get_entry(buckets, h, |entry| {
        query.matches_stored(&keys[entry as usize].get())
    })
}

fn rehash_typed<K: MapKey>(buckets: &mut [u32], keys: &[Cell<K>]) -> Result<(), TableFull> {
    for (key_idx, key) in keys.iter().enumerate() {
        let index = find_bucket_typed(buckets, keys, &key.get(), true)?.ok_or(TableFull)? as usize;
        if buckets[index] != 0 {
            return Err(TableFull);
        }
        buckets[index] = key_idx as u32 + 1;
    }
    Ok(())
}

/// Deletes the key of the bucket `index` and stores it in `deleted`, which may be one of `keys`. The last
/// key takes its place. Returns the place.
fn delete_in_typed_slices<K: MapKey>(
    hash: &mut MapHash,
    buckets: &mut [u32],
    keys: &[Cell<K>],
    index: u32,
    deleted: &Cell<K>,
) -> Result<u32, TableFull> {
    let position = buckets[index as usize] - 1;
    buckets[index as usize] = TOMBSTONE;
    hash.keys -= 1;
    let last = hash.keys;
    deleted.set(keys[position as usize].get());
    hash.size -= 1;
    if last != position {
        let moved = &keys[last as usize];
        let replacement =
            find_bucket_typed(buckets, keys, &moved.get(), false)?.ok_or(TableFull)?;
        if buckets[replacement as usize] != last + 1 {
            return Err(TableFull);
        }
        buckets[replacement as usize] = position + 1;
        keys[position as usize].set(moved.get());
    }
    Ok(position)
}

#[inline]
fn pop_typed_value<V: Copy>(values: &mut [V], position: u32, last: u32) -> V {
    let result = values[position as usize];
    if position != last {
        values[position as usize] = values[last as usize];
    }
    result
}

impl<K> Default for Set<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K> Set<K> {
    /// Empty `Set` matching C's `SET_INIT`.
    pub const fn new() -> Self {
        Self {
            hash: MapHash {
                buckets: 0,
                size: 0,
                occupied: 0,
                upper: 0,
                keys: 0,
                capacity: 0,
                hash: None,
            },
            keys: None,
            of: PhantomData,
        }
    }

    /// Moves the memory of the keys out. They are cells: a C caller may hand over the address of one.
    #[inline]
    fn take_keys(&mut self) -> HeapSlice<Cell<K>> {
        // SAFETY: `push_key` wrote all `capacity` slots when it made them.
        unsafe { HeapSlice::from_parts(self.keys.take(), self.hash.capacity as usize) }
    }

    /// Runs `call` with the buckets and the keys, which are out of the record meanwhile.
    #[inline]
    fn with_arrays<R>(
        &mut self,
        call: impl FnOnce(&mut MapHash, &mut [u32], &[Cell<K>]) -> R,
    ) -> R {
        let keys = self.take_keys();
        let result = self
            .hash
            .with_buckets(|hash, buckets| call(hash, buckets, keys.as_slice()));
        self.keys = keys.into_allocation();
        result
    }

    /// The address of the key at `position`.
    fn key_address(&mut self, position: u32) -> *mut K {
        self.with_arrays(|_, _, keys| keys[position as usize].as_ptr())
    }
}

impl<K: MapKey> Set<K> {
    #[inline]
    pub fn find_bucket(&mut self, query: impl MapQuery<K>, put: bool) -> u32 {
        self.with_arrays(
            |_, buckets, keys| match find_bucket_typed(buckets, keys, &query, put) {
                Ok(Some(idx)) => idx,
                Ok(None) => TOMBSTONE,
                Err(TableFull) => abort(),
            },
        )
    }

    #[inline]
    pub fn get(&mut self, query: impl MapQuery<K>) -> u32 {
        self.with_arrays(
            |_, buckets, keys| match get_entry_typed(buckets, keys, &query) {
                Ok(Some(pos)) => pos,
                Ok(None) => TOMBSTONE,
                Err(TableFull) => abort(),
            },
        )
    }

    pub fn rehash(&mut self) {
        self.with_arrays(|hash, buckets, keys| {
            let num_keys = hash.keys;
            if rehash_typed(buckets, &keys[..num_keys as usize]).is_err() {
                abort();
            }
            hash.finish_rehash(num_keys);
        });
    }

    /// Adds `key` behind the others. Also tells whether their memory grew, to `hash.capacity`.
    fn push_key(&mut self, key: K) -> (u32, bool) {
        let position = self.hash.keys;
        let before = self.hash.capacity;
        let mut keys = self.take_keys();
        let grew = position >= before;
        if grew {
            self.hash.capacity = self.hash.next_key_capacity();
            let added = (self.hash.capacity - before) as usize;
            keys.append(added, |spare| {
                (0..added).for_each(|_| spare.push(Cell::new(key)));
            });
        }
        keys.as_slice()[position as usize].set(key);
        self.keys = keys.into_allocation();
        self.hash.keys = position + 1;
        (position, grew)
    }

    fn put_with_status(&mut self, key: K) -> (u32, i32) {
        if self.hash.needs_rehash() {
            if should_grow_on_rehash(self.hash.size, self.hash.upper) {
                let minimum = self.hash.buckets.wrapping_add(1);
                self.hash.realloc_buckets(minimum);
            } else {
                self.hash.with_buckets(|hash, buckets| {
                    buckets.fill(0);
                    hash.size = 0;
                    hash.occupied = 0;
                });
            }
            self.rehash();
        }
        let (index, slot) = self.with_arrays(|_, buckets, keys| {
            let index = match find_bucket_typed(buckets, keys, &key, true) {
                Ok(Some(idx)) => idx,
                Ok(None) | Err(TableFull) => abort(),
            };
            let slot = buckets[index as usize];
            if slot != 0 && slot != TOMBSTONE && !keys[slot as usize - 1].get().eq_key(&key) {
                abort();
            }
            (index, slot)
        });
        if slot == 0 || slot == TOMBSTONE {
            self.hash.size += 1;
            if slot == 0 {
                self.hash.occupied += 1;
            }
            let (position, grew) = self.push_key(key);
            self.hash
                .with_buckets(|_, buckets| buckets[index as usize] = position + 1);
            (position, if grew { 2 } else { 1 })
        } else {
            (slot - 1, 0)
        }
    }

    pub fn put(&mut self, key: K, status: Option<&mut MaybeUninit<i32>>) -> u32 {
        let (position, code) = self.put_with_status(key);
        if let Some(out) = status {
            out.write(code);
        }
        position
    }

    /// Deletes the entry that `query` finds and stores its key in `deleted`, which may be a key of the
    /// set. Returns the place of the entry, `u32::MAX` when there is none.
    fn delete_query(&mut self, query: impl MapQuery<K>, deleted: &Cell<K>) -> u32 {
        self.with_arrays(|hash, buckets, keys| {
            let index = match find_bucket_typed(buckets, keys, &query, false) {
                Ok(Some(idx)) => idx,
                Ok(None) => return TOMBSTONE,
                Err(TableFull) => abort(),
            };
            match delete_in_typed_slices(hash, buckets, keys, index, deleted) {
                Ok(position) => position,
                Err(TableFull) => abort(),
            }
        })
    }

    /// Deletes the entry of the key in `key` and stores the key of the set there (`mh_delete_*`). `key`
    /// may be a key of the set, and is not looked at when the set is empty.
    pub fn delete(&mut self, key: Option<&Cell<K>>) -> u32 {
        if self.hash.size == 0 {
            return TOMBSTONE;
        }
        let Some(key) = key else { abort() };
        self.delete_query(key.get(), key)
    }
}

impl<K, V> Default for Map<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> Map<K, V> {
    /// Empty `Map` matching C's `MAP_INIT`.
    pub const fn new() -> Self {
        Self {
            set: Set::new(),
            values: None,
            of: PhantomData,
        }
    }

    /// Moves the memory of the values out.
    #[inline]
    fn take_values(&mut self) -> HeapSlice<V> {
        // SAFETY: there is a slot for each one of a key, and `put_ref` wrote all when it made them.
        unsafe { HeapSlice::from_parts(self.values.take(), self.set.hash.capacity as usize) }
    }

    /// The address of the value at `position`.
    fn value_address(&mut self, position: u32) -> *mut V {
        let mut values = self.take_values();
        let value = &raw mut values.as_mut_slice()[position as usize];
        self.values = values.into_allocation();
        value
    }
}

impl<K: MapKey, V: Copy> Map<K, V> {
    pub fn get_ref(&mut self, query: impl MapQuery<K>) -> Option<(*mut K, *mut V)> {
        let position = self.set.get(query);
        (position != TOMBSTONE)
            .then(|| (self.set.key_address(position), self.value_address(position)))
    }

    pub fn put_ref(&mut self, key: K, initial: V) -> (*mut K, *mut V, bool) {
        let mut values = self.take_values();
        let (position, status) = self.set.put_with_status(key);
        if status != 0 {
            let added = self.set.hash.capacity as usize - values.len();
            if added != 0 {
                values.append(added, |spare| spare.fill_with(initial));
            }
            values.as_mut_slice()[position as usize] = initial;
        }
        self.values = values.into_allocation();
        (
            self.set.key_address(position),
            self.value_address(position),
            status != 0,
        )
    }

    pub fn delete(&mut self, query: impl MapQuery<K>, initial: V) -> (V, Option<K>) {
        if self.set.hash.size == 0 {
            return (initial, None);
        }
        let deleted = Cell::new(self.set.with_arrays(|_, _, keys| keys[0].get()));
        let position = self.set.delete_query(query, &deleted);
        if position == TOMBSTONE {
            return (initial, None);
        }
        let mut values = self.take_values();
        let value = pop_typed_value(values.as_mut_slice(), position, self.set.hash.keys);
        self.values = values.into_allocation();
        (value, Some(deleted.get()))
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

const _: () = {
    assert!(core::mem::size_of::<Set<u64>>() == core::mem::size_of::<Set>());
    assert!(core::mem::size_of::<Map<u64, u64>>() == core::mem::size_of::<Map>());
    assert!(core::mem::size_of::<CStrKey>() == core::mem::size_of::<*const u8>());
    assert!(core::mem::size_of::<ValidApiString>() == core::mem::size_of::<ApiString>());
};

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
    fn safe_typed_keys_rehash_lookup_and_delete() {
        let mut hash = Set::<i32>::new().hash;
        (hash.size, hash.keys) = (3, 3);
        let mut buckets = [0u32; 16];
        let keys = [10i32, 40, 70].map(Cell::new);
        rehash_typed(&mut buckets, &keys).unwrap();

        assert_eq!(get_entry_typed(&buckets, &keys, &40i32), Ok(Some(1)));
        assert_eq!(get_entry_typed(&buckets, &keys, &99i32), Ok(None));

        let idx0 = find_bucket_typed(&buckets, &keys, &10i32, false)
            .unwrap()
            .unwrap();
        // As in C, the key to delete may be the one in the table.
        let position = delete_in_typed_slices(&mut hash, &mut buckets, &keys, idx0, &keys[1]);
        assert_eq!(position, Ok(0));
        assert_eq!((hash.size, hash.keys), (2, 2));
        assert_eq!(keys.each_ref().map(Cell::get), [70, 10, 70]);
        assert_eq!(get_entry_typed(&buckets, &keys[..2], &70i32), Ok(Some(0)));
        assert_eq!(get_entry_typed(&buckets, &keys[..2], &99i32), Ok(None));
    }

    #[test]
    fn a_set_grows_and_deletes() {
        let mut set = Set::<u64>::new();
        assert_eq!(set.get(1u64), TOMBSTONE);
        assert_eq!(set.delete(None), TOMBSTONE);
        let mut status = MaybeUninit::new(-1);
        for key in 0..100 {
            assert_eq!(u64::from(set.put(key, Some(&mut status))), key);
        }
        assert_eq!(set.put(7, Some(&mut status)), 7);
        assert_eq!(set.delete(Some(&Cell::new(7))), 7);
        assert_eq!(
            (set.get(7u64), set.get(99u64), set.get(98u64)),
            (TOMBSTONE, 7, 98)
        );
        assert_eq!(
            (set.hash.size, set.hash.keys, set.hash.capacity),
            (99, 99, 128)
        );
        for key in 0..100 {
            set.delete(Some(&Cell::new(key)));
        }
        assert_eq!((set.hash.size, set.hash.keys), (0, 0));
        assert_eq!(set.put(5, None), 0);
    }

    #[test]
    fn a_map_keeps_the_values_at_their_keys() {
        let mut map = Map::<CStrKey, usize>::new();
        let names = [
            c"a", c"bb", c"ccc", c"dddd", c"e", c"f", c"g", c"h", c"i", c"j",
        ];
        for name in names {
            let (_, value, new) = map.put_ref(CStrKey(CStrArg::new(name)), 0);
            assert!(new && !value.is_null());
        }
        for (i, name) in names.iter().enumerate() {
            let position = map.set.get(CStrArg::new(name));
            let mut values = map.take_values();
            values.as_mut_slice()[position as usize] = i;
            map.values = values.into_allocation();
        }
        assert!(!map.put_ref(CStrKey(CStrArg::new(names[3])), 9).2);
        assert!(map.get_ref(CStrArg::new(c"k")).is_none());
        for (i, name) in names.iter().enumerate() {
            let (value, key) = map.delete(CStrArg::new(name), 99);
            assert_eq!(value, i);
            assert!(key.is_some_and(|key| key.as_bytes() == name.to_bytes()));
            assert_eq!(map.delete(CStrArg::new(name), 99).0, 99);
        }
    }

    #[test]
    fn safe_cstr_and_value_pop_helpers() {
        let keys = [c"alpha", c"beta"].map(|key| Cell::new(CStrKey(CStrArg::new(key))));
        let mut buckets = [0u32; 16];
        rehash_typed(&mut buckets, &keys).unwrap();
        assert_eq!(
            get_entry_typed(&buckets, &keys, &CStrArg::new(c"beta")),
            Ok(Some(1))
        );
        assert_eq!(
            get_entry_typed(&buckets, &keys, &CStrArg::new(c"gamma")),
            Ok(None)
        );

        let mut values = [10i32, 20, 30];
        let popped = pop_typed_value(&mut values, 0, 2);
        assert_eq!(popped, 10);
        assert_eq!(&values[..2], &[30, 20]);

        let mut hash = MapHash {
            buckets: 16,
            size: 12,
            occupied: 12,
            upper: 12,
            keys: 12,
            capacity: 0,
            hash: None,
        };
        assert!(hash.needs_rehash());
        assert_eq!(hash.next_key_capacity(), 8);
        hash.finish_rehash(7);
        assert_eq!(hash.size, 7);
        assert_eq!(hash.occupied, 7);
    }
}
