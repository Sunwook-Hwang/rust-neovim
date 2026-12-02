//! Thin facade forwarding `os_signal` to `reovim-features`.
#![allow(clippy::missing_safety_doc, dead_code)]
use crate::upcalls_features::{
    reovim_upcall_feat_os_signal_accept_deadly, reovim_upcall_feat_os_signal_init,
    reovim_upcall_feat_os_signal_reject_deadly, reovim_upcall_feat_os_signal_stop,
    reovim_upcall_feat_os_signal_teardown,
};

pub unsafe extern "C" fn reovim_signal_init() {
    unsafe { reovim_upcall_feat_os_signal_init() }
}
pub unsafe extern "C" fn reovim_signal_teardown() {
    unsafe { reovim_upcall_feat_os_signal_teardown() }
}
pub unsafe extern "C" fn signal_stop() {
    // SAFETY: argument-free downcall to the features crate, which owns the signal state it stops.
    unsafe { reovim_upcall_feat_os_signal_stop() }
}
pub unsafe extern "C" fn reovim_signal_reject_deadly() {
    unsafe { reovim_upcall_feat_os_signal_reject_deadly() }
}
pub unsafe extern "C" fn reovim_signal_accept_deadly() {
    unsafe { reovim_upcall_feat_os_signal_accept_deadly() }
}
