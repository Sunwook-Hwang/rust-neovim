//! Link-time downcalls into the parallel sibling crate `reovim-options`.
//!
//! Compile-time signature verification lives in `crates/core/src/upcall_checks_options.rs`.

#![allow(dead_code, improper_ctypes)]

use crate::options_facade::*;
use core::ffi::c_void;
use reovim_base::options_consts::{ErrorRoom, SharedSlice};
use reovim_base::typed_refs::LiveWindowMut;

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub safe fn reovim_upcall_opt_dump_set_option_copy_stats();
    pub fn reovim_upcall_opt_free_option(value: *mut u8);
    pub safe fn reovim_upcall_opt_lc_reovim_check_blending(window: &mut LiveWindowMut<'_>);
    pub fn reovim_upcall_opt_lc_reovim_get_bkc_flags(buffer: *mut c_void) -> u32;
    pub fn reovim_upcall_opt_lc_reovim_get_ve_flags(window: *mut c_void) -> u32;
    pub safe fn reovim_upcall_opt_lc_reovim_option_was_set(index: i32) -> bool;
    pub safe fn reovim_upcall_opt_lc_reovim_reset_option_was_set(index: i32);
    pub fn reovim_upcall_opt_lc_reovim_set_iminsert_global(buffer: *mut c_void);
    pub safe fn reovim_upcall_opt_lc_set_init_tablocal();
    pub safe fn reovim_upcall_opt_or_c_csh_like_shell() -> i32;
    pub safe fn reovim_upcall_opt_didset_window_options(
        window: &mut LiveWindowMut<'_>,
        valid_cursor: bool,
    );
    pub safe fn reovim_upcall_opt_or_c_fish_like_shell() -> bool;
    pub safe fn reovim_upcall_opt_or_c_get_option(index: i32) -> &'static VimOption;
    pub safe fn reovim_upcall_opt_or_c_is_option_hidden(index: i32) -> bool;
    pub fn reovim_upcall_opt_or_c_is_tty_option(name: *const u8) -> bool;
    pub safe fn reovim_upcall_opt_or_c_option_has_type(index: i32, kind: i32) -> bool;
    pub safe fn reovim_upcall_opt_or_c_reset_modifiable();
    pub safe fn reovim_upcall_opt_or_c_set_helplang_default(
        language: Option<reovim_base::cstr_arg::CStrArg<'_>>,
    );
    pub safe fn reovim_upcall_opt_or_c_set_init_1(clean: bool);
    pub safe fn reovim_upcall_opt_or_c_set_init_2(headless: bool);
    pub safe fn reovim_upcall_opt_or_c_set_init_3();
    pub safe fn reovim_upcall_opt_reovim_can_bs(kind: i32) -> bool;
    pub safe fn reovim_upcall_opt_reovim_check_buf_options(
        buffer: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
    );
    pub safe fn reovim_upcall_opt_reovim_check_chars_options() -> *const u8;
    pub safe fn reovim_upcall_opt_check_stl_option(
        format: SharedSlice<'_, u8>,
        error: ErrorRoom<'_>,
    ) -> *const u8;
    pub fn reovim_upcall_opt_reovim_clear_string_option(value: *mut *mut u8);
    pub safe fn reovim_upcall_opt_reovim_default_fileformat() -> i32;
    pub fn reovim_upcall_opt_reovim_get_all_vimoptions(
        arena: Option<&mut crate::allocation::Arena>,
    ) -> crate::script::api_object::ApiDict;
    pub fn reovim_upcall_opt_reovim_get_fileformat(buffer: *const c_void) -> i32;
    pub fn reovim_upcall_opt_reovim_get_fileformat_force(
        buffer: *const c_void,
        command: *const c_void,
    ) -> i32;
    pub safe fn reovim_upcall_opt_reovim_get_option_default(index: i32, flags: i32) -> OptionValue;
    pub safe fn reovim_upcall_opt_reovim_get_option_value(index: i32, flags: i32) -> OptionValue;
    pub fn reovim_upcall_opt_reovim_get_option_value_for(
        index: i32,
        flags: i32,
        scope: i32,
        from: *mut c_void,
        error: *mut crate::script::api_object::ApiError,
    ) -> OptionValue;

    pub fn reovim_upcall_opt_reovim_get_tty_option(name: *const u8) -> OptionValue;
    pub fn reovim_upcall_opt_reovim_get_vimoption(
        name: OptionString,
        flags: i32,
        buffer: *mut c_void,
        window: *mut c_void,
        arena: Option<&mut crate::allocation::Arena>,
        error: *mut crate::script::api_object::ApiError,
    ) -> crate::script::api_object::ApiDict;
    pub safe fn reovim_upcall_opt_reovim_get_winbuf_options(
        buffer_options: i32,
    ) -> *mut crate::value::Dict;
    pub safe fn reovim_upcall_opt_reovim_magic_isset() -> bool;
    pub fn reovim_upcall_opt_reovim_makefoldset(stream: *mut c_void) -> i32;
    pub fn reovim_upcall_opt_reovim_makeset(
        stream: *mut c_void,
        flags: i32,
        local_only: i32,
    ) -> i32;
    pub fn reovim_upcall_opt_reovim_object_as_optval(
        value: crate::script::api_object::ApiObject,
        error: *mut bool,
    ) -> OptionValue;
    pub safe fn reovim_upcall_opt_reovim_option_has_scope(index: i32, scope: i32) -> bool;
    pub fn reovim_upcall_opt_reovim_optval_as_object(
        value: OptionValue,
    ) -> crate::script::api_object::ApiObject;
    pub fn reovim_upcall_opt_reovim_optval_free(value: OptionValue);
    pub safe fn reovim_upcall_opt_read_winhighlight(window: &mut LiveWindowMut<'_>);
    pub safe fn reovim_upcall_opt_reovim_set_fileformat(style: i32, flags: i32);
    pub fn reovim_upcall_opt_reovim_set_option_value_for(
        name: *const u8,
        index: i32,
        value: OptionValue,
        flags: i32,
        scope: i32,
        from: *mut c_void,
        error: *mut crate::script::api_object::ApiError,
    );
    pub fn reovim_upcall_opt_reovim_set_option_value_handle_tty(
        name: *const u8,
        index: i32,
        value: OptionValue,
        flags: i32,
    ) -> *const u8;
    pub safe fn reovim_upcall_opt_reovim_set_options_bin(old: i32, new: i32, flags: i32);
    pub fn reovim_upcall_opt_reovim_set_tty_option(name: *const u8, value: *mut u8) -> bool;

    pub safe fn reovim_upcall_opt_reovim_ui_refresh_options();
    pub fn reovim_upcall_opt_st_reovim_free_string_option(value: *mut u8);
}

// The names that the generic completion asks for one at a time: the completion is lent, so the
// Rust ABI is used.
unsafe extern "Rust" {
    /// Gives `buffer` the values that the global options have for new buffers.
    pub safe fn reovim_upcall_opt_reovim_buf_copy_options(
        buffer: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
        flags: i32,
    );
    /// Whether option `index` got its value from a modeline or in the sandbox.
    pub safe fn reovim_upcall_opt_was_set_insecurely(
        window: Option<reovim_base::typed_refs::LiveWindow<'_>>,
        index: i32,
        flags: i32,
    ) -> bool;
    /// `:set` with `argument`; false when an error was reported.
    pub safe fn reovim_upcall_opt_do_set(argument: &core::ffi::CStr, flags: i32) -> bool;
    /// The end of the option name at the start of `text` and the index of the option: -1 for a
    /// terminal key and for a name that no option has.
    pub safe fn reovim_upcall_opt_find_option_end(text: &[u8]) -> Option<(usize, i32)>;
    /// Sets an option as `:set` does; the error message when that is refused.
    pub safe fn reovim_upcall_opt_set_value(
        index: i32,
        value: GivenValue<'_>,
        flags: i32,
    ) -> Option<std::ffi::CString>;
    /// Sets an option as `:set` does and reports the error when that is refused.
    pub safe fn reovim_upcall_opt_set_value_or_report(
        index: i32,
        value: GivenValue<'_>,
        flags: i32,
    );
    /// Stores a value of the right type in an option without checks and without autocommands.
    pub safe fn reovim_upcall_opt_set_direct(
        index: i32,
        value: GivenValue<'_>,
        flags: i32,
        script_id: i32,
    );
    /// The same for an option of `buffer`.
    pub safe fn reovim_upcall_opt_set_direct_in_buffer(
        buffer: reovim_base::typed_refs::LiveBuffer<'_>,
        index: i32,
        value: GivenValue<'_>,
        flags: i32,
        script_id: i32,
    );
    /// The same for an option of `window` or its buffer.
    pub safe fn reovim_upcall_opt_set_direct_in_window(
        window: reovim_base::typed_refs::LiveWindow<'_>,
        index: i32,
        value: GivenValue<'_>,
        flags: i32,
        script_id: i32,
    );
    /// Gives an option its default without checks and without autocommands.
    pub safe fn reovim_upcall_opt_set_direct_to_default(index: i32, flags: i32, script_id: i32);
    /// Whether option `index` got its value from a modeline or in the sandbox.
    pub safe fn reovim_upcall_opt_or_c_was_set_insecurely(
        window: Option<reovim_base::typed_refs::LiveWindow<'_>>,
        index: i32,
        flags: i32,
    ) -> bool;
    pub safe fn reovim_upcall_opt_ret_get_fileformat_name(
        context: &reovim_base::expand::Expand,
        index: i32,
    ) -> *mut u8;
}

/// Link stubs for `cargo test -p reovim-state`: these downcalls are defined in sibling crates.
#[cfg(test)]
mod link_test_stubs_split {
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_opt_do_set(_: &core::ffi::CStr, _: i32) -> bool {
        true
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_opt_find_option_end(_: &[u8]) -> Option<(usize, i32)> {
        None
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_opt_set_value(
        _: i32,
        _: GivenValue<'_>,
        _: i32,
    ) -> Option<std::ffi::CString> {
        None
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_opt_set_direct(_: i32, _: GivenValue<'_>, _: i32, _: i32) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_opt_ret_get_fileformat_name(
        _: &reovim_base::expand::Expand,
        _: i32,
    ) -> *mut u8 {
        core::ptr::null_mut()
    }

    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        reovim_upcall_opt_lc_reovim_get_ve_flags(*mut c_void) -> u32;
        reovim_upcall_opt_reovim_get_fileformat(*const c_void) -> i32;
        reovim_upcall_opt_reovim_buf_copy_options(&mut reovim_base::typed_refs::LiveBufferMut<'_>, i32);
        reovim_upcall_opt_reovim_get_fileformat_force(*const c_void, *const c_void, *const c_void) -> i32;
        reovim_upcall_opt_didset_window_options(&mut LiveWindowMut<'_>, bool);
        reovim_upcall_opt_read_winhighlight(&mut LiveWindowMut<'_>);

        reovim_upcall_opt_st_reovim_free_string_option(*mut u8);
    }
    crate::upcall_link_test_stubs! {
        safe:
        reovim_upcall_opt_dump_set_option_copy_stats();
        reovim_upcall_opt_reovim_default_fileformat(*const c_void) -> i32;
        reovim_upcall_opt_reovim_set_fileformat(i32, i32, *const c_void);
        reovim_upcall_opt_reovim_set_options_bin(i32, i32, i32, *const c_void);
    }
}
