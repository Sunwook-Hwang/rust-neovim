//! Shell-link resolution and reparse-point detection.
use crate::allocation::xfree;
use crate::value::mbyte::{utf8_to_utf16, utf16_to_utf8};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

// CLSID_ShellLink = {00021401-0000-0000-C000-000000000046}
const CLSID_SHELL_LINK: Guid = Guid {
    data1: 0x0002_1401,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};
// IID_IShellLinkW = {000214F9-0000-0000-C000-000000000046}
const IID_ISHELL_LINK_W: Guid = Guid {
    data1: 0x0002_14F9,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};
// IID_IPersistFile = {0000010b-0000-0000-C000-000000000046}
const IID_IPERSIST_FILE: Guid = Guid {
    data1: 0x0000_010B,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};

#[repr(C)]
struct IUnknownVtbl {
    _query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    _add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct IShellLinkWVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_path: unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut c_void, u32) -> i32,
}

#[repr(C)]
struct IPersistFileVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_class_id: unsafe extern "system" fn(*mut c_void, *mut Guid) -> i32,
    is_dirty: unsafe extern "system" fn(*mut c_void) -> i32,
    load: unsafe extern "system" fn(*mut c_void, *const u16, u32) -> i32,
}

#[repr(C)]
pub(crate) struct Shortcut {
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
    fn CoCreateInstance(
        rclsid: *const Guid,
        outer: *mut c_void,
        clsctx: u32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
    fn GetFileAttributesW(name: *const u16) -> u32;
}

unsafe extern "C" fn win_create_link(link: *mut *mut c_void) -> i32 {
    unsafe {
        CoCreateInstance(
            &CLSID_SHELL_LINK,
            ptr::null_mut(),
            1,
            &IID_ISHELL_LINK_W,
            link,
        )
    }
}
unsafe extern "C" fn win_query_persist(object: *mut c_void, file: *mut *mut c_void) -> i32 {
    unsafe {
        let vtbl = *object.cast::<*const IShellLinkWVtbl>();
        ((*vtbl).query_interface)(object, &IID_IPERSIST_FILE, file)
    }
}
unsafe extern "C" fn win_load_link(object: *mut c_void, name: *const u16) -> i32 {
    unsafe {
        let vtbl = *object.cast::<*const IPersistFileVtbl>();
        ((*vtbl).load)(object, name, 0) // STGM_READ
    }
}
unsafe extern "C" fn win_link_target(object: *mut c_void, name: *mut u16, size: i32) -> i32 {
    unsafe {
        let vtbl = *object.cast::<*const IShellLinkWVtbl>();
        let mut find_data = [0u8; 592]; // sizeof(WIN32_FIND_DATAW) == 592
        ((*vtbl).get_path)(object, name, size, find_data.as_mut_ptr().cast(), 0)
    }
}
unsafe extern "C" fn win_release_unknown(object: *mut c_void) {
    unsafe {
        let vtbl = *object.cast::<*const IUnknownVtbl>();
        ((*vtbl).release)(object);
    }
}

static WIN_SHORTCUT: Shortcut = Shortcut {
    create: win_create_link,
    query_persist: win_query_persist,
    load: win_load_link,
    target: win_link_target,
    release_persist: win_release_unknown,
    release_link: win_release_unknown,
};

pub(crate) unsafe fn reovim_os_resolve_shortcut(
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
                crate::message::semsg_bytes(format!("utf8_to_utf16 failed: {result}").as_bytes());
            } else if !name.is_null() {
                if (api.query_persist)(link, &mut file) == 0 && (api.load)(file, name) == 0 {
                    let mut wide_target = vec![0u16; limit as usize];
                    if (api.target)(link, wide_target.as_mut_ptr(), limit) == 0
                        && wide_target[0] != 0
                    {
                        let result = utf16_to_utf8(wide_target.as_ptr(), -1, &mut target);
                        if result != 0 {
                            crate::message::semsg_bytes(
                                format!("utf16_to_utf8 failed: {result}").as_bytes(),
                            );
                        }
                    }
                }
                xfree(name.cast());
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

pub unsafe extern "C" fn os_resolve_shortcut(path: *const u8) -> *mut u8 {
    unsafe { reovim_os_resolve_shortcut(path, 260, &WIN_SHORTCUT) }
}

fn separator(c: u16) -> bool {
    c == u16::from(b'/') || c == u16::from(b'\\')
}

/// Returns the end index of each path prefix in `wide` (excluding drive / UNC root)
/// whose length is strictly less than `limit`.
fn reparse_prefix_ends(wide: &[u16], limit: usize) -> Vec<usize> {
    let mut start = if wide.len() >= 3
        && u8::try_from(wide[0]).is_ok_and(|b| b.is_ascii_alphabetic())
        && wide[1] == u16::from(b':')
        && separator(wide[2])
    {
        3
    } else if wide.len() >= 2 && separator(wide[0]) && separator(wide[1]) {
        2
    } else {
        0
    };
    let mut ends = Vec::new();
    while start < wide.len() {
        let mut end = start;
        while end < wide.len() && !separator(wide[end]) {
            end += 1;
        }
        if end >= limit {
            break;
        }
        ends.push(end);
        if end == wide.len() {
            break;
        }
        start = end + 1;
    }
    ends
}

pub(crate) unsafe fn reovim_os_is_reparse_point_include(
    path: *const u8,
    limit: usize,
    invalid: u32,
    reparse: u32,
) -> bool {
    unsafe {
        let mut wide = ptr::null_mut();
        let result = utf8_to_utf16(path, -1, &mut wide);
        if result != 0 {
            crate::message::semsg_bytes(format!("utf8_to_utf16 failed: {result}").as_bytes());
            return false;
        }
        let mut wide_len = 0;
        while *wide.add(wide_len) != 0 {
            wide_len += 1;
        }
        let wide_buf = core::slice::from_raw_parts_mut(wide, wide_len + 1);
        let mut found = false;
        for end in reparse_prefix_ends(&wide_buf[..wide_len], limit) {
            // The converted name is private to this call. Terminate each prefix
            // temporarily so the native lookup sees precisely that component.
            let saved = wide_buf[end];
            wide_buf[end] = 0;
            let attributes = GetFileAttributesW(wide_buf.as_ptr());
            wide_buf[end] = saved;
            if attributes != invalid && attributes & reparse != 0 {
                found = true;
                break;
            }
        }
        xfree(wide.cast());
        found
    }
}

pub unsafe extern "C" fn os_is_reparse_point_include(path: *const u8) -> bool {
    unsafe { reovim_os_is_reparse_point_include(path, 260, u32::MAX, 0x0400) }
}

#[cfg(test)]
mod tests {
    use super::reparse_prefix_ends;

    #[test]
    fn reparse_prefix_ends_skips_roots_and_honors_limit() {
        let to_u16 = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(
            reparse_prefix_ends(&to_u16(r"C:\a\bb\c"), 260),
            vec![4, 7, 9]
        );
        assert_eq!(reparse_prefix_ends(&to_u16(r"C:\a\bb\c"), 7), vec![4]);
        assert_eq!(
            reparse_prefix_ends(&to_u16(r"\\srv\share"), 260),
            vec![5, 11]
        );
        assert_eq!(
            reparse_prefix_ends(&to_u16(r"C:\"), 260),
            Vec::<usize>::new()
        );
        assert_eq!(reparse_prefix_ends(&[], 260), Vec::<usize>::new());
    }
}
