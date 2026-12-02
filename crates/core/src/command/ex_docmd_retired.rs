//! Retired `ex_docmd.c` (REOVIM_RUST_CORE): the generated `cmdnames[]`/`cmdidxs1`/`cmdidxs2`
//! tables, `cmdmods[]`, all 23 `reovim_*_host` tables, file-scope state, static callbacks,
//! and all exported C entry points and `ex_*` command handlers.
#![allow(
    unused_imports,
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc,
    clippy::missing_transmute_annotations
)]

pub(super) use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_direct_api_free_object as reovim_api_direct_api_free_object,
    reovim_upcall_l6a_reovim_api_direct_nvim__chan_set_detach as reovim_api_direct_nvim__chan_set_detach,
    reovim_upcall_l6a_reovim_api_direct_nvim_command as reovim_api_direct_nvim_command,
    reovim_upcall_l6a_reovim_api_direct_remote_ui_connect as reovim_api_direct_remote_ui_connect,
    reovim_upcall_l6a_reovim_api_direct_remote_ui_disconnect as reovim_api_direct_remote_ui_disconnect,
};
pub(super) use crate::{
    allocation::AllocationHost,
    command::{
        arguments::ArgumentHost,
        buffer_commands::BufferCommandHost,
        dispatch::NativeModifiers,
        display::DisplayHost,
        files::FileHost,
        lifecycle::LifecycleHost,
        lookup::{Definition, LookupHost, Modifier},
        navigation::NavigationHost,
        operations::{OperationHost, Operator},
        ranges::{Exarg, RangeHost},
        services::ServiceHost,
        settings::SettingHost,
    },
    completion::boundary::BoundaryHost,
    decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString},
    ex_eval::{cleanup::CleanupHost, lifecycle::LifecycleHost as ExceptionLifecycle},
    garray::{ArrayHost, GArray, string_len},
    options::OptionHost,
    regex::Prog,
    value::{
        List, Value, ValueHost,
        expression::{evaluator::parser::ScriptContext, text::TextHost},
        mbyte::Position,
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

/// `OptVal` holding a `String` (`CSTR_AS_OPTVAL`).
#[repr(C)]
struct OptVal {
    kind: i32,
    data: ApiString,
}

/// `Callback` (`eval/typval_defs.h`), 16 bytes, 8-byte aligned.
#[repr(C)]
#[derive(Clone, Copy)]
struct Callback {
    data: *mut c_void,
    kind: i32,
}

/// `CallbackReader` (`channel_defs.h`), 64 bytes, 8-byte aligned (`fwd_err` at offset 50).
#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct CallbackReader([u8; 64]);

/// Stack buffer matching `sizeof(exarg_T) == 192`, align 8.
#[repr(C, align(8))]
struct ExargBuf([u64; 24]);

/// `EvalFuncData` (`eval_defs.h`), 8 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvalFuncData(usize);

#[repr(transparent)]
pub struct SyncCmdDefs<const N: usize>(pub [Definition; N]);
unsafe impl<const N: usize> Sync for SyncCmdDefs<N> {}

#[repr(transparent)]
pub(super) struct SyncModifiers<const N: usize>(pub(super) [Modifier; N]);
unsafe impl<const N: usize> Sync for SyncModifiers<N> {}

#[repr(transparent)]
pub(super) struct SyncPtrs<const N: usize>(pub(super) [*const c_void; N]);
unsafe impl<const N: usize> Sync for SyncPtrs<N> {}

#[repr(transparent)]
struct SyncStrings<const N: usize>([*mut u8; N]);
unsafe impl<const N: usize> Sync for SyncStrings<N> {}

type Getter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8;
type CompleteGetter = unsafe extern "C" fn(*mut c_void, i32) -> *mut u8;

#[repr(transparent)]
struct SyncCompleteGetters<const N: usize>([Option<CompleteGetter>; N]);
unsafe impl<const N: usize> Sync for SyncCompleteGetters<N> {}

pub(super) const CMD_SIZE: i32 = crate::EX_COMMAND_COUNT;
pub(super) const EXPAND_NOTHING: i32 = 0;
pub(super) const MSG_BUF_LEN: usize = 480;
const MAXPATHL: usize = 4096;
const IOSIZE: usize = 1025;
const DIALOG_MSG_SIZE: usize = 1000;
const VIM_QUESTION: i32 = 4;
const OPT_VAL_STRING: i32 = 2;
const OPT_FILETYPE: i32 = 97;
const OPT_EVENTIGNORE: i32 = 88;
const OPT_LOCAL: i32 = 2;
const SID_NONE: i32 = -6;
const HLF_E: i32 = 6;
const K_RET_OBJECT: i32 = 0;
const K_RET_NIL_BOOL: i32 = 1;
const VV_OLDFILES: i32 = 58;
const VV_PROGPATH: i32 = 60;
const VV_ARGV: i32 = 89;

#[inline(always)]
fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

#[inline(always)]
unsafe fn borrowed(text: *const u8) -> ApiString {
    ApiString {
        data: text.cast_mut(),
        size: unsafe { string_len(text) },
    }
}

mod cmds {
    use super::SyncCmdDefs;
    include!(concat!(env!("OUT_DIR"), "/ex_cmds_defs.rs"));
    // Link stubs for `cargo test -p reovim-state`: these table entries now live in upper crates.
    #[cfg(test)]
    mod link_test_stubs {
        #[allow(unused_imports)]
        use super::*;
        crate::upcall_link_test_stubs! {
            ex_abbreviate(*mut core::ffi::c_void);
            ex_abclear(*mut core::ffi::c_void);
            ex_changes(*mut core::ffi::c_void);
            ex_clearjumps(*mut core::ffi::c_void);
            ex_delmarks(*mut core::ffi::c_void);
            ex_display(*mut core::ffi::c_void);
            ex_history(*mut core::ffi::c_void);
            ex_jumps(*mut core::ffi::c_void);
            ex_loadkeymap(*mut core::ffi::c_void);
            ex_loadview(*mut core::ffi::c_void);
            ex_map(*mut core::ffi::c_void);
            ex_mapclear(*mut core::ffi::c_void);
            ex_marks(*mut core::ffi::c_void);
            ex_mkrc(*mut core::ffi::c_void);
            ex_retab(*mut core::ffi::c_void);
            ex_unmap(*mut core::ffi::c_void);
        }
    }
}
pub(super) use cmds::{CMDIDXS1, CMDIDXS2, CMDNAMES, COMMAND_COUNT};

// File-scope statics of the retired `ex_docmd.c`.
pub(super) static mut quitmore: i32 = 0;
pub(super) static mut ex_pressedreturn: bool = false;
pub(super) static mut cmdline_call_depth: i32 = 0;
pub(super) static mut dollar_command: [u8; 2] = [b'$', 0];
pub(super) static mut ex_error_buf: [u8; MSG_BUF_LEN] = [0; MSG_BUF_LEN];
static mut exmode_plus: [u8; 2] = [b'+', 0];
static mut ffu_cb: Callback = Callback {
    data: ptr::null_mut(),
    kind: 0,
};
static mut filetype_detect: i32 = -1; // kNone
static mut filetype_plugin: i32 = -1; // kNone
static mut filetype_indent: i32 = -1; // kNone
static mut prev_dir: *mut u8 = ptr::null_mut();
static mut reovim_commandline_recursive: i32 = 0;
#[cfg(windows)]
static mut reovim_filename_nobslash: *mut u8 = c" \t\"|".as_ptr().cast::<u8>().cast_mut();

pub(super) static cmdmods: SyncModifiers<24> = SyncModifiers([
    Modifier {
        name: c"aboveleft".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"belowright".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"botright".as_ptr().cast(),
        minimum: 2,
        count: 0,
    },
    Modifier {
        name: c"browse".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"confirm".as_ptr().cast(),
        minimum: 4,
        count: 0,
    },
    Modifier {
        name: c"filter".as_ptr().cast(),
        minimum: 4,
        count: 0,
    },
    Modifier {
        name: c"hide".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"horizontal".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"keepalt".as_ptr().cast(),
        minimum: 5,
        count: 0,
    },
    Modifier {
        name: c"keepjumps".as_ptr().cast(),
        minimum: 5,
        count: 0,
    },
    Modifier {
        name: c"keepmarks".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"keeppatterns".as_ptr().cast(),
        minimum: 5,
        count: 0,
    },
    Modifier {
        name: c"leftabove".as_ptr().cast(),
        minimum: 5,
        count: 0,
    },
    Modifier {
        name: c"lockmarks".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"noautocmd".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"noswapfile".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"rightbelow".as_ptr().cast(),
        minimum: 6,
        count: 0,
    },
    Modifier {
        name: c"sandbox".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"silent".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"tab".as_ptr().cast(),
        minimum: 3,
        count: 1,
    },
    Modifier {
        name: c"topleft".as_ptr().cast(),
        minimum: 2,
        count: 0,
    },
    Modifier {
        name: c"unsilent".as_ptr().cast(),
        minimum: 3,
        count: 0,
    },
    Modifier {
        name: c"verbose".as_ptr().cast(),
        minimum: 4,
        count: 1,
    },
    Modifier {
        name: c"vertical".as_ptr().cast(),
        minimum: 4,
        count: 0,
    },
]);

use crate::command::ex_cmds_retired::reovim_buffer_command_host;
use crate::completion::ex_getln_retired::reovim_command_boundary_host;
use crate::ex_eval::retired::reovim_ex_cleanup_host;
use crate::ex_eval::retired::reovim_ex_lifecycle_host;
use crate::foundations::memory_retired::reovim_allocation_host;
use crate::value::expression::text::retired::reovim_text_host;
use crate::value::typval_retired::reovim_value_host;
#[inline]
pub(crate) unsafe extern "C" fn qf_get_cur_idx(eap: *mut Exarg) -> usize {
    unsafe { crate::quickfix::retired::qf_get_cur_idx(eap.cast()) }
}
#[inline]
pub(super) unsafe extern "C" fn qf_get_cur_valid_idx(eap: *mut Exarg) -> i32 {
    unsafe { crate::quickfix::retired::qf_get_cur_valid_idx(eap.cast()) }
}
#[inline]
pub(crate) unsafe extern "C" fn qf_get_valid_size(eap: *mut Exarg) -> usize {
    unsafe { crate::quickfix::retired::qf_get_valid_size(eap.cast()) }
}
#[inline]
pub(super) unsafe extern "C" fn qf_get_size(eap: *mut Exarg) -> usize {
    unsafe { crate::quickfix::retired::qf_get_size(eap.cast()) }
}
#[inline]
pub(super) unsafe extern "C" fn get_highest_fnum() -> i32 {
    crate::storage::buffer_retired::get_highest_fnum()
}
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush as beep_flush;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck as os_breakcheck;
#[inline]
pub(crate) unsafe extern "C" fn win_valid(win: *const c_void) -> bool {
    unsafe { crate::value::window::retired::win_valid(win.cast_mut().cast()) }
}
#[inline]
pub(crate) unsafe extern "C" fn validate_cursor(win: *mut c_void) {
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(win) }
}
pub(super) use crate::completion::ex_getln_retired::c_curbuf_locked as curbuf_locked;
pub(crate) use crate::completion::ex_getln_retired::c_text_locked as text_locked;
pub(crate) use crate::value::window::retired::find_tabpage;
pub(crate) use crate::value::window::retired::valid_tabpage;
pub(crate) use crate::value::window::retired::win_setheight_win;
pub(crate) use crate::value::window::retired::win_setwidth_win;
pub(crate) use crate::value::window::retired::window_layout_locked;
#[inline]
pub(super) unsafe extern "C" fn update_topline(wp: *mut c_void) {
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(wp) }
}
use crate::command::ex_cmds_retired::retired_check_fname as check_fname;
pub(super) use crate::completion::ex_getln_retired::c_allbuf_locked as allbuf_locked;
pub(super) use crate::filesystem::operations::reovim_os_dirname as os_dirname;
use crate::paths::file_search::vim_chdir;
pub(super) use crate::regex::entry_skip_regexp as skip_regexp;
pub(super) use crate::storage::buffer_retired::otherfile;
use crate::upcalls_l5_input::reovim_upcall_l5i_cb_end_batch as end_batch_changes;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_cb_start_batch as start_batch_changes;
pub(super) use crate::value::window::retired::check_can_set_curbuf_forceit;
#[inline]
unsafe fn get_vim_var_list(index: i32) -> *mut List {
    unsafe { (crate::value::expression::evaluator::vars::get_vim_var_list(index)).cast() }
}
pub(super) use crate::arglist::retired::arg_all;
pub(super) use crate::os_time::entry_os_hrtime as os_hrtime;
use crate::paths::file_search::file_name_at_cursor;
use crate::quickfix::retired::grep_internal;
pub(super) use crate::storage::buffer_retired::buflist_findnr;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_c_suspend as ui_call_suspend;
use crate::value::mbyte::retired::get_encoding_name;
pub(super) use crate::value::mbyte::retired::mb_copy_char;
pub(super) use crate::value::mbyte::retired::utf_head_off;
#[inline]
pub(super) unsafe extern "C" fn expand_env_save(src: *mut u8) -> *mut u8 {
    unsafe { crate::environment::expand::expand_env_save_c(src.cast_const().cast()) }
}
#[inline]
pub(super) unsafe extern "C" fn expand_env_esc(
    srcp: *const u8,
    dst: *mut u8,
    dstlen: i32,
    esc: bool,
    one: bool,
    prefix: *mut u8,
) -> usize {
    unsafe {
        crate::environment::expand::reovim_expand_env_esc(
            srcp,
            dst,
            dstlen,
            esc,
            one,
            prefix.cast_const().cast(),
        )
    }
}
use crate::completion::retired::ExpandInit;
pub(super) use crate::text_unicode::entry_del_trailing_spaces as del_trailing_spaces;
#[inline]
pub(super) unsafe extern "C" fn tv_clear(varp: *mut Value) {
    unsafe { crate::value::typval_retired::entry_tv_clear(varp.cast()) }
}
#[inline]
unsafe extern "C" fn save_typeahead(tp: *mut c_void) {
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_save_typeahead(tp.cast()) }
}
#[inline]
unsafe extern "C" fn restore_typeahead(tp: *mut c_void) {
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_restore_typeahead(tp.cast()) }
}
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_ins_typebuf as ins_typebuf;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_empty as stuff_empty;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_typebuf_typed as typebuf_typed;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape as ui_cursor_shape;
#[inline]
pub(crate) unsafe extern "C" fn setmouse() {
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_setmouse() }
}
pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_active as ui_active;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_c_error_exit as ui_call_error_exit;
#[inline]
pub(super) unsafe extern "C" fn add_win_cmd_modifiers(
    buf: *mut u8,
    cmod: *mut c_void,
    multi_mods: *mut bool,
) -> usize {
    unsafe {
        crate::completion::user_context::usercmd_retired::add_win_cmd_modifiers(
            buf,
            cmod.cast_const().cast(),
            multi_mods,
        )
    }
}
#[inline]
unsafe extern "C" fn home_replace(
    buf: *mut c_void,
    src: *const u8,
    dst: *mut u8,
    dstlen: usize,
    one: bool,
) -> usize {
    unsafe {
        crate::environment::home::home_replace_c(buf.cast_const().cast(), src, dst, dstlen, one)
    }
}
#[inline]
pub(crate) unsafe extern "C" fn vim_regfree(prog: *mut Prog) {
    unsafe { crate::regex::entry_vim_regfree(prog.cast()) }
}
use crate::completion::ex_getln_retired::c_cmdpreview_get_bufnr as cmdpreview_get_bufnr;
pub(crate) use crate::completion::ex_getln_retired::c_cmdpreview_get_ns as cmdpreview_get_ns;
use crate::completion::ex_getln_retired::c_get_text_locked_msg as get_text_locked_msg;
pub(crate) use crate::storage::buffer_retired::buflist_findpat;
#[inline]
pub(super) unsafe extern "C" fn is_aucmd_win(wp: *mut c_void) -> bool {
    unsafe { crate::autocmd::context::is_aucmd_win(wp) }
}
#[inline]
pub(super) unsafe extern "C" fn vim_findfile_cleanup(ctx: *mut u8) {
    unsafe { crate::paths::file_search::vim_findfile_cleanup(ctx.cast()) }
}
pub(crate) use crate::arglist::retired::check_arg_idx;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_readbuff as stuffReadbuff;
use crate::upcalls_l6_ui::reovim_upcall_l6u_has as ui_has;
#[inline]
unsafe fn create_environment(
    env: *mut c_void,
    clear_env: bool,
    is_terminal: bool,
    is_rpc: bool,
    pty_name: *const u8,
) -> *mut c_void {
    unsafe {
        (crate::value::expression::evaluator::job_environment::job_environment_funcs_retired::create_environment(env.cast_const().cast(), clear_env, is_terminal, is_rpc, pty_name)).cast()
    }
}
use crate::autocmd::retired::getnextac;
#[inline]
pub(super) unsafe extern "C" fn script_line_end() {
    unsafe { crate::profile::script_line_end() }
}
#[inline]
pub(super) unsafe extern "C" fn script_line_start() {
    unsafe { crate::profile::script_line_start() }
}
pub(super) use crate::completion::ex_getln_retired::c_ui_ext_cmdline_block_append as ui_ext_cmdline_block_append;
pub(super) use crate::completion::ex_getln_retired::c_ui_ext_cmdline_block_leave as ui_ext_cmdline_block_leave;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck;
#[inline]
unsafe extern "C" fn emsg(s: *const u8) -> bool {
    unsafe { crate::message::emsg(s) }
}

pub(super) use crate::ffi::libc_ext::fclose;
pub(super) use crate::text::strings_retired::vim_strsave_escaped;

use crate::foundations::garray_retired::reovim_array_host;
use crate::runtime::retired::exestack;

#[inline]
unsafe fn reovim_text_gettext(message: *const u8) -> *const u8 {
    unsafe { crate::text::strings_retired::reovim_text_gettext(message).cast_const() }
}
pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark as setpcmark;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_edit_beginline as beginline;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_nm_set_cursor_for_append as set_cursor_for_append_to_line;
pub(super) use crate::upcalls_l6_screen::reovim_upcall_l6s_clearmode as clearmode;
pub(super) use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later;
pub(super) use crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_curbuf as status_redraw_curbuf;
#[inline]
unsafe extern "C" fn check_cursor(wp: *mut c_void) {
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(wp.cast()) }
}
pub(super) use crate::autocmd::retired::check_nomodeline;
#[inline]
pub(crate) unsafe extern "C" fn hasFolding(
    win: *mut c_void,
    lnum: i32,
    firstp: *mut i32,
    lastp: *mut i32,
) -> bool {
    unsafe { crate::fold::retired::entry_hasFolding(win.cast(), lnum, firstp, lastp) }
}
pub(super) use crate::filesystem::operations::reovim_os_mkdir as os_mkdir;
use crate::options::retired::get_fileformat_name;
pub(super) use crate::storage::buffer_retired::bt_prompt;
pub(crate) use crate::storage::memline::native::goto_byte;
pub(super) use crate::storage::memline::native::ml_clearmarked;
pub(super) use crate::storage::memline::native::ml_delete;
pub(super) use crate::storage::memline::native::ml_setmarked;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor_mayforce as setcursor_mayforce;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_get_vim_var_str as get_vim_var_str;
#[inline]
pub(super) unsafe extern "C-unwind" fn msg_make(arg: *const u8) {
    unsafe {
        crate::message::reovim_msg_make(
            arg,
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
use crate::options::option_retired::c_option_set_callback_func as option_set_callback_func;
use crate::runtime::retired::c_estack_sfile as estack_sfile;
use crate::value::expression::entry_callback_free as callback_free;
use crate::value::expression::evaluator::retired::set_ref_in_callback;
pub(super) use crate::value::expression::evaluator::userfunc::retired::entry_get_scriptlocal_funcname as get_scriptlocal_funcname;
use crate::value::fs::retired::entry_modify_fname as modify_fname;
#[inline]
pub(super) unsafe extern "C-unwind" fn verbose_enter_scroll() {
    unsafe {
        crate::message::reovim_verbose_enter_scroll(
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
#[inline]
pub(super) unsafe extern "C-unwind" fn verbose_leave_scroll() {
    unsafe {
        crate::message::reovim_verbose_leave_scroll(
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
#[inline]
pub(super) unsafe extern "C-unwind" fn msg_puts(s: *const u8) {
    unsafe {
        crate::message::reovim_msg_puts(
            s,
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
pub(super) use crate::event::channel::reovim_channel_find_native;
pub(super) use crate::profile_retired::func_line_exec;
pub(super) use crate::profile_retired::script_line_exec;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_v_exception as v_exception;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_v_throwpoint as v_throwpoint;
#[inline]
pub(super) unsafe extern "C-unwind" fn msg_start() {
    unsafe {
        crate::message::reovim_msg_start(
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
#[inline]
pub(super) unsafe extern "C-unwind" fn msg_outtrans(str: *const u8, hl_id: i32, hist: bool) -> i32 {
    unsafe {
        crate::message::reovim_msg_outtrans(
            str,
            hl_id,
            hist,
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
#[inline]
pub(crate) unsafe extern "C-unwind" fn redirecting() -> i32 {
    unsafe {
        crate::message::reovim_redirecting(
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
#[inline]
unsafe extern "C" fn mark_check(fm: *mut c_void, errormsg: *mut *const u8) -> bool {
    unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_m_check(fm.cast(), errormsg) }
}
pub(super) use crate::search::patterns::retired::entry_restore_last_search_pattern as restore_last_search_pattern;
pub(super) use crate::search::patterns::retired::entry_save_last_search_pattern as save_last_search_pattern;
#[inline]
pub(super) unsafe extern "C" fn tv_dict_add_str(
    d: *mut c_void,
    key: *const u8,
    key_len: usize,
    val: *const u8,
) -> i32 {
    unsafe { crate::value::typval_retired::entry_tv_dict_add_str(d.cast(), key, key_len, val) }
}
#[inline]
pub(super) unsafe extern "C" fn arena_mem_free(mem: *mut c_void) {
    unsafe { crate::foundations::memory_retired::arena_mem_free(mem.cast()) }
}
pub(super) use crate::event::proc::entry_proc_stop as proc_stop;
pub(super) use crate::profile_retired::func_line_end;
pub(super) use crate::profile_retired::func_line_start;
pub(super) use crate::value::expression::evaluator::userfunc::retired::entry_current_func_returned as current_func_returned;
pub(crate) use crate::value::expression::evaluator::userfunc::retired::entry_func_breakpoint as func_breakpoint;
pub(super) use crate::value::expression::evaluator::userfunc::retired::entry_func_dbg_tick as func_dbg_tick;
pub(super) use crate::value::expression::evaluator::userfunc::retired::entry_func_has_abort as func_has_abort;
pub(super) use crate::value::expression::evaluator::userfunc::retired::entry_func_has_ended as func_has_ended;
pub(crate) use crate::value::expression::evaluator::userfunc::retired::entry_func_level as func_level;
pub(crate) use crate::value::expression::evaluator::userfunc::retired::entry_func_name as func_name;
#[inline]
unsafe fn set_option_direct(opt_idx: i32, value: OptVal, opt_flags: i32, set_sid: i32) {
    unsafe {
        crate::options::option_retired::c_set_option_direct(
            opt_idx,
            core::mem::transmute(value),
            opt_flags,
            set_sid,
        )
    }
}
use crate::fileio::retired::c_shorten_fnames as shorten_fnames;
use crate::storage::memline::native::ml_recover;
pub(crate) use crate::value::typval_retired::entry_tv_get_string as tv_get_string;
#[inline]
unsafe fn iemsg(s: *const u8) {
    unsafe {
        crate::message::reovim_iemsg(
            s,
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
#[cfg(windows)]
use crate::os_win_console_retired::os_swap_to_hidden_console;

pub(super) use crate::command::ex_cmds_retired::retired_check_changed as check_changed;
pub(crate) use crate::command::ex_cmds_retired::retired_do_bang as do_bang;
pub(super) use crate::command::ex_cmds_retired::retired_do_ecmd as do_ecmd;
pub(super) use crate::command::ex_cmds_retired::retired_do_move as do_move;
pub(crate) use crate::command::ex_cmds_retired::retired_do_write as do_write;
pub(super) use crate::command::ex_cmds_retired::retired_ex_copy as ex_copy;
pub(super) use crate::command::ex_cmds_retired::retired_global_exe as global_exe;
pub(crate) use crate::command::ex_cmds_retired::retired_prepare_tagpreview as prepare_tagpreview;
pub(super) use crate::command::ex_cmds_retired::retired_print_line as print_line;
pub(super) use crate::command::ex_cmds_retired::retired_print_line_no_prefix as print_line_no_prefix;
pub(super) use crate::completion::ex_getln_retired::c_text_locked_msg as text_locked_msg;
pub(super) use crate::completion::ex_getln_retired::c_text_or_buf_locked as text_or_buf_locked;
pub(super) use crate::paths::file_search::do_autocmd_dirchanged;
pub(super) use crate::storage::buffer_retired::setaltfname;
pub(super) use crate::tag::retired::do_tag;
pub(super) use crate::value::window::retired::do_window;
pub(super) use crate::value::window::retired::win_close_othertab;

pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_op_do_join as do_join;

pub(crate) use crate::highlight_group::retired::do_highlight;
pub(crate) use crate::highlight_group::retired::load_colors;
pub(crate) use crate::storage::buffer_retired::do_bufdel;
pub(crate) use crate::storage::buffer_retired::maketitle;
pub(crate) use crate::value::window::retired::close_others;
pub(crate) use crate::value::window::retired::tabpage_move;
pub(crate) use crate::value::window::retired::trigger_tabclosedpre;
pub(crate) use crate::value::window::retired::win_enter;
pub(crate) use crate::value::window::retired::win_goto;
/// The one `getexline` identity. `do_cmdline` and friends compare line getters by
/// address (Neovim's `getline_equal(..., getexline)`), and normal mode passes
/// `c_getexline` itself, so this must be the same function, not a wrapper.
const getexline: Getter = unsafe {
    core::mem::transmute::<unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8, Getter>(
        crate::completion::ex_getln_retired::c_getexline,
    )
};
#[inline]
unsafe extern "C-unwind" fn win_split(size: i32, flags: i32) -> i32 {
    unsafe { crate::value::window::retired::win_split(size, flags) }
}
#[inline]
unsafe extern "C-unwind" fn msg_ext_set_kind(kind: *const u8) {
    unsafe {
        crate::message::reovim_msg_ext_set_kind(
            kind,
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
use crate::runtime::retired::c_getsourceline as getsourceline;
use crate::startup::main_retired::getout;
use crate::value::expression::evaluator::debugger::retired::entry_dbg_breakpoint as dbg_breakpoint;
#[inline]
pub(crate) unsafe extern "C-unwind" fn op_delete(oap: *mut Operator) -> i32 {
    unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_op_delete(oap.cast()) }
}
pub(crate) use crate::storage::undo::retired::entry_u_undo as u_undo;
use crate::storage::undo::retired::entry_u_write_undo as u_write_undo;
#[inline]
pub(crate) unsafe extern "C-unwind" fn goto_buffer(
    eap: *mut Exarg,
    start: i32,
    dir: i32,
    count: i32,
) {
    unsafe { crate::storage::buffer_retired::goto_buffer(eap.cast(), start, dir, count) }
}
pub(crate) use crate::autocmd::retired::do_doautocmd;
pub(crate) use crate::runtime::retired::c_source_runtime_vim_lua as source_runtime_vim_lua;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_screen_resize as screen_resize;
#[inline]
pub(super) unsafe extern "C-unwind" fn eval_to_string(
    arg: *mut u8,
    convert: bool,
    use_sandbox: bool,
) -> *mut u8 {
    unsafe {
        crate::value::expression::evaluator::retired::eval_to_string(
            arg.cast(),
            convert,
            use_sandbox,
        )
        .cast()
    }
}
#[inline]
pub(crate) unsafe extern "C-unwind" fn msg(s: *const u8, hl_id: i32) -> bool {
    unsafe {
        crate::message::reovim_msg(
            s,
            hl_id,
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
#[inline]
unsafe fn set_option_value_give_err(opt_idx: i32, value: OptVal, opt_flags: i32) {
    unsafe {
        crate::options::option_retired::c_set_option_value_give_err(
            opt_idx,
            core::mem::transmute(value),
            opt_flags,
        )
    }
}
#[inline]
pub(crate) unsafe extern "C-unwind" fn do_autocmd(eap: *mut Exarg, arg: *mut u8, forceit: i32) {
    unsafe { crate::autocmd::retired::do_autocmd(eap.cast(), arg, forceit) }
}
pub(super) use crate::autocmd::retired::do_augroup;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_dig_list as listdigraphs;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_dig_put as putdigraph;
#[inline]
#[allow(clippy::too_many_arguments)]
unsafe extern "C-unwind" fn find_pattern_in_path(
    ptr: *mut u8,
    dir: i32,
    len: usize,
    whole: bool,
    skip_comments: bool,
    type_: i32,
    count: i32,
    action: i32,
    start_lnum: i32,
    end_lnum: i32,
    forceit: bool,
    all: bool,
) {
    unsafe {
        crate::search::patterns::retired::entry_find_pattern_in_path(
            ptr,
            dir,
            len,
            whole,
            skip_comments,
            type_,
            count,
            action,
            start_lnum,
            end_lnum,
            forceit,
            all,
        )
    }
}
#[inline]
pub(super) unsafe extern "C-unwind" fn shada_write_file(file: *const u8, nomerge: bool) -> i32 {
    unsafe { crate::shada::retired::c_shada_write_file(file.cast(), nomerge) }
}
pub(super) use crate::storage::memline::native::ml_preserve;
pub(crate) use crate::storage::undo::retired::entry_u_redo as u_redo;
pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_make_popup as pum_make_popup;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_var_redir_start as var_redir_start;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_var_redir_stop as var_redir_stop;
pub(crate) use crate::value::window::frame::entry_win_float_remove as win_float_remove;
#[inline]
unsafe fn vim_dialog_yesno(type_: i32, title: *const u8, message: *const u8, dflt: i32) -> i32 {
    unsafe {
        crate::message::reovim_vim_dialog_yesno(
            type_,
            title.cast_mut(),
            message.cast_mut(),
            dflt,
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
pub(super) use crate::event::loop_state::entry_loop_poll_events as loop_poll_events;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_vpeekc as vpeekc;
#[inline]
#[allow(clippy::too_many_arguments)]
pub(super) unsafe extern "C-unwind" fn ExpandGeneric(
    pat: *const u8,
    xp: *mut c_void,
    regmatch: *mut c_void,
    matches: *mut *mut *mut u8,
    num_matches: *mut i32,
    func: Option<CompleteGetter>,
    escaped: bool,
) {
    unsafe {
        crate::completion::retired::ExpandGeneric(
            pat,
            xp,
            regmatch.cast(),
            matches,
            num_matches,
            core::mem::transmute(func),
            escaped,
        )
    }
}
#[inline]
unsafe fn emsg_multiline(s: *const u8, kind: *const u8, hl_id: i32, multiline: bool) -> bool {
    unsafe {
        crate::message::reovim_emsg_multiline(
            s,
            kind,
            hl_id,
            multiline,
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
use crate::value::expression::evaluator::retired::callback_call;
#[inline]
pub(crate) unsafe extern "C-unwind" fn normal_cmd(oap: *mut Operator, toplevel: bool) {
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_nm_normal_cmd(oap.cast(), toplevel) }
}
pub(super) use crate::event::channel::reovim_channel_close_native;
#[inline]
pub(crate) unsafe extern "C-unwind" fn do_ucmd(eap: *mut Exarg, preview: bool) -> i32 {
    unsafe { crate::completion::user_context::usercmd_retired::do_ucmd(eap.cast(), preview) }
}
#[inline]
unsafe extern "C-unwind" fn mark_get(
    win: *mut c_void,
    buf: *mut c_void,
    fmp: *mut c_void,
    flags: i32,
    name: i32,
) -> *mut c_void {
    unsafe {
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_get(win, buf, fmp.cast(), flags, name).cast()
    }
}
pub(super) use crate::search::patterns::retired::entry_do_search as do_search;
pub(super) use crate::search::patterns::retired::entry_searchit as searchit;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_st_may_trigger_modechanged as may_trigger_modechanged;
#[inline]
pub(super) unsafe extern "C-unwind" fn msg_scroll_flush() {
    unsafe {
        crate::message::reovim_msg_scroll_flush(
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
#[inline]
pub(super) unsafe extern "C-unwind" fn msg_clr_eos() {
    unsafe {
        crate::message::reovim_msg_clr_eos(
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}
pub(crate) use crate::event::server::entry_server_stop as server_stop;
pub(crate) use crate::ex_eval::retired::c_enter_cleanup as enter_cleanup;
pub(crate) use crate::ex_eval::retired::c_leave_cleanup as leave_cleanup;
#[inline]
pub(super) unsafe extern "C-unwind" fn server_start(endpoint: *const u8) -> i32 {
    unsafe { crate::event::server::entry_server_start(endpoint) }
}
#[inline]
#[allow(clippy::too_many_arguments)]
unsafe fn channel_job_start(
    argv: *mut *mut u8,
    exepath: *const u8,
    on_stdout: CallbackReader,
    on_stderr: CallbackReader,
    on_exit: Callback,
    pty: bool,
    rpc: bool,
    overlapped: bool,
    detach: bool,
    stdin_mode: i32,
    cwd: *const u8,
    pty_width: u16,
    pty_height: u16,
    env: *mut c_void,
    status_out: *mut i64,
) -> *mut c_void {
    unsafe {
        crate::event::channel::retired::channel_job_start(
            argv,
            exepath,
            core::mem::transmute(on_stdout),
            core::mem::transmute(on_stderr),
            core::mem::transmute(on_exit),
            pty,
            rpc,
            overlapped,
            detach,
            stdin_mode,
            cwd,
            pty_width,
            pty_height,
            env.cast(),
            status_out,
        )
    }
}
pub(super) use crate::event::proc::entry_proc_wait as proc_wait;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_c_restart as ui_call_restart;
#[inline]
pub(super) unsafe extern "C-unwind" fn dbg_check_breakpoint(eap: *mut Exarg) {
    unsafe {
        crate::value::expression::evaluator::debugger::retired::entry_dbg_check_breakpoint(
            eap.cast(),
        )
    }
}
pub(super) use crate::runtime::retired::c_do_finish as do_finish;
use crate::upcalls_l5_input::reovim_upcall_l5i_prompt_ask_yesno as ask_yesno;
#[inline]
pub(super) unsafe extern "C-unwind" fn do_return(
    eap: *mut Exarg,
    reanimate: bool,
    is_cmd: bool,
    rettv: *mut c_void,
) -> bool {
    unsafe {
        crate::value::expression::evaluator::userfunc::retired::entry_do_return(
            eap.cast(),
            reanimate,
            is_cmd,
            rettv,
        )
    }
}
#[inline]
unsafe extern "C-unwind" fn wait_return(redraw: i32) {
    unsafe {
        crate::message::reovim_wait_return(
            redraw,
            &raw const crate::decoration_provider::reovim_message_core_host,
        )
    }
}

// ---------------------------------------------------------------------------
// Static callbacks used by the 23 host tables
// ---------------------------------------------------------------------------

pub(crate) unsafe extern "C-unwind" fn reovim_ex_lookup_fatal() {
    unsafe {
        iemsg(reovim_text_gettext(s(
            c"E943: Command table needs to be updated, run 'make'",
        )));
        getout(1);
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_ex_range_error(kind: i32) -> *mut u8 {
    unsafe {
        match kind {
            0 => reovim_text_gettext(
                ((&raw const crate::startup::globals_retired::e_invrange).cast::<[u8; 0]>()).cast(),
            )
            .cast_mut(),
            1 => reovim_text_gettext(
                ((&raw const crate::startup::globals_retired::e_no_errors).cast::<[u8; 0]>())
                    .cast(),
            )
            .cast_mut(),
            2 => reovim_text_gettext(
                ((&raw const crate::startup::globals_retired::e_norange).cast::<[u8; 0]>()).cast(),
            )
            .cast_mut(),
            3 => reovim_text_gettext(
                ((&raw const crate::startup::globals_retired::e_zerocount).cast::<[u8; 0]>())
                    .cast(),
            )
            .cast_mut(),
            _ => {
                iemsg(reovim_text_gettext(s(
                    c"INTERNAL: Cannot use EX_DFLALL with ADDR_NONE, ADDR_UNSIGNED or ADDR_QUICKFIX",
                )));
                ptr::null_mut()
            }
        }
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_ex_setting_filetype(arg: *const u8) {
    unsafe {
        set_option_value_give_err(
            OPT_FILETYPE,
            OptVal {
                kind: OPT_VAL_STRING,
                data: borrowed(arg),
            },
            OPT_LOCAL,
        );
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_lifecycle_confirm_more(n: i32) -> i32 {
    unsafe {
        let mut text = [0u8; DIALOG_MSG_SIZE];
        let fmt = if n == 1 {
            s(c"%d more file to edit.  Quit anyway?")
        } else {
            s(c"%d more files to edit.  Quit anyway?")
        };
        crate::message::format_to_buf(
            text.as_mut_ptr(),
            DIALOG_MSG_SIZE,
            fmt,
            &[crate::message::FormatArg::Signed(i64::from(n))],
        );
        vim_dialog_yesno(VIM_QUESTION, ptr::null(), text.as_ptr(), 1)
    }
}

pub(super) unsafe extern "C" fn reovim_filename_oldfiles() -> *mut List {
    unsafe { get_vim_var_list(VV_OLDFILES) }
}

pub(super) unsafe extern "C" fn reovim_filename_stack(kind: i32) -> *mut u8 {
    unsafe { estack_sfile(kind) }
}

#[inline(always)]
unsafe fn sourcing_entry() -> *mut u8 {
    unsafe {
        let len = exestack.len as usize;
        exestack.data.cast::<u8>().add((len - 1) * 32)
    }
}

unsafe extern "C" fn reovim_filename_source_name() -> *const u8 {
    unsafe { *(sourcing_entry().add(8).cast::<*const u8>()) }
}

pub(super) unsafe extern "C" fn reovim_filename_source_line() -> i32 {
    unsafe { *(sourcing_entry().cast::<i32>()) }
}

pub(super) unsafe extern "C-unwind" fn reovim_filename_expand_one(
    arg: *mut u8,
    context: i32,
    flags: i32,
    mode: i32,
) -> *mut u8 {
    unsafe {
        let mut xp = [0u64; 49]; // sizeof(expand_T) == 392, align 8
        let p = xp.as_mut_ptr().cast::<c_void>();
        ExpandInit(p);
        *(xp.as_mut_ptr().cast::<u8>().add(8).cast::<i32>()) = context;
        ExpandOne(p, arg, ptr::null(), flags, mode)
    }
}

pub(super) unsafe extern "C" fn reovim_normal_command_stack_check(_expected: i32) {}

pub(super) unsafe extern "C-unwind" fn reovim_normal_command_multiline(
    text: *const u8,
    multiline: bool,
) {
    unsafe {
        emsg_multiline(text, s(c"emsg"), HLF_E, multiline);
    }
}

pub(super) unsafe extern "C" fn reovim_ui_command_console() {
    #[cfg(windows)]
    unsafe {
        os_swap_to_hidden_console();
    }
}

pub(super) unsafe extern "C" fn reovim_ui_command_log(channel: u64) {
    unsafe {
        crate::logging::log_fmt_raw(
            1, // INFO_LOG_LEVEL
            ptr::null(),
            s(c"reovim_ui_command_log"),
            -1,
            true,
            format_args!("detach current_ui={}", channel as i64),
        );
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_ui_command_lua(
    kind: i32,
    mods: *const u8,
    modslen: usize,
    arg: *const u8,
    err: *mut ApiError,
) {
    unsafe {
        if crate::runtime::steel_loader::is_steel_startup_mode() {
            let arg_str = if arg.is_null() {
                ""
            } else {
                let s = borrowed(arg);
                core::str::from_utf8(core::slice::from_raw_parts(s.data, s.size)).unwrap_or("")
            };
            if kind == 0 {
                let mods_str = if mods.is_null() || modslen == 0 {
                    ""
                } else {
                    core::str::from_utf8(core::slice::from_raw_parts(mods, modslen)).unwrap_or("")
                };
                crate::upcalls_l8_l9::run_checkhealth(mods_str, arg_str);
            } else {
                crate::upcalls_l8_l9::ex_lsp(arg_str);
            }
            return;
        }
        if kind == 0 {
            let mut items = [
                ApiObject {
                    kind: 4,
                    data: ApiData {
                        string: ApiString {
                            data: mods.cast_mut(),
                            size: modslen,
                        },
                    },
                },
                ApiObject {
                    kind: 4,
                    data: ApiData {
                        string: borrowed(arg),
                    },
                },
            ];
            let args = ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            };
            nlua_exec(
                borrowed(s(c"vim.health._check(...)")),
                ptr::null(),
                args,
                K_RET_NIL_BOOL,
                ptr::null_mut(),
                err,
            );
        } else {
            let mut items = [ApiObject {
                kind: 4,
                data: ApiData {
                    string: borrowed(arg),
                },
            }];
            let args = ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            };
            nlua_exec(
                borrowed(s(c"require'vim._core.ex_cmd'.ex_lsp(...)")),
                ptr::null(),
                args,
                K_RET_NIL_BOOL,
                ptr::null_mut(),
                err,
            );
        }
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_ui_command_error(kind: i32, message: *const u8) {
    unsafe {
        match kind {
            0 => {
                emsg(message);
            }
            1 => {
                emsg(
                    ((&raw const crate::startup::globals_retired::e_invchan).cast::<[u8; 0]>())
                        .cast(),
                );
            }
            2 => {
                emsg(reovim_text_gettext(s(
                    c"E5009: $VIMRUNTIME is empty or unset",
                )));
            }
            3 => {
                crate::message::semsg_fmt(
                    reovim_text_gettext(s(c"E5009: Invalid $VIMRUNTIME: %s")),
                    &[crate::message::FormatArg::Str(message)],
                );
            }
            4 => {
                emsg(reovim_text_gettext(s(c"E5009: Invalid 'runtimepath'")));
            }
            5 => {
                crate::message::semsg_multiline_bytes(
                    s(c"emsg"),
                    if message.is_null() {
                        b""
                    } else {
                        core::ffi::CStr::from_ptr(message.cast()).to_bytes()
                    },
                );
            }
            _ => {
                emsg_multiline(message, s(c"lua_error"), HLF_E, true);
            }
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_dispatch_eventignore(value: *const u8) {
    unsafe {
        set_option_direct(
            OPT_EVENTIGNORE,
            OptVal {
                kind: OPT_VAL_STRING,
                data: borrowed(value),
            },
            0,
            SID_NONE,
        );
    }
}

pub(crate) unsafe extern "C" fn reovim_dispatch_modifiable(buffer: *const c_void) -> bool {
    unsafe { *(buffer.cast::<u8>().add(10584)) != 0 }
}

pub(crate) unsafe extern "C" fn reovim_dispatch_locked_message() -> *const u8 {
    unsafe { reovim_text_gettext(get_text_locked_msg()) }
}

pub(super) unsafe extern "C" fn reovim_editing_changedtick(buf: *const c_void) -> i64 {
    unsafe { *(buf.cast::<u8>().add(224).cast::<i64>()) }
}

pub(super) unsafe extern "C" fn reovim_editing_cmdline_ui() -> bool {
    unsafe { ui_has(0) } // kUICmdline == 0
}

pub unsafe extern "C" fn reovim_editing_error_text(kind: i32) -> *const u8 {
    unsafe {
        match kind {
            0 => reovim_text_gettext(s(
                c"Entering Ex mode.  Type \"visual\" to go to Normal mode.",
            )),
            1 => reovim_text_gettext(
                ((&raw const crate::startup::globals_retired::e_empty_buffer).cast::<[u8; 0]>())
                    .cast(),
            ),
            2 => reovim_text_gettext(s(c"E501: At end-of-file")),
            _ => reovim_text_gettext(
                ((&raw const crate::startup::globals_retired::e_autocmd_close).cast::<[u8; 0]>())
                    .cast(),
            ),
        }
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_command_restart_session(
    args: ApiArray,
    err: *mut ApiError,
) {
    unsafe {
        nlua_exec(
            borrowed(s(c"require'vim._core.server'.ex_session_restart(...)")),
            ptr::null(),
            args,
            K_RET_NIL_BOOL,
            ptr::null_mut(),
            err,
        );
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_command_restart_canonical(
    err: *mut ApiError,
) -> ApiObject {
    unsafe {
        let empty = ApiArray {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        nlua_exec(
            borrowed(s(
                c"return require('vim._core.server').restart_canonical_addr",
            )),
            ptr::null(),
            empty,
            K_RET_OBJECT,
            ptr::null_mut(),
            err,
        )
    }
}

pub(super) unsafe extern "C" fn reovim_command_restart_executable() -> *const u8 {
    unsafe { get_vim_var_str(VV_PROGPATH) }
}

pub(super) unsafe extern "C" fn reovim_command_restart_argv() -> *const List {
    unsafe { get_vim_var_list(VV_ARGV) }
}

pub(super) unsafe extern "C" fn reovim_command_restart_environment() -> *mut c_void {
    unsafe { create_environment(ptr::null_mut(), false, false, false, ptr::null()) }
}

pub(super) unsafe extern "C-unwind" fn reovim_command_restart_job(
    argv: *mut *mut u8,
    path: *const u8,
    env: *mut c_void,
    forward: bool,
    status: *mut i64,
) -> *mut c_void {
    unsafe {
        let on_out = CallbackReader([0u8; 64]);
        let mut on_err = CallbackReader([0u8; 64]);
        on_err.0[50] = u8::from(forward); // offsetof(CallbackReader, fwd_err) == 50
        let on_exit = Callback {
            data: ptr::null_mut(),
            kind: 0,
        };
        channel_job_start(
            argv,
            path,
            on_out,
            on_err,
            on_exit,
            false,
            true,
            true,
            true,
            0, // kChannelStdinPipe
            ptr::null(),
            0,
            0,
            env,
            status,
        )
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_command_execution_ask() -> i32 {
    unsafe { ask_yesno(reovim_text_gettext(s(c"Backwards range given, OK to swap"))) }
}

pub(super) unsafe extern "C" fn reovim_commandline_source_name() -> *mut u8 {
    unsafe { *(sourcing_entry().add(8).cast::<*mut u8>()) }
}

pub(super) unsafe extern "C" fn reovim_commandline_source_line() -> *mut i32 {
    unsafe { sourcing_entry().cast::<i32>() }
}

pub(super) unsafe extern "C" fn reovim_commandline_has_ui() -> bool {
    unsafe { ui_has(0) } // kUICmdline == 0
}

pub(super) unsafe extern "C-unwind" fn reovim_commandline_debug(text: *const u8) {
    unsafe {
        do_debug(text.cast_mut());
    }
}

// ---------------------------------------------------------------------------
// Offset / ID / skip-flag tables for the 23 host structs
// ---------------------------------------------------------------------------

pub(super) static reovim_ex_argument_offsets: [usize; 13] =
    [0, 64, 68, 72, 96, 128, 132, 136, 140, 144, 148, 152, 40];
pub(super) static reovim_ex_argument_ids: [i32; 11] =
    [205, 382, 410, 415, 344, 197, 151, 135, 139, 138, 136];
pub(super) static reovim_ex_lookup_ids: [i32; 3] = [556, 548, 278];
pub(super) static reovim_ex_range_offsets: [usize; 11] =
    [120, 128, 16, 0, 8, 112, 136, 784, 776, 0, 8];
pub(super) static reovim_ex_range_ids: [i32; 5] = [527, 59, 243, 119, 122];
pub(super) static reovim_ex_operation_offsets: [usize; 8] =
    [136, 1008, 40, 7792, 7768, 7760, 0, 32];
pub(super) static reovim_ex_operation_ids: [i32; 18] = [
    546, 109, 553, 304, 549, 210, 272, 410, 134, 6, 5, 1, 2, 5, 4, 1, 2, 1,
];
pub(super) static reovim_ex_navigation_offsets: [usize; 7] = [996, 10417, 444, 420, 16, 48, 80];
pub(super) static reovim_ex_navigation_ids: [i32; 19] = [
    25, 42, 79, 311, 181, 459, 461, 458, 466, 460, 464, 465, 463, 454, 0, 2, -13821, 10, 462,
];
static reovim_ex_setting_files: SyncStrings<6> = SyncStrings([
    c"filetype.lua filetype.vim"
        .as_ptr()
        .cast::<u8>()
        .cast_mut(),
    c"ftplugin.vim".as_ptr().cast::<u8>().cast_mut(),
    c"indent.vim".as_ptr().cast::<u8>().cast_mut(),
    c"ftplugof.vim".as_ptr().cast::<u8>().cast_mut(),
    c"indoff.vim".as_ptr().cast::<u8>().cast_mut(),
    c"ftoff.vim".as_ptr().cast::<u8>().cast_mut(),
]);
static reovim_ex_setting_ids: [i32; 2] = [57, 35];
pub(super) static reovim_ex_display_offsets: [usize; 3] = [136, 148, 1108];
pub(super) static reovim_ex_display_ids: [i32; 6] = [432, 434, 50, 40, 20, 105];
static reovim_ex_feature_ids: [i32; 3] = [17, 166, 165];
pub(super) static reovim_ex_file_offsets: [usize; 6] = [40, 160, 176, 0, 168, 184];
pub(super) static reovim_ex_file_ids: [i32; 8] = [381, 375, 148, 23, 24, 133, 1, 10];
static reovim_directory_offsets: [usize; 4] = [800, 232, 792, 224];
static reovim_directory_ids: [i32; 5] = [448, 449, 225, 226, 0];
pub(super) static reovim_lifecycle_offsets: [usize; 8] = [776, 0, 784, 176, 8, 136, 144, 140];
pub(super) static reovim_lifecycle_ids: [i32; 7] = [128, 105, 91, 47, -14845, -15101, 128];
static reovim_filename_offsets: [usize; 11] =
    [0, 112, 16, 10808, 10816, 176, 10352, 10360, 80, 12, 0];
static reovim_filename_ids: [i32; 38] = [
    172, 239, 173, 240, 274, 248, 3, 3, 7, 2, -1, 5, 1, 2, 3, 510, 267, 511, 268, 8192, 8, 2048,
    554, 363, 0, 43, 184, 98, 548, 471, 16, 2065, 256, 2, 2, 99, 2, 1,
];
static reovim_normal_command_offsets: [usize; 8] = [12480, 1096, 40, 8, 4120, 700, 1256, 0];
static reovim_normal_command_ids: [i32; 23] = [
    101, 3, 128, 128, 254, 88, -1, 0, 10, 1, 2, 54, 2048, 4096, 140, 141, 1, 159, 143, 145, 146,
    147, 5,
];
static reovim_ui_command_offsets: [usize; 7] = [0, 24, 40, 10473, 10894, 8, 176];
static reovim_ui_command_ids: [i32; 3] = [4, 1, 23];
static reovim_dispatch_ids: [i32; 26] = [
    1, 2, 8, 4, 16, 318, 1281, 6, 8, 32768, 25, 42, 41, 65536, 488, 1048576, 344, 197, 524288,
    16777216, 75, 133, 154, CMD_SIZE, 64, 0,
];
static reovim_dispatch_offsets: [usize; 1] = [12480];
static reovim_parser_ids: [i32; 40] = [
    128, 64, 64, 16, 128, 512, 256, 4096, 1024, 4, 32, 2048, 16, 8192, 1, 2, 4, 8, 2, 8, 1,
    CMD_SIZE, 1, 548, 360, 256, 2, 32, 8, 1, 0, 2147483647, 1024, 32, 12, 1, 0, -1, 1, 6,
];
static reovim_editing_offsets: [usize; 10] = [8, 10417, 136, 40, 160, 10616, 788, 768, 1096, 1136];
static reovim_editing_ids: [i32; 34] = [
    3, 532, 1, 4, 16, 79, 128, 1, 1, 40, 1, 508, 509, 291, 462, 456, 517, 1, 1, 8, 420, 519, 442,
    148, 24, 23, 4, 16, 32, 256, 457, 403, 116, 2,
];
pub(super) static reovim_command_restart_offsets: [usize; 2] = [0, 32];
pub(super) static reovim_command_restart_ids: [i32; 7] = [4, 1, 6, 5, 2, 128, 105];
pub(super) static reovim_command_execution_ids: [i32; 16] = [
    1, 344, 197, 75, 133, 154, 548, 522, 503, 360, 551, 553, 471, 170, 504, 29,
];

const fn build_skip_flags() -> [u8; CMD_SIZE as usize] {
    let mut flags = [0u8; CMD_SIZE as usize];
    #[cfg(feature = "steel")]
    {
        flags[557] = 1; // :steel can consume a here-document in a skipped branch.
    }
    let indices: [usize; 78] = [
        3, 26, 31, 38, 53, 54, 97, 99, 115, 126, 127, 131, 132, 135, 136, 138, 139, 140, 141, 143,
        145, 146, 147, 149, 151, 157, 159, 167, 168, 176, 181, 183, 187, 188, 189, 198, 199, 206,
        207, 208, 209, 230, 231, 255, 256, 264, 278, 288, 298, 302, 323, 334, 346, 349, 351, 353,
        355, 371, 374, 378, 382, 407, 410, 415, 444, 453, 468, 473, 484, 488, 498, 499, 506, 507,
        525, 527, 550, 555,
    ];
    let mut i = 0;
    while i < indices.len() {
        flags[indices[i]] = 1;
        i += 1;
    }
    flags
}
static reovim_parser_skip_flags: [u8; CMD_SIZE as usize] = build_skip_flags();

pub(super) use crate::command::ex_cmds_retired::retired_ex_substitute as ex_substitute;
pub(crate) use crate::command::ex_cmds_retired::retired_ex_substitute_preview as ex_substitute_preview;

use crate::upcalls_l5_input::{
    reovim_upcall_l5i_map_ex_abbreviate as ex_abbreviate,
    reovim_upcall_l5i_map_ex_abclear as ex_abclear, reovim_upcall_l5i_map_ex_map as ex_map,
    reovim_upcall_l5i_map_ex_mapclear as ex_mapclear, reovim_upcall_l5i_map_ex_unmap as ex_unmap,
};

pub(super) static reovim_ex_lookup_functions: SyncPtrs<7> = SyncPtrs([
    ex_map as *const c_void,
    ex_unmap as *const c_void,
    ex_mapclear as *const c_void,
    ex_abbreviate as *const c_void,
    ex_abclear as *const c_void,
    ex_ni as *const c_void,
    ex_script_ni as *const c_void,
]);

static reovim_filename_getters: SyncCompleteGetters<4> = SyncCompleteGetters([
    Some(get_fileformat_name),
    Some(get_encoding_name),
    Some(get_bad_name),
    Some(get_argopt_name),
]);

// ---------------------------------------------------------------------------
// Sync impls & the 23 exported `reovim_*_host` tables
// ---------------------------------------------------------------------------

unsafe impl Sync for SettingHost {}

pub static reovim_ex_argument_host: ArgumentHost = ArgumentHost(0);

#[unsafe(no_mangle)]
pub static reovim_ex_lookup_host: LookupHost = LookupHost(0);

pub static reovim_ex_range_host: RangeHost = RangeHost(0);

pub(crate) mod line_native {
    use super::*;
    pub(crate) fn array() -> *const ArrayHost {
        &raw const reovim_array_host
    }
    pub(crate) fn allocation() -> *const AllocationHost {
        &raw const reovim_allocation_host
    }
    pub(crate) fn command() -> *const BoundaryHost {
        &raw const reovim_command_boundary_host
    }
    pub(crate) fn stack() -> *mut GArray {
        &raw mut exestack
    }
    pub(crate) const STACK_ENTRY_SIZE: usize = 32;
    pub(crate) const STACK_LINE_OFFSET: usize = 0;
    pub(crate) fn key_typed() -> *mut bool {
        (&raw mut crate::startup::globals_retired::KeyTyped).cast::<bool>()
    }
    pub(crate) fn loop_getter() -> *const c_void {
        get_loop_line as *const c_void
    }
}

pub static reovim_ex_operation_host: OperationHost = OperationHost(0);

#[unsafe(no_mangle)]
pub static reovim_ex_navigation_host: NavigationHost = NavigationHost(0);

/// Former `SettingHost` callback and scalar fields, called or read directly at their use sites.
pub(crate) mod setting_native {
    use super::*;
    /// Former `SettingHost.did_filetype_offset`.
    pub(crate) const DID_FILETYPE_OFFSET: usize = 7742;
    /// Former `SettingHost.runtime_flags` (`DIP_ALL`).
    pub(crate) const RUNTIME_FLAGS: i32 = 1;
    /// Former `SettingHost.evaluate`.
    pub(crate) unsafe fn evaluate(arg: *mut u8, convert: bool, use_sandbox: bool) -> *mut u8 {
        unsafe { eval_to_string(arg, convert, use_sandbox) }
    }
    /// Former `SettingHost.kind`.
    pub(crate) unsafe fn kind(kind: *const u8) {
        unsafe {
            let f: unsafe extern "C" fn(*const u8) =
                core::mem::transmute(msg_ext_set_kind as *const ());
            f(kind)
        }
    }
}

pub static reovim_ex_setting_host: SettingHost = SettingHost(0);

impl SettingHost {
    #[inline(always)]
    pub(crate) fn range(&self) -> *const RangeHost {
        &raw const reovim_ex_range_host
    }
    #[inline(always)]
    pub(crate) fn options(&self) -> *const crate::options::OptionHost {
        (&raw const reovim_option_host).cast::<crate::options::OptionHost>()
    }
    #[inline(always)]
    pub(crate) fn detect(&self) -> *mut i32 {
        &raw mut filetype_detect
    }
    #[inline(always)]
    pub(crate) fn plugin(&self) -> *mut i32 {
        &raw mut filetype_plugin
    }
    #[inline(always)]
    pub(crate) fn indent(&self) -> *mut i32 {
        &raw mut filetype_indent
    }
    #[inline(always)]
    pub(crate) fn files(&self) -> *const *mut u8 {
        reovim_ex_setting_files.0.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn errors_off(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::emsg_off).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn no_search(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::no_hlsearch).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn search_highlight(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_hls).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        reovim_ex_setting_ids.as_ptr()
    }
}

#[unsafe(no_mangle)]
pub static reovim_ex_display_host: DisplayHost = DisplayHost(0);

pub(crate) mod feature_native {
    use super::*;
    pub(crate) fn settings() -> *const SettingHost {
        &raw const reovim_ex_setting_host
    }
    pub(crate) fn navigation() -> *const NavigationHost {
        &raw const reovim_ex_navigation_host
    }
    pub(crate) fn ids() -> *const i32 {
        reovim_ex_feature_ids.as_ptr()
    }
    pub(crate) fn secure() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::secure).cast::<i32>()
    }
    pub(crate) fn split_tab() -> *const i32 {
        ((&raw const crate::startup::globals_retired::cmdmod).cast::<NativeModifiers>())
            .cast::<u8>()
            .wrapping_add(8)
            .cast()
    }
    pub(crate) fn postponed() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::postponed_split).cast::<i32>()
    }
    pub(crate) fn postponed_flags() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::postponed_split_flags).cast::<i32>()
    }
    pub(crate) fn postponed_tab() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::postponed_split_tab).cast::<i32>()
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn find(
        ptr: *mut u8,
        dir: i32,
        len: usize,
        whole: bool,
        skip_comments: bool,
        type_: i32,
        count: i32,
        action: i32,
        start_lnum: i32,
        end_lnum: i32,
        forceit: bool,
        all: bool,
    ) {
        unsafe {
            super::find_pattern_in_path(
                ptr,
                dir,
                len,
                whole,
                skip_comments,
                type_,
                count,
                action,
                start_lnum,
                end_lnum,
                forceit,
                all,
            )
        }
    }
}

pub static reovim_ex_file_host: FileHost = FileHost(0);

#[unsafe(no_mangle)]
pub static reovim_ex_service_host: ServiceHost = ServiceHost(0);

pub(crate) mod directory_native {
    use super::*;
    #[allow(dead_code)]
    pub(crate) unsafe fn dirname(buf: *mut u8, len: usize) -> i32 {
        unsafe { super::os_dirname(buf, len) }
    }
    pub(crate) fn range() -> *const RangeHost {
        &raw const reovim_ex_range_host
    }
    pub(crate) fn offsets() -> *const usize {
        reovim_directory_offsets.as_ptr()
    }
    pub(crate) fn ids() -> *const i32 {
        reovim_directory_ids.as_ptr()
    }
    pub(crate) fn name() -> *mut u8 {
        (&raw mut crate::startup::globals_retired::NameBuff).cast::<u8>()
    }
    pub(crate) const CAPACITY: usize = MAXPATHL;
    pub(crate) fn previous() -> *mut *mut u8 {
        &raw mut prev_dir
    }
    pub(crate) fn global() -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::globaldir).cast::<*mut u8>()
    }
    pub(crate) fn reason() -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::last_chdir_reason).cast::<*mut u8>()
    }
    pub(crate) fn home() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_cdh).cast::<i32>()
    }
    pub(crate) fn verbose() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_verbose).cast::<i64>()
    }
    pub(crate) fn key_typed() -> *const bool {
        (&raw const crate::startup::globals_retired::KeyTyped).cast::<bool>()
    }
    pub(crate) fn cpoptions() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>()
    }
    pub(crate) const NO_SYMLINKS: u8 = 126; // CPO_NOSYMLINKS
    pub(crate) unsafe fn chdir(dir: *mut u8) -> i32 {
        unsafe {
            let f: unsafe extern "C" fn(*mut u8) -> i32 =
                core::mem::transmute(vim_chdir as *const ());
            f(dir)
        }
    }
    pub(crate) unsafe fn shorten(force: i32) {
        unsafe {
            let f: unsafe extern "C-unwind" fn(i32) =
                core::mem::transmute(shorten_fnames as *const ());
            f(force)
        }
    }
}

pub static reovim_quit_host: LifecycleHost = LifecycleHost(0);

/// Former `FilenameHost` fields, read directly from the Native globals and callbacks they named.
pub mod filename_native {
    use super::*;
    use crate::value::Callback as ValueCallback;
    pub(crate) fn range() -> *const RangeHost {
        &raw const reovim_ex_range_host
    }
    pub(crate) fn values() -> *const ValueHost {
        &raw const reovim_value_host
    }
    pub(crate) fn offsets() -> *const usize {
        reovim_filename_offsets.as_ptr()
    }
    pub(crate) fn ids() -> *const i32 {
        reovim_filename_ids.as_ptr()
    }
    pub(crate) fn dollar_command() -> *mut u8 {
        (&raw mut super::dollar_command).cast()
    }
    pub(crate) fn io() -> *mut u8 {
        (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>()
    }
    pub(crate) const IO_SIZE: usize = IOSIZE;
    pub(crate) fn name() -> *mut u8 {
        (&raw mut crate::startup::globals_retired::NameBuff).cast::<u8>()
    }
    pub(crate) const PATH_SIZE: usize = MAXPATHL;
    #[cfg(windows)]
    pub(crate) fn escape_chars() -> *const *mut u8 {
        &raw const reovim_filename_nobslash
    }
    #[cfg(not(windows))]
    pub(crate) fn escape_chars() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::escape_chars).cast::<*mut u8>()
    }
    pub(crate) fn cpoptions() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>()
    }
    pub(crate) fn wildcard_ignore_case() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_wic).cast::<i32>()
    }
    pub(crate) fn grep_program() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_gp).cast::<*mut u8>()
    }
    pub(crate) fn make_program() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_mp).cast::<*mut u8>()
    }
    pub(crate) fn context() -> *mut ScriptContext {
        (&raw mut crate::startup::globals_retired::current_sctx).cast::<ScriptContext>()
    }
    pub(crate) fn textlock() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::textlock).cast::<i32>()
    }
    pub(crate) fn find_option() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_ffu).cast::<*mut u8>()
    }
    pub(crate) fn find_callback() -> *mut ValueCallback {
        (&raw mut ffu_cb).cast()
    }
    pub(crate) fn autocmd_name() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::autocmd_fname).cast::<*mut u8>()
    }
    pub(crate) fn autocmd_full() -> *mut bool {
        (&raw mut crate::startup::globals_retired::autocmd_fname_full).cast::<bool>()
    }
    pub(crate) fn autocmd_buffer() -> *const i32 {
        (&raw const crate::startup::globals_retired::autocmd_bufnr).cast::<i32>()
    }
    pub(crate) fn autocmd_match() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::autocmd_match).cast::<*mut u8>()
    }
    pub(crate) fn complete_getters() -> *const Option<CompleteGetter> {
        reovim_filename_getters.0.as_ptr()
    }
    pub(crate) unsafe fn grep_internal(cmdidx: i32) -> i32 {
        unsafe {
            let f: unsafe extern "C" fn(i32) -> i32 =
                core::mem::transmute(super::grep_internal as *const ());
            f(cmdidx)
        }
    }
    pub unsafe fn error(text: *const u8) -> bool {
        unsafe {
            let f: unsafe extern "C-unwind" fn(*const u8) -> bool =
                core::mem::transmute(emsg as *const ());
            f(text)
        }
    }
    pub(crate) unsafe fn cursor_filename(options: i32, count: i32, lnum: *mut i32) -> *mut u8 {
        unsafe {
            let f: unsafe extern "C" fn(i32, i32, *mut i32) -> *mut u8 =
                core::mem::transmute(file_name_at_cursor as *const ());
            f(options, count, lnum)
        }
    }
    pub(crate) unsafe fn sourcing_name() -> *const u8 {
        unsafe { reovim_filename_source_name() }
    }
    pub(crate) unsafe fn modify(
        src: *mut u8,
        tilde: bool,
        used: *mut usize,
        result: *mut *mut u8,
        owned: *mut *mut u8,
        length: *mut usize,
    ) -> i32 {
        unsafe {
            let f: unsafe extern "C" fn(
                *mut u8,
                bool,
                *mut usize,
                *mut *mut u8,
                *mut *mut u8,
                *mut usize,
            ) -> i32 = core::mem::transmute(modify_fname as *const ());
            f(src, tilde, used, result, owned, length)
        }
    }
    pub(crate) unsafe fn callback_call(
        callback: *mut ValueCallback,
        argc: i32,
        argv: *mut Value,
        result: *mut Value,
    ) -> bool {
        unsafe {
            let f: unsafe extern "C-unwind" fn(
                *mut ValueCallback,
                i32,
                *mut Value,
                *mut Value,
            ) -> bool = core::mem::transmute(super::callback_call as *const ());
            f(callback, argc, argv, result)
        }
    }
    pub(crate) unsafe fn set_callback(option: *mut u8, callback: *mut ValueCallback) -> i32 {
        unsafe {
            let f: unsafe extern "C" fn(*mut u8, *mut ValueCallback) -> i32 =
                core::mem::transmute(option_set_callback_func as *const ());
            f(option, callback)
        }
    }
    pub(crate) unsafe fn free_callback(callback: *mut ValueCallback) {
        unsafe {
            let f: unsafe extern "C" fn(*mut ValueCallback) =
                core::mem::transmute(callback_free as *const ());
            f(callback)
        }
    }
    pub(crate) unsafe fn reference(
        callback: *mut ValueCallback,
        copy: i32,
        ht_stack: *mut c_void,
        list_stack: *mut c_void,
    ) -> bool {
        unsafe {
            let f: unsafe extern "C" fn(*mut ValueCallback, i32, *mut c_void, *mut c_void) -> bool =
                core::mem::transmute(set_ref_in_callback as *const ());
            f(callback, copy, ht_stack, list_stack)
        }
    }
}

/// Former `NormalCommandHost` fields, read directly from the Native globals they named.
pub mod normal_native {
    use super::*;
    #[inline]
    pub(crate) fn range() -> *const RangeHost {
        &raw const reovim_ex_range_host
    }
    #[inline]
    pub(crate) fn operations() -> *const OperationHost {
        &raw const reovim_ex_operation_host
    }
    #[inline]
    pub fn lifecycle() -> *const LifecycleHost {
        &raw const reovim_quit_host
    }
    #[inline]
    pub(crate) fn exceptions() -> *const ExceptionLifecycle {
        &raw const reovim_ex_lifecycle_host
    }
    #[inline]
    pub(crate) fn services() -> *const ServiceHost {
        &raw const reovim_ex_service_host
    }
    #[inline]
    pub(crate) fn offsets() -> *const usize {
        reovim_normal_command_offsets.as_ptr()
    }
    #[inline]
    pub(crate) fn ids() -> *const i32 {
        reovim_normal_command_ids.as_ptr()
    }
    #[inline]
    pub(crate) fn scroll() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_scroll).cast::<i32>()
    }
    #[inline]
    pub(crate) fn restart() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>()
    }
    #[inline]
    pub(crate) fn did_out() -> *mut bool {
        (&raw mut crate::startup::globals_retired::msg_didout).cast::<bool>()
    }
    #[inline]
    pub(crate) fn state() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::State).cast::<i32>()
    }
    #[inline]
    pub(crate) fn finish() -> *mut bool {
        (&raw mut crate::startup::globals_retired::finish_op).cast::<bool>()
    }
    #[inline]
    pub(crate) fn count() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::opcount).cast::<i32>()
    }
    #[inline]
    pub(crate) fn register() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::reg_executing).cast::<i32>()
    }
    #[inline]
    pub(crate) fn pending_register() -> *mut bool {
        (&raw mut crate::startup::globals_retired::pending_end_reg_executing).cast::<bool>()
    }
    #[inline]
    pub fn force_restart() -> *mut bool {
        (&raw mut crate::startup::globals_retired::force_restart_edit).cast::<bool>()
    }
    #[inline]
    pub(crate) fn type_buffer() -> *const crate::value::abi_types::TypeBuffer {
        ((&raw const crate::startup::globals_retired::typebuf).cast::<u8>()).cast()
    }
    #[inline]
    pub(crate) fn from_register() -> *mut bool {
        (&raw mut crate::startup::globals_retired::exec_from_reg).cast::<bool>()
    }
    #[inline]
    pub(crate) fn normal_busy() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::ex_normal_busy).cast::<i32>()
    }
    #[inline]
    pub(crate) fn maximum_depth() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_mmd).cast::<i64>()
    }
    #[inline]
    pub(crate) fn postponed_flags() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::postponed_split_flags).cast::<i32>()
    }
    #[inline]
    pub(crate) fn postponed_tab() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::postponed_split_tab).cast::<i32>()
    }
    #[inline]
    pub(crate) fn modifier_split() -> *const i32 {
        ((&raw const crate::startup::globals_retired::cmdmod).cast::<NativeModifiers>())
            .cast::<u8>()
            .wrapping_add(4)
            .cast()
    }
    #[inline]
    pub(crate) fn modifier_tab() -> *const i32 {
        ((&raw const crate::startup::globals_retired::cmdmod).cast::<NativeModifiers>())
            .cast::<u8>()
            .wrapping_add(8)
            .cast()
    }
    #[inline]
    pub(crate) fn synced() -> *mut bool {
        (&raw mut crate::startup::globals_retired::did_syncbind).cast::<bool>()
    }
    #[inline]
    pub(crate) fn check_stack() -> *mut bool {
        (&raw mut crate::startup::globals_retired::check_cstack).cast::<bool>()
    }
    #[inline]
    pub(crate) fn profiling() -> *const i32 {
        (&raw const crate::startup::globals_retired::do_profiling).cast::<i32>()
    }
    #[inline]
    pub(crate) unsafe fn save_typeahead(saved: *mut crate::value::abi_types::SavedTypeahead) {
        unsafe { super::save_typeahead(saved.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn restore_typeahead(saved: *mut crate::value::abi_types::SavedTypeahead) {
        unsafe { super::restore_typeahead(saved.cast()) }
    }
    #[inline]
    pub(crate) fn ex_getter() -> Option<Getter> {
        Some(getexline)
    }
    #[inline]
    pub(crate) fn function_getter() -> *const c_void {
        // The getter user functions run with: a different function with the same body only
        // compares equal when the linker folds the two.
        crate::value::expression::evaluator::userfunc::retired::reovim_userfunc_get_func_line_unwind
            as *const c_void
    }
    #[inline]
    pub(crate) fn source_getter() -> *const c_void {
        getsourceline as *const c_void
    }
}

pub(crate) mod ui_native {
    use super::*;
    pub(crate) fn range() -> *const RangeHost {
        &raw const reovim_ex_range_host
    }
    pub(crate) fn offsets() -> *const usize {
        reovim_ui_command_offsets.as_ptr()
    }
    pub(crate) fn ids() -> *const i32 {
        reovim_ui_command_ids.as_ptr()
    }
    pub(crate) fn current_ui() -> *const u64 {
        (&raw const crate::startup::globals_retired::current_ui).cast::<u64>()
    }
    pub(crate) fn exiting() -> *mut bool {
        (&raw mut crate::startup::globals_retired::exiting).cast::<bool>()
    }
    pub(crate) fn modifiers() -> *mut c_void {
        ((&raw mut crate::startup::globals_retired::cmdmod).cast::<NativeModifiers>()).cast()
    }
    pub(crate) fn modifier_tab() -> *const i32 {
        ((&raw const crate::startup::globals_retired::cmdmod).cast::<NativeModifiers>())
            .cast::<u8>()
            .wrapping_add(8)
            .cast()
    }
    pub(crate) fn modifier_split() -> *const i32 {
        ((&raw const crate::startup::globals_retired::cmdmod).cast::<NativeModifiers>())
            .cast::<u8>()
            .wrapping_add(4)
            .cast()
    }
    pub(crate) fn runtimepath() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_rtp).cast::<*mut u8>()
    }
    pub(crate) fn last_tab() -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::lastused_tabpage).cast::<*mut c_void>()
    }
    pub(crate) fn interrupted() -> *const bool {
        (&raw const crate::startup::globals_retired::got_int).cast::<bool>()
    }
    pub(crate) fn scroll() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_scroll).cast::<i32>()
    }
    pub(crate) fn message_col() -> *const i32 {
        (&raw const crate::startup::globals_retired::msg_col).cast::<i32>()
    }
    pub(crate) unsafe fn detach(channel: u64, force: bool, error: *mut ApiError) {
        unsafe {
            let f: unsafe extern "C" fn(u64, bool, *mut ApiError) =
                core::mem::transmute(reovim_api_direct_nvim__chan_set_detach as *const ());
            f(channel, force, error)
        }
    }
    pub(crate) unsafe fn kind(kind: *const u8) {
        unsafe {
            let f: unsafe extern "C" fn(*const u8) =
                core::mem::transmute(msg_ext_set_kind as *const ());
            f(kind)
        }
    }
    pub(crate) unsafe fn home_replace(
        buffer: *const c_void,
        source: *const u8,
        destination: *mut u8,
        size: usize,
        one: bool,
    ) -> usize {
        unsafe {
            let f: unsafe extern "C" fn(*const c_void, *const u8, *mut u8, usize, bool) -> usize =
                core::mem::transmute(super::home_replace as *const ());
            f(buffer, source, destination, size, one)
        }
    }
}

/// Former `DispatchHost` fields, read directly from the Native globals they named.
pub mod dispatch_native {
    use super::*;
    #[inline]
    pub fn range() -> *const RangeHost {
        &raw const reovim_ex_range_host
    }
    #[inline]
    pub(crate) fn operations() -> *const OperationHost {
        &raw const reovim_ex_operation_host
    }
    #[inline]
    pub(crate) fn services() -> *const ServiceHost {
        &raw const reovim_ex_service_host
    }
    #[inline]
    pub(crate) fn modifiers() -> *mut NativeModifiers {
        (&raw mut crate::startup::globals_retired::cmdmod).cast::<NativeModifiers>()
    }
    #[inline]
    pub(crate) fn id(i: usize) -> i32 {
        reovim_dispatch_ids[i]
    }
    #[inline]
    pub(crate) fn offset(i: usize) -> usize {
        reovim_dispatch_offsets[i]
    }
    #[inline]
    pub(crate) fn sandbox() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::sandbox).cast::<i32>()
    }
    #[inline]
    pub(crate) fn verbose() -> *mut i64 {
        (&raw mut crate::startup::globals_retired::p_verbose).cast::<i64>()
    }
    #[inline]
    pub(crate) fn silent() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_silent).cast::<i32>()
    }
    #[inline]
    pub(crate) fn scroll() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_scroll).cast::<i32>()
    }
    #[inline]
    pub(crate) fn error_silent() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::emsg_silent).cast::<i32>()
    }
    #[inline]
    pub(crate) fn errors() -> *const i32 {
        (&raw const crate::startup::globals_retired::did_emsg).cast::<i32>()
    }
    #[inline]
    pub(crate) fn message_col() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_col).cast::<i32>()
    }
    #[inline]
    pub(crate) fn eventignore() -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_ei).cast::<*mut u8>()
    }
    #[inline]
    pub(crate) fn exmode() -> *const bool {
        (&raw const crate::startup::globals_retired::exmode_active).cast::<bool>()
    }
    #[inline]
    pub(crate) fn exmode_plus() -> *mut u8 {
        (&raw mut super::exmode_plus).cast()
    }
    #[inline]
    pub(crate) fn command_window() -> *const i32 {
        (&raw const crate::startup::globals_retired::cmdwin_type).cast::<i32>()
    }
    #[inline]
    pub(crate) fn global_busy() -> *const i32 {
        (&raw const crate::startup::globals_retired::global_busy).cast::<i32>()
    }
    #[inline]
    pub(crate) unsafe fn text_locked() -> bool {
        unsafe { super::text_locked() }
    }
    #[inline]
    pub(crate) unsafe fn buffer_locked() -> bool {
        unsafe { curbuf_locked() }
    }
    #[inline]
    pub(crate) unsafe fn preview_buffer() -> i32 {
        unsafe { cmdpreview_get_bufnr() }
    }
}

pub(crate) mod parser_native {
    use super::*;
    pub(crate) fn id(i: usize) -> i32 {
        reovim_parser_ids[i]
    }
    pub(crate) fn skip_flag(i: usize) -> u8 {
        reovim_parser_skip_flags[i]
    }
    pub(crate) const SKIP_COUNT: usize = CMD_SIZE as usize;
    pub(crate) fn pressed_return() -> *mut bool {
        &raw mut ex_pressedreturn
    }
    pub(crate) fn message_skip() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::emsg_skip).cast::<i32>()
    }
    pub(crate) fn ex_getter() -> *const c_void {
        getexline as *const c_void
    }
    pub(crate) unsafe fn mark_check(fm: *mut c_void, errormsg: *mut *const u8) -> bool {
        unsafe { super::mark_check(fm, errormsg) }
    }
    pub(crate) const MARK_LINE_OFFSET: usize = 0;
    pub(crate) unsafe fn check_cursor(wp: *mut c_void) {
        unsafe { super::check_cursor(wp) }
    }
    pub(crate) unsafe fn mark_get(
        win: *mut c_void,
        buf: *mut c_void,
        fmp: *mut c_void,
        flags: i32,
        name: i32,
    ) -> *mut c_void {
        unsafe { super::mark_get(win, buf, fmp, flags, name) }
    }
    pub(crate) const MARK_NUMBER_OFFSET: usize = 12;
    pub(crate) const BUFFER_HANDLE_OFFSET: usize = 0;
    pub(crate) unsafe fn skip_regexp(startp: *mut u8, delim: i32, magic: i32) -> *mut u8 {
        unsafe { super::skip_regexp(startp, delim, magic) }
    }
    pub(crate) fn search_length() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::searchcmdlen).cast::<i32>()
    }
    pub(crate) unsafe fn message(s: *const u8, hl_id: i32) -> bool {
        unsafe { msg(s, hl_id) }
    }
}

pub(crate) mod editing_native {
    use super::*;
    #[inline]
    pub(crate) fn display() -> *const DisplayHost {
        &raw const reovim_ex_display_host
    }
    #[inline]
    pub(crate) fn offset(index: usize) -> usize {
        reovim_editing_offsets[index]
    }
    #[inline]
    pub(crate) fn id(index: usize) -> i32 {
        reovim_editing_ids[index]
    }
    #[inline]
    pub(crate) fn exmode() -> *mut bool {
        (&raw mut crate::startup::globals_retired::exmode_active).cast::<bool>()
    }
    #[inline]
    pub(crate) fn pressed_return() -> *mut bool {
        &raw mut ex_pressedreturn
    }
    #[inline]
    pub(crate) fn no_reprint() -> *mut bool {
        (&raw mut crate::startup::globals_retired::ex_no_reprint).cast::<bool>()
    }
    #[inline]
    pub(crate) fn message_row() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_row).cast::<i32>()
    }
    #[inline]
    pub(crate) fn command_row() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::cmdline_row).cast::<i32>()
    }
    #[inline]
    pub(crate) fn lines_left() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::lines_left).cast::<i32>()
    }
    #[inline]
    pub(crate) fn ex_getter() -> Option<Getter> {
        Some(getexline)
    }
    #[inline]
    pub(crate) fn global_busy() -> *const i32 {
        (&raw const crate::startup::globals_retired::global_busy).cast::<i32>()
    }
    #[inline]
    pub(crate) fn pending_exmode() -> *mut bool {
        (&raw mut crate::startup::globals_retired::pending_exmode_active).cast::<bool>()
    }
    #[inline]
    pub(crate) fn readonly() -> *mut bool {
        (&raw mut crate::startup::globals_retired::readonlymode).cast::<bool>()
    }
    pub(crate) unsafe fn can_set_buffer(forceit: i32) -> bool {
        unsafe {
            let f: unsafe extern "C-unwind" fn(i32) -> bool =
                core::mem::transmute(check_can_set_curbuf_forceit as *const ());
            f(forceit)
        }
    }
    pub(crate) unsafe fn leave_cmdline() {
        unsafe {
            let f: unsafe extern "C-unwind" fn() =
                core::mem::transmute(ui_ext_cmdline_block_leave as *const ());
            f()
        }
    }
    pub(crate) unsafe fn split(size: i32, flags: i32) -> i32 {
        unsafe { win_split(size, flags) }
    }
}

/// Former `CommandlineHost` fields, read directly from Native globals/callbacks.
pub(crate) mod commandline_native {
    use super::*;
    #[inline]
    pub(crate) fn cleanup() -> *const CleanupHost {
        &raw const reovim_ex_cleanup_host
    }
    #[inline]
    pub(crate) fn source_getter() -> *const c_void {
        getsourceline as *const c_void
    }
    #[inline]
    pub(crate) fn loop_getter() -> Option<Getter> {
        Some(get_loop_line)
    }
    #[inline]
    pub(crate) fn recursive() -> *mut i32 {
        &raw mut reovim_commandline_recursive
    }
    #[inline]
    pub(crate) fn interrupted() -> *mut bool {
        (&raw mut crate::startup::globals_retired::got_int).cast::<bool>()
    }
    #[inline]
    pub(crate) fn did_endif() -> *mut bool {
        (&raw mut crate::startup::globals_retired::did_endif).cast::<bool>()
    }
    #[inline]
    pub(crate) fn redraw_disabled() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::RedrawingDisabled).cast::<i32>()
    }
    #[inline]
    pub(crate) fn no_wait() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::no_wait_return).cast::<i32>()
    }
    #[inline]
    pub(crate) fn need_wait() -> *mut bool {
        (&raw mut crate::startup::globals_retired::need_wait_return).cast::<bool>()
    }
    #[inline]
    pub(crate) fn did_any() -> *mut bool {
        (&raw mut crate::startup::globals_retired::msg_didany).cast::<bool>()
    }
    #[inline]
    pub(crate) fn debug_tick() -> *const i32 {
        (&raw const crate::startup::globals_retired::debug_tick).cast::<i32>()
    }
    #[inline]
    pub(crate) fn debug_level() -> *const i32 {
        (&raw const crate::startup::globals_retired::debug_break_level).cast::<i32>()
    }
    #[inline]
    pub(crate) fn repeat() -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::repeat_cmdline).cast::<*mut u8>()
    }
    #[inline]
    pub(crate) fn last() -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::last_cmdline).cast::<*mut u8>()
    }
    #[inline]
    pub(crate) fn new_last() -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::new_last_cmdline).cast::<*mut u8>()
    }
    #[inline]
    pub(crate) unsafe fn find_breakpoint(file: bool, name: *const u8, line: i32) -> i32 {
        unsafe {
            let f: unsafe extern "C" fn(bool, *const u8, i32) -> i32 =
                core::mem::transmute(dbg_find_breakpoint as *const ());
            f(file, name, line)
        }
    }
    #[inline]
    pub(crate) unsafe fn breakpoint(name: *const u8, line: i32) {
        unsafe {
            let f: unsafe extern "C" fn(*const u8, i32) =
                core::mem::transmute(dbg_breakpoint as *const ());
            f(name, line)
        }
    }
    #[inline]
    pub(crate) unsafe fn wait_return(redraw: i32) {
        unsafe { super::wait_return(redraw) }
    }
}

// ---------------------------------------------------------------------------
// Rust `reovim_*` implementation targets
// ---------------------------------------------------------------------------

use crate::command::arguments::reovim_cmd_check_nextcmd;
use crate::command::arguments::reovim_cmd_checkforcmd;
use crate::command::arguments::reovim_cmd_find_nextcmd;
use crate::command::arguments::reovim_cmd_get_argopt_name;
use crate::command::arguments::reovim_cmd_get_bad_name;
use crate::command::arguments::reovim_cmd_getargcmd;
use crate::command::arguments::reovim_cmd_has_expr_args;
use crate::command::arguments::reovim_cmd_skip_arg;
use crate::command::commandline::reovim_do_cmdline;
use crate::command::directories::reovim_cmd_change_directory;
use crate::command::directories::reovim_cmd_free_directories;
use crate::command::dispatch::reovim_apply_cmdmod;
use crate::command::dispatch::reovim_execute_cmd;
use crate::command::dispatch::reovim_undo_cmdmod;
use crate::command::display::reovim_not_exiting;
use crate::command::display::reovim_update_topline_cursor;
use crate::command::editing::reovim_do_exedit;
use crate::command::editing::reovim_do_exmode;
use crate::command::editing::reovim_ex_window_close;
use crate::command::filename::reovim_cmdline_variable;
use crate::command::filename::reovim_eval_filename;
use crate::command::filename::reovim_expand_argopt;
use crate::command::filename::reovim_expand_filename;
use crate::command::filename::reovim_expand_findfunc;
use crate::command::filename::reovim_expand_sfile;
use crate::command::filename::reovim_free_findfunc;
use crate::command::filename::reovim_ref_findfunc;
use crate::command::filename::reovim_replace_makeprg;
use crate::command::filename::reovim_separate_nextcmd;
use crate::command::filename::reovim_set_findfunc;
use crate::command::files::reovim_get_pressedreturn;
use crate::command::files::reovim_set_pressedreturn;
use crate::command::lifecycle::reovim_cmd_before_quit;
use crate::command::lifecycle::reovim_cmd_before_quit_all;
use crate::command::lifecycle::reovim_cmd_expression_locked;
use crate::command::lifecycle::reovim_cmd_sleep;
use crate::command::lines::reovim_cmd_loop_line;
use crate::command::lookup::reovim_cmd_get_argt;
use crate::command::lookup::reovim_cmd_get_cmdidx;
use crate::command::lookup::reovim_cmd_get_name;
use crate::command::lookup::reovim_cmd_is_loclist;
use crate::command::lookup::reovim_cmd_is_map;
use crate::command::lookup::reovim_cmd_is_ni;
use crate::command::navigation::reovim_ex_close_other_tab;
use crate::command::navigation::reovim_ex_close_tab;
use crate::command::navigation::reovim_ex_new_tab;
use crate::command::normal::reovim_ex_syncbind;
use crate::command::normal::reovim_execute_normal;
use crate::command::normal::reovim_execute_normal_command;
use crate::command::normal::reovim_handle_did_throw;
use crate::command::operations::reovim_ex_submagic_preview;
use crate::command::parser::reovim_get_address;
use crate::command::parser::reovim_parse_address;
use crate::command::parser::reovim_parse_modifiers;
use crate::command::redirection::reovim_cmd_mkdir;
use crate::command::redirection::reovim_cmd_open_output;
use crate::command::reovim_ex_range;
use crate::command::services::reovim_do_cmdline_cmd;
use crate::command::services::reovim_ex_errmsg;
use crate::command::settings::reovim_filetype_maybe_enable;
use crate::command::settings::reovim_filetype_plugin_enable;
use crate::command::settings::reovim_set_no_hlsearch;
use crate::command::ui::reovim_ex_tabs;
use crate::ex_eval::reovim_modifier_len;

use crate::command::arguments::{reovim_cmd_get_bad_opt, reovim_cmd_getargopt};
use crate::command::lines::{reovim_cmd_getline_cookie, reovim_cmd_getline_equal};
use crate::command::lookup::{
    reovim_cmd_exists, reovim_cmd_find_ex_command, reovim_cmd_fullcommand,
};
use crate::command::normal::{reovim_restore_current_state, reovim_save_current_state};
use crate::command::parser::{reovim_parse_cmdline, reovim_verify_command};
use crate::command::ranges::{
    reovim_cmd_all_range, reovim_cmd_default_range, reovim_cmd_invalid_range,
    reovim_cmd_set_address, reovim_cmd_set_count,
};
use crate::command::redirection::reovim_cmd_dialog_message;
use crate::completion::retired::ExpandOne as dn_ExpandOne;
use crate::completion::user::reovim_ends_excmd;
use crate::event::multiqueue::entry_multiqueue_process_events as dn_multiqueue_process_events;
use crate::event::rpc_channel::retired::rpc_send_call as dn_rpc_send_call;
use crate::fold::retired::entry_foldCreate as dn_foldCreate;
pub(super) use crate::fold::retired::entry_foldManualAllowed as foldManualAllowed;
use crate::fold::retired::entry_opFoldRange as dn_opFoldRange;
use crate::options::option_retired::c_get_option_sctx as dn_get_option_sctx;
use crate::options::retired::REOVIM_OPTION_HOST as reovim_option_host;
use crate::paths::file_search::find_file_in_path as dn_find_file_in_path;
pub(super) use crate::paths::retired::entry_path_fnamecmp as path_fnamecmp;
pub(super) use crate::paths::retired::entry_path_has_wildcard as path_has_wildcard;
pub(super) use crate::paths::retired::entry_path_try_shorten_fname as path_try_shorten_fname;
pub(super) use crate::paths::retired::entry_pathcmp as pathcmp;
use crate::regex::entry_vim_regcomp as dn_vim_regcomp;
pub(super) use crate::storage::change::retired::deleted_lines_mark;
use crate::storage::undo::retired::entry_u_clearline as dn_u_clearline;
use crate::storage::undo::retired::entry_u_compute_hash as dn_u_compute_hash;
use crate::storage::undo::retired::entry_u_read_undo as dn_u_read_undo;
pub(super) use crate::storage::undo::retired::entry_u_save as u_save;
pub(super) use crate::storage::undo::retired::entry_u_savedel as u_savedel;
use crate::storage::undo::retired::entry_u_undo_and_forget as dn_u_undo_and_forget;
use crate::storage::undo::retired::entry_undo_time as dn_undo_time;
use crate::upcalls::ex_lua as dn_ex_lua;
use crate::upcalls::nlua_exec as dn_nlua_exec;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_moved as dn_check_cursor_moved;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_cursor_correct as dn_cursor_correct;
pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_cursor_valid as cursor_valid;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_m_win_fill as plines_m_win_fill;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_scrolldown as scrolldown;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_scrollup as scrollup;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_update_curswant as dn_update_curswant;
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_checkpcmark as dn_checkpcmark;
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_get_visual as dn_mark_get_visual;
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_move_to as dn_mark_move_to;
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_setmark as dn_setmark;
use crate::upcalls_l5_edit::reovim_upcall_l5e_op_shift as dn_op_shift;
use crate::upcalls_l5_input::reovim_upcall_l5i_nm_do_check_scrollbind as dn_do_check_scrollbind;
use crate::upcalls_l5_input::reovim_upcall_l5i_nm_end_visual_mode as dn_end_visual_mode;
use crate::upcalls_l5_input::reovim_upcall_l5i_nm_find_ident_under_cursor as dn_find_ident_under_cursor;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_nm_get_vtopline as get_vtopline;
use crate::upcalls_l5_input::reovim_upcall_l5i_nm_normal_enter as dn_normal_enter;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_reg_valid_yank as valid_yank_reg;
use crate::upcalls_l5_input::{
    reovim_upcall_l5i_reg_do_execreg as dn_do_execreg, reovim_upcall_l5i_reg_do_put as dn_do_put,
    reovim_upcall_l5i_reg_op_yank as dn_op_yank,
    reovim_upcall_l5i_reg_set_expr_line as dn_set_expr_line,
    reovim_upcall_l5i_reg_write_contents as dn_write_reg_contents,
};
use crate::upcalls_l6_grid::reovim_upcall_l6g_stl_draw_tabline as dn_draw_tabline;
use crate::value::expression::evaluator::debugger::retired::entry_dbg_find_breakpoint as dbg_find_breakpoint;
use crate::value::expression::evaluator::debugger::retired::entry_do_debug as dn_do_debug;
pub(super) use crate::value::expression::evaluator::retired::get_copyID;
use crate::value::expression::evaluator::retired::skip_expr as dn_skip_expr;
use crate::value::expression::text::retired::entry_backslash_halve as dn_backslash_halve;
use crate::value::mbyte::retired::utf8len_tab;
use crate::value::window::retired::win_new_tabpage as dn_win_new_tabpage;
// passb-adapter:checkpcmark
#[inline]
pub(super) unsafe fn checkpcmark() {
    unsafe { dn_checkpcmark() }
}

// passb-adapter:mark_get_visual
#[inline]
pub(super) unsafe fn mark_get_visual(buf: *mut c_void, name: i32) -> *mut c_void {
    unsafe { dn_mark_get_visual(buf as _, name as _) as _ }
}

// passb-adapter:setmark
#[inline]
pub(super) unsafe fn setmark(c: i32) -> i32 {
    unsafe { dn_setmark(c as _) as _ }
}

// passb-adapter:multiqueue_process_events
#[inline]
pub(super) unsafe fn multiqueue_process_events(q: *mut c_void) {
    unsafe { dn_multiqueue_process_events(q as _) }
}

// passb-adapter:mark_move_to
#[inline]
pub(super) unsafe fn mark_move_to(fm: *mut c_void, flags: i32) -> i32 {
    unsafe { dn_mark_move_to(fm as _, flags as _) as _ }
}
// passb-adapter:end_visual_mode
#[inline]
pub unsafe fn end_visual_mode() {
    unsafe { dn_end_visual_mode() }
}

// passb-adapter:u_clearline
#[inline]
pub(super) unsafe fn u_clearline(buf: *mut c_void) {
    unsafe { dn_u_clearline(buf as _) }
}

// passb-adapter:u_compute_hash
#[inline]
pub(super) unsafe fn u_compute_hash(buf: *mut c_void, hash: *mut u8) {
    unsafe { dn_u_compute_hash(buf as _, hash as _) }
}

// passb-adapter:update_curswant
#[inline]
pub(super) unsafe fn update_curswant() {
    unsafe { dn_update_curswant() }
}

// passb-adapter:find_ident_under_cursor
#[inline]
pub(super) unsafe fn find_ident_under_cursor(
    text: *mut *mut u8,
    find_type: i32,
    col: *mut i32,
) -> usize {
    unsafe { dn_find_ident_under_cursor(text as _, find_type as _, col as _) as _ }
}

// passb-adapter:backslash_halve
#[inline]
pub(super) unsafe fn backslash_halve(p: *mut u8) {
    unsafe { dn_backslash_halve(p as _) }
}

// passb-adapter:check_cursor_moved
#[inline]
pub(super) unsafe fn check_cursor_moved(wp: *mut c_void) {
    unsafe { dn_check_cursor_moved(wp as _) }
}

// passb-adapter:cursor_correct
#[inline]
pub(super) unsafe fn cursor_correct(wp: *mut c_void) {
    unsafe { dn_cursor_correct(wp as _) }
}

// passb-adapter:set_expr_line
#[inline]
pub(super) unsafe fn set_expr_line(new_line: *mut u8) {
    unsafe { dn_set_expr_line(new_line as _) }
}

// passb-adapter:op_yank
#[inline]
pub(super) unsafe fn op_yank(oap: *mut Operator, message: bool) -> bool {
    unsafe { dn_op_yank(oap as _, message as _) as _ }
}

// passb-adapter:do_put
#[inline]
pub(super) unsafe fn do_put(regname: i32, reg: *mut c_void, dir: i32, count: i32, flags: i32) {
    unsafe { dn_do_put(regname as _, reg as _, dir as _, count as _, flags as _) }
}

// passb-adapter:u_undo_and_forget
#[inline]
pub(super) unsafe fn u_undo_and_forget(count: i32, clear: bool) -> bool {
    unsafe { dn_u_undo_and_forget(count as _, clear as _) as _ }
}

// passb-adapter:undo_time
#[inline]
pub(super) unsafe fn undo_time(step: i32, sec: bool, file: bool, absolute: bool) {
    unsafe { dn_undo_time(step as _, sec as _, file as _, absolute as _) }
}

// passb-adapter:u_read_undo
#[inline]
pub(super) unsafe fn u_read_undo(name: *mut u8, hash: *const u8, orig_name: *const u8) {
    unsafe { dn_u_read_undo(name as _, hash as _, orig_name as _) }
}

// passb-adapter:draw_tabline
#[inline]
pub(super) unsafe fn draw_tabline() {
    unsafe { dn_draw_tabline() }
}

// passb-adapter:foldCreate
#[inline]
pub(super) unsafe fn foldCreate(wp: *mut c_void, start: Position, end: Position) {
    unsafe { dn_foldCreate(wp as _, start as _, end as _) }
}

// passb-adapter:opFoldRange
#[inline]
pub(super) unsafe fn opFoldRange(
    first: Position,
    last: Position,
    opening: i32,
    recurse: i32,
    had_visual: bool,
) {
    unsafe {
        dn_opFoldRange(
            first as _,
            last as _,
            opening as _,
            recurse as _,
            had_visual as _,
        )
    }
}

// passb-adapter:write_reg_contents
#[inline]
pub(super) unsafe fn write_reg_contents(
    name: i32,
    str: *const u8,
    maxlen: isize,
    must_append: i32,
) {
    unsafe { dn_write_reg_contents(name as _, str as _, maxlen as _, must_append as _) }
}

// passb-adapter:skip_expr
#[inline]
pub(super) unsafe fn skip_expr(arg: *mut *mut u8, evalcookie: *mut c_void) -> i32 {
    unsafe { dn_skip_expr(arg as _, evalcookie as _) as _ }
}

// passb-adapter:do_execreg
#[inline]
pub(super) unsafe fn do_execreg(regname: i32, colon: i32, addcr: i32, silent: i32) -> i32 {
    unsafe { dn_do_execreg(regname as _, colon as _, addcr as _, silent as _) as _ }
}

// passb-adapter:normal_enter
#[inline]
pub(super) unsafe fn normal_enter(cmdwin: bool, noexmode: bool) {
    unsafe { dn_normal_enter(cmdwin as _, noexmode as _) }
}

// passb-adapter:do_check_scrollbind
#[inline]
pub(super) unsafe fn do_check_scrollbind(check: bool) {
    unsafe { dn_do_check_scrollbind(check as _) }
}

// passb-adapter:do_debug
#[inline]
unsafe fn do_debug(cmd: *mut u8) {
    unsafe { dn_do_debug(cmd as _) }
}
// passb-adapter:get_option_sctx
#[inline]
pub(super) unsafe fn get_option_sctx(opt_idx: i32) -> *mut ScriptContext {
    unsafe { dn_get_option_sctx(opt_idx as _) as _ }
}

// passb-adapter:op_shift
#[inline]
pub(super) unsafe fn op_shift(oap: *mut Operator, curs_top: bool, amount: i32) {
    unsafe { dn_op_shift(oap as _, curs_top as _, amount as _) }
}

// passb-adapter:ExpandOne
#[inline]
unsafe fn ExpandOne(
    xp: *mut c_void,
    str: *mut u8,
    orig: *const u8,
    options: i32,
    mode: i32,
) -> *mut u8 {
    unsafe { dn_ExpandOne(xp as _, str as _, orig as _, options as _, mode as _) as _ }
}

// passb-adapter:vim_regcomp
#[inline]
pub(super) unsafe fn vim_regcomp(expr_arg: *mut u8, re_flags: i32) -> *mut Prog {
    unsafe { dn_vim_regcomp(expr_arg as _, re_flags as _) as _ }
}

// passb-adapter:find_file_in_path
#[inline]
pub(super) unsafe fn find_file_in_path(
    ptr: *mut u8,
    len: usize,
    options: i32,
    first: i32,
    rel_fname: *mut u8,
    ff_ctx: *mut *mut u8,
    search_ctx: *mut *mut u8,
) -> *mut u8 {
    unsafe {
        dn_find_file_in_path(
            ptr as _,
            len as _,
            options as _,
            first as _,
            rel_fname as _,
            ff_ctx as _,
            search_ctx as _,
        ) as _
    }
}

// passb-adapter:win_new_tabpage
#[inline]
pub(super) unsafe fn win_new_tabpage(
    after: i32,
    filename: *mut u8,
    tab_local: bool,
    new_tp: *mut *mut c_void,
) -> *mut c_void {
    unsafe { dn_win_new_tabpage(after as _, filename as _, tab_local as _, new_tp as _) as _ }
}

// passb-adapter:rpc_send_call
#[inline]
pub(super) unsafe fn rpc_send_call(
    chan_id: u64,
    method_name: *const u8,
    args: ApiArray,
    mem: *mut *mut c_void,
    err: *mut ApiError,
) -> ApiObject {
    unsafe {
        dn_rpc_send_call(
            chan_id as _,
            method_name as _,
            args as _,
            mem as _,
            err as _,
        ) as _
    }
}

// passb-adapter:nlua_exec
#[inline]
unsafe fn nlua_exec(
    code: ApiString,
    name: *const u8,
    args: ApiArray,
    mode: i32,
    arena: *mut c_void,
    err: *mut ApiError,
) -> ApiObject {
    unsafe {
        dn_nlua_exec(
            code as _, name as _, args as _, mode as _, arena as _, err as _,
        ) as _
    }
}

// passb-adapter:ex_lua
#[inline]
pub(super) unsafe fn ex_lua(eap: *mut Exarg) {
    unsafe { dn_ex_lua(eap as _) }
}
pub(super) use crate::options::option_retired::c_get_findfunc as get_findfunc;
pub(super) use crate::options::option_retired::c_get_scrolloff_value as get_scrolloff_value;

// ---------------------------------------------------------------------------
// Exported C entry points (79 global functions + static-referenced helpers)
// ---------------------------------------------------------------------------

unsafe extern "C-unwind" fn get_loop_line(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    unsafe { reovim_cmd_loop_line(c, cookie, indent, do_concat) }
}
unsafe extern "C" fn get_bad_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_cmd_get_bad_name(xp, idx) }
}
unsafe extern "C" fn get_argopt_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_cmd_get_argopt_name(xp, idx) }
}

pub unsafe extern "C-unwind" fn ex_submagic_preview(eap: *mut Exarg, ns: i32, bufnr: i32) -> i32 {
    unsafe { reovim_ex_submagic_preview(eap, ns, bufnr, &raw const reovim_ex_operation_host) }
}

pub unsafe extern "C-unwind" fn do_exmode() {
    unsafe { reovim_do_exmode() }
}
pub unsafe extern "C-unwind" fn do_cmdline_cmd(cmd: *const u8) -> i32 {
    unsafe { reovim_do_cmdline_cmd(cmd, &raw const reovim_ex_service_host) }
}
pub unsafe extern "C-unwind" fn do_cmdline(
    cmdline: *mut u8,
    fgetline: Option<Getter>,
    cookie: *mut c_void,
    flags: i32,
) -> i32 {
    unsafe { reovim_do_cmdline(cmdline, fgetline, cookie, flags) }
}
pub unsafe extern "C-unwind" fn handle_did_throw() {
    unsafe { reovim_handle_did_throw() }
}
pub unsafe extern "C-unwind" fn getline_equal(
    fgetline: Option<Getter>,
    cookie: *mut c_void,
    func: Option<Getter>,
) -> bool {
    unsafe {
        reovim_cmd_getline_equal(
            core::mem::transmute::<Option<Getter>, *const c_void>(fgetline),
            cookie,
            core::mem::transmute::<Option<Getter>, *const c_void>(func),
        )
    }
}
pub unsafe extern "C-unwind" fn getline_cookie(
    fgetline: Option<Getter>,
    cookie: *mut c_void,
) -> *mut c_void {
    unsafe {
        reovim_cmd_getline_cookie(
            core::mem::transmute::<Option<Getter>, *const c_void>(fgetline),
            cookie,
        )
    }
}
pub unsafe extern "C-unwind" fn set_cmd_addr_type(eap: *mut Exarg, p: *mut u8) {
    unsafe { reovim_cmd_set_address(eap, p, &raw const reovim_ex_range_host) }
}
pub unsafe extern "C-unwind" fn get_cmd_default_range(eap: *mut Exarg) -> i32 {
    unsafe { reovim_cmd_default_range(eap, &raw const reovim_ex_range_host) }
}
pub unsafe extern "C-unwind" fn set_cmd_dflall_range(eap: *mut Exarg) {
    unsafe { reovim_cmd_all_range(eap, &raw const reovim_ex_range_host) }
}
pub unsafe extern "C-unwind" fn set_cmd_count(eap: *mut Exarg, count: i32, validate: bool) {
    unsafe { reovim_cmd_set_count(eap, count, validate, &raw const reovim_ex_range_host) }
}
pub unsafe extern "C-unwind" fn is_cmd_ni(cmdidx: i32) -> bool {
    unsafe { reovim_cmd_is_ni(cmdidx, &raw const reovim_ex_lookup_host) }
}
pub unsafe extern "C-unwind" fn cmd_has_expr_args(cmdidx: i32) -> bool {
    unsafe { reovim_cmd_has_expr_args(cmdidx, &raw const reovim_ex_argument_host) }
}
pub unsafe extern "C-unwind" fn parse_cmdline(
    cmdline: *mut *mut u8,
    eap: *mut Exarg,
    cmdinfo: *mut c_void,
    errormsg: *mut *const u8,
) -> bool {
    unsafe { reovim_parse_cmdline(cmdline, eap, cmdinfo.cast(), errormsg) }
}
pub unsafe extern "C-unwind" fn execute_cmd(
    eap: *mut Exarg,
    cmdinfo: *mut c_void,
    preview: bool,
) -> i32 {
    unsafe { reovim_execute_cmd(eap, cmdinfo, preview) }
}
pub unsafe extern "C-unwind" fn ex_errmsg(msg: *const u8, arg: *const u8) -> *mut u8 {
    unsafe { reovim_ex_errmsg(msg, arg, &raw const reovim_ex_service_host) }
}
pub unsafe extern "C-unwind" fn parse_command_modifiers(
    eap: *mut Exarg,
    errormsg: *mut *const u8,
    cmod: *mut NativeModifiers,
    skip_only: bool,
) -> i32 {
    unsafe { reovim_parse_modifiers(eap, errormsg, cmod, skip_only) }
}
pub unsafe extern "C-unwind" fn apply_cmdmod(cmod: *mut NativeModifiers) {
    unsafe { reovim_apply_cmdmod(cmod) }
}
pub unsafe extern "C-unwind" fn undo_cmdmod(cmod: *mut NativeModifiers) {
    unsafe { reovim_undo_cmdmod(cmod) }
}
pub unsafe extern "C-unwind" fn parse_cmd_address(
    eap: *mut Exarg,
    errormsg: *mut *const u8,
    silent: bool,
) -> i32 {
    unsafe { reovim_parse_address(eap, errormsg, silent) }
}
pub unsafe extern "C-unwind" fn checkforcmd(pp: *mut *mut u8, cmd: *const u8, len: i32) -> bool {
    unsafe { reovim_cmd_checkforcmd(pp, cmd, len) }
}
pub unsafe extern "C-unwind" fn find_ex_command(eap: *mut Exarg, full: *mut i32) -> *mut u8 {
    unsafe { reovim_cmd_find_ex_command(eap.cast(), full, &raw const reovim_ex_lookup_host) }
}
pub unsafe extern "C-unwind" fn modifier_len(cmd: *const u8) -> i32 {
    unsafe { reovim_modifier_len(cmd) }
}
pub unsafe extern "C-unwind" fn cmd_exists(name: *const u8) -> i32 {
    unsafe {
        let mut ea = ExargBuf([0; 24]);
        reovim_cmd_exists(name, (&raw mut ea).cast(), &raw const reovim_ex_lookup_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn f_fullcommand(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: EvalFuncData,
) {
    unsafe {
        let mut ea = ExargBuf([0; 24]);
        reovim_cmd_fullcommand(
            argvars,
            rettv,
            (&raw mut ea).cast(),
            &raw const reovim_ex_lookup_host,
        );
    }
}
pub unsafe extern "C-unwind" fn excmd_get_cmdidx(cmd: *const u8, len: usize) -> i32 {
    unsafe { reovim_cmd_get_cmdidx(cmd, len, &raw const reovim_ex_lookup_host) }
}
pub unsafe extern "C-unwind" fn excmd_get_argt(idx: i32) -> u32 {
    unsafe { reovim_cmd_get_argt(idx, &raw const reovim_ex_lookup_host) }
}
pub unsafe extern "C-unwind" fn skip_range(cmd: *const u8, ctx: *mut i32) -> *mut u8 {
    unsafe { reovim_ex_range(cmd, ctx, EXPAND_NOTHING) }
}
pub unsafe extern "C-unwind" fn get_address(
    eap: *mut Exarg,
    ptr: *mut *mut u8,
    addr_type: i32,
    skip: bool,
    silent: bool,
    to_other_file: i32,
    address_count: i32,
    errormsg: *mut *const u8,
) -> i32 {
    unsafe {
        reovim_get_address(
            eap,
            ptr,
            addr_type,
            skip,
            silent,
            to_other_file,
            address_count,
            errormsg,
        )
    }
}
pub unsafe extern "C-unwind" fn invalid_range(eap: *mut Exarg) -> *mut u8 {
    unsafe { reovim_cmd_invalid_range(eap, &raw const reovim_ex_range_host) }
}
pub unsafe extern "C-unwind" fn replace_makeprg(
    eap: *mut Exarg,
    arg: *mut u8,
    cmdlinep: *mut *mut u8,
) -> *mut u8 {
    unsafe { reovim_replace_makeprg(eap, arg, cmdlinep) }
}
pub unsafe extern "C-unwind" fn expand_filename(
    eap: *mut Exarg,
    cmdlinep: *mut *mut u8,
    errormsgp: *mut *const u8,
) -> i32 {
    unsafe { reovim_expand_filename(eap, cmdlinep, errormsgp) }
}
pub unsafe extern "C-unwind" fn separate_nextcmd(eap: *mut Exarg) {
    unsafe { reovim_separate_nextcmd(eap) }
}
pub unsafe extern "C-unwind" fn getargcmd(argp: *mut *mut u8) -> *mut u8 {
    unsafe { reovim_cmd_getargcmd(argp, &raw const reovim_ex_argument_host) }
}
pub unsafe extern "C-unwind" fn skip_cmd_arg(p: *mut u8, rembs: bool) -> *mut u8 {
    unsafe { reovim_cmd_skip_arg(p, rembs, &raw const reovim_ex_argument_host) }
}
pub unsafe extern "C-unwind" fn get_bad_opt(p: *const u8, eap: *mut Exarg) -> i32 {
    unsafe { reovim_cmd_get_bad_opt(p, eap.cast(), &raw const reovim_ex_argument_host) }
}
pub unsafe extern "C-unwind" fn getargopt(eap: *mut Exarg) -> i32 {
    unsafe { reovim_cmd_getargopt(eap.cast(), &raw const reovim_ex_argument_host) }
}
pub unsafe extern "C-unwind" fn expand_argopt(
    pat: *mut u8,
    xp: *mut c_void,
    rmp: *mut c_void,
    matches: *mut *mut *mut u8,
    num_matches: *mut i32,
) -> i32 {
    unsafe { reovim_expand_argopt(pat, xp, rmp, matches, num_matches) }
}
pub unsafe extern "C-unwind" fn ends_excmd(c: i32) -> i32 {
    reovim_ends_excmd(c)
}
pub unsafe extern "C-unwind" fn find_nextcmd(p: *const u8) -> *mut u8 {
    unsafe { reovim_cmd_find_nextcmd(p) }
}
pub unsafe extern "C-unwind" fn check_nextcmd(p: *mut u8) -> *mut u8 {
    unsafe { reovim_cmd_check_nextcmd(p) }
}
pub unsafe extern "C-unwind" fn get_command_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_cmd_get_name(xp, idx, &raw const reovim_ex_lookup_host) }
}
pub unsafe extern "C-unwind" fn not_exiting(save_exiting: bool) {
    unsafe { reovim_not_exiting(save_exiting, &raw const reovim_ex_display_host) }
}
pub unsafe extern "C-unwind" fn before_quit_autocmds(
    wp: *mut c_void,
    quit_all: bool,
    forceit: bool,
) -> bool {
    unsafe { reovim_cmd_before_quit(wp, quit_all, forceit, &raw const reovim_quit_host) }
}
pub unsafe extern "C-unwind" fn before_quit_all(eap: *mut Exarg) -> i32 {
    unsafe { reovim_cmd_before_quit_all(eap, &raw const reovim_quit_host) }
}
pub unsafe extern "C-unwind" fn ex_win_close(forceit: i32, win: *mut c_void, tp: *mut c_void) {
    unsafe { reovim_ex_window_close(forceit, win, tp) }
}
pub unsafe extern "C-unwind" fn tabpage_close(forceit: i32) {
    unsafe { reovim_ex_close_tab(forceit, &raw const reovim_ex_navigation_host) }
}
pub unsafe extern "C-unwind" fn tabpage_close_other(tp: *mut c_void, forceit: i32) {
    unsafe { reovim_ex_close_other_tab(tp, forceit, &raw const reovim_ex_navigation_host) }
}
pub unsafe extern "C-unwind" fn expand_findfunc(
    pat: *mut u8,
    files: *mut *mut *mut u8,
    num_matches: *mut i32,
) -> i32 {
    unsafe { reovim_expand_findfunc(pat, files, num_matches) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn did_set_findfunc(args: *mut c_void) -> *const u8 {
    unsafe { reovim_set_findfunc(args) }
}
pub unsafe extern "C-unwind" fn free_findfunc_option() {
    unsafe { reovim_free_findfunc() }
}
pub unsafe extern "C-unwind" fn set_ref_in_findfunc(copy_id: i32) -> bool {
    unsafe { reovim_ref_findfunc(copy_id) }
}
pub unsafe extern "C-unwind" fn tabpage_new() {
    unsafe { reovim_ex_new_tab(&raw const reovim_ex_navigation_host) }
}
pub unsafe extern "C-unwind" fn do_exedit(eap: *mut Exarg, old_curwin: *mut c_void) {
    unsafe { reovim_do_exedit(eap, old_curwin) }
}
pub unsafe extern "C-unwind" fn free_cd_dir() {
    unsafe { reovim_cmd_free_directories() }
}
pub unsafe extern "C-unwind" fn changedir_func(new_dir: *mut u8, scope: i32) -> bool {
    unsafe { reovim_cmd_change_directory(new_dir, scope) }
}
pub unsafe extern "C-unwind" fn do_sleep(msec: i64, hide_cursor: bool) {
    unsafe { reovim_cmd_sleep(msec, hide_cursor, &raw const reovim_quit_host) }
}
pub unsafe extern "C-unwind" fn vim_mkdir_emsg(name: *const u8, prot: i32) -> i32 {
    unsafe { reovim_cmd_mkdir(name, prot) }
}
pub unsafe extern "C-unwind" fn open_exfile(
    fname: *mut u8,
    forceit: i32,
    mode: *mut u8,
) -> *mut c_void {
    unsafe { reovim_cmd_open_output(fname, forceit, mode) }
}
pub unsafe extern "C-unwind" fn update_topline_cursor() {
    unsafe { reovim_update_topline_cursor(&raw const reovim_ex_display_host) }
}
pub unsafe extern "C-unwind" fn save_current_state(sst: *mut c_void) -> bool {
    unsafe { reovim_save_current_state(sst.cast()) }
}
pub unsafe extern "C-unwind" fn restore_current_state(sst: *mut c_void) {
    unsafe { reovim_restore_current_state(sst.cast()) }
}
pub unsafe extern "C-unwind" fn expr_map_locked() -> bool {
    unsafe { reovim_cmd_expression_locked(&raw const reovim_quit_host) }
}
pub unsafe extern "C-unwind" fn exec_normal_cmd(cmd: *mut u8, remap: i32, silent: bool) {
    unsafe { reovim_execute_normal_command(cmd, remap, silent) }
}
pub unsafe extern "C-unwind" fn exec_normal(was_typed: bool, use_vpeekc: bool) {
    unsafe { reovim_execute_normal(was_typed, use_vpeekc) }
}
pub unsafe extern "C-unwind" fn find_cmdline_var(src: *const u8, usedlen: *mut usize) -> isize {
    unsafe { reovim_cmdline_variable(src, usedlen) }
}
pub unsafe extern "C-unwind" fn eval_vars(
    src: *mut u8,
    srcstart: *const u8,
    usedlen: *mut usize,
    lnump: *mut i32,
    errormsg: *mut *const u8,
    escaped: *mut i32,
    empty_is_error: bool,
) -> *mut u8 {
    unsafe {
        reovim_eval_filename(
            src,
            srcstart,
            usedlen,
            lnump,
            errormsg,
            escaped,
            empty_is_error,
        )
    }
}
pub unsafe extern "C-unwind" fn expand_sfile(arg: *mut u8) -> *mut u8 {
    unsafe { reovim_expand_sfile(arg) }
}
pub unsafe extern "C-unwind" fn dialog_msg(buff: *mut u8, format: *mut u8, fname: *mut u8) {
    unsafe { reovim_cmd_dialog_message(buff, format, fname) }
}
pub unsafe extern "C-unwind" fn filetype_plugin_enable() {
    unsafe { reovim_filetype_plugin_enable(&raw const reovim_ex_setting_host) }
}
pub unsafe extern "C-unwind" fn filetype_maybe_enable() {
    unsafe { reovim_filetype_maybe_enable(&raw const reovim_ex_setting_host) }
}
pub unsafe extern "C-unwind" fn set_no_hlsearch(flag: bool) {
    unsafe { reovim_set_no_hlsearch(flag, &raw const reovim_ex_setting_host) }
}
pub unsafe extern "C-unwind" fn is_loclist_cmd(cmdidx: i32) -> bool {
    unsafe { reovim_cmd_is_loclist(cmdidx, &raw const reovim_ex_lookup_host) }
}
pub unsafe extern "C-unwind" fn get_pressedreturn() -> bool {
    unsafe { reovim_get_pressedreturn(&raw const reovim_ex_file_host) }
}
pub unsafe extern "C-unwind" fn set_pressedreturn(val: bool) {
    unsafe { reovim_set_pressedreturn(val, &raw const reovim_ex_file_host) }
}
pub unsafe extern "C-unwind" fn verify_command(cmd: *mut u8) {
    unsafe { reovim_verify_command(cmd) }
}
pub unsafe extern "C-unwind" fn is_map_cmd(cmdidx: i32) -> bool {
    unsafe { reovim_cmd_is_map(cmdidx, &raw const reovim_ex_lookup_host) }
}

// ---------------------------------------------------------------------------
// Exported `ex_*` command handlers (referenced by `cmdnames[]` or C callers)
// ---------------------------------------------------------------------------

macro_rules! ex_cmd {
    ($name:ident, $target:path, $host:ident : $hty:ty) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name(eap: *mut Exarg) {
            unsafe { $target(eap.cast(), &raw const $host) }
        }
    };
    ($name:ident, $target:path) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name(eap: *mut Exarg) {
            unsafe { $target(eap) }
        }
    };
}

ex_cmd!(ex_ni, super::settings::reovim_ex_ni, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_script_ni, super::settings::reovim_ex_script_ni, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_splitview, crate::command::editing::reovim_ex_splitview);
ex_cmd!(ex_cd, crate::command::directories::reovim_ex_cd);
ex_cmd!(ex_may_print, super::operations::reovim_ex_may_print, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_autocmd, crate::command::features::reovim_ex_autocmd);
ex_cmd!(ex_doautocmd, crate::command::features::reovim_ex_doautocmd);
ex_cmd!(ex_bunload, super::navigation::reovim_ex_bunload, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_buffer, super::navigation::reovim_ex_do_buffer, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_bmodified, super::navigation::reovim_ex_bmodified, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_bnext, super::navigation::reovim_ex_bnext, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_bprevious, super::navigation::reovim_ex_bprevious, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_brewind, super::navigation::reovim_ex_brewind, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_blast, super::navigation::reovim_ex_blast, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_colorscheme, super::settings::reovim_ex_colorscheme, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_highlight, super::settings::reovim_ex_highlight, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_quit, crate::command::editing::reovim_ex_quit);
ex_cmd!(ex_cquit, crate::command::ui::reovim_ex_cquit);
ex_cmd!(ex_quitall, crate::command::editing::reovim_ex_quitall);
ex_cmd!(ex_restart, crate::command::restart::reovim_ex_restart);
ex_cmd!(ex_close, super::navigation::reovim_ex_close, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_pclose, super::navigation::reovim_ex_pclose, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_tabclose, super::navigation::reovim_ex_tabclose, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_tabonly, super::navigation::reovim_ex_tabonly, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_only, super::navigation::reovim_ex_only, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_hide, super::navigation::reovim_ex_hide, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_stop, super::lifecycle::reovim_ex_stop, reovim_quit_host: LifecycleHost);
ex_cmd!(ex_exit, crate::command::editing::reovim_ex_exit);
ex_cmd!(ex_print, super::operations::reovim_ex_print, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_goto, super::services::reovim_ex_goto, reovim_ex_service_host: ServiceHost);
ex_cmd!(ex_preserve, super::services::reovim_ex_preserve, reovim_ex_service_host: ServiceHost);
ex_cmd!(ex_recover, super::files::reovim_ex_recover, reovim_ex_file_host: FileHost);
ex_cmd!(ex_wrongmodifier, super::settings::reovim_ex_wrongmodifier, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_tabnext, super::navigation::reovim_ex_tabnext, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_tabmove, super::navigation::reovim_ex_tabmove, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_detach, crate::command::ui::reovim_ex_detach);
ex_cmd!(ex_connect, crate::command::ui::reovim_ex_connect);
ex_cmd!(ex_mode, super::display::reovim_ex_mode, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_resize, super::navigation::reovim_ex_resize, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_find, crate::command::editing::reovim_ex_find);
ex_cmd!(ex_edit, super::files::reovim_ex_edit, reovim_ex_file_host: FileHost);
ex_cmd!(ex_nogui, crate::command::ui::reovim_ex_nogui);
ex_cmd!(ex_popup, super::services::reovim_ex_popup, reovim_ex_service_host: ServiceHost);
ex_cmd!(ex_swapname, super::files::reovim_ex_swapname, reovim_ex_file_host: FileHost);
ex_cmd!(ex_read, super::files::reovim_ex_read, reovim_ex_file_host: FileHost);
ex_cmd!(ex_pwd, crate::command::directories::reovim_ex_pwd);
ex_cmd!(ex_equal, super::operations::reovim_ex_equal, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_sleep, super::lifecycle::reovim_ex_sleep, reovim_quit_host: LifecycleHost);
ex_cmd!(ex_winsize, super::navigation::reovim_ex_winsize, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_wincmd, crate::command::normal::reovim_ex_wincmd);
ex_cmd!(ex_operators, super::operations::reovim_ex_operators, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_put, super::operations::reovim_ex_put, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_iput, super::operations::reovim_ex_iput, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_copymove, super::operations::reovim_ex_copymove, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_submagic, super::operations::reovim_ex_submagic, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_join, super::operations::reovim_ex_join, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_at, crate::command::normal::reovim_ex_at);
ex_cmd!(ex_bang, super::services::reovim_ex_bang, reovim_ex_service_host: ServiceHost);
ex_cmd!(ex_undo, super::operations::reovim_ex_undo, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_wundo, super::operations::reovim_ex_wundo, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_rundo, super::operations::reovim_ex_rundo, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_redo, super::services::reovim_ex_redo, reovim_ex_service_host: ServiceHost);
ex_cmd!(ex_later, super::operations::reovim_ex_later, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_redir, crate::command::redirection::reovim_ex_redir);
ex_cmd!(ex_redraw, super::display::reovim_ex_redraw, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_redrawstatus, super::display::reovim_ex_redrawstatus, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_redrawtabline, super::display::reovim_ex_redrawtabline, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_mark, super::operations::reovim_ex_mark, reovim_ex_operation_host: OperationHost);
ex_cmd!(ex_normal, crate::command::normal::reovim_ex_normal);
ex_cmd!(ex_startinsert, super::display::reovim_ex_startinsert, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_stopinsert, super::display::reovim_ex_stopinsert, reovim_ex_display_host: DisplayHost);
ex_cmd!(ex_checkpath, crate::command::features::reovim_ex_checkpath);
ex_cmd!(ex_psearch, crate::command::features::reovim_ex_psearch);
ex_cmd!(ex_findpat, crate::command::features::reovim_ex_findpat);
ex_cmd!(ex_ptag, crate::command::features::reovim_ex_ptag);
ex_cmd!(ex_pedit, crate::command::editing::reovim_ex_preview_edit);
ex_cmd!(ex_pbuffer, super::navigation::reovim_ex_pbuffer, reovim_ex_navigation_host: NavigationHost);
ex_cmd!(ex_stag, crate::command::features::reovim_ex_stag);
ex_cmd!(ex_tag, crate::command::features::reovim_ex_tag);
ex_cmd!(ex_shada, super::files::reovim_ex_shada, reovim_ex_file_host: FileHost);
ex_cmd!(ex_filetype, super::settings::reovim_ex_filetype, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_setfiletype, super::settings::reovim_ex_setfiletype, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_digraphs, crate::command::features::reovim_ex_digraphs);
ex_cmd!(ex_nohlsearch, super::settings::reovim_ex_nohlsearch, reovim_ex_setting_host: SettingHost);
ex_cmd!(ex_fold, crate::command::features::reovim_ex_fold);
ex_cmd!(ex_foldopen, crate::command::features::reovim_ex_foldopen);
ex_cmd!(ex_folddo, crate::command::features::reovim_ex_folddo);
ex_cmd!(ex_checkhealth, crate::command::ui::reovim_ex_checkhealth);
ex_cmd!(
    ex_terminal,
    crate::command::shell_controller::reovim_ex_terminal
);
ex_cmd!(ex_lsp, crate::command::ui::reovim_ex_lsp);
ex_cmd!(ex_fclose, super::services::reovim_ex_fclose, reovim_ex_service_host: ServiceHost);

pub unsafe extern "C-unwind" fn ex_tabs(_eap: *mut Exarg) {
    unsafe { reovim_ex_tabs() }
}
pub unsafe extern "C-unwind" fn ex_syncbind(_eap: *mut Exarg) {
    unsafe { reovim_ex_syncbind() }
}
