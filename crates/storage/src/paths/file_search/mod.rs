//! L2 `reovim-storage::paths::file_search`: context, state, init, iterate, find, and cursor search.
pub use super::identity::FileId;
pub use reovim_base::api_string::ApiString;
pub use reovim_base::grapheme::Break;
pub use reovim_base::libc_ext::isalpha;

pub mod cursor;
pub mod find;
pub mod init;
pub mod iterate;
pub mod state;

#[cfg(windows)]
pub const PATHSEPSTR: &[u8] = b"\\\0";
#[cfg(not(windows))]
pub const PATHSEPSTR: &[u8] = b"/\0";

/// Safe Rust NUL-terminated owned byte string replacing C `ApiString` (`xmalloc`/`xfree`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CBytes {
    buf: Vec<u8>,
}

impl Default for CBytes {
    fn default() -> Self {
        Self::empty()
    }
}

impl CBytes {
    pub fn empty() -> Self {
        Self { buf: vec![0] }
    }

    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut buf = Vec::with_capacity(bytes.len() + 1);
        buf.extend_from_slice(bytes);
        buf.push(0);
        Self { buf }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.buf.len() - 1
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len()]
    }

    #[inline]
    pub fn as_mut_bytes(&mut self) -> &mut [u8] {
        let n = self.len();
        &mut self.buf[..n]
    }

    #[inline]
    pub fn as_ptr(&self) -> *const u8 {
        self.buf.as_ptr()
    }

    #[inline]
    pub fn as_mut_ptr(&mut self) -> *mut u8 {
        self.buf.as_mut_ptr()
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.buf.push(0);
    }

    pub fn truncate(&mut self, new_len: usize) {
        let n = new_len.min(self.len());
        self.buf.truncate(n);
        self.buf.push(0);
    }

    pub fn remove_prefix(&mut self, count: usize) {
        let n = count.min(self.len());
        self.buf.drain(..n);
    }

    pub fn prepend_bytes(&mut self, prefix: &[u8]) {
        if prefix.is_empty() {
            return;
        }
        let mut next = Vec::with_capacity(prefix.len() + self.buf.len());
        next.extend_from_slice(prefix);
        next.extend_from_slice(&self.buf);
        self.buf = next;
    }

    /// Returns the length up to the first NUL byte (matching C `strlen`).
    #[inline]
    pub fn cstr_len(&self) -> usize {
        self.as_bytes()
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.len())
    }
}

pub struct StackFrame {
    pub fixed: CBytes,
    pub wild: CBytes,
    pub names: *mut *mut u8,
    pub count: i32,
    pub index: i32,
    pub stage: i32,
    pub level: i32,
    pub empty_star: i32,
}

impl StackFrame {
    pub fn new(fixed: &[u8], wild: &[u8], level: i32, empty_star: i32) -> Self {
        Self {
            fixed: CBytes::from_bytes(fixed),
            wild: CBytes::from_bytes(wild),
            names: core::ptr::null_mut(),
            count: 0,
            index: 0,
            stage: 0,
            level,
            empty_star,
        }
    }
}

impl Drop for StackFrame {
    fn drop(&mut self) {
        if !self.names.is_null() {
            // SAFETY: `names` is an array of `count` heap-allocated wildcard results owned by this frame.
            unsafe { crate::paths::wildcard::reovim_path_free_wild(self.count, self.names) };
        }
    }
}

pub struct VisitedEntry {
    pub wild: Option<CBytes>,
    pub valid: bool,
    pub id: FileId,
    pub name: CBytes,
}

pub struct VisitedList {
    pub name: CBytes,
    pub visited: Vec<VisitedEntry>,
}

#[derive(Default)]
pub struct Context {
    pub stack: Vec<StackFrame>,
    pub files: Option<usize>,
    pub dirs: Option<usize>,
    pub file_lists: Vec<VisitedList>,
    pub dir_lists: Vec<VisitedList>,
    pub file: CBytes,
    pub start: Option<CBytes>,
    pub fixed: CBytes,
    pub wild: Option<CBytes>,
    pub level: i32,
    pub stops: Option<Vec<CBytes>>,
    pub what: i32,
    pub tag: i32,
}

impl Context {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.stack.clear();
        self.stops = None;
        self.file.clear();
        self.start = None;
        self.fixed.clear();
        self.wild = None;
        self.level = 0;
    }

    pub fn clear_visited(&mut self) {
        self.file_lists.clear();
        self.dir_lists.clear();
        self.files = None;
        self.dirs = None;
    }
}

#[repr(C)]
pub struct StateCfg {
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
pub(super) unsafe fn cstr_into_cbytes(p: *mut u8) -> Option<CBytes> {
    if p.is_null() {
        return None;
    }
    // SAFETY: Caller transfers ownership of a NUL-terminated heap C string allocated via `xmalloc`.
    unsafe {
        let len = reovim_base::text::length(p);
        let bytes = CBytes::from_bytes(core::slice::from_raw_parts(p, len));
        reovim_base::allocation::reovim_xfree(p.cast());
        Some(bytes)
    }
}
