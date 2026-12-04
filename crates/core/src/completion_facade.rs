//! Thin facade for `crate::completion::*` forwarding to parallel sibling crate `reovim-features`
//! via `crate::upcalls_features`. All 15 `completion` files (496 KB) live in `crates/features/`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_upper_case_globals
)]

use crate::options::{OptionGetter, OptionHost};
use crate::upcalls_features as uf;
pub use crate::value::abi_types::FuzzyString;
use crate::value::{Callback, Value};
use core::ffi::c_void;

pub unsafe fn escape_text(_h: &OptionHost, text: *const u8, characters: *const u8) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated strings.
    unsafe { uf::reovim_upcall_feat_cmp_escape_text(text, characters) }
}

pub unsafe fn reovim_cmdline_fuzzy_complete(text: *const u8, _h: *const OptionHost) -> bool {
    // SAFETY: Caller obeys completion C ABI.
    unsafe { uf::reovim_upcall_feat_cmp_cmdline_fuzzy_complete(text) }
}
pub unsafe fn reovim_vim_strsave_fnameescape(
    filename: *const u8,
    kind: i32,
    _h: *const OptionHost,
) -> *mut u8 {
    // SAFETY: Caller obeys completion C ABI.
    unsafe { uf::reovim_upcall_feat_cmp_vim_strsave_fnameescape(filename, kind) }
}
pub unsafe fn reovim_tilde_replace(
    pattern: *const u8,
    count: i32,
    files: *mut *mut u8,
    _h: *const OptionHost,
) {
    // SAFETY: Caller obeys completion C ABI.
    unsafe { uf::reovim_upcall_feat_cmp_tilde_replace(pattern, count, files) }
}
pub unsafe fn reovim_text_locked(_h: *const OptionHost) -> bool {
    // SAFETY: Main thread lock state query.
    unsafe { uf::reovim_upcall_feat_cmp_text_locked() }
}
pub unsafe fn reovim_curbuf_locked(_h: *const OptionHost) -> bool {
    // SAFETY: Main thread lock state query.
    unsafe { uf::reovim_upcall_feat_cmp_curbuf_locked() }
}
pub unsafe fn reovim_compute_cmdrow(_h: *const OptionHost) {
    // SAFETY: Main thread cmdline layout.
    unsafe { uf::reovim_upcall_feat_cmp_compute_cmdrow() }
}
pub unsafe fn reovim_gotocmdline(clear: bool, _h: *const OptionHost) {
    // SAFETY: Main thread cmdline cursor.
    unsafe { uf::reovim_upcall_feat_cmp_gotocmdline(clear) }
}
pub unsafe fn reovim_redrawcmd(_h: *const OptionHost) {
    // SAFETY: Main thread cmdline redraw.
    unsafe { uf::reovim_upcall_feat_cmp_redrawcmd() }
}
pub unsafe fn reovim_redrawcmdline(_h: *const OptionHost) {
    // SAFETY: Main thread cmdline redraw.
    unsafe { uf::reovim_upcall_feat_cmp_redrawcmdline() }
}
pub unsafe fn reovim_cmdline_ui_flush(_h: *const OptionHost) {
    // SAFETY: Main thread cmdline UI flush.
    unsafe { uf::reovim_upcall_feat_cmp_cmdline_ui_flush() }
}
pub unsafe fn reovim_cmdline_screen_cleared(_h: *const OptionHost) {
    // SAFETY: Main thread cmdline screen clear hook.
    unsafe { uf::reovim_upcall_feat_cmp_cmdline_screen_cleared() }
}
pub unsafe fn reovim_cmdline_paste_str(text: *const u8, literally: bool, _h: *const OptionHost) {
    // SAFETY: Caller passes valid NUL-terminated string.
    unsafe { uf::reovim_upcall_feat_cmp_cmdline_paste_str(text, literally) }
}
pub unsafe fn reovim_cmdline_pum_display(changed: bool, _h: *const OptionHost) {
    // SAFETY: Main thread wildmenu pum display.
    unsafe { uf::reovim_upcall_feat_cmp_cmdline_pum_display(changed) }
}
pub unsafe fn reovim_cmdline_pum_active(_h: *const OptionHost) -> bool {
    // SAFETY: Main thread wildmenu pum query.
    unsafe { uf::reovim_upcall_feat_cmp_cmdline_pum_active() }
}
pub unsafe fn reovim_set_cmd_context(
    xp: *mut c_void,
    text: *mut u8,
    length: i32,
    column: i32,
    use_line: i32,
    _h: *const OptionHost,
) {
    // SAFETY: Caller obeys completion C ABI.
    unsafe { uf::reovim_upcall_feat_cmp_set_cmd_context(xp, text, length, column, use_line) }
}
pub unsafe fn reovim_expand_cmdline(
    xp: *mut c_void,
    text: *const u8,
    column: i32,
    count: *mut i32,
    matches: *mut *mut *mut u8,
    _h: *const OptionHost,
) -> i32 {
    // SAFETY: Caller obeys completion C ABI.
    unsafe { uf::reovim_upcall_feat_cmp_expand_cmdline(xp, text, column, count, matches) }
}
pub unsafe fn reovim_addstar(
    filename: *mut u8,
    length: usize,
    current: i32,
    _h: *const OptionHost,
) -> *mut u8 {
    // SAFETY: Caller obeys completion C ABI.
    unsafe { uf::reovim_upcall_feat_cmp_addstar(filename, length, current) }
}
pub unsafe fn reovim_get_list_range(
    text: *mut *mut u8,
    first: *mut i32,
    last: *mut i32,
    _h: *const OptionHost,
) -> i32 {
    // SAFETY: Caller obeys completion C ABI.
    unsafe { uf::reovim_upcall_feat_cmp_get_list_range(text, first, last) }
}
pub unsafe fn reovim_putcmdline(character: i8, shift: bool, _h: *const OptionHost) {
    // SAFETY: Main thread cmdline output.
    unsafe { uf::reovim_upcall_feat_cmp_putcmdline(character, shift) }
}
pub unsafe fn reovim_unputcmdline(_h: *const OptionHost) {
    // SAFETY: Main thread cmdline output.
    unsafe { uf::reovim_upcall_feat_cmp_unputcmdline() }
}
pub unsafe fn reovim_script_get(
    command: *mut c_void,
    length: *mut usize,
    _h: *const OptionHost,
) -> *mut u8 {
    // SAFETY: Caller passes valid `exarg_T*`.
    unsafe { uf::reovim_upcall_feat_cmp_script_get(command, length) }
}
pub unsafe fn reovim_getcmdline_prompt(
    first: i32,
    prompt: *const u8,
    highlight: i32,
    expand: i32,
    argument: *const u8,
    callback: Callback,
    one_key: bool,
    mouse_used: *mut bool,
    _h: *const OptionHost,
) -> *mut u8 {
    // SAFETY: Caller obeys Neovim `getcmdline_prompt` C ABI.
    unsafe {
        uf::reovim_upcall_feat_cmp_getcmdline_prompt(
            first, prompt, highlight, expand, argument, callback, one_key, mouse_used,
        )
    }
}
pub unsafe fn reovim_globpath(
    path: *mut u8,
    file: *mut u8,
    ga: *mut crate::garray::GArray,
    flags: i32,
    alllinks: bool,
    _h: *const OptionHost,
) {
    // SAFETY: Caller obeys Neovim `globpath` C ABI.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_globpath(path, file, ga, flags, alllinks) }
}

pub unsafe fn reovim_get_user_input(
    arguments: *const Value,
    result: *mut Value,
    dialog: bool,
    secret: bool,
    _h: *const OptionHost,
) {
    // SAFETY: Caller obeys Neovim `get_user_input` C ABI.
    unsafe { uf::reovim_upcall_feat_cmp_get_user_input(arguments, result, dialog, secret) }
}

pub mod boundary {
    use super::uf;
    use core::ffi::c_void;

    pub type BoundaryHost = u8;

    pub unsafe fn reovim_cmdline_overstrike(_h: *const BoundaryHost) -> bool {
        // SAFETY: Main thread cmdline query.
        unsafe { uf::reovim_upcall_feat_cmp_cmdline_overstrike() }
    }
    pub unsafe fn reovim_cmdline_at_end(_h: *const BoundaryHost) -> bool {
        // SAFETY: Main thread cmdline query.
        unsafe { uf::reovim_upcall_feat_cmp_cmdline_at_end() }
    }
    pub unsafe fn reovim_get_cmdline_firstc(_h: *const BoundaryHost) -> i32 {
        // SAFETY: Main thread cmdline query.
        unsafe { uf::reovim_upcall_feat_cmp_get_cmdline_firstc() }
    }
    pub unsafe fn reovim_get_cmdline_info(_h: *const BoundaryHost) -> *mut c_void {
        // SAFETY: Main thread cmdline state pointer.
        unsafe { uf::reovim_upcall_feat_cmp_get_cmdline_info() }
    }
    pub unsafe fn reovim_text_locked_msg(_h: *const BoundaryHost) {
        // SAFETY: Main thread error message.
        unsafe { uf::reovim_upcall_feat_cmp_text_locked_msg() }
    }
    pub unsafe fn reovim_getcmdline(
        first: i32,
        count: i32,
        indent: i32,
        _h: *const BoundaryHost,
    ) -> *mut u8 {
        // SAFETY: Main thread cmdline input.
        unsafe { uf::reovim_upcall_feat_cmp_getcmdline(first, count, indent, false) }
    }
    pub unsafe fn reovim_cmdline_compl_pattern(_h: *const BoundaryHost) -> *mut u8 {
        // SAFETY: Main thread completion pattern query.
        unsafe { uf::reovim_upcall_feat_cmp_cmdline_compl_pattern() }
    }
    pub unsafe fn reovim_cmdline_compl_is_fuzzy(_h: *const BoundaryHost) -> bool {
        // SAFETY: Main thread completion fuzzy query.
        unsafe { uf::reovim_upcall_feat_cmp_cmdline_compl_is_fuzzy() }
    }
}

pub mod user {
    pub extern "C" fn reovim_ends_excmd(c: i32) -> i32 {
        // SAFETY: Pure character classification helper.
        unsafe { crate::upcalls_features::reovim_upcall_feat_cmp_ends_excmd(c) }
    }
    pub use crate::upcalls_features::{
        reovim_upcall_feat_cmp_uc_nargs_upper_bound as reovim_uc_nargs_upper_bound,
        reovim_upcall_feat_cmp_uc_split_args_iter as reovim_uc_split_args_iter,
        reovim_upcall_feat_cmp_uc_validate_name as reovim_uc_validate_name,
    };
}

pub mod attributes {
    pub use crate::upcalls_features::{
        reovim_upcall_feat_cmp_parse_addr_type_arg as reovim_parse_addr_type_arg,
        reovim_upcall_feat_cmp_parse_compl_arg as reovim_parse_compl_arg,
    };
}

pub mod metadata {
    pub use crate::upcalls_features::reovim_upcall_feat_cmp_commands_array as reovim_commands_array;
}

pub mod retired {
    use super::{OptionGetter, uf};
    use crate::regex::Match;
    use core::ffi::c_void;

    pub use crate::upcalls_features::{
        reovim_upcall_feat_cmp_expand_cleanup as ExpandCleanup,
        reovim_upcall_feat_cmp_expand_init as ExpandInit,
        reovim_upcall_feat_cmp_expand_one as ExpandOne,
    };

    #[allow(non_snake_case)] // keeps the C name `ExpandGeneric` of the moved entry point
    pub unsafe extern "C" fn ExpandGeneric(
        pat: *const u8,
        xp: *mut c_void,
        regmatch: *mut Match,
        matches: *mut *mut *mut u8,
        num_matches: *mut i32,
        func: OptionGetter,
        insensitive: bool,
    ) {
        // SAFETY: Caller obeys Neovim `ExpandGeneric` C ABI.
        unsafe {
            uf::reovim_upcall_feat_cmp_expand_generic(
                pat,
                xp,
                regmatch.cast(),
                matches,
                num_matches,
                func,
                insensitive,
            )
        }
    }
}

pub mod ex_getln_retired {
    pub use crate::upcalls_features::{
        reovim_upcall_feat_cmp_allbuf_locked as c_allbuf_locked,
        reovim_upcall_feat_cmp_cmdpreview_get_bufnr as c_cmdpreview_get_bufnr,
        reovim_upcall_feat_cmp_cmdpreview_get_ns as c_cmdpreview_get_ns,
        reovim_upcall_feat_cmp_curbuf_locked as c_curbuf_locked,
        reovim_upcall_feat_cmp_get_text_locked_msg as c_get_text_locked_msg,
        reovim_upcall_feat_cmp_get_user_input as c_get_user_input,
        reovim_upcall_feat_cmp_getcmdline as c_getcmdline,
        reovim_upcall_feat_cmp_getcmdline_prompt as c_getcmdline_prompt,
        reovim_upcall_feat_cmp_gotocmdline as c_gotocmdline,
        reovim_upcall_feat_cmp_script_get as c_script_get,
        reovim_upcall_feat_cmp_text_locked as c_text_locked,
        reovim_upcall_feat_cmp_text_locked_msg as c_text_locked_msg,
        reovim_upcall_feat_cmp_text_or_buf_locked as c_text_or_buf_locked,
        reovim_upcall_feat_cmp_ui_ext_cmdline_block_append as c_ui_ext_cmdline_block_append,
        reovim_upcall_feat_cmp_ui_ext_cmdline_block_leave as c_ui_ext_cmdline_block_leave,
    };

    pub unsafe extern "C" fn c_getexline(
        c: i32,
        cookie: *mut core::ffi::c_void,
        indent: i32,
        do_concat: bool,
    ) -> *mut u8 {
        // SAFETY: Caller obeys Neovim `getexline` C ABI.
        unsafe {
            crate::upcalls_features::reovim_upcall_feat_cmp_getexline(c, cookie, indent, do_concat)
        }
    }

    pub static BOUNDARY_HOST_TOKEN: super::boundary::BoundaryHost = 0;
    pub use BOUNDARY_HOST_TOKEN as reovim_command_boundary_host;
}

pub mod registry {
    use crate::value::abi_types::ScriptContext;

    #[repr(C)]
    pub struct Command {
        pub name: *mut u8,
        pub flags: u32,
        pub replacement: *mut u8,
        pub default: i64,
        pub completion: i32,
        pub address: i32,
        pub context: ScriptContext,
        pub completion_argument: *mut u8,
        pub completion_reference: i32,
        pub preview_reference: i32,
        pub lua_reference: i32,
        pub native_reference: i32,
    }

    pub unsafe extern "C-unwind" fn reovim_free_ucmd(command: *mut Command) {
        // SAFETY: Caller passes valid `ucmd_T*`.
        unsafe { crate::upcalls_features::reovim_upcall_feat_cmp_free_ucmd(command.cast()) }
    }

    pub use crate::upcalls_features::{
        reovim_upcall_feat_cmp_expand_user_command_name as reovim_expand_user_command_name,
        reovim_upcall_feat_cmp_get_user_command_name as reovim_get_user_command_name,
        reovim_upcall_feat_cmp_uc_add_command as reovim_uc_add_command,
    };
}

pub mod user_context {
    pub use crate::upcalls_features::reovim_upcall_feat_cmp_find_ucmd as reovim_find_ucmd;

    pub mod usercmd_retired {
        pub const EXPAND_NOTHING: i32 = 0;
        pub const EXPAND_USER_LUA: i32 = 32;
        pub const UC_BUFFER: i32 = 1;
        pub const LUA_NOREF: i32 = -2;
        pub const CMD_USER: i32 = -1;
        pub const CMD_USER_BUF: i32 = -2;
        pub const CMD_SIZE: i32 = crate::EX_COMMAND_COUNT;
        pub const BUF_UCMDS: usize = 7680;
        pub const MODIFIER_FLAGS: [i32; 14] = [
            64, 128, 32, 256, 1024, 512, 4096, 2048, 8192, 8, 16, 1, 2, 4,
        ];
        pub const MODIFIER_SPLITS: [i32; 6] = [128, 64, 16, 8, 2, 4];
        pub const ATTRIBUTE_MASKS: [u32; 13] = [
            2, 512, 67108864, 256, 4, 16, 128, 1, 32, 4096, 1024, 32768, 8,
        ];
        pub const ATTRIBUTE_CONTEXTS: [i32; 7] = [11, 0, 10, 9, 3, 2, 57];

        pub use crate::upcalls_features::{
            reovim_upcall_feat_cmp_add_win_cmd_modifiers as add_win_cmd_modifiers,
            reovim_upcall_feat_cmp_cmdcomplete_str_to_type as cmdcomplete_str_to_type,
            reovim_upcall_feat_cmp_cmdcomplete_type_to_str as cmdcomplete_type_to_str,
            reovim_upcall_feat_cmp_do_ucmd as do_ucmd,
            reovim_upcall_feat_cmp_find_ucmd as find_ucmd,
            reovim_upcall_feat_cmp_parse_compl_arg as parse_compl_arg,
            reovim_upcall_feat_cmp_set_context_in_user_cmd as set_context_in_user_cmd,
            reovim_upcall_feat_cmp_set_context_in_user_cmdarg as set_context_in_user_cmdarg,
            reovim_upcall_feat_cmp_uc_mods as uc_mods,
            reovim_upcall_feat_cmp_uc_split_args_iter as uc_split_args_iter,
            reovim_upcall_feat_cmp_ucmds_ptr as ucmds_ptr,
        };
    }
}
