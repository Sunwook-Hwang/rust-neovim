//! Compile-time signature checks for L4 downcalls defined in `reovim_command::upcall_exports` (B8).
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type U = *const u8;

macro_rules! c {
    ($n:ident, $($rest:tt)*) => {
        c!("C-unwind" $n, $($rest)*);
    };
    ($abi:literal $n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern $abi fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern $abi fn($($t),*) $(-> $r)? = reovim_command::upcall_exports::$n;
    };
}
/// A downcall both sides declare as a safe Rust function.
macro_rules! r {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: fn($($t),*) $(-> $r)? = reovim_command::upcall_exports::$n;
    };
}

r!(reovim_upcall_l4e_cmd_get_arglist_name, (&reovim_base::expand::Expand, N) -> *mut u8);
r!(reovim_upcall_l4e_cmd_get_command_name, (&reovim_base::expand::Expand, N) -> *mut u8);
c!(reovim_upcall_l4e_cmd_handle_did_throw, ());
r!(reovim_upcall_l4e_cmd_exists, (&[u8]) -> N);
r!(reovim_upcall_l4e_full_command_name, (&[u8]) -> Option<Vec<u8>>);
r!(reovim_upcall_l4e_cmd_find_cmdline_var, (&[u8]) -> Option<usize>);
r!(reovim_upcall_l4e_cmd_changedir_func, (Option<&core::ffi::CStr>, N) -> B);
r!(reovim_upcall_l4e_cmd_vim_mkdir_emsg, (&core::ffi::CStr, N) -> N);
r!(reovim_upcall_l4e_cmd_body_begin, (N, B) -> V);
c!(reovim_upcall_l4e_cmd_body_run_pre, (V));
c!(reovim_upcall_l4e_cmd_body_run_post, (V, U) -> B);
c!(reovim_upcall_l4e_cmd_body_enter_try, (V));
c!(reovim_upcall_l4e_cmd_body_enter_finally, (V) -> V);
c!(reovim_upcall_l4e_cmd_body_leave_try, (V, V, B) -> B);
c!(reovim_upcall_l4e_cmd_body_pending_free, (V));
c!(reovim_upcall_l4e_cmd_body_end, (V));

// Moved from `upcall_exports_l4.rs` (state) with `command`/`arglist`.
r!(reovim_upcall_l4e_alist_exp, (&core::ffi::CStr, B) -> Option<reovim_base::found_names::FoundNames>);
r!(reovim_upcall_l4e_alist_add, (&core::ffi::CStr, B));
c!(reovim_upcall_l4e_alist_unlink, (V));
c!(
    reovim_upcall_l4e_check_arg_idx,
    (reovim_base::typed_refs::LiveWindow<'_>)
);
r!(reovim_upcall_l4e_expand_sfile, (&core::ffi::CStr) -> Option<std::ffi::CString>);
c!(reovim_upcall_l4e_get_pressedreturn, () -> B);
c!(reovim_upcall_l4e_set_pressedreturn, (B));
r!(
    reovim_upcall_l4e_get_address,
    (&core::ffi::CStr, &crate::value::ex_command::AddressRequest)
        -> Result<(i32, usize), Option<&'static core::ffi::CStr>>
);
r!(reovim_upcall_l4e_append_redir, (&mut [u8], &[u8], &[u8]));
r!(
    reovim_upcall_l4e_ex_file,
    (&mut reovim_state::value::ex_command::ExCommand<'_>)
);
r!(reovim_upcall_l4e_do_cmdline_cmd, (&core::ffi::CStr) -> N);
r!(reovim_upcall_l4e_run_lines, (Option<&core::ffi::CStr>, Option<&dyn reovim_base::line_source::LineSource>, N) -> N);
// `reovim-text` lies below the crate of `upcalls_l4_eval` and declares it itself.
const _: fn(&core::ffi::CStr) -> N = reovim_text::upcalls::reovim_upcall_l4e_do_cmdline_cmd;
r!(
    reovim_upcall_l4e_do_exedit,
    (&mut reovim_state::value::ex_command::ExCommand<'_>, V)
);
r!(reovim_upcall_l4e_ex_errmsg, (&core::ffi::CStr, Option<&core::ffi::CStr>) -> std::borrow::Cow<'static, core::ffi::CStr>);
c!(reovim_upcall_l4e_cmd_find_nextcmd, (U) -> *mut u8);
c!(reovim_upcall_l4e_cmd_check_nextcmd, (*mut u8) -> *mut u8);
c!(reovim_upcall_l4e_set_no_hlsearch, (B));
c!(reovim_upcall_l4e_cmd_sleep, (i64, B));
c!(reovim_upcall_l4e_cmd_expr_locked, () -> B);
r!(
    reovim_upcall_l4e_skip_modifiers,
    (&mut crate::value::ex_command::ExCommand<'_>)
);
r!(
    reovim_upcall_l4e_parse_address,
    (&mut crate::value::ex_command::ExCommand<'_>, bool)
        -> Result<(), Option<&'static core::ffi::CStr>>
);
c!("Rust" reovim_upcall_l4e_parse_cmdline, (&mut crate::value::ex_command::ExCommand<'_>, V) -> B);
c!(reovim_upcall_l4e_write_rename, (*mut u8) -> N);
c!(reovim_upcall_l4e_excmd_get_argt, (N) -> u32);
r!(reovim_upcall_l4e_excmd_get_cmdidx, (&[u8], usize) -> N);
const _: unsafe fn(&mut reovim_state::value::ex_command::ExCommand<'_>, V, B) -> N =
    crate::upcalls_l4_eval::reovim_upcall_l4e_execute_cmd;
const _: unsafe fn(&mut reovim_state::value::ex_command::ExCommand<'_>, V, B) -> N =
    reovim_command::upcall_exports::reovim_upcall_l4e_execute_cmd;
r!(reovim_upcall_l4e_expand_argopt, (&core::ffi::CStr, &reovim_base::expand::Expand, &mut reovim_base::found_names::NameMatches<'_>) -> Option<reovim_base::found_names::FoundNames>);
r!(reovim_upcall_l4e_expand_findfunc, (&core::ffi::CStr) -> Option<reovim_base::found_names::FoundNames>);
c!(reovim_upcall_l4e_skip_cmd_arg, (*mut u8, B) -> *mut u8);
c!(reovim_upcall_l4e_undo_cmdmod, (V));
c!(reovim_upcall_l4e_write_secure, () -> B);
c!(reovim_upcall_l4e_filter_command, (*mut u8, *mut u8, *mut u8, B) -> *mut u8);
c!(reovim_upcall_l4e_cmd_autowrite_all, ());
r!(reovim_upcall_l4e_eval_filename, (&core::ffi::CStr, B) -> Result<reovim_base::ex_scan::SpecialName, &'static core::ffi::CStr>);
c!(reovim_upcall_l4e_cmd_is_loclist, (N) -> B);
r!(
    reovim_upcall_l4e_ex_cd,
    (&mut reovim_state::value::ex_command::ExCommand<'_>)
);
c!(reovim_upcall_l4e_cmd_can_abandon, (reovim_base::typed_refs::LiveBuffer<'_>, B) -> B);
r!(reovim_upcall_l4e_do_ecmd, (N, Option<&core::ffi::CStr>, N, N, Option<reovim_base::typed_refs::LiveWindow<'_>>) -> N);
r!(reovim_upcall_l4e_do_shell, (&core::ffi::CStr, N));
r!(reovim_upcall_l4e_vimgrep_pattern, (&core::ffi::CStr, B) -> Option<reovim_state::value::ex_command::VimgrepPattern>);
c!(reovim_upcall_l4e_sub_message, (B) -> B);
c!(reovim_upcall_l4e_prepare_tagpreview, (B) -> B);
r!(reovim_upcall_l4e_getfile, (N, Option<&core::ffi::CStr>, B, N, B) -> N);
c!(reovim_upcall_l4e_filetype_maybe_enable, ());
c!(reovim_upcall_l4e_filetype_plugin_enable, ());
c!(reovim_upcall_l4e_free_cd_dir, ());
c!(reovim_upcall_l4e_expr_map_locked, () -> B);
r!(
    reovim_upcall_l4e_expand_filename,
    (&mut reovim_state::value::ex_command::ExCommand<'_>) -> Result<(), Option<&'static core::ffi::CStr>>
);
c!(
    reovim_upcall_l4e_cmd_dialog_changed,
    (reovim_base::typed_refs::LiveBuffer<'_>, B)
);
c!(reovim_upcall_l4e_ex_new_tab, ());
c!(reovim_upcall_l4e_cmd_close_terminal, (reovim_base::typed_refs::LiveBuffer<'_>) -> B);
c!(reovim_upcall_l4e_autowrite, (reovim_base::typed_refs::LiveBuffer<'_>, B) -> N);
c!(reovim_upcall_l4e_get_local_additions, ());
c!(reovim_upcall_l4e_setting_eval, (*mut u8, B, B) -> *mut u8);
