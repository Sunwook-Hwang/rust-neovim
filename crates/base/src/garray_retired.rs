//! Retired `garray.c` (REOVIM_RUST_CORE): re-exports the `ga_*` C entry points defined directly
//! on the kernels in `crate::garray` (checked by `tests/core_retired_garray_memory_verify.py`).
#![allow(non_upper_case_globals)]
pub use crate::garray::{
    reovim_ga_append as ga_append, reovim_ga_append_via_ptr as ga_append_via_ptr,
    reovim_ga_clear as ga_clear, reovim_ga_clear_strings as ga_clear_strings,
    reovim_ga_concat as ga_concat, reovim_ga_concat_len as ga_concat_len,
    reovim_ga_concat_strings as ga_concat_strings, reovim_ga_grow as ga_grow,
    reovim_ga_init as ga_init,
};
