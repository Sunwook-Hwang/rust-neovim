//! Growing array layout and allocation/sort helpers (`R1a`).

pub use crate::text::length as string_len;

#[repr(C)]
pub struct GArray {
    pub len: i32,
    pub maxlen: i32,
    pub itemsize: i32,
    pub growsize: i32,
    pub data: *mut u8,
}

pub use crate::allocation::{
    reovim_xfree as free, reovim_xmalloc as alloc, reovim_xrealloc as realloc,
};
