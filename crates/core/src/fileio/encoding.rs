//! Input encoding selection and Unicode byte-order marks.
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xmemdupz},
    text::length,
    value::mbyte::{MbyteHost, reovim_enc_canon_props, reovim_enc_canonize},
};
use core::{ffi::CStr, ptr, slice};

pub(super) const LATIN1: i32 = 1;
pub(super) const UTF8: i32 = 2;
pub(super) const UCS2: i32 = 4;
pub(super) const UCS4: i32 = 8;
pub(super) const UTF16: i32 = 16;
pub(super) const LITTLE: i32 = 0x80;

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_fileio_encoding_flags(
    mut name: *const u8,
    mb: &MbyteHost,
) -> i32 {
    unsafe {
        if *name == 0 {
            name = *mb.internal_encoding;
        }
        let props = reovim_enc_canon_props(name, mb);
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

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_fileio_need_conversion(
    name: *const u8,
    mb: &MbyteHost,
) -> bool {
    unsafe {
        let enc = *mb.internal_encoding;
        if *name == 0 || CStr::from_ptr(name.cast()) == CStr::from_ptr(enc.cast()) {
            return false;
        }
        let enc_flags = reovim_fileio_encoding_flags(enc, mb);
        let flags = reovim_fileio_encoding_flags(name, mb);
        (enc_flags == 0 || flags != enc_flags) && flags != UTF8
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_fileio_next_encoding(
    cursor: *mut *mut u8,
    owned: *mut bool,
    mb: &MbyteHost,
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
            let result = reovim_enc_canonize(portion.cast(), mb);
            reovim_xfree(portion, alloc);
            result
        } else {
            let result = reovim_enc_canonize(start, mb);
            *cursor = start.add(length(start));
            result
        };
        *owned = true;
        name
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_fileio_bom(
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

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_fileio_prep_exarg(
    e: *mut crate::command::ranges::Exarg,
    enc: *const u8,
    format: u8,
    bad: i32,
    binary: bool,
    alloc: *const AllocationHost,
) {
    unsafe {
        let n = length(enc);
        let cmd = crate::allocation::reovim_xmalloc(n + 15, alloc).cast::<u8>();
        (*e).cmd = cmd;
        ptr::copy_nonoverlapping(b"e ++enc=".as_ptr(), cmd, 8);
        ptr::copy_nonoverlapping(enc, cmd.add(8), n + 1);
        (*e).force_enc = 8;
        (*e).bad_char = bad;
        (*e).force_ff = i32::from(format);
        (*e).force_bin = if binary { 1 } else { 2 };
        (*e).read_edit = 0;
        (*e).forceit = 0;
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C-unwind" fn reovim_fileio_set_options(
    set: bool,
    e: *mut crate::command::ranges::Exarg,
    h: &crate::options::OptionHost,
) {
    use crate::options::{
        field, reovim_default_fileformat, reovim_get_fileformat_force, reovim_set_fileformat,
        reovim_set_options_bin,
    };
    unsafe {
        let w = &*h.windows;
        if set {
            if !e.is_null() && (*e).force_ff != 0 {
                reovim_set_fileformat(
                    reovim_get_fileformat_force(*w.current_buf, e.cast(), h),
                    2,
                    h,
                );
            } else if **h.fileformats != 0 {
                reovim_set_fileformat(reovim_default_fileformat(h), 2, h);
            }
        }
        if !e.is_null() && (*e).force_bin != 0 {
            let option = field::<i32>(*w.current_buf, h.buffer_binary);
            let old = *option;
            *option = i32::from((*e).force_bin == 1);
            reovim_set_options_bin(old, *option, 2, h);
        }
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C-unwind" fn reovim_fileio_set_encoding(
    e: *mut crate::command::ranges::Exarg,
    id: i32,
    h: &crate::options::OptionHost,
    alloc: *const AllocationHost,
) {
    use crate::options::{OptionData, OptionString, OptionValue, reovim_set_option_direct};
    unsafe {
        if (*e).force_enc == 0 {
            return;
        }
        let name = reovim_enc_canonize((*e).cmd.add((*e).force_enc as usize), h.mbyte);
        let val = OptionValue {
            kind: 2,
            data: OptionData {
                string: OptionString {
                    data: name,
                    size: length(name),
                },
            },
        };
        reovim_set_option_direct(id, val, 2, 0, h);
        reovim_xfree(name.cast(), alloc);
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_fileio_read_linenr(
    before: i32,
    start: *const u8,
    end: *const u8,
    current: i32,
) -> i32 {
    unsafe {
        let n = if end > start {
            end.offset_from(start) as usize
        } else {
            0
        };
        let newlines = if n == 0 {
            0
        } else {
            slice::from_raw_parts(start, n)
                .iter()
                .filter(|&&b| b == b'\n')
                .count() as i32
        };
        current - before + 1 + newlines
    }
}
