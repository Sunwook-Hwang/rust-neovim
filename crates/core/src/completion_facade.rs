//! Thin facade for `crate::completion::*` forwarding to parallel sibling crate `reovim-features`
//! via `crate::upcalls_features`. All 15 `completion` files (496 KB) live in `crates/features/`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_upper_case_globals
)]

use crate::options::OptionGetter;
use crate::upcalls_features as uf;
pub use crate::value::abi_types::FuzzyString;

pub use uf::reovim_upcall_feat_cmp_escape_text as escape_text;

pub use crate::upcalls_l4_eval::reovim_upcall_l4e_globpath as reovim_globpath;
pub use uf::reovim_upcall_feat_cmp_addstar as reovim_addstar;
pub use uf::reovim_upcall_feat_cmp_cmdline_fuzzy_complete as reovim_cmdline_fuzzy_complete;
pub use uf::reovim_upcall_feat_cmp_cmdline_paste_str as reovim_cmdline_paste_str;
pub use uf::reovim_upcall_feat_cmp_cmdline_pum_active as reovim_cmdline_pum_active;
pub use uf::reovim_upcall_feat_cmp_cmdline_pum_display as reovim_cmdline_pum_display;
pub use uf::reovim_upcall_feat_cmp_cmdline_screen_cleared as reovim_cmdline_screen_cleared;
pub use uf::reovim_upcall_feat_cmp_cmdline_ui_flush as reovim_cmdline_ui_flush;
pub use uf::reovim_upcall_feat_cmp_compute_cmdrow as reovim_compute_cmdrow;
pub use uf::reovim_upcall_feat_cmp_curbuf_locked as reovim_curbuf_locked;
pub use uf::reovim_upcall_feat_cmp_expand_cmdline as reovim_expand_cmdline;
pub use uf::reovim_upcall_feat_cmp_get_list_range as reovim_get_list_range;
pub use uf::reovim_upcall_feat_cmp_getcmdline_prompt as reovim_getcmdline_prompt;
pub use uf::reovim_upcall_feat_cmp_gotocmdline as reovim_gotocmdline;
pub use uf::reovim_upcall_feat_cmp_putcmdline as reovim_putcmdline;
pub use uf::reovim_upcall_feat_cmp_redrawcmd as reovim_redrawcmd;
pub use uf::reovim_upcall_feat_cmp_redrawcmdline as reovim_redrawcmdline;
pub use uf::reovim_upcall_feat_cmp_script_get as reovim_script_get;
pub use uf::reovim_upcall_feat_cmp_set_cmd_context as reovim_set_cmd_context;
pub use uf::reovim_upcall_feat_cmp_text_locked as reovim_text_locked;
pub use uf::reovim_upcall_feat_cmp_tilde_replace as reovim_tilde_replace;
pub use uf::reovim_upcall_feat_cmp_unputcmdline as reovim_unputcmdline;
pub use uf::reovim_upcall_feat_cmp_vim_strsave_fnameescape as reovim_vim_strsave_fnameescape;

pub use uf::reovim_upcall_feat_cmp_get_user_input as reovim_get_user_input;

pub mod boundary {
    use super::uf;

    pub use uf::reovim_upcall_feat_cmp_cmdline_at_end as reovim_cmdline_at_end;
    pub use uf::reovim_upcall_feat_cmp_cmdline_overstrike as reovim_cmdline_overstrike;
    pub use uf::reovim_upcall_feat_cmp_get_cmdline_firstc as reovim_get_cmdline_firstc;
    pub use uf::reovim_upcall_feat_cmp_get_cmdline_info as reovim_get_cmdline_info;
    pub use uf::reovim_upcall_feat_cmp_text_locked_msg as reovim_text_locked_msg;
    pub unsafe fn reovim_getcmdline(first: i32, count: i32, indent: i32) -> *mut u8 {
        // SAFETY: Called on the main thread to read a command line.
        unsafe { uf::reovim_upcall_feat_cmp_getcmdline(first, count, indent, false) }
    }
    pub use uf::reovim_upcall_feat_cmp_cmdline_compl_is_fuzzy as reovim_cmdline_compl_is_fuzzy;
    pub use uf::reovim_upcall_feat_cmp_cmdline_compl_pattern as reovim_cmdline_compl_pattern;
}

pub mod user {
    pub extern "C" fn reovim_ends_excmd(c: i32) -> i32 {
        i32::from(reovim_base::text::ends_excmd_byte(c))
    }
    /// # Safety
    /// `arg` points to `length` readable bytes.
    pub unsafe extern "C" fn reovim_uc_nargs_upper_bound(arg: *const u8, length: usize) -> usize {
        if length == 0 {
            return 0;
        }
        // SAFETY: Caller guarantees `arg` points to `length` readable bytes.
        let text = unsafe { core::slice::from_raw_parts(arg, length) };
        reovim_base::text::uc_nargs_upper_bound_bytes(text)
    }
    /// # Safety
    /// `arg` and `output` are valid for `length` bytes; `end` and `output_length` are writable.
    pub unsafe extern "C" fn reovim_uc_split_args_iter(
        arg: *const u8,
        length: usize,
        end: *mut usize,
        output: *mut u8,
        output_length: *mut usize,
    ) -> bool {
        if length == 0 {
            return true;
        }
        // SAFETY: Caller guarantees valid slices and writable out-pointers.
        unsafe {
            let input = core::slice::from_raw_parts(arg, length);
            let out = core::slice::from_raw_parts_mut(output, length);
            let (next_end, written, done) = reovim_base::text::split_user_cmd_arg(input, *end, out);
            if !done {
                *end = next_end;
            }
            *output_length = written;
            done
        }
    }
    /// # Safety
    /// `name` points to readable NUL-terminated storage.
    pub unsafe extern "C" fn reovim_uc_validate_name(name: *mut u8) -> *mut u8 {
        // SAFETY: Caller guarantees `name` is a valid NUL-terminated C string.
        unsafe {
            let input = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
            match reovim_base::text::validate_user_cmd_name(input) {
                Some(len) => name.add(len),
                None => core::ptr::null_mut(),
            }
        }
    }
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

        pub use super::super::user::reovim_uc_split_args_iter as uc_split_args_iter;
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
            reovim_upcall_feat_cmp_ucmds_ptr as ucmds_ptr,
        };
    }
}
