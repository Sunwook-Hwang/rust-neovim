//! Thin facade forwarding `os_proc` to `reovim-features`.
#![allow(clippy::missing_safety_doc, dead_code)]
#[cfg(windows)]
use crate::allocation::Arena;
#[cfg(windows)]
use crate::script::api_object::ApiDict;
#[cfg(windows)]
use crate::upcalls_features::reovim_upcall_feat_os_proc_info;
use crate::upcalls_features::{
    reovim_upcall_feat_os_proc_children, reovim_upcall_feat_os_proc_running,
    reovim_upcall_feat_os_proc_tree_kill,
};

pub unsafe extern "C" fn os_proc_children(pid: i32, out: *mut *mut i32, count: *mut usize) -> i32 {
    // SAFETY: forwards the caller's pid and out/count pointers unchanged to the features-crate definition, which has the same contract.
    unsafe { reovim_upcall_feat_os_proc_children(pid, out, count) }
}
pub unsafe extern "C" fn os_proc_running(pid: i32) -> bool {
    unsafe { reovim_upcall_feat_os_proc_running(pid) }
}
pub unsafe extern "C" fn os_proc_tree_kill(pid: i32, sig: i32) -> bool {
    // SAFETY: plain pid/signal values forwarded to the features-crate definition; no pointers cross the call.
    unsafe { reovim_upcall_feat_os_proc_tree_kill(pid, sig) }
}
#[cfg(windows)]
pub unsafe extern "C" fn os_proc_info(pid: i32, arena: *mut Arena) -> ApiDict {
    unsafe { reovim_upcall_feat_os_proc_info(pid, arena) }
}
