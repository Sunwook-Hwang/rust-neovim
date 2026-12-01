//! Incremental replacements for Neovim's C core. The C ABI stays unchanged.

/// Steel builds put the Rust heap (Steel VM, compiler, startup image) on
/// mimalloc so pages freed after init go back to the OS. See
/// `docs/steel/m3-allocator.md`.
#[cfg(feature = "steel")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

pub use reovim_base::allocation;
pub mod api;
pub mod arglist;
pub mod autocmd;
pub use reovim_base::codec;
pub mod command;
pub mod completion;
pub mod decoration_diagnostic;
pub mod decoration_lifecycle;
pub mod decoration_provider;
mod diff;
mod environment;
pub mod event;
pub mod extmark;
pub(crate) mod ffi;
mod fileio;
mod filesystem;
pub mod fold;
pub mod format;
mod foundations;
pub mod fuzzy;
pub use reovim_base::grapheme;
pub mod grid;
pub mod hashtab;
pub mod highlight;
pub(crate) mod host_tables;
pub mod input;
pub use reovim_base::key_trace;
pub mod keycodes;
pub use reovim_storage::linematch;
mod logging;
pub mod lua;
pub use reovim_base::maps;
pub use reovim_storage::marktree;
pub mod matches;
pub mod menu;
pub mod mpack;
pub mod options;
mod os_libcall;
mod os_proc;
#[cfg(unix)]
mod os_pty;
mod os_shell;
mod os_signal;
mod os_time;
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
pub(crate) mod script;
pub mod search;
mod shada;
pub mod signs;
pub mod spell;
mod startup;
#[cfg(feature = "steel")]
pub(crate) mod steel;

// Upstream Ex IDs remain stable. Steel commands extend the end of the table.
const EX_COMMAND_COUNT: i32 = 557 + if cfg!(feature = "steel") { 3 } else { 0 };
pub mod text;
pub use reovim_base::text_unicode;
pub use reovim_base::unicode;
pub use reovim_base::utf8;
pub use reovim_base::utf8proc;
mod version;

pub use reovim_base::hash::{reovim_hash_hash, reovim_hash_hash_len};

pub mod garray;
pub mod value;
pub mod viml;

pub mod cursor;

pub mod syntax;

pub mod decoration;
pub mod decoration_retired;

pub mod highlight_group;

mod runtime;
pub(crate) mod runtime_rs;
pub mod screen;

pub mod ui;

pub mod compositor;

pub mod drawline;

pub mod statusline;

pub mod profile;
mod profile_retired;

pub mod ex_session;

pub mod ex_eval;

pub mod storage;

pub mod popupmenu;

pub mod message;

pub mod ui_client;

mod terminal;
mod terminfo;
mod tui;

mod upcall_checks;
mod upcall_checks_l8_l9;
pub(crate) mod upcalls;
pub(crate) mod upcalls_l8_l9;

pub mod tag;
