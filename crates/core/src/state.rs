//! Incremental replacements for Neovim's C core. The C ABI stays unchanged.
#![allow(clippy::missing_safety_doc)]

pub use reovim_base::allocation;
pub mod arglist;
pub mod autocmd;
pub use reovim_base::codec;
pub mod command;
pub mod completion;
pub mod decoration_diagnostic;
pub mod decoration_lifecycle;
pub mod decoration_provider;
pub mod diff;
pub mod environment;
pub mod event;
#[path = "../../state/src/event_multiqueue.rs"]
pub mod event_multiqueue;
pub mod extmark;
pub mod ffi;
pub mod fileio;
pub mod filesystem;
pub mod fold;
pub mod format;
pub mod foundations;
pub mod fuzzy;
pub use reovim_base::grapheme;
pub use reovim_base::hashtab;
pub mod highlight;
pub mod host_tables;
pub mod input;
pub use reovim_base::key_trace;
pub use reovim_base::keycodes;
pub use reovim_storage::linematch;
pub mod logging;
pub use reovim_base::maps;
pub use reovim_storage::marktree;
pub mod matches;
pub mod menu;
pub mod mpack;
pub mod options;
mod os_libcall;
pub mod os_proc;
#[cfg(unix)]
mod os_pty;
pub mod os_shell;
mod os_signal;
pub mod os_time;
#[cfg(windows)]
mod os_win_conpty;
#[cfg(windows)]
mod os_win_console;
#[cfg(windows)]
mod os_win_pty;
pub mod paths;
pub mod quickfix;
pub mod regex;
pub use reovim_base::render;
pub mod script;
pub mod search;
pub mod shada;
pub mod signs;
pub mod spell;
pub mod startup;

// Upstream Ex IDs remain stable. Steel commands extend the end of the table.
const EX_COMMAND_COUNT: i32 = 557 + if cfg!(feature = "steel") { 3 } else { 0 };
pub mod text;
pub use reovim_base::text_unicode;
pub use reovim_base::unicode;
pub use reovim_base::utf8;
pub use reovim_base::utf8proc;
pub mod version;

pub use reovim_base::hash::{reovim_hash_hash, reovim_hash_hash_len};

pub use reovim_base::garray;
pub mod value;
pub mod viml;

pub mod cursor;

pub mod syntax;

pub mod decoration;
pub mod decoration_retired;

pub mod highlight_group;

pub mod runtime;
pub mod runtime_rs;

pub mod profile;
pub mod profile_retired;

pub mod ex_session;

pub mod ex_eval;

pub mod storage;

pub mod message;

/// Defines `cfg(test)` link stubs for upcalls whose real definitions live in upper crates, so
/// `cargo test -p reovim-state` links. A stub returns the all-zero value of its return type; a
/// `singleton` stub returns a pointer to its own zeroed cell, like the real singleton accessors.
#[cfg(test)]
macro_rules! upcall_link_test_stubs {
    () => {};
    (singleton $n:ident() -> *mut $t:ty; $($rest:tt)*) => {
        #[unsafe(export_name = stringify!($n))]
        pub(crate) unsafe extern "C-unwind" fn $n() -> *mut $t {
            static mut CELL: [u64; 8] = [0; 8];
            (&raw mut CELL).cast()
        }
        crate::upcall_link_test_stubs! { $($rest)* }
    };
    ($n:ident($($t:ty),*) $(-> $r:ty)?; $($rest:tt)*) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(non_snake_case)]
        pub(crate) unsafe extern "C-unwind" fn $n($(_: $t),*) $(-> $r)? {
            // SAFETY: stub return types are plain C data (ints, bools, raw pointers, POD structs).
            unsafe { core::mem::zeroed() }
        }
        crate::upcall_link_test_stubs! { $($rest)* }
    };
}
#[cfg(test)]
pub(crate) use upcall_link_test_stubs;

mod upcall_checks_l2;
mod upcall_checks_l2_storage;
mod upcall_checks_l3;
mod upcall_checks_l4_eval;
mod upcall_checks_l5_cursor;
mod upcall_checks_l5_edit;
mod upcall_checks_l5_input;
pub mod upcall_exports_l0;
pub mod upcall_exports_l2;
pub mod upcall_exports_l3;
pub mod upcalls;
pub(crate) mod upcalls_l2;
pub(crate) mod upcalls_l2_storage;
pub(crate) mod upcalls_l3;
pub(crate) mod upcalls_l4_eval;
pub(crate) mod upcalls_l5_cursor;
pub(crate) mod upcalls_l5_edit;
pub(crate) mod upcalls_l5_input;
pub mod upcalls_l6_api;
pub mod upcalls_l6_grid;
pub mod upcalls_l6_screen;
pub mod upcalls_l6_ui;
pub mod upcalls_l8_l9;

pub mod tag;
