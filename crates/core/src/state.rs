//! Incremental replacements for Neovim's C core. The C ABI stays unchanged.
#![allow(clippy::missing_safety_doc)]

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
pub mod diff;
pub mod environment;
pub mod event;
#[path = "../../state/src/event_multiqueue.rs"]
pub mod event_multiqueue;
pub mod extmark;
pub mod ffi;
mod fileio;
pub mod filesystem;
pub mod fold;
pub mod format;
pub mod foundations;
pub mod fuzzy;
pub use reovim_base::grapheme;
pub mod grid;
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
mod os_proc;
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
mod shada;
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
mod version;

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
pub mod screen;

pub mod ui;

pub mod compositor;

pub mod drawline;

pub mod statusline;

pub mod profile;
pub mod profile_retired;

pub mod ex_session;

pub mod ex_eval;

pub mod storage;

pub mod popupmenu;

pub mod message;

pub mod ui_client;

mod terminal;
mod terminfo;
mod tui;

mod upcall_checks_l2;
mod upcall_checks_l2_storage;
mod upcall_checks_l3;
mod upcall_checks_l4_eval;
mod upcall_checks_l5_cursor;
mod upcall_checks_l5_edit;
mod upcall_checks_l5_input;
mod upcall_checks_l6_api;
mod upcall_checks_l6_grid;
mod upcall_checks_l6_screen;
mod upcall_checks_l6_ui;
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
pub(crate) mod upcalls_l6_api;
pub(crate) mod upcalls_l6_grid;
pub(crate) mod upcalls_l6_screen;
pub(crate) mod upcalls_l6_ui;
pub mod upcalls_l8_l9;

pub mod tag;
