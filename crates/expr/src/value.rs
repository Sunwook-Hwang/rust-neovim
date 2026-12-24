//! `value` as seen from L4: the reovim-state value module plus the expression evaluator.
pub use reovim_state::value::*;
pub use reovim_value::value::{buffer, decode, fs, string_sub};

// The private imports of `reovim_state::value` that the moved `use super::*` files rely on.
use crate::garray::{self, GArray};
use crate::hashtab::{HashItem, HashTable};
use core::ffi::c_void;
use core::mem::{offset_of, size_of};
use core::ptr;

pub mod builtin;
pub mod context;
pub mod expression;
