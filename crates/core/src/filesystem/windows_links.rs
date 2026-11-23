//! Shell-link resolution and reparse-point detection.
use crate::allocation::{AllocationHost, reovim_xfree};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    fn utf8_to_utf16(path: *const u8, len: i32, wide: *mut *mut u16) -> i32;
    fn utf16_to_utf8(wide: *const u16, len: i32, path: *mut *mut u8) -> i32;
    fn semsg(format: *const core::ffi::c_char, ...) -> bool;
    fn isalpha(value: i32) -> i32;

}

#[repr(C)]
struct Shortcut {
    create: unsafe extern "C" fn(*mut *mut c_void) -> i32,
    query_persist: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32,
    load: unsafe extern "C" fn(*mut c_void, *const u16) -> i32,
    target: unsafe extern "C" fn(*mut c_void, *mut u16, i32) -> i32,
    release_persist: unsafe extern "C" fn(*mut c_void),
    release_link: unsafe extern "C" fn(*mut c_void),
}

unsafe extern "system" {
    fn CoInitialize(reserved: *mut c_void) -> i32;
    fn CoUninitialize();
    fn GetFileAttributesW(name: *const u16) -> u32;
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_resolve_shortcut(
    path: *const u8,
    limit: i32,
    api: &Shortcut,
) -> *mut u8 {
    unsafe {
        if path.is_null() {
            return ptr::null_mut();
        }
        let bytes = CStr::from_ptr(path.cast()).to_bytes();
        if bytes.len() <= 4 || !bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".lnk") {
            return ptr::null_mut();
        }

        let mut link = ptr::null_mut();
        let mut file = ptr::null_mut();
        let mut target = ptr::null_mut();
        CoInitialize(ptr::null_mut());
        if (api.create)(&mut link) == 0 {
            let mut name = ptr::null_mut();
            let result = utf8_to_utf16(path, -1, &mut name);
            if result != 0 {
                semsg(c"utf8_to_utf16 failed: %d".as_ptr().cast(), result);
            } else if !name.is_null() {
                if (api.query_persist)(link, &mut file) == 0 && (api.load)(file, name) == 0 {
                    let mut wide_target = vec![0u16; limit as usize];
                    if (api.target)(link, wide_target.as_mut_ptr(), limit) == 0
                        && wide_target[0] != 0
                    {
                        let result = utf16_to_utf8(wide_target.as_ptr(), -1, &mut target);
                        if result != 0 {
                            semsg(c"utf16_to_utf8 failed: %d".as_ptr().cast(), result);
                        }
                    }
                }
                reovim_xfree(name.cast(), &raw const reovim_allocation_host);
            }
        }
        if !file.is_null() {
            (api.release_persist)(file);
        }
        if !link.is_null() {
            (api.release_link)(link);
        }
        CoUninitialize();
        target
    }
}

fn separator(c: u16) -> bool {
    c == u16::from(b'/') || c == u16::from(b'\\')
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_is_reparse_point_include(
    path: *const u8,
    limit: usize,
    invalid: u32,
    reparse: u32,
) -> bool {
    unsafe {
        let mut wide = ptr::null_mut();
        let result = utf8_to_utf16(path, -1, &mut wide);
        if result != 0 {
            semsg(c"utf8_to_utf16 failed: %d".as_ptr().cast(), result);
            return false;
        }
        let mut start = wide;
        if isalpha(i32::from(*wide as u8)) != 0
            && *wide.add(1) == u16::from(b':')
            && separator(*wide.add(2))
        {
            start = wide.add(3);
        } else if separator(*wide) && separator(*wide.add(1)) {
            start = wide.add(2);
        }
        let mut found = false;
        while *start != 0 {
            let mut end = start;
            while *end != 0 && !separator(*end) {
                end = end.add(1);
            }
            if end.offset_from(wide) as usize >= limit {
                break;
            }
            // The converted name is private to this call. Terminate each prefix
            // temporarily so the native lookup sees precisely that component.
            let saved = *end;
            *end = 0;
            let attributes = GetFileAttributesW(wide);
            *end = saved;
            found = attributes != invalid && attributes & reparse != 0;
            if found || saved == 0 {
                break;
            }
            start = end.add(1);
        }
        reovim_xfree(wide.cast(), &raw const reovim_allocation_host);
        found
    }
}
