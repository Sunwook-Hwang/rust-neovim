//! Compile-time signature verification for `reovim-options` link-time downcalls.

use reovim_options::upcall_exports as defs;
use reovim_state::options_facade::*;
use reovim_state::upcalls_options as decls;

macro_rules! check_upcall_opt {
    ($name:ident, ($($arg:ty),* $(,)?) $(-> $ret:ty)?) => {
        const _: () = {
            let _: extern "C-unwind" fn($($arg),*) $(-> $ret)? = decls::$name;
            let _: extern "C-unwind" fn($($arg),*) $(-> $ret)? = defs::$name;
        };
    };
    ($name:ident, rust ($($arg:ty),* $(,)?) $(-> $ret:ty)?) => {
        const _: () = {
            let _: fn($($arg),*) $(-> $ret)? = decls::$name;
            let _: fn($($arg),*) $(-> $ret)? = defs::$name;
        };
    };
}

check_upcall_opt!(reovim_upcall_opt_dump_set_option_copy_stats, ());
check_upcall_opt!(
    reovim_upcall_opt_lc_reovim_check_blending,
    rust(&mut reovim_base::typed_refs::LiveWindowMut<'_>)
);
check_upcall_opt!(reovim_upcall_opt_lc_reovim_option_was_set, (i32) -> bool);
check_upcall_opt!(reovim_upcall_opt_lc_reovim_reset_option_was_set, (i32));
check_upcall_opt!(reovim_upcall_opt_lc_set_init_tablocal, ());
check_upcall_opt!(reovim_upcall_opt_or_c_csh_like_shell, () -> i32);
check_upcall_opt!(reovim_upcall_opt_or_c_fish_like_shell, () -> bool);
check_upcall_opt!(reovim_upcall_opt_or_c_get_option, (i32) -> &'static VimOption);
check_upcall_opt!(reovim_upcall_opt_or_c_is_option_hidden, (i32) -> bool);
check_upcall_opt!(reovim_upcall_opt_or_c_option_has_type, (i32, i32) -> bool);
check_upcall_opt!(reovim_upcall_opt_or_c_reset_modifiable, ());
check_upcall_opt!(
    reovim_upcall_opt_or_c_set_helplang_default,
    (Option<reovim_base::cstr_arg::CStrArg<'_>>)
);
check_upcall_opt!(reovim_upcall_opt_or_c_set_init_1, (bool));
check_upcall_opt!(reovim_upcall_opt_or_c_set_init_2, (bool));
check_upcall_opt!(reovim_upcall_opt_or_c_set_init_3, ());
const _: fn(Option<reovim_base::typed_refs::LiveWindow<'_>>, i32, i32) -> bool =
    decls::reovim_upcall_opt_or_c_was_set_insecurely;
const _: fn(Option<reovim_base::typed_refs::LiveWindow<'_>>, i32, i32) -> bool =
    defs::reovim_upcall_opt_or_c_was_set_insecurely;
const _: fn(&mut reovim_base::typed_refs::LiveBufferMut<'_>, i32) =
    decls::reovim_upcall_opt_reovim_buf_copy_options;
const _: fn(&mut reovim_base::typed_refs::LiveBufferMut<'_>, i32) =
    defs::reovim_upcall_opt_reovim_buf_copy_options;
check_upcall_opt!(reovim_upcall_opt_reovim_can_bs, (i32) -> bool);
check_upcall_opt!(
    reovim_upcall_opt_reovim_check_buf_options,
    rust(&mut reovim_base::typed_refs::LiveBufferMut<'_>)
);
const _: fn() -> Option<&'static core::ffi::CStr> =
    decls::reovim_upcall_opt_reovim_check_chars_options;
const _: fn() -> Option<&'static core::ffi::CStr> =
    defs::reovim_upcall_opt_reovim_check_chars_options;
check_upcall_opt!(reovim_upcall_opt_reovim_default_fileformat, () -> i32);

check_upcall_opt!(reovim_upcall_opt_reovim_magic_isset, () -> bool);
check_upcall_opt!(reovim_upcall_opt_reovim_option_has_scope, (i32, i32) -> bool);
check_upcall_opt!(
    reovim_upcall_opt_didset_window_options,
    rust(&mut reovim_base::typed_refs::LiveWindowMut<'_>, bool)
);
check_upcall_opt!(
    reovim_upcall_opt_read_winhighlight,
    rust(&mut reovim_base::typed_refs::LiveWindowMut<'_>)
);
check_upcall_opt!(reovim_upcall_opt_reovim_set_fileformat, (i32, i32));
check_upcall_opt!(reovim_upcall_opt_reovim_set_options_bin, (i32, i32, i32));

check_upcall_opt!(reovim_upcall_opt_reovim_ui_refresh_options, ());
const _: reovim_base::expand::NameGetter = decls::reovim_upcall_opt_ret_get_fileformat_name;
const _: reovim_base::expand::NameGetter = defs::reovim_upcall_opt_ret_get_fileformat_name;

macro_rules! check_rust_upcall_opt {
    ($name:ident, $($type:tt)+) => {
        const _: $($type)+ = decls::$name;
        const _: $($type)+ = defs::$name;
    };
}
check_rust_upcall_opt!(
    reovim_upcall_opt_was_set_insecurely,
    fn(Option<reovim_base::typed_refs::LiveWindow<'_>>, i32, i32) -> bool
);
check_rust_upcall_opt!(reovim_upcall_opt_option_value, fn(i32, i32) -> HeldValue);
check_rust_upcall_opt!(
    reovim_upcall_opt_option_value_for,
    fn(i32, i32, OptionPlace<'_>) -> Result<HeldValue, &'static core::ffi::CStr>
);
check_rust_upcall_opt!(
    reovim_upcall_opt_set_option_value_for,
    fn(i32, HeldValue, i32, OptionPlace<'_>) -> Option<std::ffi::CString>
);
check_rust_upcall_opt!(
    reovim_upcall_opt_set_named_value,
    fn(&core::ffi::CStr, i32, HeldValue, i32) -> Option<std::ffi::CString>
);
check_rust_upcall_opt!(
    reovim_upcall_opt_is_tty_option,
    fn(&core::ffi::CStr) -> bool
);
check_rust_upcall_opt!(
    reovim_upcall_opt_tty_option,
    fn(&core::ffi::CStr) -> HeldValue
);
check_rust_upcall_opt!(reovim_upcall_opt_set_terminal_name, fn(&[u8]));
type Buffer<'a> = Option<reovim_base::typed_refs::LiveBuffer<'a>>;
type Window<'a> = Option<reovim_base::typed_refs::LiveWindow<'a>>;
type InfoArena<'a> = Option<&'a mut crate::allocation::Arena>;
type Info = crate::script::api_object::ApiDict;
check_rust_upcall_opt!(
    reovim_upcall_opt_option_info,
    fn(&[u8], i32, Buffer<'_>, Window<'_>, InfoArena<'_>) -> Option<Info>
);
check_rust_upcall_opt!(
    reovim_upcall_opt_all_option_infos,
    fn(Option<&mut crate::allocation::Arena>) -> crate::script::api_object::ApiDict
);
check_rust_upcall_opt!(
    reovim_upcall_opt_set_value,
    fn(i32, GivenValue<'_>, i32) -> Option<std::ffi::CString>
);
check_rust_upcall_opt!(
    reovim_upcall_opt_check_stl_option,
    fn(&[u8]) -> Option<std::borrow::Cow<'static, core::ffi::CStr>>
);
check_rust_upcall_opt!(
    reovim_upcall_opt_reovim_get_winbuf_options,
    fn(bool) -> crate::value::shared::OwnedDict
);
check_rust_upcall_opt!(reovim_upcall_opt_do_set, fn(&core::ffi::CStr, i32) -> bool);
check_rust_upcall_opt!(
    reovim_upcall_opt_find_option_end,
    fn(&[u8]) -> Option<(usize, i32)>
);
check_rust_upcall_opt!(
    reovim_upcall_opt_set_value_or_report,
    fn(i32, GivenValue<'_>, i32)
);
check_rust_upcall_opt!(
    reovim_upcall_opt_set_direct,
    fn(i32, GivenValue<'_>, i32, i32)
);
check_rust_upcall_opt!(
    reovim_upcall_opt_set_direct_in_buffer,
    fn(reovim_base::typed_refs::LiveBuffer<'_>, i32, GivenValue<'_>, i32, i32)
);
check_rust_upcall_opt!(
    reovim_upcall_opt_set_direct_in_window,
    fn(reovim_base::typed_refs::LiveWindow<'_>, i32, GivenValue<'_>, i32, i32)
);
check_rust_upcall_opt!(reovim_upcall_opt_reovim_makefoldset, fn() -> Vec<u8>);
check_rust_upcall_opt!(reovim_upcall_opt_reovim_makeset, fn(i32, i32) -> Vec<u8>);
check_rust_upcall_opt!(reovim_upcall_opt_set_direct_to_default, fn(i32, i32, i32));

/// The callbacks that the generated option table declares by their names.
const _: [reovim_base::option_table::DidSetOption; 18] = {
    use reovim_command::command::ex_docmd_retired as command;
    use reovim_edit::{input::mapping, upcall_exports as edit};
    use reovim_features::{quickfix::retired as quickfix, tag::retired as tag};
    use reovim_options::options::option_retired::table_callbacks as declared;
    use reovim_runtime::runtime::retired as runtime;
    [
        declared::did_set_completefunc,
        edit::did_set_completefunc,
        declared::did_set_findfunc,
        command::did_set_findfunc,
        declared::did_set_langmap,
        mapping::did_set_langmap,
        declared::did_set_omnifunc,
        edit::did_set_omnifunc,
        declared::did_set_operatorfunc,
        edit::did_set_operatorfunc,
        declared::did_set_quickfixtextfunc,
        quickfix::did_set_quickfixtextfunc,
        declared::did_set_runtimepackpath,
        runtime::did_set_runtimepackpath,
        declared::did_set_tagfunc,
        tag::did_set_tagfunc,
        declared::did_set_thesaurusfunc,
        edit::did_set_thesaurusfunc,
    ]
};
