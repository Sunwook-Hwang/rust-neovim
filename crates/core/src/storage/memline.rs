//! Thin facade re-exporting L2 `reovim_storage::memline` and keeping core-side submodules.
use crate::{
    allocation::reovim_xfree,
    garray::string_len,
    storage::memfile::{self, Block},
};
use core::{ffi::c_void, mem, ptr};
pub use reovim_storage::memline::*;

pub mod discovery;
pub mod lifecycle;
pub mod native;
pub mod recovery;
pub mod report;
pub mod selection;

pub use reovim_ml_append_buffer as ml_append_buf;
pub use reovim_ml_delete_buffer as ml_delete_buf;
pub use reovim_ml_replace_buf as ml_replace_buf;
