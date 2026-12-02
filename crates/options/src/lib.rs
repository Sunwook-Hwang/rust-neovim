//! Parallel sibling crate `reovim-options` (`options.rs` + `options/*`, 552 KB).
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_state::*;

/// Zero-returning link stubs for `cargo test -p reovim-options`: the callbacks the option
/// table names are defined in upper crates (same shape as the reovim-state test stubs).
#[cfg(test)]
macro_rules! upcall_link_test_stubs {
    ($($n:ident($($t:ty),*) $(-> $r:ty)?;)*) => {$(
        #[unsafe(export_name = stringify!($n))]
        #[allow(non_snake_case)]
        pub(crate) unsafe extern "C-unwind" fn $n($(_: $t),*) $(-> $r)? {
            // SAFETY: stub return types are plain C data (ints, bools, raw pointers, POD structs).
            unsafe { core::mem::zeroed() }
        }
    )*};
}
#[cfg(test)]
pub(crate) use upcall_link_test_stubs;

pub mod options;
pub mod upcall_exports;
