//! Shell-link resolution and reparse-point detection.
use core::{
    ffi::{CStr, c_void},
    marker::PhantomData,
    ptr::{self, NonNull},
};
use std::ffi::CString;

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

#[repr(transparent)]
#[derive(Clone, Copy)]
struct NullPtr(*mut c_void);

const NULL_PTR: NullPtr = NullPtr(ptr::null_mut());

/// Borrowed NUL-terminated UTF-16 string pointer for Win32 `*W` APIs.
#[repr(transparent)]
#[derive(Clone, Copy)]
struct WideCStr<'a>(*const u16, PhantomData<&'a [u16]>);

impl<'a> WideCStr<'a> {
    fn from_nul(slice: &'a [u16]) -> Option<Self> {
        slice
            .contains(&0)
            .then_some(Self(slice.as_ptr(), PhantomData))
    }
}

unsafe extern "system" {
    safe fn CoInitialize(reserved: NullPtr) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const Guid,
        outer: *mut c_void,
        clsctx: u32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
    safe fn GetFileAttributesW(name: WideCStr<'_>) -> u32;
}

/// RAII guard for a `CoInitialize`/`CoUninitialize` pair on the current thread.
struct ComGuard;

impl ComGuard {
    fn enter() -> Self {
        let _ = CoInitialize(NULL_PTR);
        Self
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: Pairs 1-to-1 with `CoInitialize` in `ComGuard::enter`, after all COM pointers drop.
        unsafe {
            CoUninitialize();
        }
    }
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

fn encode_utf16_nul(bytes: &[u8]) -> Vec<u16> {
    String::from_utf8_lossy(bytes)
        .encode_utf16()
        .chain(core::iter::once(0))
        .collect()
}

fn decode_utf16_nul(wide: &[u16]) -> Option<CString> {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    if end == 0 {
        return None;
    }
    CString::new(String::from_utf16_lossy(&wide[..end])).ok()
}

fn resolve_shortcut(path: &CStr, limit: usize) -> Option<CString> {
    if !has_lnk_extension(path.to_bytes()) {
        return None;
    }
    let _com = ComGuard::enter();
    let link = ShellLink::create()?;
    let wide_name = encode_utf16_nul(path.to_bytes());
    let file = link.query_persist()?;
    if !file.load(&wide_name) {
        return None;
    }
    let mut wide_target = vec![0u16; limit];
    if !link.get_path(&mut wide_target) {
        return None;
    }
    decode_utf16_nul(&wide_target)
}

/// `os_resolve_shortcut()`: the file that the shortcut `path` stands for.
pub fn os_resolve_shortcut(path: &CStr) -> Option<CString> {
    resolve_shortcut(path, 260)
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
    let mut wide_buf = encode_utf16_nul(path.to_bytes());
    let wide_len = wide_buf.len().saturating_sub(1);
    for end in reparse_prefix_ends(&wide_buf[..wide_len], limit) {
        // Terminate each prefix temporarily so the native lookup sees precisely that component.
        let saved = wide_buf[end];
        wide_buf[end] = 0;
        let attributes = WideCStr::from_nul(&wide_buf).map_or(invalid, GetFileAttributesW);
        wide_buf[end] = saved;
        if attributes != invalid && attributes & reparse != 0 {
            return true;
        }
    }
    false
}

/// `os_is_reparse_point_include()`: whether a link is somewhere in `path`.
pub fn os_is_reparse_point_include(path: &CStr) -> bool {
    is_reparse_point_include(path, 260, u32::MAX, 0x0400)
}

pub(crate) use os_is_reparse_point_include as reovim_os_is_reparse_point_include;
pub(crate) use os_resolve_shortcut as reovim_os_resolve_shortcut;

#[cfg(test)]
mod tests {
    use super::{
        WideCStr, decode_utf16_nul, encode_utf16_nul, has_lnk_extension, reparse_prefix_ends,
    };

    #[test]
    fn utf16_roundtrip_and_wide_cstr_validate_nul() {
        let wide = encode_utf16_nul(br"C:\tmp\hi");
        assert_eq!(wide.last(), Some(&0));
        assert!(WideCStr::from_nul(&wide).is_some());
        assert!(WideCStr::from_nul(&wide[..wide.len() - 1]).is_none());
        assert_eq!(decode_utf16_nul(&wide).as_deref(), Some(c"C:\\tmp\\hi"));
        assert_eq!(decode_utf16_nul(&[0]), None);
    }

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
