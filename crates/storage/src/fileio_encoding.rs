//! Input encoding selection and Unicode byte-order marks.
use crate::upcalls::{
    reovim_upcall_l2_fileio_enc_canon_props, reovim_upcall_l2_undo_global_ptr,
    reovim_upcall_l3_enc_canonize,
};
use core::{ffi::CStr, ptr, slice};
use reovim_base::{
    allocation::{reovim_xfree, reovim_xmemdupz},
    text::length,
};

pub const LATIN1: i32 = 1;
pub const UTF8: i32 = 2;
pub const UCS2: i32 = 4;
pub const UCS4: i32 = 8;
pub const UTF16: i32 = 16;
pub const LITTLE: i32 = 0x80;

/// Maps Neovim's `enc_canon_props` bitmask to file I/O encoding flags.
fn encoding_flags_from_props(props: i32) -> i32 {
    if props & 0x04 == 0 {
        return if props & 0x200 != 0 { LATIN1 } else { 0 };
    }
    let encoding = if props & 0x40 != 0 {
        UCS2
    } else if props & 0x80 != 0 {
        UCS4
    } else if props & 0x100 != 0 {
        UTF16
    } else {
        return UTF8;
    };
    encoding | if props & 0x20 != 0 { LITTLE } else { 0 }
}

/// Returns whether converting from `flags` to editor encoding `enc_flags` is required.
fn conversion_needed(enc_flags: i32, flags: i32) -> bool {
    (enc_flags == 0 || flags != enc_flags) && flags != UTF8
}

/// Detects a Unicode byte-order mark in `prefix` (up to 4 bytes) given allowed `flags`.
fn detect_bom(prefix: &[u8], flags: i32) -> (Option<&'static CStr>, i32) {
    if prefix.starts_with(&[0xef, 0xbb, 0xbf]) && matches!(flags, -1 | UTF8 | 0) {
        (Some(c"utf-8"), 3)
    } else if prefix.starts_with(&[0xff, 0xfe]) {
        if prefix.starts_with(&[0xff, 0xfe, 0, 0]) && (flags == -1 || flags == UCS4 | LITTLE) {
            (Some(c"ucs-4le"), 4)
        } else if flags == UCS2 | LITTLE {
            (Some(c"ucs-2le"), 2)
        } else if flags == -1 || flags == UTF16 | LITTLE {
            (Some(c"utf-16le"), 2)
        } else {
            (None, 2)
        }
    } else if prefix.starts_with(&[0xfe, 0xff]) && matches!(flags, -1 | UCS2 | UTF16) {
        (Some(if flags == UCS2 { c"ucs-2" } else { c"utf-16" }), 2)
    } else if prefix == [0, 0, 0xfe, 0xff] && matches!(flags, -1 | UCS4) {
        (Some(c"ucs-4"), 4)
    } else {
        (None, 2)
    }
}

pub unsafe extern "C" fn reovim_fileio_encoding_flags(mut name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated encoding name; upcalls return valid C strings/props.
    let props = unsafe {
        if *name == 0 {
            name = *reovim_upcall_l2_undo_global_ptr(24).cast::<*mut u8>();
        }
        reovim_upcall_l2_fileio_enc_canon_props(name)
    };
    encoding_flags_from_props(props)
}

pub unsafe extern "C" fn reovim_fileio_need_conversion(name: *const u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated encoding name; `p_enc` is a valid C string.
    let (enc_flags, flags) = unsafe {
        let enc = *reovim_upcall_l2_undo_global_ptr(24).cast::<*mut u8>();
        if *name == 0 || CStr::from_ptr(name.cast()) == CStr::from_ptr(enc.cast()) {
            return false;
        }
        (
            reovim_fileio_encoding_flags(enc),
            reovim_fileio_encoding_flags(name),
        )
    };
    conversion_needed(enc_flags, flags)
}

pub unsafe extern "C" fn reovim_fileio_next_encoding(
    cursor: *mut *mut u8,
    owned: *mut bool,
) -> *mut u8 {
    // SAFETY: Caller provides valid `cursor` pointing to a NUL-terminated comma-separated list and writable `owned`.
    unsafe {
        *owned = false;
        let start = *cursor;
        if *start == 0 {
            *cursor = ptr::null_mut();
            return c"".as_ptr().cast_mut().cast();
        }
        let bytes = slice::from_raw_parts(start, length(start));
        let name = if let Some(i) = bytes.iter().position(|&b| b == b',') {
            let portion = reovim_xmemdupz(start.cast(), i);
            *cursor = start.add(i + 1);
            let result = reovim_upcall_l3_enc_canonize(portion.cast());
            reovim_xfree(portion);
            result
        } else {
            let result = reovim_upcall_l3_enc_canonize(start);
            *cursor = start.add(bytes.len());
            result
        };
        *owned = true;
        name
    }
}

pub unsafe extern "C" fn reovim_fileio_bom(
    text: *const u8,
    size: i32,
    len: *mut i32,
    flags: i32,
) -> *mut u8 {
    // SAFETY: Caller provides `text` readable for at least `size.clamp(0, 4)` bytes.
    let prefix = unsafe { slice::from_raw_parts(text, size.clamp(0, 4) as usize) };
    let (name, n) = detect_bom(prefix, flags);
    // SAFETY: Caller provides a valid writable `len` pointer.
    unsafe { *len = n };
    name.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_flags_maps_canon_props() {
        assert_eq!(encoding_flags_from_props(0), 0);
        assert_eq!(encoding_flags_from_props(0x200), LATIN1);
        assert_eq!(encoding_flags_from_props(0x04), UTF8);
        assert_eq!(encoding_flags_from_props(0x04 | 0x40), UCS2);
        assert_eq!(encoding_flags_from_props(0x04 | 0x40 | 0x20), UCS2 | LITTLE);
        assert_eq!(encoding_flags_from_props(0x04 | 0x80), UCS4);
        assert_eq!(
            encoding_flags_from_props(0x04 | 0x100 | 0x20),
            UTF16 | LITTLE
        );
    }

    #[test]
    fn detect_bom_handles_all_unicode_boms() {
        assert_eq!(
            detect_bom(&[0xef, 0xbb, 0xbf, b'a'], -1),
            (Some(c"utf-8"), 3)
        );
        assert_eq!(
            detect_bom(&[0xff, 0xfe, 0x00, 0x00], -1),
            (Some(c"ucs-4le"), 4)
        );
        assert_eq!(
            detect_bom(&[0xff, 0xfe, b'a', 0], UCS2 | LITTLE),
            (Some(c"ucs-2le"), 2)
        );
        assert_eq!(
            detect_bom(&[0xff, 0xfe, b'a', 0], -1),
            (Some(c"utf-16le"), 2)
        );
        assert_eq!(
            detect_bom(&[0xfe, 0xff, 0, b'a'], UCS2),
            (Some(c"ucs-2"), 2)
        );
        assert_eq!(detect_bom(&[0xfe, 0xff, 0, b'a'], -1), (Some(c"utf-16"), 2));
        assert_eq!(detect_bom(&[0, 0, 0xfe, 0xff], -1), (Some(c"ucs-4"), 4));
        assert_eq!(detect_bom(b"hello", -1), (None, 2));
    }
}
