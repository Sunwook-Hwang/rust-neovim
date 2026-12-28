//! Link-time upcall declarations into `reovim-runtime` (`runtime` 20 files, 248 KB).

use crate::allocation::Arena;
use crate::script::api_object::ApiArray as Array;
use crate::value::execution_stack::SourceName;
use core::ffi::{CStr, c_void};

pub type SearchCallback = unsafe extern "C" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool;

#[cfg(not(test))]
unsafe extern "Rust" {
    /// `do_source()`: 1, or 0 when the file cannot be read.
    pub safe fn reovim_upcall_rt_do_source(
        name: &core::ffi::CStr,
        check_other: bool,
        is_vimrc: i32,
    ) -> i32;
    /// `do_source_str()`: runs the lines of `text`, a script that messages call `name`.
    pub safe fn reovim_upcall_rt_do_source_str(text: &CStr, name: &CStr) -> i32;
    /// `source_runtime()`: sources the files `name` of 'runtimepath' that `flags` ask for.
    pub safe fn reovim_upcall_rt_source_runtime(name: &CStr, flags: i32) -> i32;
    /// `source_runtime_vim_lua()`: the same, and for each file the one with the other extension.
    pub safe fn reovim_upcall_rt_source_runtime_vim_lua(name: &CStr, flags: i32) -> i32;
    /// The script that the autoload function `name` belongs to.
    pub safe fn reovim_upcall_rt_autoload_name(name: &CStr) -> std::ffi::CString;
    /// The directory of the libraries that nvim ships.
    pub safe fn reovim_upcall_rt_get_lib_dir() -> Option<reovim_base::allocation::HeapText>;
    /// Calls `visit` with every directory `name` in the entries of 'runtimepath'.
    pub safe fn reovim_upcall_rt_visit_directories(
        name: &core::ffi::CStr,
        visit: &mut dyn FnMut(&core::ffi::CStr),
    );
    /// Ends the script that runs `command`, or lets it wait for a `:finally`.
    pub safe fn reovim_upcall_rt_do_finish(
        command: &mut crate::value::ex_command::ExCommand<'_>,
        reanimate: bool,
    );
    /// Sources the lines of the current buffer in the range of `command`.
    pub safe fn reovim_upcall_rt_cmd_source_buffer(
        command: &crate::value::abi_types::Exarg,
        ex_lua: bool,
    );
    /// Sources the autoload script that `name` belongs to; false when that has no script to source.
    pub safe fn reovim_upcall_rt_script_autoload(name: &[u8], reload: bool) -> bool;
}

#[cfg(not(test))]
unsafe extern "C-unwind" {
    pub safe fn reovim_upcall_rt_free_autoload_scriptnames();
    pub safe fn reovim_upcall_rt_search_path_validate();
    pub safe fn reovim_upcall_rt_rtp_generation() -> u64;
    pub safe fn reovim_upcall_rt_did_set_runtimepackpath() -> *const u8;
}
// A `List` or `Arena` is a Rust type without a fixed layout, so the Rust ABI is used.
#[cfg(not(test))]
unsafe extern "Rust" {
    pub safe fn reovim_upcall_rt_runtime_inspect(arena: Option<&mut Arena>) -> Array;
    pub safe fn reovim_upcall_rt_runtime_get_named(
        lua: bool,
        patterns: &Array,
        all: bool,
        arena: Option<&mut Arena>,
    ) -> Array;
    pub safe fn reovim_upcall_rt_runtime_get_named_thread(
        lua: bool,
        patterns: &Array,
        all: bool,
        arena: Option<&mut Arena>,
    ) -> Array;
    /// `estack_sfile()`: a text for what runs, none where nothing has a name.
    pub safe fn reovim_upcall_rt_estack_sfile(which: SourceName) -> Option<std::ffi::CString>;
    pub safe fn reovim_upcall_rt_stacktrace_create() -> crate::value::owned::OwnedList;
}

// Direct-symbol wrappers for ex_cmds_defs.rs, options_table.rs:
pub extern "C" fn did_set_runtimepackpath(_: &mut crate::options::OptionSet<'_>) -> *const u8 {
    reovim_upcall_rt_did_set_runtimepackpath()
}

#[cfg(test)]
pub use test_stubs::*;

#[cfg(test)]
#[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
mod test_stubs {
    use super::*;

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_do_source(_: &core::ffi::CStr, _: bool, _: i32) -> i32 {
        0
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_get_lib_dir() -> Option<reovim_base::allocation::HeapText> {
        None
    }

    pub fn reovim_upcall_rt_visit_directories(
        _: &core::ffi::CStr,
        _: &mut dyn FnMut(&core::ffi::CStr),
    ) {
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_do_source_str(_: &CStr, _: &CStr) -> i32 {
        0
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_source_runtime(_: &CStr, _: i32) -> i32 {
        0
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_source_runtime_vim_lua(_: &CStr, _: i32) -> i32 {
        0
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_autoload_name(_: &CStr) -> std::ffi::CString {
        std::ffi::CString::default()
    }

    #[unsafe(no_mangle)]
    pub extern "C-unwind" fn reovim_upcall_rt_did_set_runtimepackpath() -> *const u8 {
        core::ptr::null()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_estack_sfile(_: SourceName) -> Option<std::ffi::CString> {
        None
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_stacktrace_create() -> crate::value::owned::OwnedList {
        crate::value::owned::OwnedList::new()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_do_finish(_: &mut crate::value::ex_command::ExCommand<'_>, _: bool) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_script_autoload(_: &[u8], _: bool) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_cmd_source_buffer(_: &crate::value::abi_types::Exarg, _: bool) {}

    #[unsafe(no_mangle)]
    pub extern "C-unwind" fn reovim_upcall_rt_rtp_generation() -> u64 {
        0
    }

    macro_rules! stub_zero {
        ($($n:ident($($t:ty),*) $(-> $r:ty)?;)*) => {$(
            #[unsafe(no_mangle)]
            pub unsafe extern "C-unwind" fn $n($(_: $t),*) $(-> $r)? {
                crate::StubDefault::stub_default()
            }
        )*};
    }

    stub_zero! {
        reovim_upcall_rt_free_autoload_scriptnames();
        reovim_upcall_rt_search_path_validate();
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_runtime_inspect(_: Option<&mut Arena>) -> Array {
        crate::script::api_build::empty_array()
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_runtime_get_named(
        _: bool,
        _: &Array,
        _: bool,
        _: Option<&mut Arena>,
    ) -> Array {
        crate::script::api_build::empty_array()
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_rt_runtime_get_named_thread(
        _: bool,
        _: &Array,
        _: bool,
        _: Option<&mut Arena>,
    ) -> Array {
        crate::script::api_build::empty_array()
    }
}
