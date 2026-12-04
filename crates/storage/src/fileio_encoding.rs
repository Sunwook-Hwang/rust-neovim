//! Input encoding selection and Unicode byte-order marks.
use crate::upcalls::{
    reovim_upcall_l2_fileio_enc_canon_props, reovim_upcall_l2_fileio_enc_canonize,
    reovim_upcall_l2_fileio_p_enc,
};
use core::{ffi::CStr, ptr, slice};
use reovim_base::{
    allocation::{AllocationHost, reovim_xfree, reovim_xmemdupz},
    text::length,
};

pub const LATIN1: i32 = 1;
pub const UTF8: i32 = 2;
pub const UCS2: i32 = 4;
pub const UCS4: i32 = 8;
pub const UTF16: i32 = 16;
pub const LITTLE: i32 = 0x80;

pub unsafe extern "C" fn reovim_fileio_encoding_flags(mut name: *const u8) -> i32 {
    unsafe {
        if *name == 0 {
            name = reovim_upcall_l2_fileio_p_enc();
        }
        let props = reovim_upcall_l2_fileio_enc_canon_props(name);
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
}

pub unsafe extern "C" fn reovim_fileio_need_conversion(name: *const u8) -> bool {
    unsafe {
        let enc = reovim_upcall_l2_fileio_p_enc();
        if *name == 0 || CStr::from_ptr(name.cast()) == CStr::from_ptr(enc.cast()) {
            return false;
        }
        let enc_flags = reovim_fileio_encoding_flags(enc);
        let flags = reovim_fileio_encoding_flags(name);
        (enc_flags == 0 || flags != enc_flags) && flags != UTF8
    }
}

pub unsafe extern "C" fn reovim_fileio_next_encoding(
    cursor: *mut *mut u8,
    owned: *mut bool,
    alloc: *const AllocationHost,
) -> *mut u8 {
    unsafe {
        *owned = false;
        let start = *cursor;
        if *start == 0 {
            *cursor = ptr::null_mut();
            return c"".as_ptr().cast_mut().cast();
        }
        let bytes = slice::from_raw_parts(start, length(start));
        let name = if let Some(i) = bytes.iter().position(|&b| b == b',') {
            let portion = reovim_xmemdupz(start.cast(), i, alloc);
            *cursor = start.add(i + 1);
            let result = reovim_upcall_l2_fileio_enc_canonize(portion.cast());
            reovim_xfree(portion, alloc);
            result
        } else {
            let result = reovim_upcall_l2_fileio_enc_canonize(start);
            *cursor = start.add(length(start));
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
    unsafe {
        let prefix = slice::from_raw_parts(text, size.clamp(0, 4) as usize);
        let (name, n) = if prefix.starts_with(&[0xef, 0xbb, 0xbf]) && matches!(flags, -1 | UTF8 | 0)
        {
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
        };
        *len = n;
        name.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast())
    }
}
