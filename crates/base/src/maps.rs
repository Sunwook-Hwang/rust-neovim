//! Native map layouts with probing, ownership and rehashing performed in Rust.
use crate::foundations::garray_retired::reovim_array_host;
use crate::{decoration::ApiString, garray::ArrayHost};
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
/// Copies one key or value slot. Integer and pointer slots are copied inline instead of
/// through an out-of-line `memmove`; the full slot is read before it is written.
#[inline(always)]
unsafe fn copy_slot(source: *const u8, target: *mut u8, size: usize) {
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
unsafe fn hash_bytes(bytes: *const u8, size: usize) -> u32 {
    unsafe {
        if size < 4 {
            return match size {
                0 => 0,
                1 => *bytes as u32,
                2 => (*bytes as u32)
                    .wrapping_mul(31)
                    .wrapping_add(*bytes.add(1) as u32),
                _ => (*bytes as u32)
                    .wrapping_mul(961)
                    .wrapping_add((*bytes.add(1) as u32).wrapping_mul(31))
                    .wrapping_add(*bytes.add(2) as u32),
            };
        }
        let mut hash = 0u32;
        let mut i = 0;
        while size - i >= 4 {
            hash = hash
                .wrapping_mul(923521)
                .wrapping_add((*bytes.add(i) as u32).wrapping_mul(29791))
                .wrapping_add((*bytes.add(i + 1) as u32).wrapping_mul(961))
                .wrapping_add((*bytes.add(i + 2) as u32).wrapping_mul(31))
                .wrapping_add(*bytes.add(i + 3) as u32);
            i += 4;
        }
        while i < size {
            hash = hash.wrapping_mul(31).wrapping_add(*bytes.add(i) as u32);
            i += 1;
        }
        hash
    }
}
#[inline]
unsafe fn key_hash(key: *const u8, size: usize, kind: u32) -> u32 {
    unsafe {
        match kind {
            0 => ptr::read_unaligned(key.cast::<u32>()),
            1 => {
                let value = ptr::read_unaligned(key.cast::<u64>());
                ((value >> 33) ^ value ^ (value << 11)) as u32
            }
            2 => {
                let text = ptr::read_unaligned(key.cast::<*const u8>());
                // Read each byte only after proving the preceding byte is not NUL.
                // Four independent terms shorten the rolling-hash dependency chain.
                let first = *text;
                if first == 0 {
                    return 0;
                }
                if *text.add(1) == 0 {
                    return u32::from(first);
                }
                let mut hash = 0u32;
                let mut cursor = text;
                loop {
                    let a = *cursor;
                    if a == 0 {
                        break;
                    }
                    let b = *cursor.add(1);
                    if b == 0 {
                        hash = hash.wrapping_mul(31).wrapping_add(u32::from(a));
                        break;
                    }
                    let c = *cursor.add(2);
                    if c == 0 {
                        hash = hash
                            .wrapping_mul(961)
                            .wrapping_add(u32::from(a) * 31 + u32::from(b));
                        break;
                    }
                    let d = *cursor.add(3);
                    if d == 0 {
                        hash = hash
                            .wrapping_mul(29791)
                            .wrapping_add(u32::from(a) * 961 + u32::from(b) * 31 + u32::from(c));
                        break;
                    }
                    hash = hash.wrapping_mul(923521).wrapping_add(
                        u32::from(a) * 29791
                            + u32::from(b) * 961
                            + u32::from(c) * 31
                            + u32::from(d),
                    );
                    cursor = cursor.add(4);
                }
                hash
            }
            3 => {
                let text = ptr::read_unaligned(key.cast::<ApiString>());
                hash_bytes(text.data, text.size)
            }
            _ => hash_bytes(key, size),
        }
    }
}
#[inline]
unsafe fn key_equal(a: *const u8, b: *const u8, size: usize, kind: u32) -> bool {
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
                // Stop at the first difference or shared NUL. Neither side
                // needs a length scan before comparing a collision candidate.
                let mut offset = 0;
                loop {
                    let a = *left.add(offset);
                    let b = *right.add(offset);
                    if a != b {
                        return false;
                    }
                    if a == 0 {
                        return true;
                    }
                    offset += 1;
                }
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
        for i in 0..length {
            if *left.add(i) != *right.add(i) {
                return false;
            }
        }
        true
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_mh_realloc(
    hash: *mut MapHash,
    minimum: u32,
    host: *const ArrayHost,
) {
    unsafe {
        let h = &*host;
        h.free((*hash).hash.cast());
        let mut buckets = minimum.max(16).wrapping_sub(1);
        buckets |= buckets >> 1;
        buckets |= buckets >> 2;
        buckets |= buckets >> 4;
        buckets |= buckets >> 8;
        buckets |= buckets >> 16;
        buckets = buckets.wrapping_add(1);
        (*hash).hash = h
            .alloc(buckets as usize * core::mem::size_of::<u32>())
            .cast();
        (*hash).hash.write_bytes(0, buckets as usize);
        (*hash).occupied = 0;
        (*hash).size = 0;
        (*hash).buckets = buckets;
        (*hash).upper = (buckets as f64 * 0.77 + 0.5) as u32;
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_mh_clear(hash: *mut MapHash, host: *const ArrayHost) {
    unsafe {
        let h = &*host;
        let _ = h;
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
pub unsafe extern "C" fn reovim_mh_find_bucket(
    set: *mut Set,
    key: *const u8,
    size: usize,
    kind: u32,
    put: bool,
    host: *const ArrayHost,
) -> u32 {
    unsafe { find_bucket(set, key, size, kind, put, host) }
}
#[inline]
unsafe fn find_bucket(
    set: *mut Set,
    key: *const u8,
    size: usize,
    kind: u32,
    put: bool,
    host: *const ArrayHost,
) -> u32 {
    unsafe {
        let h = &*host;
        let _ = h;
        let mask = (*set).hash.buckets.wrapping_sub(1);
        let mut step = 0u32;
        let mut index = key_hash(key, size, kind) & mask;
        let last = index;
        let mut site = if put { last } else { TOMBSTONE };
        while *(*set).hash.hash.add(index as usize) != 0 {
            let entry = *(*set).hash.hash.add(index as usize);
            if entry == TOMBSTONE {
                if site == last {
                    site = index;
                }
            } else if key_equal(
                (*set).keys.add((entry - 1) as usize * size),
                key,
                size,
                kind,
            ) {
                return index;
            }
            step = step.wrapping_add(1);
            index = index.wrapping_add(step) & mask;
            if index == last {
                abort();
            }
        }
        if site == last {
            site = index;
        }
        site
    }
}
unsafe fn get_u64(set: *const Set, key: u64) -> u32 {
    unsafe {
        let mask = (*set).hash.buckets.wrapping_sub(1);
        let mut step = 0u32;
        let mut index = ((key >> 33) ^ key ^ (key << 11)) as u32 & mask;
        let first = index;
        loop {
            let entry = *(*set).hash.hash.add(index as usize);
            if entry == 0 {
                return TOMBSTONE;
            }
            if entry != TOMBSTONE
                && ptr::read_unaligned((*set).keys.add((entry - 1) as usize * 8).cast::<u64>())
                    == key
            {
                return entry - 1;
            }
            step = step.wrapping_add(1);
            index = index.wrapping_add(step) & mask;
            if index == first {
                abort();
            }
        }
    }
}
unsafe fn get_u32(set: *const Set, key: u32) -> u32 {
    unsafe {
        let mask = (*set).hash.buckets.wrapping_sub(1);
        let mut step = 0u32;
        let mut index = key & mask;
        let first = index;
        loop {
            let entry = *(*set).hash.hash.add(index as usize);
            if entry == 0 {
                return TOMBSTONE;
            }
            if entry != TOMBSTONE
                && ptr::read_unaligned((*set).keys.add((entry - 1) as usize * 4).cast::<u32>())
                    == key
            {
                return entry - 1;
            }
            step = step.wrapping_add(1);
            index = index.wrapping_add(step) & mask;
            if index == first {
                abort();
            }
        }
    }
}
unsafe fn find_bucket_put_u64(set: *const Set, key: u64) -> u32 {
    // SAFETY: Caller guarantees `set` has non-zero power-of-two `buckets` and valid `hash`/`keys`.
    unsafe {
        let mask = (*set).hash.buckets.wrapping_sub(1);
        let mut step = 0u32;
        let mut index = ((key >> 33) ^ key ^ (key << 11)) as u32 & mask;
        let last = index;
        let mut site = last;
        loop {
            let entry = *(*set).hash.hash.add(index as usize);
            if entry == 0 {
                break;
            }
            if entry == TOMBSTONE {
                if site == last {
                    site = index;
                }
            } else if ptr::read_unaligned((*set).keys.add((entry - 1) as usize * 8).cast::<u64>())
                == key
            {
                return index;
            }
            step = step.wrapping_add(1);
            index = index.wrapping_add(step) & mask;
            if index == last {
                abort();
            }
        }
        if site == last { index } else { site }
    }
}
unsafe fn find_bucket_put_u32(set: *const Set, key: u32) -> u32 {
    // SAFETY: Caller guarantees `set` has non-zero power-of-two `buckets` and valid `hash`/`keys`.
    unsafe {
        let mask = (*set).hash.buckets.wrapping_sub(1);
        let mut step = 0u32;
        let mut index = key & mask;
        let last = index;
        let mut site = last;
        loop {
            let entry = *(*set).hash.hash.add(index as usize);
            if entry == 0 {
                break;
            }
            if entry == TOMBSTONE {
                if site == last {
                    site = index;
                }
            } else if ptr::read_unaligned((*set).keys.add((entry - 1) as usize * 4).cast::<u32>())
                == key
            {
                return index;
            }
            step = step.wrapping_add(1);
            index = index.wrapping_add(step) & mask;
            if index == last {
                abort();
            }
        }
        if site == last { index } else { site }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_mh_get(
    set: *mut Set,
    key: *const u8,
    size: usize,
    kind: u32,
    host: *const ArrayHost,
) -> u32 {
    unsafe {
        let h = &*host;
        if (*set).hash.buckets == 0 {
            return TOMBSTONE;
        }
        if kind == 0 && size == 4 {
            return get_u32(set, ptr::read_unaligned(key.cast::<u32>()));
        }
        if kind == 1 && size == 8 {
            return get_u64(set, ptr::read_unaligned(key.cast::<u64>()));
        }
        let index = find_bucket(set, key, size, kind, false, h);
        if index == TOMBSTONE {
            TOMBSTONE
        } else {
            *(*set).hash.hash.add(index as usize) - 1
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_mh_rehash(
    set: *mut Set,
    size: usize,
    kind: u32,
    host: *const ArrayHost,
) {
    unsafe {
        let h = &*host;
        if kind == 1 && size == 8 {
            for key in 0..(*set).hash.keys {
                let k = ptr::read_unaligned((*set).keys.add(key as usize * 8).cast::<u64>());
                let index = find_bucket_put_u64(set, k);
                let slot = (*set).hash.hash.add(index as usize);
                if *slot != 0 {
                    abort();
                }
                *slot = key + 1;
            }
        } else if kind == 0 && size == 4 {
            for key in 0..(*set).hash.keys {
                let k = ptr::read_unaligned((*set).keys.add(key as usize * 4).cast::<u32>());
                let index = find_bucket_put_u32(set, k);
                let slot = (*set).hash.hash.add(index as usize);
                if *slot != 0 {
                    abort();
                }
                *slot = key + 1;
            }
        } else {
            for key in 0..(*set).hash.keys {
                let index = find_bucket(
                    set,
                    (*set).keys.add(key as usize * size),
                    size,
                    kind,
                    true,
                    h,
                );
                let slot = (*set).hash.hash.add(index as usize);
                if *slot != 0 {
                    abort();
                }
                *slot = key + 1;
            }
        }
        (*set).hash.occupied = (*set).hash.keys;
        (*set).hash.size = (*set).hash.keys;
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_mh_put(
    set: *mut Set,
    key: *const u8,
    size: usize,
    kind: u32,
    status: *mut i32,
    host: *const ArrayHost,
) -> u32 {
    unsafe {
        let h = &*host;
        let hash = ptr::addr_of_mut!((*set).hash);
        if (*hash).occupied >= (*hash).upper {
            if (*hash).size as f64 >= (*hash).upper as f64 * 0.9 {
                reovim_mh_realloc(hash, (*hash).buckets.wrapping_add(1), h);
            } else {
                (*hash).hash.write_bytes(0, (*hash).buckets as usize);
                (*hash).size = 0;
                (*hash).occupied = 0;
            }
            reovim_mh_rehash(set, size, kind, h);
        }
        let index = if kind == 1 && size == 8 {
            find_bucket_put_u64(set, ptr::read_unaligned(key.cast::<u64>()))
        } else if kind == 0 && size == 4 {
            find_bucket_put_u32(set, ptr::read_unaligned(key.cast::<u32>()))
        } else {
            find_bucket(set, key, size, kind, true, h)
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
                (*set).keys = h
                    .realloc((*set).keys.cast(), (*hash).capacity as usize * size)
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
pub unsafe extern "C" fn reovim_mh_delete(
    set: *mut Set,
    key: *mut u8,
    size: usize,
    kind: u32,
    host: *const ArrayHost,
) -> u32 {
    unsafe { delete_inner(set, key, size, kind, host) }
}
#[inline]
unsafe fn delete_inner(
    set: *mut Set,
    key: *mut u8,
    size: usize,
    kind: u32,
    host: *const ArrayHost,
) -> u32 {
    unsafe {
        let h = &*host;
        if (*set).hash.size == 0 {
            return TOMBSTONE;
        }
        let index = find_bucket(set, key, size, kind, false, h);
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
            let replacement = reovim_mh_find_bucket(set, source, size, kind, false, h);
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
pub unsafe extern "C" fn reovim_map_ref(
    map: *mut Map,
    key: *const u8,
    key_size: usize,
    kind: u32,
    value_size: usize,
    key_allocation: *mut *mut u8,
    host: *const ArrayHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let position = reovim_mh_get(ptr::addr_of_mut!((*map).set), key, key_size, kind, h);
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
pub unsafe extern "C" fn reovim_map_put_ref(
    map: *mut Map,
    key: *const u8,
    key_size: usize,
    kind: u32,
    value_size: usize,
    initial: *const u8,
    key_allocation: *mut *mut u8,
    new_item: *mut bool,
    host: *const ArrayHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let mut status = 0;
        let position = reovim_mh_put(
            ptr::addr_of_mut!((*map).set),
            key,
            key_size,
            kind,
            &mut status,
            h,
        );
        if status != 0 {
            if status == 2 {
                (*map).values = h
                    .realloc(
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
pub unsafe extern "C" fn reovim_map_del(
    map: *mut Map,
    key: *mut u8,
    key_size: usize,
    kind: u32,
    value_size: usize,
    result: *mut u8,
    key_allocation: *mut u8,
    host: *const ArrayHost,
) {
    unsafe {
        map_delete(
            map,
            key,
            key_size,
            kind,
            value_size,
            result,
            key_allocation,
            host,
        )
    }
}
// Keep the native deletion parameters together to preserve alias and allocation contracts.
#[allow(clippy::too_many_arguments)]
#[inline]
pub unsafe fn map_delete(
    map: *mut Map,
    key: *mut u8,
    key_size: usize,
    kind: u32,
    value_size: usize,
    result: *mut u8,
    key_allocation: *mut u8,
    host: *const ArrayHost,
) {
    unsafe {
        let h = &*host;
        let position = delete_inner(ptr::addr_of_mut!((*map).set), key, key_size, kind, h);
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
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_hash_map_bytes(
    bytes: *const u8,
    size: usize,
    host: *const ArrayHost,
) -> u32 {
    unsafe {
        let h = &*host;
        let _ = h;
        hash_bytes(bytes, size)
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_map_equal_bytes(
    left: *const u8,
    right: *const u8,
    size: usize,
    host: *const ArrayHost,
) -> bool {
    unsafe {
        let h = &*host;
        let _ = h;
        key_equal(left, right, size, 4)
    }
}
unsafe fn reovim_mh_find_bucket_glyph(
    set: *mut Set,
    key: ApiString,
    put: bool,
    host: *const ArrayHost,
) -> u32 {
    unsafe {
        let h = &*host;
        let _ = h;
        let mask = (*set).hash.buckets.wrapping_sub(1);
        let mut step = 0u32;
        let mut index = hash_bytes(key.data, key.size) & mask;
        let last = index;
        let mut site = if put { last } else { TOMBSTONE };
        while *(*set).hash.hash.add(index as usize) != 0 {
            let entry = *(*set).hash.hash.add(index as usize);
            if entry == TOMBSTONE {
                if site == last {
                    site = index;
                }
            } else {
                let text = (*set).keys.add((entry - 1) as usize);
                if key.size <= core::mem::size_of::<usize>() {
                    // A machine-word-sized query avoids two out-of-line scans.
                    let mut offset = 0;
                    while offset < key.size {
                        let byte = *text.add(offset);
                        if byte == 0 || byte != *key.data.add(offset) {
                            break;
                        }
                        offset += 1;
                    }
                    if offset == key.size && *text.add(offset) == 0 {
                        return index;
                    }
                } else if CStr::from_ptr(text.cast()).count_bytes() == key.size
                    && core::slice::from_raw_parts(text, key.size)
                        == core::slice::from_raw_parts(key.data, key.size)
                {
                    // Bounds are established before the vectorizable comparison.
                    return index;
                }
            }
            step = step.wrapping_add(1);
            index = index.wrapping_add(step) & mask;
            if index == last {
                abort();
            }
        }
        if site == last {
            site = index;
        }
        site
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_mh_get_glyph(
    set: *mut Set,
    key: ApiString,
    host: *const ArrayHost,
) -> u32 {
    unsafe {
        let h = &*host;
        if (*set).hash.buckets == 0 {
            return TOMBSTONE;
        }
        let index = reovim_mh_find_bucket_glyph(set, key, false, h);
        if index == TOMBSTONE {
            TOMBSTONE
        } else {
            *(*set).hash.hash.add(index as usize) - 1
        }
    }
}
unsafe fn reovim_mh_rehash_glyph(set: *mut Set, host: *const ArrayHost) {
    unsafe {
        let h = &*host;
        let mut key = 0u32;
        while key < (*set).hash.keys {
            let text = (*set).keys.add(key as usize);
            let length = CStr::from_ptr(text.cast()).count_bytes();
            let index = reovim_mh_find_bucket_glyph(
                set,
                ApiString {
                    data: text,
                    size: length,
                },
                true,
                h,
            );
            let slot = (*set).hash.hash.add(index as usize);
            if *slot != 0 {
                abort();
            }
            *slot = key + 1;
            key = key.wrapping_add(length as u32).wrapping_add(1);
        }
        (*set).hash.occupied = (*set).hash.keys;
        (*set).hash.size = (*set).hash.keys;
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_mh_put_glyph(
    set: *mut Set,
    key: ApiString,
    status: *mut i32,
    host: *const ArrayHost,
) -> u32 {
    unsafe {
        let h = &*host;
        let hash = ptr::addr_of_mut!((*set).hash);
        if (*hash).occupied >= (*hash).upper {
            reovim_mh_realloc(hash, (*hash).buckets.wrapping_add(1), h);
            reovim_mh_rehash_glyph(set, h);
        }
        let index = reovim_mh_find_bucket_glyph(set, key, true, h);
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
                (*set).keys = h
                    .realloc((*set).keys.cast(), (*hash).capacity as usize)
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
pub unsafe extern "C" fn reovim_pmap_del2(map: *mut Map, key: *const u8, host: *const ArrayHost) {
    unsafe {
        let h = &*host;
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
            h,
        );
        h.free(allocated);
        h.free(value);
    }
}

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_set_put(
    set: *mut Set,
    key: *const u8,
    size: usize,
    kind: u32,
    key_alloc: *mut *mut u8,
    host: *const ArrayHost,
) -> bool {
    unsafe {
        let h = &*host;
        let mut status = 0;
        let index = reovim_mh_put(set, key, size, kind, &mut status, h);
        if !key_alloc.is_null() {
            *key_alloc = (*set).keys.add(index as usize * size);
        }
        status != 0
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_set_has(
    set: *mut Set,
    key: *const u8,
    size: usize,
    kind: u32,
    host: *const ArrayHost,
) -> bool {
    unsafe {
        let h = &*host;
        reovim_mh_get(set, key, size, kind, h) != TOMBSTONE
    }
}
/// Pointer lookup under an `int` key, as `pmap_get(int)` does through `reovim_map_get`.
///
/// # Safety
/// `map` is a live `PMap(int)`.
// Kept out of line so handle 0 (the current buffer, window or tab page) stays inlined in callers.
#[inline(never)]
pub unsafe fn pmap_get_int(map: *mut Map, key: i32) -> *mut c_void {
    unsafe {
        let set = ptr::addr_of!((*map).set);
        if (*set).hash.buckets == 0 {
            return ptr::null_mut();
        }
        let index = get_u32(set, key as u32);
        if index == TOMBSTONE {
            ptr::null_mut()
        } else {
            *(*map).values.cast::<*mut c_void>().add(index as usize)
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_map_get(
    map: *mut Map,
    key: *const u8,
    key_size: usize,
    kind: u32,
    value_size: usize,
    initial: *const u8,
    host: *const ArrayHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        let index = reovim_mh_get(ptr::addr_of_mut!((*map).set), key, key_size, kind, h);
        if index == TOMBSTONE {
            initial
        } else {
            (*map).values.add(index as usize * value_size)
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_set_destroy(set: *mut Set, host: *const ArrayHost) {
    unsafe {
        let h = &*host;
        h.free((*set).keys.cast());
        h.free((*set).hash.hash.cast());
        set.write_bytes(0, 1);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_map_destroy(map: *mut Map, host: *const ArrayHost) {
    unsafe {
        let h = &*host;
        reovim_set_destroy(ptr::addr_of_mut!((*map).set), h);
        h.free((*map).values.cast());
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
pub unsafe extern "C" fn reovim_mh_get_u32(set: *const Set, key: u32) -> u32 {
    unsafe {
        if (*set).hash.buckets == 0 {
            TOMBSTONE
        } else {
            get_u32(set, key)
        }
    }
}

/// # Safety
/// Retains Neovim's `mh_find_bucket_glyph` C entry point contract.
pub unsafe extern "C" fn entry_mh_find_bucket_glyph(
    set: *mut Set,
    key: ApiString,
    put: bool,
) -> u32 {
    unsafe { reovim_mh_find_bucket_glyph(set, key, put, &raw const reovim_array_host) }
}

/// # Safety
/// Retains Neovim's `mh_get_glyph` C entry point contract.
pub unsafe extern "C" fn entry_mh_get_glyph(set: *mut Set, key: ApiString) -> u32 {
    unsafe { reovim_mh_get_glyph(set, key, &raw const reovim_array_host) }
}

/// # Safety
/// Retains Neovim's `mh_rehash_glyph` C entry point contract.
pub unsafe extern "C" fn entry_mh_rehash_glyph(set: *mut Set) {
    unsafe { reovim_mh_rehash_glyph(set, &raw const reovim_array_host) }
}

/// # Safety
/// Retains Neovim's `mh_put_glyph` C entry point contract.
pub unsafe extern "C" fn entry_mh_put_glyph(
    set: *mut Set,
    key: ApiString,
    status: *mut i32,
) -> u32 {
    unsafe { reovim_mh_put_glyph(set, key, status, &raw const reovim_array_host) }
}
