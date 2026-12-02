//! Link-time upcall declarations into `reovim-runtime` (`runtime` 20 files, 248 KB).

use crate::allocation::Arena;
use crate::script::api_object::ApiArray as Array;
use crate::upcalls_l4_eval::Getter;
use crate::value::{
    List,
    abi_types::{Exarg, ScriptContext},
    expr_types::StackEntry,
};
use core::ffi::c_void;

pub type SearchCallback = unsafe extern "C" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool;

#[cfg(not(test))]
unsafe extern "C-unwind" {
    pub fn reovim_upcall_rt_ex_finish(eap: *mut Exarg);
    pub fn reovim_upcall_rt_ex_options(eap: *mut Exarg);
    pub fn reovim_upcall_rt_ex_packadd(eap: *mut Exarg);
    pub fn reovim_upcall_rt_ex_packloadall(eap: *mut Exarg);
    pub fn reovim_upcall_rt_ex_runtime(eap: *mut Exarg);
    pub fn reovim_upcall_rt_ex_scriptencoding(eap: *mut Exarg);
    pub fn reovim_upcall_rt_ex_scriptnames(eap: *mut Exarg);
    pub fn reovim_upcall_rt_ex_source(eap: *mut Exarg);

    pub fn reovim_upcall_rt_do_in_path(
        path: *const u8,
        prefix: *const u8,
        name: *mut u8,
        flags: i32,
        callback: SearchCallback,
        cookie: *mut c_void,
    ) -> i32;
    pub fn reovim_upcall_rt_do_finish(eap: *mut Exarg, reanimate: bool);
    pub fn reovim_upcall_rt_do_source(
        fname: *mut u8,
        check_other: bool,
        is_vimrc: i32,
        ret_sid: *mut i32,
    ) -> i32;
    pub fn reovim_upcall_rt_do_source_str(str_: *const u8, traceback_name: *mut u8) -> i32;
    pub fn reovim_upcall_rt_estack_push(kind: i32, name: *mut u8, lnum: i32) -> *mut StackEntry;
    pub fn reovim_upcall_rt_estack_pop();
    pub fn reovim_upcall_rt_estack_push_ufunc(ufunc: *mut c_void, lnum: i32);
    pub fn reovim_upcall_rt_estack_sfile(which: i32) -> *mut u8;
    pub fn reovim_upcall_rt_get_lib_dir() -> *mut u8;
    pub fn reovim_upcall_rt_get_scriptname(
        script_ctx: ScriptContext,
        should_free: *mut bool,
    ) -> *mut u8;
    pub fn reovim_upcall_rt_get_sourced_lnum(fgetline: Option<Getter>, cookie: *mut c_void) -> i32;
    pub fn reovim_upcall_rt_getsourceline(
        c: i32,
        cookie: *mut c_void,
        indent: i32,
        do_concat: bool,
    ) -> *mut u8;
    pub fn reovim_upcall_rt_new_script_item(name: *mut u8, sid_out: *mut i32) -> *mut c_void;
    pub fn reovim_upcall_rt_script_autoload(name: *const u8, name_len: usize, reload: bool)
    -> bool;
    pub fn reovim_upcall_rt_script_is_lua(sid: i32) -> bool;
    pub fn reovim_upcall_rt_source_runtime(name: *mut u8, flags: i32) -> i32;
    pub fn reovim_upcall_rt_source_runtime_vim_lua(name: *mut u8, flags: i32) -> i32;
    pub fn reovim_upcall_rt_sourcing_a_script(eap: *mut Exarg) -> i32;
    pub fn reovim_upcall_rt_stacktrace_create() -> *mut List;
    pub fn reovim_upcall_rt_autoload_name(name: *const u8, len: usize) -> *mut u8;
    pub fn reovim_upcall_rt_free_scriptnames();
    pub fn reovim_upcall_rt_free_autoload_scriptnames();
    pub fn reovim_upcall_rt_search_path_validate();
    pub fn reovim_upcall_rt_rtp_generation() -> u64;
    pub fn reovim_upcall_rt_source_finished(getter: Option<Getter>, cookie: *mut c_void) -> bool;
    pub fn reovim_upcall_rt_source_level(cookie: *mut c_void) -> i32;
    pub fn reovim_upcall_rt_source_dbg_tick(cookie: *mut c_void) -> *mut i32;
    pub fn reovim_upcall_rt_source_breakpoint(cookie: *mut c_void) -> *mut i32;
    pub fn reovim_upcall_rt_runtime_inspect(arena: *mut Arena) -> Array;
    pub fn reovim_upcall_rt_runtime_get_named(
        lua: bool,
        patterns: Array,
        all: bool,
        arena: *mut Arena,
    ) -> Array;
    pub fn reovim_upcall_rt_runtime_get_named_thread(
        lua: bool,
        patterns: Array,
        all: bool,
    ) -> Array;
    pub fn reovim_upcall_rt_did_set_runtimepackpath(args: *mut c_void) -> *const u8;
    pub fn reovim_upcall_rt_f_getscriptinfo(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    pub fn reovim_upcall_rt_f_getstacktrace(
        a: *mut crate::value::Value,
        r: *mut crate::value::Value,
        d: crate::value::abi_types::EvalFuncData,
    );
    pub fn reovim_upcall_rt_is_steel_startup_mode() -> bool;
    pub fn reovim_upcall_rt_set_steel_startup_mode(on: bool);
    pub fn reovim_upcall_rt_dump_require_stats();
    pub fn reovim_upcall_rt_cmd_source_buffer(eap: *const Exarg, ex_lua: bool);
    pub fn reovim_upcall_rt_find_script_by_name(name: *const u8) -> i32;
}

// Direct-symbol wrappers for ex_cmds_defs.rs, options_table.rs, eval_funcs.rs:
pub unsafe extern "C-unwind" fn ex_finish(eap: *mut Exarg) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_rt_ex_finish(eap) }
}
pub unsafe extern "C-unwind" fn ex_options(eap: *mut Exarg) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_rt_ex_options(eap) }
}
pub unsafe extern "C-unwind" fn ex_packadd(eap: *mut Exarg) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_rt_ex_packadd(eap) }
}
pub unsafe extern "C-unwind" fn ex_packloadall(eap: *mut Exarg) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_rt_ex_packloadall(eap) }
}
pub unsafe extern "C-unwind" fn ex_runtime(eap: *mut Exarg) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_rt_ex_runtime(eap) }
}
pub unsafe extern "C-unwind" fn ex_scriptencoding(eap: *mut Exarg) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_rt_ex_scriptencoding(eap) }
}
pub unsafe extern "C-unwind" fn ex_scriptnames(eap: *mut Exarg) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_rt_ex_scriptnames(eap) }
}
pub unsafe extern "C-unwind" fn ex_source(eap: *mut Exarg) {
    // SAFETY: Caller obeys `ex_cmds_defs.rs` command table ABI.
    unsafe { reovim_upcall_rt_ex_source(eap) }
}
pub unsafe extern "C" fn did_set_runtimepackpath(
    args: *mut crate::options::OptionSet,
) -> *const u8 {
    // SAFETY: Caller obeys `options_table.rs` callback ABI.
    unsafe { reovim_upcall_rt_did_set_runtimepackpath(args.cast()) }
}
pub unsafe extern "C" fn f_getscriptinfo(
    a: *mut crate::value::Value,
    r: *mut crate::value::Value,
    d: crate::value::abi_types::EvalFuncData,
) {
    // SAFETY: Caller obeys `eval_funcs.rs` builtin ABI.
    unsafe { reovim_upcall_rt_f_getscriptinfo(a, r, d) }
}
pub unsafe extern "C" fn f_getstacktrace(
    a: *mut crate::value::Value,
    r: *mut crate::value::Value,
    d: crate::value::abi_types::EvalFuncData,
) {
    // SAFETY: Caller obeys `eval_funcs.rs` builtin ABI.
    unsafe { reovim_upcall_rt_f_getstacktrace(a, r, d) }
}

#[cfg(test)]
pub use test_stubs::*;

#[cfg(test)]
#[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
mod test_stubs {
    use super::*;

    macro_rules! stub_zero {
        ($($n:ident($($t:ty),*) $(-> $r:ty)?;)*) => {$(
            pub unsafe extern "C-unwind" fn $n($(_: $t),*) $(-> $r)? {
                // SAFETY: Return types are plain C POD / bool / pointers / unit.
                unsafe { core::mem::zeroed() }
            }
        )*};
    }

    stub_zero! {
        reovim_upcall_rt_ex_finish(*mut Exarg);
        reovim_upcall_rt_ex_options(*mut Exarg);
        reovim_upcall_rt_ex_packadd(*mut Exarg);
        reovim_upcall_rt_ex_packloadall(*mut Exarg);
        reovim_upcall_rt_ex_runtime(*mut Exarg);
        reovim_upcall_rt_ex_scriptencoding(*mut Exarg);
        reovim_upcall_rt_ex_scriptnames(*mut Exarg);
        reovim_upcall_rt_ex_source(*mut Exarg);
        reovim_upcall_rt_do_in_path(*const u8, *const u8, *mut u8, i32, SearchCallback, *mut c_void) -> i32;
        reovim_upcall_rt_do_finish(*mut Exarg, bool);
        reovim_upcall_rt_do_source(*mut u8, bool, i32, *mut i32) -> i32;
        reovim_upcall_rt_do_source_str(*const u8, *mut u8) -> i32;
        reovim_upcall_rt_estack_push(i32, *mut u8, i32) -> *mut StackEntry;
        reovim_upcall_rt_estack_pop();
        reovim_upcall_rt_estack_push_ufunc(*mut c_void, i32);
        reovim_upcall_rt_estack_sfile(i32) -> *mut u8;
        reovim_upcall_rt_get_lib_dir() -> *mut u8;
        reovim_upcall_rt_get_scriptname(ScriptContext, *mut bool) -> *mut u8;
        reovim_upcall_rt_get_sourced_lnum(Option<Getter>, *mut c_void) -> i32;
        reovim_upcall_rt_getsourceline(i32, *mut c_void, i32, bool) -> *mut u8;
        reovim_upcall_rt_new_script_item(*mut u8, *mut i32) -> *mut c_void;
        reovim_upcall_rt_script_autoload(*const u8, usize, bool) -> bool;
        reovim_upcall_rt_script_is_lua(i32) -> bool;
        reovim_upcall_rt_source_runtime(*mut u8, i32) -> i32;
        reovim_upcall_rt_source_runtime_vim_lua(*mut u8, i32) -> i32;
        reovim_upcall_rt_sourcing_a_script(*mut Exarg) -> i32;
        reovim_upcall_rt_stacktrace_create() -> *mut List;
        reovim_upcall_rt_autoload_name(*const u8, usize) -> *mut u8;
        reovim_upcall_rt_free_scriptnames();
        reovim_upcall_rt_free_autoload_scriptnames();
        reovim_upcall_rt_search_path_validate();
        reovim_upcall_rt_rtp_generation() -> u64;
        reovim_upcall_rt_source_finished(Option<Getter>, *mut c_void) -> bool;
        reovim_upcall_rt_source_level(*mut c_void) -> i32;
        reovim_upcall_rt_source_dbg_tick(*mut c_void) -> *mut i32;
        reovim_upcall_rt_source_breakpoint(*mut c_void) -> *mut i32;
        reovim_upcall_rt_runtime_inspect(*mut Arena) -> Array;
        reovim_upcall_rt_runtime_get_named(bool, Array, bool, *mut Arena) -> Array;
        reovim_upcall_rt_runtime_get_named_thread(bool, Array, bool) -> Array;
        reovim_upcall_rt_did_set_runtimepackpath(*mut c_void) -> *const u8;
        reovim_upcall_rt_f_getscriptinfo(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_rt_f_getstacktrace(*mut crate::value::Value, *mut crate::value::Value, crate::value::abi_types::EvalFuncData);
        reovim_upcall_rt_is_steel_startup_mode() -> bool;
        reovim_upcall_rt_set_steel_startup_mode(bool);
        reovim_upcall_rt_dump_require_stats();
        reovim_upcall_rt_cmd_source_buffer(*const Exarg, bool);
        reovim_upcall_rt_find_script_by_name(*const u8) -> i32;
    }
}
