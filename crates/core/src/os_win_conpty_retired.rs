//! Retired C entry points for `neovim/src/nvim/os/pty_conpty_win.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

pub use super::imp::{
    reovim_os_dyn_conpty_init as os_dyn_conpty_init,
    reovim_os_has_conpty_working as os_has_conpty_working,
};
