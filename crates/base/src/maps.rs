//! Native map layouts with probing, ownership and rehashing performed in Rust.
use crate::cstr_arg::CStrArg;
use crate::decoration::ApiString;
use core::{
    ffi::{CStr, c_char, c_void},
    mem::MaybeUninit,
    ptr::{self, NonNull},
};
const TOMBSTONE: u32 = u32::MAX;
#[repr(C)]
pub struct MapHash {
    buckets: u32,
    size: u32,
    occupied: u32,
    upper: u32,
    keys: u32,
    capacity: u32,
    hash: *mut u32,
}
#[repr(C)]
pub struct Set<K = u8> {
    hash: MapHash,
    keys: *mut K,
}
#[repr(C)]
pub struct Map<K = u8, V = u8> {
    set: Set<K>,
    values: *mut V,
}

/// Borrowed NUL-terminated C string key with the exact C ABI of `const char *`.
///
/// Safe Rust can only construct keys backed by `'static` C strings; C callers across the ABI
/// keep each inserted string alive while it remains in the `Set`/`Map`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct CStrKey(NonNull<c_char>);

impl CStrKey {
    #[inline]
    pub const fn from_static(text: &'static CStr) -> Self {
        // SAFETY-FREE: `CStr::as_ptr` is guaranteed non-null.
        Self(NonNull::new(text.as_ptr().cast_mut()).expect("CStr pointer is non-null"))
    }

    #[inline]
    pub const fn as_ptr(self) -> *const c_char {
        self.0.as_ptr()
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: `CStrKey` guarantees a live NUL-terminated C string while stored in the table.
        unsafe { CStr::from_ptr(self.0.as_ptr()).to_bytes() }
    }
}

/// Validated `ApiString` key with the exact C ABI of `ApiString` (`{ *mut u8, usize }`).
///
/// Safe Rust can only construct keys backed by `'static` slices; C callers pass raw `ApiString`
/// through `unsafe extern "C"` entry points and keep each stored string alive until deletion.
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

    /// # Safety
    /// `raw.size == 0`, or `raw.data` points to `raw.size` readable bytes that stay live while
    /// this key is used or stored in a `Set`/`Map`.
    #[inline]
    pub const unsafe fn from_raw(raw: ApiString) -> Self {
        Self(raw)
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
        ptr::eq(self.as_ptr(), other.as_ptr()) || self.as_bytes() == other.as_bytes()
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
        ptr::eq(stored.as_ptr(), self.as_ptr()) || stored.as_bytes() == self.text().to_bytes()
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
        let buckets = next_bucket_count(minimum);
        // SAFETY: `self.hash` is null or an owned `array_host::alloc` buffer; `alloc` returns
        // `buckets` writable `u32` slots.
        let ptr = unsafe {
            crate::array_host::free(self.hash.cast());
            let ptr = crate::array_host::alloc(buckets as usize * core::mem::size_of::<u32>())
                .cast::<u32>();
            core::slice::from_raw_parts_mut(ptr, buckets as usize).fill(0);
            ptr
        };
        self.hash = ptr;
        self.occupied = 0;
        self.size = 0;
        self.buckets = buckets;
        self.upper = upper_bound(buckets);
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
    keys: &[K],
    query: &impl MapQuery<K>,
    put: bool,
) -> Result<Option<u32>, TableFull> {
    if buckets.is_empty() {
        return Ok(None);
    }
    let h = query.hash_query();
    probe_find_bucket(buckets, h, put, |entry| {
        query.matches_stored(&keys[entry as usize])
    })
}

#[inline]
fn get_entry_typed<K: MapKey>(
    buckets: &[u32],
    keys: &[K],
    query: &impl MapQuery<K>,
) -> Result<Option<u32>, TableFull> {
    if buckets.is_empty() {
        return Ok(None);
    }
    let h = query.hash_query();
    probe_get_entry(buckets, h, |entry| {
        query.matches_stored(&keys[entry as usize])
    })
}

fn rehash_typed<K: MapKey>(buckets: &mut [u32], keys: &[K]) -> Result<(), TableFull> {
    for (key_idx, key) in keys.iter().enumerate() {
        let index = find_bucket_typed(buckets, keys, key, true)?.ok_or(TableFull)? as usize;
        if buckets[index] != 0 {
            return Err(TableFull);
        }
        buckets[index] = key_idx as u32 + 1;
    }
    Ok(())
}

fn delete_in_typed_slices<K: MapKey>(
    size: &mut u32,
    keys_len: &mut u32,
    buckets: &mut [u32],
    keys: &mut [K],
    index: u32,
    stored_alias: Option<usize>,
) -> Result<(u32, K), TableFull> {
    let position = buckets[index as usize] - 1;
    buckets[index as usize] = TOMBSTONE;
    *keys_len -= 1;
    let last = *keys_len;
    let deleted = keys[position as usize];
    if let Some(alias_idx) = stored_alias
        && alias_idx != position as usize
    {
        keys[alias_idx] = deleted;
    }
    *size -= 1;
    if last != position {
        let replacement =
            find_bucket_typed(buckets, keys, &keys[last as usize], false)?.ok_or(TableFull)?;
        if buckets[replacement as usize] != last + 1 {
            return Err(TableFull);
        }
        buckets[replacement as usize] = position + 1;
        keys[position as usize] = keys[last as usize];
    }
    Ok((position, deleted))
}

#[inline]
fn pop_typed_value<V: Copy>(values: &mut [V], position: u32, last: u32) -> V {
    let result = values[position as usize];
    if position != last {
        values[position as usize] = values[last as usize];
    }
    result
}

struct SetPartsMut<'a, K> {
    size: &'a mut u32,
    occupied: &'a mut u32,
    keys_len: &'a mut u32,
    buckets: &'a mut [u32],
    keys: &'a mut [K],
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
                hash: ptr::null_mut(),
            },
            keys: ptr::null_mut(),
        }
    }

    #[inline]
    fn slices(&self) -> (&[u32], &[K]) {
        // SAFETY: `self` owns `hash.buckets` entries in `hash.hash` and `hash.keys` initialized
        // keys in `self.keys`.
        unsafe {
            let buckets = if self.hash.buckets == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(self.hash.hash, self.hash.buckets as usize)
            };
            let keys = if self.hash.keys == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(self.keys, self.hash.keys as usize)
            };
            (buckets, keys)
        }
    }

    #[inline]
    fn parts_mut(&mut self) -> SetPartsMut<'_, K> {
        let hash_ptr = self.hash.hash;
        let buckets_len = self.hash.buckets as usize;
        let keys_ptr = self.keys;
        let keys_len = self.hash.keys as usize;
        // SAFETY: `hash_ptr` (`buckets_len` u32s) and `keys_ptr` (`keys_len` K's) are owned heap
        // allocations disjoint from each other and from the metadata integers in `self.hash`.
        let (buckets, keys) = unsafe {
            let buckets = if buckets_len == 0 {
                &mut []
            } else {
                core::slice::from_raw_parts_mut(hash_ptr, buckets_len)
            };
            let keys = if keys_len == 0 {
                &mut []
            } else {
                core::slice::from_raw_parts_mut(keys_ptr, keys_len)
            };
            (buckets, keys)
        };
        SetPartsMut {
            size: &mut self.hash.size,
            occupied: &mut self.hash.occupied,
            keys_len: &mut self.hash.keys,
            buckets,
            keys,
        }
    }

    fn push_key(&mut self, key: K) -> (u32, bool) {
        let position = self.hash.keys;
        let grew = position >= self.hash.capacity;
        // SAFETY: `self.keys` is null or an owned `array_host` allocation; after optional growth
        // `position < capacity`, so writing at `self.keys.add(position)` is in bounds.
        unsafe {
            if grew {
                self.hash.capacity = self.hash.next_key_capacity();
                self.keys = crate::array_host::realloc(
                    self.keys.cast(),
                    self.hash.capacity as usize * core::mem::size_of::<K>(),
                )
                .cast();
            }
            self.keys.add(position as usize).write(key);
        }
        self.hash.keys = position + 1;
        (position, grew)
    }
}

impl<K: MapKey> Set<K> {
    #[inline]
    pub fn find_bucket(&self, query: impl MapQuery<K>, put: bool) -> u32 {
        let (buckets, keys) = self.slices();
        match find_bucket_typed(buckets, keys, &query, put) {
            Ok(Some(idx)) => idx,
            Ok(None) => TOMBSTONE,
            Err(TableFull) => abort(),
        }
    }

    #[inline]
    pub fn get(&self, query: impl MapQuery<K>) -> u32 {
        let (buckets, keys) = self.slices();
        match get_entry_typed(buckets, keys, &query) {
            Ok(Some(pos)) => pos,
            Ok(None) => TOMBSTONE,
            Err(TableFull) => abort(),
        }
    }

    pub fn rehash(&mut self) {
        let num_keys = self.hash.keys;
        let parts = self.parts_mut();
        if rehash_typed(parts.buckets, parts.keys).is_err() {
            abort();
        }
        self.hash.finish_rehash(num_keys);
    }

    fn put_with_status(&mut self, key: K) -> (u32, i32) {
        if self.hash.needs_rehash() {
            if should_grow_on_rehash(self.hash.size, self.hash.upper) {
                let minimum = self.hash.buckets.wrapping_add(1);
                self.hash.realloc_buckets(minimum);
            } else {
                let parts = self.parts_mut();
                parts.buckets.fill(0);
                *parts.size = 0;
                *parts.occupied = 0;
            }
            self.rehash();
        }
        let (index, slot) = {
            let parts = self.parts_mut();
            let index = match find_bucket_typed(parts.buckets, parts.keys, &key, true) {
                Ok(Some(idx)) => idx,
                Ok(None) | Err(TableFull) => abort(),
            };
            (index, parts.buckets[index as usize])
        };
        if slot == 0 || slot == TOMBSTONE {
            self.hash.size += 1;
            if slot == 0 {
                self.hash.occupied += 1;
            }
            let (position, grew) = self.push_key(key);
            self.parts_mut().buckets[index as usize] = position + 1;
            (position, if grew { 2 } else { 1 })
        } else {
            let position = slot - 1;
            if !self.slices().1[position as usize].eq_key(&key) {
                abort();
            }
            (position, 0)
        }
    }

    pub fn put(&mut self, key: K, status: Option<&mut MaybeUninit<i32>>) -> u32 {
        let (position, code) = self.put_with_status(key);
        if let Some(out) = status {
            out.write(code);
        }
        position
    }

    fn delete_query(&mut self, query: impl MapQuery<K>) -> Option<(u32, K)> {
        if self.hash.size == 0 {
            return None;
        }
        let parts = self.parts_mut();
        let index = match find_bucket_typed(parts.buckets, parts.keys, &query, false) {
            Ok(Some(idx)) => idx,
            Ok(None) => return None,
            Err(TableFull) => abort(),
        };
        match delete_in_typed_slices(
            parts.size,
            parts.keys_len,
            parts.buckets,
            parts.keys,
            index,
            None,
        ) {
            Ok(found) => Some(found),
            Err(TableFull) => abort(),
        }
    }

    /// Deletes the entry matching `*key` and writes the stored key back to `*key` (`mh_delete_*`).
    ///
    /// # Safety
    /// When `self` is non-empty, `key` must be readable and writable for `K` (and may point to a
    /// stored key inside `self.keys`).
    pub unsafe fn delete_raw(&mut self, key: *mut K) -> u32 {
        if self.hash.size == 0 {
            return TOMBSTONE;
        }
        let elem_size = core::mem::size_of::<K>();
        let keys_base = self.keys as usize;
        let keys_bytes = self.hash.keys as usize * elem_size;
        let key_addr = key as usize;
        let stored_alias = if elem_size > 0
            && (keys_base..keys_base.saturating_add(keys_bytes)).contains(&key_addr)
        {
            Some((key_addr - keys_base) / elem_size)
        } else {
            None
        };
        // SAFETY: When `stored_alias` is `None`, `key` does not alias `self.keys` and caller
        // guarantees `key` is readable and writable for `K`.
        unsafe {
            let parts = self.parts_mut();
            let query = match stored_alias {
                Some(idx) => parts.keys[idx],
                None => key.read(),
            };
            let index = match find_bucket_typed(parts.buckets, parts.keys, &query, false) {
                Ok(Some(idx)) => idx,
                Ok(None) => return TOMBSTONE,
                Err(TableFull) => abort(),
            };
            let (position, deleted) = match delete_in_typed_slices(
                parts.size,
                parts.keys_len,
                parts.buckets,
                parts.keys,
                index,
                stored_alias,
            ) {
                Ok(found) => found,
                Err(TableFull) => abort(),
            };
            if stored_alias.is_none() {
                key.write(deleted);
            }
            position
        }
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
            values: ptr::null_mut(),
        }
    }

    #[inline]
    fn values_mut(&mut self, len: usize) -> &mut [V] {
        if len == 0 {
            return &mut [];
        }
        // SAFETY: `self.values` owns at least `len` initialized `V` slots.
        unsafe { core::slice::from_raw_parts_mut(self.values, len) }
    }

    fn push_value(&mut self, position: u32, grew: bool, initial: V) {
        // SAFETY: `self.values` is null or an owned `array_host` allocation; after optional growth
        // to `self.set.hash.capacity`, `position` is in bounds for writing `initial`.
        unsafe {
            if grew {
                self.values = crate::array_host::realloc(
                    self.values.cast(),
                    self.set.hash.capacity as usize * core::mem::size_of::<V>(),
                )
                .cast();
            }
            self.values.add(position as usize).write(initial);
        }
    }
}

impl<K: MapKey, V: Copy> Map<K, V> {
    pub fn get_ref(&mut self, query: impl MapQuery<K>) -> Option<(*mut K, *mut V)> {
        let position = self.set.get(query);
        if position == TOMBSTONE {
            return None;
        }
        let key_ptr = &raw mut self.set.parts_mut().keys[position as usize];
        let len = self.set.hash.keys as usize;
        let val_ptr = &raw mut self.values_mut(len)[position as usize];
        Some((key_ptr, val_ptr))
    }

    pub fn put_ref(&mut self, key: K, initial: V) -> (*mut K, *mut V, bool) {
        let (position, status) = self.set.put_with_status(key);
        if status != 0 {
            self.push_value(position, status == 2, initial);
        }
        let key_ptr = &raw mut self.set.parts_mut().keys[position as usize];
        let len = self.set.hash.keys as usize;
        let val_ptr = &raw mut self.values_mut(len)[position as usize];
        (key_ptr, val_ptr, status != 0)
    }

    pub fn delete(&mut self, query: impl MapQuery<K>, initial: V) -> (V, Option<K>) {
        let Some((position, deleted_key)) = self.set.delete_query(query) else {
            return (initial, None);
        };
        let last = self.set.hash.keys;
        let value = pop_typed_value(self.values_mut(last as usize + 1), position, last);
        (value, Some(deleted_key))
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
    assert!(core::mem::size_of::<CStrKey>() == core::mem::size_of::<*const c_char>());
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
        let mut size = 3u32;
        let mut keys_len = 3u32;
        let mut buckets = [0u32; 16];
        let mut keys = [10i32, 40, 70];
        rehash_typed(&mut buckets, &keys).unwrap();

        assert_eq!(get_entry_typed(&buckets, &keys, &40i32), Ok(Some(1)));
        assert_eq!(get_entry_typed(&buckets, &keys, &99i32), Ok(None));

        let idx0 = find_bucket_typed(&buckets, &keys, &10i32, false)
            .unwrap()
            .unwrap();
        let (pos, deleted) = delete_in_typed_slices(
            &mut size,
            &mut keys_len,
            &mut buckets,
            &mut keys,
            idx0,
            None,
        )
        .unwrap();
        assert_eq!(pos, 0);
        assert_eq!(deleted, 10);
        assert_eq!(size, 2);
        assert_eq!(keys_len, 2);
        assert_eq!(get_entry_typed(&buckets, &keys[..2], &70i32), Ok(Some(0)));
        assert_eq!(get_entry_typed(&buckets, &keys[..2], &10i32), Ok(None));
    }

    #[test]
    fn safe_cstr_and_value_pop_helpers() {
        let k0 = CStrKey::from_static(c"alpha");
        let k1 = CStrKey::from_static(c"beta");
        let keys = [k0, k1];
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
            hash: ptr::null_mut(),
        };
        assert!(hash.needs_rehash());
        assert_eq!(hash.next_key_capacity(), 8);
        hash.finish_rehash(7);
        assert_eq!(hash.size, 7);
        assert_eq!(hash.occupied, 7);
    }
}
