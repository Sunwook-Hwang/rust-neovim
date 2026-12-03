//! Incremental replacements for Neovim's C core. The C ABI stays unchanged.
#![allow(clippy::missing_safety_doc)]

/// Set when `:redrawstatus` (without `!`) defers its immediate redraw/flush during
/// synchronous macro replay (`reg_executing != 0`). Cleared by `update_screen()` /
/// `redraw_statuslines()`, or flushed right before any wait point (`:sleep`,
/// `getchar()`, `input()`, prompts) inside `reovim_ui_flush()`.
pub static DEFERRED_MACRO_REDRAWSTATUS: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);

pub use reovim_base::allocation;
pub mod autocmd_facade;
pub use autocmd_facade as autocmd;
pub use reovim_base::codec;
pub mod completion_facade;
pub use completion_facade as completion;
pub mod decoration_provider;
pub mod environment;
pub mod event;
#[path = "../../state/src/event_multiqueue.rs"]
pub mod event_multiqueue;
pub mod extmark;
pub mod ffi;
pub mod fileio;
pub mod filesystem;
pub mod format;
pub mod foundations;
pub use reovim_base::grapheme;
pub use reovim_base::hashtab;
pub mod highlight;
pub mod host_tables;
pub use reovim_base::key_trace;
pub use reovim_base::keycodes;
pub use reovim_storage::linematch;
pub mod logging;
pub use reovim_base::maps;
pub use reovim_storage::marktree;
pub mod mpack;
pub mod options_facade;
pub use options_facade as options;
pub mod os_libcall;
pub mod os_proc;
pub mod os_shell;
pub mod os_signal;
pub mod os_time;
#[cfg(windows)]
mod os_win_conpty;
#[cfg(windows)]
mod os_win_console;
pub mod paths;
pub mod regex;
pub use reovim_base::render;
pub mod script;
pub mod search;
pub mod spell;
pub mod startup;

// Upstream Ex IDs remain stable. Steel commands extend the end of the table.
pub const EX_COMMAND_COUNT: i32 = 557 + if cfg!(feature = "steel") { 3 } else { 0 };
pub mod text;
pub use reovim_base::text_unicode;
pub use reovim_base::unicode;
pub use reovim_base::utf8;
pub use reovim_base::utf8proc;

pub use reovim_base::hash::{reovim_hash_hash, reovim_hash_hash_len};

pub use reovim_base::garray;
pub mod value;
pub use reovim_base::viml_vec;

pub mod decoration;
pub use reovim_storage::diff_engine;

pub mod runtime_facade;
pub use runtime_facade as runtime;
pub mod runtime_rs;

pub mod eval_funcs_table;
pub mod ex_cmds_table;

pub mod storage;

pub mod message;

/// Defines `cfg(test)` link stubs for upcalls whose real definitions live in upper crates, so
/// `cargo test -p reovim-state` links. A stub returns the all-zero value of its return type; a
/// `singleton` stub returns a pointer to its own zeroed cell, like the real singleton accessors.
#[cfg(test)]
macro_rules! upcall_link_test_stubs {
    (singleton $($n:ident() -> *mut $t:ty;)*) => {$(
        #[unsafe(export_name = stringify!($n))]
        pub(crate) unsafe extern "C-unwind" fn $n() -> *mut $t {
            static mut CELL: [u64; 8] = [0; 8];
            (&raw mut CELL).cast()
        }
    )*};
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

mod upcall_checks_l2;
mod upcall_checks_l2_storage;
mod upcall_checks_l3;
pub mod upcall_exports_l0;
pub mod upcall_exports_l2;
pub mod upcall_exports_l3;
pub mod upcall_exports_l4;
pub mod upcalls;
pub mod upcalls_events;
pub mod upcalls_features;
pub mod upcalls_l2;
pub mod upcalls_l2_storage;
pub mod upcalls_l3;
pub mod upcalls_l4_display;
pub mod upcalls_l4_eval;
pub mod upcalls_l5_cursor;
pub mod upcalls_l5_edit;
pub mod upcalls_l5_input;
pub mod upcalls_l6_api;
pub mod upcalls_l6_grid;
pub mod upcalls_l6_screen;
pub mod upcalls_l6_ui;
pub mod upcalls_l8_l9;
pub mod upcalls_options;
pub mod upcalls_runtime;

pub const RVI_VERSION_CSTR: &[u8] = concat!("rvim ", env!("RVI_VERSION"), "\0").as_bytes();
