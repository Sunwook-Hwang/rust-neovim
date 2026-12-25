//! Shell-link resolution and reparse-point detection.
use crate::allocation::xfree;
use crate::value::mbyte::{utf8_to_utf16, utf16_to_utf8};
use core::{
    ffi::{CStr, c_void},
    ptr::{self, NonNull},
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

/// Owned COM interface pointer released via `IUnknown::Release` on drop.
struct ComPtr(NonNull<c_void>);

impl Drop for ComPtr {
    fn drop(&mut self) {
        let object = self.0.as_ptr();
        // SAFETY: `ComPtr` is only constructed from a live COM interface pointer returned by
        // `CoCreateInstance` or `QueryInterface`; its leading vtable slot is `IUnknownVtbl`.
        unsafe {
            let vtbl = *object.cast::<*const IUnknownVtbl>();
            ((*vtbl).release)(object);
        }
    }
}

/// Owned `IShellLinkW` COM interface handle.
struct ShellLink(ComPtr);

impl ShellLink {
    fn create() -> Option<Self> {
        let mut raw = ptr::null_mut();
        // SAFETY: `CLSID_SHELL_LINK` and `IID_ISHELL_LINK_W` are valid static GUIDs;
        // `CoCreateInstance` writes an owned `IShellLinkW` pointer into `raw` on `S_OK` (0).
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_SHELL_LINK,
                ptr::null_mut(),
                1,
                &IID_ISHELL_LINK_W,
                &mut raw,
            )
        };
        if hr != 0 {
            return None;
        }
        NonNull::new(raw).map(|ptr| Self(ComPtr(ptr)))
    }

    fn query_persist(&self) -> Option<PersistFile> {
        let object = self.0.0.as_ptr();
        let mut raw = ptr::null_mut();
        // SAFETY: `self` holds a live `IShellLinkW` pointer; `QueryInterface` writes an owned
        // `IPersistFile` pointer into `raw` on `S_OK` (0).
        let hr = unsafe {
            let vtbl = *object.cast::<*const IShellLinkWVtbl>();
            ((*vtbl).query_interface)(object, &IID_IPERSIST_FILE, &mut raw)
        };
        if hr != 0 {
            return None;
        }
        NonNull::new(raw).map(|ptr| PersistFile(ComPtr(ptr)))
    }

    fn get_path(&self, buf: &mut [u16]) -> bool {
        let Ok(len) = i32::try_from(buf.len()) else {
            return false;
        };
        let object = self.0.0.as_ptr();
        let mut find_data = [0u8; 592]; // sizeof(WIN32_FIND_DATAW) == 592
        // SAFETY: `self` holds a live `IShellLinkW` pointer, `buf` is writable for `len` `u16`
        // elements, and `find_data` has the exact size of `WIN32_FIND_DATAW`.
        let hr = unsafe {
            let vtbl = *object.cast::<*const IShellLinkWVtbl>();
            ((*vtbl).get_path)(
                object,
                buf.as_mut_ptr(),
                len,
                find_data.as_mut_ptr().cast(),
                0,
            )
        };
        hr == 0 && !buf.is_empty() && buf[0] != 0
    }
}

/// Owned `IPersistFile` COM interface handle.
struct PersistFile(ComPtr);

impl PersistFile {
    fn load(&self, wide_nul: &[u16]) -> bool {
        assert!(
            wide_nul.last() == Some(&0),
            "PersistFile::load requires a NUL-terminated UTF-16 slice"
        );
        let object = self.0.0.as_ptr();
        // SAFETY: `self` holds a live `IPersistFile` pointer and `wide_nul` is NUL-terminated.
        let hr = unsafe {
            let vtbl = *object.cast::<*const IPersistFileVtbl>();
            ((*vtbl).load)(object, wide_nul.as_ptr(), 0) // STGM_READ
        };
        hr == 0
    }
}

/// Returns `true` when `path` has a non-empty stem followed by a `.lnk` suffix (ASCII case-insensitive).
fn has_lnk_extension(path: &[u8]) -> bool {
    path.len() > 4 && path[path.len() - 4..].eq_ignore_ascii_case(b".lnk")
}

fn resolve_shortcut(path: &CStr, limit: usize) -> *mut u8 {
    if !has_lnk_extension(path.to_bytes()) {
        return ptr::null_mut();
    }

    let mut target = ptr::null_mut();
    // SAFETY: `CoInitialize`/`CoUninitialize` bracket COM usage on this thread, with all
    // `ShellLink`/`PersistFile` handles dropped inside the inner block before `CoUninitialize`.
    // `path` is NUL-terminated, and `name` is allocated by `utf8_to_utf16` and freed with `xfree`.
    unsafe {
        CoInitialize(ptr::null_mut());
        {
            if let Some(link) = ShellLink::create() {
                let mut name = ptr::null_mut();
                let result = utf8_to_utf16(path.as_ptr().cast(), -1, &mut name);
                if result != 0 {
                    crate::message::semsg_bytes(
                        format!("utf8_to_utf16 failed: {result}").as_bytes(),
                    );
                } else if !name.is_null() {
                    let mut name_len = 0;
                    while *name.add(name_len) != 0 {
                        name_len += 1;
                    }
                    let wide_name = core::slice::from_raw_parts(name, name_len + 1);
                    if let Some(file) = link.query_persist()
                        && file.load(wide_name)
                    {
                        let mut wide_target = vec![0u16; limit];
                        if link.get_path(&mut wide_target) {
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
        }
        CoUninitialize();
    }
    target
}

/// # Safety
/// `path` must be null or point to a valid NUL-terminated UTF-8 string.
pub unsafe extern "C" fn os_resolve_shortcut(path: *const u8) -> *mut u8 {
    if path.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: caller guarantees non-null `path` is NUL-terminated.
    let cstr = unsafe { CStr::from_ptr(path.cast()) };
    resolve_shortcut(cstr, 260)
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

fn is_reparse_point_include(path: &CStr, limit: usize, invalid: u32, reparse: u32) -> bool {
    // SAFETY: `path` is NUL-terminated; `utf8_to_utf16` returns a NUL-terminated `xmalloc`
    // buffer on success which is mutated in place and freed with `xfree` before returning.
    unsafe {
        let mut wide = ptr::null_mut();
        let result = utf8_to_utf16(path.as_ptr().cast(), -1, &mut wide);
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

/// # Safety
/// `path` must point to a valid NUL-terminated UTF-8 string.
pub unsafe extern "C" fn os_is_reparse_point_include(path: *const u8) -> bool {
    // SAFETY: caller guarantees `path` is a valid NUL-terminated string.
    let cstr = unsafe { CStr::from_ptr(path.cast()) };
    is_reparse_point_include(cstr, 260, u32::MAX, 0x0400)
}

pub(crate) use os_is_reparse_point_include as reovim_os_is_reparse_point_include;
pub(crate) use os_resolve_shortcut as reovim_os_resolve_shortcut;

#[cfg(test)]
mod tests {
    use super::{has_lnk_extension, reparse_prefix_ends};

    #[test]
    fn has_lnk_extension_checks_stem_and_case() {
        assert!(has_lnk_extension(b"a.lnk"));
        assert!(has_lnk_extension(br"C:\dir\foo.LNK"));
        assert!(has_lnk_extension(b"file.LnK"));
        assert!(!has_lnk_extension(b".lnk"));
        assert!(!has_lnk_extension(b"lnk"));
        assert!(!has_lnk_extension(b"a.lnk.txt"));
        assert!(!has_lnk_extension(b""));
    }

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
