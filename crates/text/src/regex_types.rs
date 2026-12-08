//! Shared regex ABI types (`Prog`) for L3 `reovim-text` (`R1a`).

use core::ffi::c_void;
pub use reovim_base::Position;

#[repr(C)]
pub struct Prog {
    pub engine: *mut c_void,
    pub flags: u32,
    pub engine_number: u32,
    pub re_flags: u32,
    pub in_use: bool,
}

#[repr(C)]
pub struct Match {
    pub prog: *mut Prog,
    pub start: [*mut u8; 10],
    pub end: [*mut u8; 10],
    pub col: i32,
    pub ic: bool,
}

impl Match {
    #[inline]
    pub const fn for_prog(prog: *mut Prog, ic: bool) -> Self {
        Self {
            prog,
            start: [core::ptr::null_mut(); 10],
            end: [core::ptr::null_mut(); 10],
            col: 0,
            ic,
        }
    }
}

impl Default for Match {
    #[inline]
    fn default() -> Self {
        Self::for_prog(core::ptr::null_mut(), false)
    }
}
