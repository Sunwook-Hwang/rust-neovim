//! Pinned option names borrow bounded input; no Native callback or allocation.
use core::ffi::CStr;
#[path = "lookup_data.rs"]
mod data;
#[inline]
pub(crate) fn find(name: &[u8]) -> i32 {
    data::find(name)
}
#[inline]
fn find_fixed<const LENGTH: usize>(name: &[u8], range: core::ops::Range<usize>) -> i32 {
    for &(candidate, index) in &data::ENTRIES[range] {
        let equal = if LENGTH <= 4 {
            // Generated short-name buckets already prove the final byte.
            name[..LENGTH - 1] == candidate[..LENGTH - 1]
        } else {
            name[..LENGTH] == candidate[..LENGTH]
        };
        if equal {
            return index;
        }
    }
    -1
}
/// # Safety
/// `name` points to `length` readable bytes, including for a non-NUL-terminated name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_find_option_len(name: *const u8, length: usize) -> i32 {
    // The original hash rejects these lengths without reading input bytes.
    if !(2..=19).contains(&length) || length == 18 {
        return -1;
    }
    find(unsafe { core::slice::from_raw_parts(name, length) })
}
/// # Safety
/// `name` is a readable NUL-terminated Native string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_find_option(name: *const u8) -> i32 {
    find(unsafe { CStr::from_ptr(name.cast()) }.to_bytes())
}
