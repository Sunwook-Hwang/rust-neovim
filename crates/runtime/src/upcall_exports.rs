//! Link-time downcall shims for `runtime` (20 files, 248 KB) moved into `reovim-runtime`.
#![allow(clippy::too_many_arguments, unused_unsafe)]

use crate::allocation::Arena;
use crate::runtime::{self as rt, retired as rtr};
use crate::script::api_object::ApiArray as Array;
use crate::upcalls_l4_eval::Getter;
use crate::value::{
    List, Value,
    abi_types::{EvalFuncData, Exarg, ScriptContext},
    expr_types::StackEntry,
};
use core::ffi::c_void;

type RtpCb = unsafe extern "C" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool;

macro_rules! e {
    ($n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            // SAFETY: Runtime link-time downcall shim; caller satisfies editor invariants.
            unsafe { $body }
        }
    };
}

// Moved directly from upcall_exports_l4.rs:
e!(reovim_upcall_l4e_estack_pop, (), rt::estack_pop());
e!(reovim_upcall_l4e_estack_push, (a: i32, b: *mut u8, c: i32) -> *mut c_void, rt::estack_push(a, b, c).cast());
e!(
    reovim_upcall_l4e_dump_source_stats,
    (),
    rt::script_bytes::dump_source_stats()
);
e!(reovim_upcall_l4e_source_runtime_vim_lua, (a: *mut u8, b: i32) -> i32, rtr::c_source_runtime_vim_lua(a, b));
e!(reovim_upcall_l4e_estack_sfile, (a: i32) -> *mut u8, rtr::c_estack_sfile(a));
e!(reovim_upcall_l4e_expand_runtime_cmd, (a: *mut u8, b: *mut i32, c: *mut *mut *mut u8) -> i32, rtr::c_expand_runtime_cmd(a, b, c));
e!(reovim_upcall_l4e_expand_packadd_dir, (a: *mut u8, b: *mut i32, c: *mut *mut *mut u8) -> i32, rtr::c_expand_packadd_dir(a, b, c));
e!(reovim_upcall_l4e_expand_rt_dir, (a: *mut u8, b: i32, c: *mut i32, d: *mut *mut *mut u8, e: *mut *mut u8) -> i32, rtr::c_expand_rt_dir(a, b, c, d, e));
e!(reovim_upcall_l4e_set_ctx_runtime_cmd, (a: *mut c_void, b: *const u8), rtr::c_set_context_in_runtime_cmd(a, b));
e!(reovim_upcall_l4e_runtimepath_default, (a: bool) -> *mut u8, rtr::c_runtimepath_default(a));
e!(reovim_upcall_l4e_do_in_runtimepath, (a: *mut u8, b: i32, c: RtpCb, d: *mut c_void) -> i32, rt::reovim_do_in_runtimepath(a, b, c, d));
e!(reovim_upcall_l4e_do_source, (a: *mut u8, b: bool, c: i32, d: *mut i32) -> i32, rt::commands::do_source(a, b, c, d));
e!(
    reovim_upcall_l4e_runtime_init,
    (),
    rt::cache::runtime_init()
);
e!(reovim_upcall_l4e_estack_init, (), rt::estack_init());
e!(reovim_upcall_l4e_load_plugins, (), rt::pack::load_plugins());

// Facade & table shims (upcalls_runtime.rs):
e!(reovim_upcall_rt_ex_finish, (eap: *mut Exarg), rtr::c_ex_finish(eap));
e!(reovim_upcall_rt_ex_options, (eap: *mut Exarg), rtr::c_ex_options(eap));
e!(reovim_upcall_rt_ex_packadd, (eap: *mut Exarg), rtr::c_ex_packadd(eap));
e!(reovim_upcall_rt_ex_packloadall, (eap: *mut Exarg), rtr::c_ex_packloadall(eap));
e!(reovim_upcall_rt_ex_runtime, (eap: *mut Exarg), rtr::c_ex_runtime(eap));
e!(reovim_upcall_rt_ex_scriptencoding, (eap: *mut Exarg), rtr::c_ex_scriptencoding(eap));
e!(reovim_upcall_rt_ex_scriptnames, (eap: *mut Exarg), rtr::c_ex_scriptnames(eap));
e!(reovim_upcall_rt_ex_source, (eap: *mut Exarg), rtr::c_ex_source(eap));
e!(reovim_upcall_rt_do_in_path, (path: *const u8, prefix: *const u8, name: *mut u8, flags: i32, cb: RtpCb, cookie: *mut c_void) -> i32, rtr::c_do_in_path(path, prefix, name, flags, cb, cookie));
e!(reovim_upcall_rt_do_finish, (eap: *mut Exarg, reanimate: bool), rtr::c_do_finish(eap, reanimate));
e!(reovim_upcall_rt_do_source, (fname: *mut u8, check_other: bool, is_vimrc: i32, ret_sid: *mut i32) -> i32, rtr::c_do_source(fname, check_other, is_vimrc, ret_sid));
e!(reovim_upcall_rt_do_source_str, (str_: *const u8, traceback_name: *mut u8) -> i32, rtr::c_do_source_str(str_, traceback_name));
e!(reovim_upcall_rt_estack_push, (kind: i32, name: *mut u8, lnum: i32) -> *mut StackEntry, rtr::c_estack_push(kind, name, lnum));
e!(reovim_upcall_rt_estack_pop, (), rtr::c_estack_pop());
e!(reovim_upcall_rt_estack_push_ufunc, (ufunc: *mut c_void, lnum: i32), rtr::c_estack_push_ufunc(ufunc, lnum));
e!(reovim_upcall_rt_estack_sfile, (which: i32) -> *mut u8, rtr::c_estack_sfile(which));
e!(reovim_upcall_rt_get_lib_dir, () -> *mut u8, rtr::c_get_lib_dir());
e!(reovim_upcall_rt_get_scriptname, (ctx: ScriptContext, should_free: *mut bool) -> *mut u8, rtr::c_get_scriptname(ctx, should_free));
e!(reovim_upcall_rt_get_sourced_lnum, (fgetline: Option<Getter>, cookie: *mut c_void) -> i32, rtr::c_get_sourced_lnum(fgetline, cookie));
e!(reovim_upcall_rt_getsourceline, (c: i32, cookie: *mut c_void, indent: i32, do_concat: bool) -> *mut u8, rtr::c_getsourceline(c, cookie, indent, do_concat));
e!(reovim_upcall_rt_new_script_item, (name: *mut u8, sid_out: *mut i32) -> *mut c_void, rtr::c_new_script_item(name, sid_out));
e!(reovim_upcall_rt_script_autoload, (name: *const u8, name_len: usize, reload: bool) -> bool, rtr::c_script_autoload(name, name_len, reload));
e!(reovim_upcall_rt_script_is_lua, (sid: i32) -> bool, rtr::c_script_is_lua(sid));
e!(reovim_upcall_rt_source_runtime, (name: *mut u8, flags: i32) -> i32, rtr::c_source_runtime(name, flags));
e!(reovim_upcall_rt_source_runtime_vim_lua, (name: *mut u8, flags: i32) -> i32, rtr::c_source_runtime_vim_lua(name, flags));
e!(reovim_upcall_rt_sourcing_a_script, (eap: *mut Exarg) -> i32, rtr::c_sourcing_a_script(eap));
e!(reovim_upcall_rt_stacktrace_create, () -> *mut List, rtr::c_stacktrace_create());
e!(reovim_upcall_rt_autoload_name, (name: *const u8, len: usize) -> *mut u8, rt::reovim_autoload_name(name, len));
e!(
    reovim_upcall_rt_free_scriptnames,
    (),
    rt::reovim_free_scriptnames()
);
e!(
    reovim_upcall_rt_free_autoload_scriptnames,
    (),
    rt::reovim_free_autoload_scriptnames()
);
e!(
    reovim_upcall_rt_search_path_validate,
    (),
    rt::cache::reovim_runtime_search_path_validate()
);
e!(reovim_upcall_rt_rtp_generation, () -> u64, rt::cache::rtp_generation());
e!(reovim_upcall_rt_source_finished, (getter: Option<Getter>, cookie: *mut c_void) -> bool, rt::lines::reovim_source_finished(getter, cookie));
e!(reovim_upcall_rt_source_level, (cookie: *mut c_void) -> i32, rt::lines::reovim_source_level(cookie));
e!(reovim_upcall_rt_source_dbg_tick, (cookie: *mut c_void) -> *mut i32, rt::lines::reovim_source_dbg_tick(cookie));
e!(reovim_upcall_rt_source_breakpoint, (cookie: *mut c_void) -> *mut i32, rt::lines::reovim_source_breakpoint(cookie));
e!(reovim_upcall_rt_runtime_inspect, (arena: *mut Arena) -> Array, rt::named::reovim_runtime_inspect(arena));
e!(reovim_upcall_rt_runtime_get_named, (lua: bool, patterns: Array, all: bool, arena: *mut Arena) -> Array, rt::named::reovim_runtime_get_named(lua, patterns, all, arena));
e!(reovim_upcall_rt_runtime_get_named_thread, (lua: bool, patterns: Array, all: bool) -> Array, rt::named::reovim_runtime_get_named_thread(lua, patterns, all));
e!(reovim_upcall_rt_did_set_runtimepackpath, (args: *mut c_void) -> *const u8, rtr::c_did_set_runtimepackpath(args));
e!(reovim_upcall_rt_f_getscriptinfo, (a: *mut Value, r: *mut Value, d: EvalFuncData), rtr::c_f_getscriptinfo(a, r, d.null.cast_mut()));
e!(reovim_upcall_rt_f_getstacktrace, (a: *mut Value, r: *mut Value, d: EvalFuncData), rtr::c_f_getstacktrace(a, r, d.null.cast_mut()));
e!(reovim_upcall_rt_is_steel_startup_mode, () -> bool, rt::steel_loader::is_steel_startup_mode());
e!(reovim_upcall_rt_set_steel_startup_mode, (on: bool), rt::steel_loader::set_steel_startup_mode(on));
#[unsafe(export_name = "reovim_upcall_rt_dump_require_stats")]
pub unsafe extern "C-unwind" fn reovim_upcall_rt_dump_require_stats() {
    #[cfg(feature = "steel")]
    rt::steel_loader::dump_require_stats();
}
e!(reovim_upcall_rt_cmd_source_buffer, (eap: *const Exarg, ex_lua: bool), rtr::c_cmd_source_buffer(eap, ex_lua));
e!(reovim_upcall_rt_find_script_by_name, (name: *const u8) -> i32, rtr::c_find_script_by_name(name));
