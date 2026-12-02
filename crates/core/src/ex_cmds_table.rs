//! The generated Ex command table (`ex_cmds_defs.rs`) and its entry type. It stays in
//! reovim-state with the other generated tables; reovim-command reads it.

#[repr(C)]
pub struct Definition {
    pub name: *mut u8,
    pub function: *const core::ffi::c_void,
    pub preview: *const core::ffi::c_void,
    pub flags: u32,
    pub address: i32,
}

#[repr(transparent)]
pub struct SyncCmdDefs<const N: usize>(pub [Definition; N]);
unsafe impl<const N: usize> Sync for SyncCmdDefs<N> {}

include!(concat!(env!("OUT_DIR"), "/ex_cmds_defs.rs"));
// Link stubs for `cargo test -p reovim-state`: these table entries now live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        ex_abbreviate(*mut core::ffi::c_void);
        ex_abclear(*mut core::ffi::c_void);
        ex_changes(*mut core::ffi::c_void);
        ex_clearjumps(*mut core::ffi::c_void);
        ex_delmarks(*mut core::ffi::c_void);
        ex_display(*mut core::ffi::c_void);
        ex_history(*mut core::ffi::c_void);
        ex_jumps(*mut core::ffi::c_void);
        ex_loadkeymap(*mut core::ffi::c_void);
        ex_loadview(*mut core::ffi::c_void);
        ex_map(*mut core::ffi::c_void);
        ex_mapclear(*mut core::ffi::c_void);
        ex_marks(*mut core::ffi::c_void);
        ex_mkrc(*mut core::ffi::c_void);
        ex_retab(*mut core::ffi::c_void);
        ex_unmap(*mut core::ffi::c_void);
    }
}
