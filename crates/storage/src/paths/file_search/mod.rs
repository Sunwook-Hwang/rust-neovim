//! L2 `reovim-storage::paths::file_search`: context, state, init, iterate, find, and cursor search.
pub use super::identity::FileId;
pub use reovim_base::allocation::AllocationHost;
pub use reovim_base::api_string::ApiString;
pub use reovim_base::grapheme::Break;
pub use reovim_base::libc_ext::{isalpha, strtol};

pub mod cursor;
pub mod find;
pub mod init;
pub mod iterate;
pub mod state;

#[cfg(windows)]
pub const PATHSEPSTR: &[u8] = b"\\\0";
#[cfg(not(windows))]
pub const PATHSEPSTR: &[u8] = b"/\0";

#[repr(C)]
pub struct Stack {
    pub prev: *mut Stack,
    pub fixed: ApiString,
    pub wild: ApiString,
    pub names: *mut *mut u8,
    pub count: i32,
    pub index: i32,
    pub stage: i32,
    pub level: i32,
    pub empty_star: i32,
}

#[repr(C)]
pub struct Visited {
    pub next: *mut Visited,
    pub wild: *mut u8,
    pub valid: bool,
    pub id: FileId,
    pub name: [u8; 0],
}

#[repr(C)]
pub struct List {
    pub next: *mut List,
    pub name: *mut u8,
    pub visited: *mut Visited,
}

#[repr(C)]
pub struct Context {
    pub stack: *mut Stack,
    pub files: *mut List,
    pub dirs: *mut List,
    pub file_lists: *mut List,
    pub dir_lists: *mut List,
    pub file: ApiString,
    pub start: ApiString,
    pub fixed: ApiString,
    pub wild: ApiString,
    pub level: i32,
    pub stops: *mut ApiString,
    pub what: i32,
    pub tag: i32,
}

#[repr(C)]
pub struct StateCfg {
    pub alloc: *const AllocationHost,
    pub mbyte: *const core::ffi::c_void,
    pub scratch: *mut ApiString,
    pub maxpath: usize,
    pub ignore_case: *const i32,
    pub breaks: Break,
    pub compare: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub compare_n: unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
    pub stat: unsafe extern "C" fn(*const u8, *mut FileId) -> bool,
    pub trace_list: Option<unsafe extern "C" fn(bool, *const u8)>,
}

// SAFETY: `StateCfg` holds process-global immutable pointers and callbacks.
unsafe impl Sync for StateCfg {}

#[inline]
pub(super) unsafe fn state_host() -> &'static StateCfg {
    // SAFETY: `reovim_upcall_l2_fs_state_host_ptr` returns `&STATE_HOST` with static lifetime.
    unsafe { &*crate::upcalls::reovim_upcall_l2_fs_state_host_ptr().cast::<StateCfg>() }
}

#[inline]
#[allow(non_snake_case)]
pub(super) unsafe fn FullName_save(name: *const u8, force: bool) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated path pointer.
    unsafe { super::resolve::reovim_path_save_full_name(name, force, super::retired::PLATFORM) }
}

#[inline]
pub(super) unsafe extern "C" fn fs_full_name(
    fname: *const u8,
    buf: *mut u8,
    len: usize,
    force: bool,
) -> i32 {
    // SAFETY: Caller passes valid path and output buffer pointers.
    unsafe {
        super::resolve::reovim_path_full_name(fname, buf, len, force, super::retired::PLATFORM)
    }
}

#[inline]
pub(super) unsafe fn fs_init_error(invalid_depth: bool) {
    // SAFETY: Delegates to `reovim_upcall_l2_fs_init_error`.
    unsafe { crate::upcalls::reovim_upcall_l2_fs_init_error(invalid_depth) }
}

#[inline]
pub(super) unsafe fn cstr_as_api_string(p: *mut u8) -> ApiString {
    // SAFETY: Caller passes a nullable NUL-terminated heap C string.
    unsafe {
        if p.is_null() {
            ApiString {
                data: core::ptr::null_mut(),
                size: 0,
            }
        } else {
            ApiString {
                data: p,
                size: reovim_base::text::length(p),
            }
        }
    }
}
