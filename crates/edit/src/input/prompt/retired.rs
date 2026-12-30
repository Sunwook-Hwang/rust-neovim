//! Retired `input.c` (REOVIM_RUST_CORE): its three C entry points, the
//! `reovim_prompt_input_host` table and the `static` translation callback the table named
//! now live here. Every pointer names the same object or function as the original C
//! initializer (checked by `tests/input_retired_input_verify.py`).
#![allow(non_upper_case_globals, dead_code)]
use super::reovim_get_keystroke;
use core::ffi::c_void;

/// `get_keystroke()` of the retired file.
pub use super::reovim_get_keystroke as get_keystroke;
