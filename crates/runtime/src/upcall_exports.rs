//! Link-time downcall shims for `runtime` (20 files, 248 KB) moved into `reovim-runtime`.
#![allow(clippy::too_many_arguments)]

use crate::allocation::Arena;
use crate::runtime::{self as rt, retired as rtr};
use crate::script::api_object::ApiArray as Array;
use crate::value::{
    List, Value,
    abi_types::{EvalFuncData, Exarg, ScriptContext},
    execution_stack::SourceName,
};
use core::ffi::{CStr, c_void};
use reovim_base::found_names::FoundNames;
use reovim_base::line_source::BodyState;

macro_rules! e {
    // No argument can break the body, which is safe code.
    (safe $n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            $body
        }
    };
    ($n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        e!("C-unwind" $n, ($($a: $t),*) $(-> $r)?, $body);
    };
    // The Rust ABI is for a function that names a Rust type without a fixed layout, like `List`.
    ($abi:tt $n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern $abi fn $n($($a: $t),*) $(-> $r)? {
            $body
        }
    };
}

// Moved directly from upcall_exports_l4.rs:
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_expand_runtime_cmd(pattern: &CStr) -> Option<FoundNames> {
    rtr::expand_runtime_cmd(pattern)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_expand_packadd_dir(pattern: &CStr) -> Option<FoundNames> {
    rt::complete::expand_packadd_dir(pattern)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_expand_rt_dir(
    pattern: &CStr,
    flags: i32,
    names: &[&CStr],
) -> Option<FoundNames> {
    rt::complete::expand_rt_dir(pattern, flags, names)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_set_ctx_runtime_cmd(xp: &reovim_base::expand::Expand, argument: &CStr) {
    rtr::set_context_in_runtime_cmd(xp, argument);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_runtimepath_default(clean: bool) -> Option<Vec<u8>> {
    rt::defaults::reovim_runtimepath_default(clean)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_do_in_runtimepath(
    name: &CStr,
    flags: i32,
    visit: &mut dyn FnMut(&[&CStr], bool),
) -> i32 {
    rt::do_in_runtimepath(Some(name), flags, visit)
}
e!(
    safe reovim_upcall_l4e_runtime_init,
    (),
    rt::cache::reovim_runtime_init()
);
e!(
    safe reovim_upcall_l4e_load_plugins,
    (),
    rt::pack::reovim_load_plugins()
);

// Facade & table shims (upcalls_runtime.rs):
#[unsafe(export_name = "reovim_upcall_rt_visit_directories")]
pub fn reovim_upcall_rt_visit_directories(name: &CStr, visit: &mut dyn FnMut(&CStr)) {
    rt::search::visit_directories(name, visit);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_do_finish(
    command: &mut reovim_features::ex_command::ExCommand<'_>,
    reanimate: bool,
) {
    rt::commands::reovim_do_finish(command, reanimate);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_do_source(name: &CStr, check_other: bool, is_vimrc: i32) -> i32 {
    rt::commands::reovim_do_source(name, check_other, is_vimrc)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_do_source_str(text: &CStr, name: &CStr) -> i32 {
    rt::commands::reovim_do_source_str(text, name)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_estack_sfile(which: SourceName) -> Option<std::ffi::CString> {
    rt::reovim_estack_sfile(which)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_get_lib_dir() -> Option<reovim_base::allocation::HeapText> {
    rt::defaults::reovim_get_lib_dir()
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_script_autoload(name: &[u8], reload: bool) -> bool {
    rt::autoload::reovim_script_autoload(name, reload)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_source_runtime(name: &CStr, flags: i32) -> i32 {
    rt::source::reovim_source_runtime(name, flags)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_source_runtime_vim_lua(name: &CStr, flags: i32) -> i32 {
    rt::source::source_runtime_vim_lua(name, flags)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_stacktrace_create() -> crate::value::owned::OwnedList {
    rt::stacktrace()
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_autoload_name(name: &CStr) -> std::ffi::CString {
    rt::reovim_autoload_name(name)
}
e!(
    safe reovim_upcall_rt_free_autoload_scriptnames,
    (),
    rt::reovim_free_autoload_scriptnames()
);
e!(
    safe reovim_upcall_rt_search_path_validate,
    (),
    rt::cache::reovim_runtime_search_path_validate()
);
e!(safe reovim_upcall_rt_rtp_generation, () -> u64, rt::cache::rtp_generation());
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_runtime_inspect(arena: Option<&mut Arena>) -> Array {
    rt::named::reovim_runtime_inspect(arena)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_runtime_get_named(
    lua: bool,
    patterns: &Array,
    all: bool,
    arena: Option<&mut Arena>,
) -> Array {
    rt::named::reovim_runtime_get_named(lua, patterns, all, arena)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_runtime_get_named_thread(
    lua: bool,
    patterns: &Array,
    all: bool,
    arena: Option<&mut Arena>,
) -> Array {
    rt::named::reovim_runtime_get_named_thread(lua, patterns, all, arena)
}
e!(safe reovim_upcall_rt_did_set_runtimepackpath, () -> *const u8, rt::cache::reovim_did_set_runtimepackpath());
#[unsafe(no_mangle)]
pub fn reovim_upcall_rt_cmd_source_buffer(command: &Exarg, ex_lua: bool) {
    rt::commands::reovim_cmd_source_buffer(command, ex_lua);
}
