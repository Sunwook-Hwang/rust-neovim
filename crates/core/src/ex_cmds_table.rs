//! The generated Ex command table (`ex_cmds_defs.rs`) and its entry type. It stays in
//! reovim-state with the other generated tables; reovim-command reads it, and its `handlers`
//! module says which function a [`Handler`] is.

use core::ffi::CStr;

pub struct Definition {
    pub name: &'static CStr,
    pub handler: Handler,
    pub preview: Option<Preview>,
    pub flags: u32,
    pub address: i32,
}

include!(concat!(env!("OUT_DIR"), "/ex_cmds_defs.rs"));
