//! Retired C entry points and globals for `neovim/src/nvim/os/pty_conpty_win.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::imp::{Close, Create, Resize, reovim_os_dyn_conpty_init, reovim_os_has_conpty_working};
use reovim_base::SyncCell;

pub static pCreatePseudoConsole: SyncCell<Option<Create>> = SyncCell::new(None);

pub static pResizePseudoConsole: SyncCell<Option<Resize>> = SyncCell::new(None);

pub static pClosePseudoConsole: SyncCell<Option<Close>> = SyncCell::new(None);

pub use super::imp::{
    reovim_os_dyn_conpty_init as os_dyn_conpty_init,
    reovim_os_has_conpty_working as os_has_conpty_working,
};
