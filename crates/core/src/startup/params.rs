//! C ABI of `mparm_T` (`nvim/main.h`) and `alist_T`/`aentry_T` (`nvim/arglist_defs.h`).
//! Pointer fields borrow native argv or editor storage.
use crate::garray::GArray;
use core::ffi::{c_char, c_int};
use core::mem::{offset_of, size_of};
use core::ptr;

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct ArgEntry {
    pub name: *mut u8,
    pub number: i32,
}

#[repr(C)]
pub(super) struct ArgList {
    pub entries: GArray,
    pub refs: i32,
    pub id: i32,
}

const _: () = {
    assert!(size_of::<ArgEntry>() == 16);
    assert!(offset_of!(ArgList, id) == 28);
    assert!(size_of::<ArgList>() == 32);
};

impl ArgList {
    /// Returns the initialized argument-list entries as a Safe Rust slice.
    #[inline]
    pub(super) fn entries(&self) -> &[ArgEntry] {
        if self.entries.len <= 0 || self.entries.data.is_null() {
            &[]
        } else {
            // SAFETY: `self.entries.data` owns `len` initialized `ArgEntry` items.
            unsafe {
                core::slice::from_raw_parts(
                    self.entries.data.cast::<ArgEntry>(),
                    self.entries.len as usize,
                )
            }
        }
    }
    /// Returns `true` when the argument list contains no entries.
    #[inline]
    pub(super) fn is_empty(&self) -> bool {
        self.entries.len <= 0
    }
    /// Reserves capacity for at least `needed` additional entries.
    #[inline]
    pub(super) fn reserve(&mut self, needed: usize) {
        // SAFETY: `&mut self.entries` is a valid `GArray` with exclusive mutable access.
        unsafe {
            crate::garray::ga_grow(ptr::from_mut(&mut self.entries).cast(), needed);
        }
    }
}

/// Runs `f` with a shared reference to the editor's `global_alist`.
#[inline]
pub(super) fn with_global_alist<R>(f: impl FnOnce(&ArgList) -> R) -> R {
    // SAFETY: `global_alist` is a 32-byte 8-byte-aligned global storing an `alist_T` on the main thread.
    let list = unsafe { &*super::globals_retired::global_alist.get().cast::<ArgList>() };
    f(list)
}

/// Runs `f` with an exclusive mutable reference to the editor's `global_alist`.
#[inline]
pub(super) fn with_global_alist_mut<R>(f: impl FnOnce(&mut ArgList) -> R) -> R {
    // SAFETY: `global_alist` is a 32-byte 8-byte-aligned global storing an `alist_T` on the main thread.
    let list = unsafe { &mut *super::globals_retired::global_alist.get().cast::<ArgList>() };
    f(list)
}

#[repr(C)]
pub struct StartupParams {
    pub argc: c_int,
    pub argv: *mut *mut c_char,
    pub use_vimrc: *mut c_char,
    pub clean: bool,
    pub n_commands: c_int,
    pub commands: [*mut c_char; 10],
    pub cmds_tofree: [c_char; 10],
    pub n_pre_commands: c_int,
    pub pre_commands: [*mut c_char; 10],
    pub luaf: *mut c_char,
    pub lua_arg0: c_int,
    pub edit_type: c_int,
    pub tagname: *mut c_char,
    pub use_ef: *mut c_char,
    pub input_istext: bool,
    pub no_swap_file: c_int,
    pub use_debug_break_level: c_int,
    pub window_count: c_int,
    pub window_layout: c_int,
    pub diff_mode: c_int,
    pub listen_addr: *mut c_char,
    pub remote: c_int,
    pub server_addr: *mut c_char,
    pub scriptin: *mut c_char,
    pub scriptout: *mut c_char,
    pub scriptout_append: bool,
    pub had_stdin_file: bool,
}

impl Default for StartupParams {
    fn default() -> Self {
        Self {
            argc: 0,
            argv: ptr::null_mut(),
            use_vimrc: ptr::null_mut(),
            clean: false,
            n_commands: 0,
            commands: [ptr::null_mut(); 10],
            cmds_tofree: [0; 10],
            n_pre_commands: 0,
            pre_commands: [ptr::null_mut(); 10],
            luaf: ptr::null_mut(),
            lua_arg0: 0,
            edit_type: 0,
            tagname: ptr::null_mut(),
            use_ef: ptr::null_mut(),
            input_istext: false,
            no_swap_file: 0,
            use_debug_break_level: 0,
            window_count: 0,
            window_layout: 0,
            diff_mode: 0,
            listen_addr: ptr::null_mut(),
            remote: 0,
            server_addr: ptr::null_mut(),
            scriptin: ptr::null_mut(),
            scriptout: ptr::null_mut(),
            scriptout_append: false,
            had_stdin_file: false,
        }
    }
}

impl StartupParams {
    pub(super) fn for_argv(argc: c_int, argv: *mut *mut c_char) -> Self {
        Self {
            argc,
            argv,
            use_debug_break_level: -1,
            window_count: -1,
            lua_arg0: -1,
            ..Self::default()
        }
    }
}
