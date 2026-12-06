//! Thin facade forwarding `os_proc` to `reovim-features`.
#![allow(clippy::missing_safety_doc, dead_code)]
#[cfg(windows)]
pub use crate::upcalls_features::reovim_upcall_feat_os_proc_info as os_proc_info;
pub use crate::upcalls_features::{
    reovim_upcall_feat_os_proc_children as os_proc_children,
    reovim_upcall_feat_os_proc_running as os_proc_running,
    reovim_upcall_feat_os_proc_tree_kill as os_proc_tree_kill,
};
