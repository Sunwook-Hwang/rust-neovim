//! Thin facade forwarding `os_signal` to `reovim-features`.
#![allow(clippy::missing_safety_doc, dead_code)]
pub use crate::upcalls_features::reovim_upcall_feat_os_signal_accept_deadly as reovim_signal_accept_deadly;
pub use crate::upcalls_features::reovim_upcall_feat_os_signal_init as reovim_signal_init;
pub use crate::upcalls_features::reovim_upcall_feat_os_signal_reject_deadly as reovim_signal_reject_deadly;
pub use crate::upcalls_features::reovim_upcall_feat_os_signal_stop as signal_stop;
pub use crate::upcalls_features::reovim_upcall_feat_os_signal_teardown as reovim_signal_teardown;
