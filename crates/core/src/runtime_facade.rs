//! Thin facade for `crate::runtime::*` forwarding to `reovim-runtime` via `crate::upcalls_runtime`.
//! All 20 `runtime` files (248 KB) live in `crates/runtime/src/runtime*`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_upper_case_globals
)]

pub use crate::upcalls_l4_eval::reovim_upcall_l4e_do_in_runtimepath as reovim_do_in_runtimepath;
pub use crate::upcalls_runtime::{
    reovim_upcall_rt_autoload_name as reovim_autoload_name,
    reovim_upcall_rt_do_source_str as reovim_do_source_str,
    reovim_upcall_rt_estack_pop as reovim_estack_pop,
    reovim_upcall_rt_estack_push as reovim_estack_push,
    reovim_upcall_rt_free_autoload_scriptnames as reovim_free_autoload_scriptnames,
    reovim_upcall_rt_free_scriptnames as reovim_free_scriptnames,
    reovim_upcall_rt_get_lib_dir as reovim_get_lib_dir,
    reovim_upcall_rt_search_path_validate as reovim_runtime_search_path_validate,
};

pub mod steel_loader {
    pub fn is_steel_startup_mode() -> bool {
        // SAFETY: Reads atomic Steel startup flag.
        unsafe { crate::upcalls_runtime::reovim_upcall_rt_is_steel_startup_mode() }
    }
    pub fn set_steel_startup_mode(on: bool) {
        // SAFETY: Sets atomic Steel startup flag during startup.
        unsafe { crate::upcalls_runtime::reovim_upcall_rt_set_steel_startup_mode(on) }
    }
    #[cfg(feature = "steel")]
    pub fn dump_require_stats() {
        // SAFETY: Dumps Steel require timing statistics on exit.
        unsafe { crate::upcalls_runtime::reovim_upcall_rt_dump_require_stats() }
    }
}

pub mod cache {
    pub fn rtp_generation() -> u64 {
        // SAFETY: Reads atomic runtimepath generation counter.
        unsafe { crate::upcalls_runtime::reovim_upcall_rt_rtp_generation() }
    }
}

pub mod commands {
    pub use crate::upcalls_runtime::reovim_upcall_rt_do_source as do_source;
}

pub mod lines {
    pub use crate::upcalls_runtime::{
        reovim_upcall_rt_source_breakpoint as reovim_source_breakpoint,
        reovim_upcall_rt_source_dbg_tick as reovim_source_dbg_tick,
        reovim_upcall_rt_source_finished as reovim_source_finished,
        reovim_upcall_rt_source_level as reovim_source_level,
    };
}

pub mod named {
    pub use crate::upcalls_runtime::{
        reovim_upcall_rt_runtime_get_named as reovim_runtime_get_named,
        reovim_upcall_rt_runtime_get_named_thread as reovim_runtime_get_named_thread,
        reovim_upcall_rt_runtime_inspect as reovim_runtime_inspect,
    };
}

pub mod retired {
    pub use crate::upcalls_runtime::{
        reovim_upcall_rt_cmd_source_buffer as c_cmd_source_buffer,
        reovim_upcall_rt_do_finish as c_do_finish, reovim_upcall_rt_do_in_path as c_do_in_path,
        reovim_upcall_rt_do_source as c_do_source,
        reovim_upcall_rt_estack_push_ufunc as c_estack_push_ufunc,
        reovim_upcall_rt_estack_sfile as c_estack_sfile,
        reovim_upcall_rt_find_script_by_name as c_find_script_by_name,
        reovim_upcall_rt_get_scriptname as c_get_scriptname,
        reovim_upcall_rt_get_sourced_lnum as c_get_sourced_lnum,
        reovim_upcall_rt_getsourceline as c_getsourceline,
        reovim_upcall_rt_new_script_item as c_new_script_item,
        reovim_upcall_rt_script_autoload as c_script_autoload,
        reovim_upcall_rt_script_is_lua as c_script_is_lua,
        reovim_upcall_rt_source_runtime as c_source_runtime,
        reovim_upcall_rt_source_runtime_vim_lua as c_source_runtime_vim_lua,
        reovim_upcall_rt_sourcing_a_script as c_sourcing_a_script,
        reovim_upcall_rt_stacktrace_create as c_stacktrace_create,
    };
    pub use crate::value::abi_types::{exestack, script_items};
}
