//! Retired `ex_docmd.c` (REOVIM_RUST_CORE): the generated `cmdnames[]`/`cmdidxs1`/`cmdidxs2`
//! tables, `cmdmods[]`, all 23 `reovim_*_host` tables, file-scope state, static callbacks,
//! and all exported C entry points and `ex_*` command handlers.
#![allow(
    unused_imports,
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc
)]

pub(super) use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_direct_api_free_object as reovim_api_direct_api_free_object,
    reovim_upcall_l6a_reovim_api_direct_nvim__chan_set_detach as reovim_api_direct_nvim__chan_set_detach,
    reovim_upcall_l6a_reovim_api_direct_nvim_command as reovim_api_direct_nvim_command,
    reovim_upcall_l6a_reovim_api_direct_remote_ui_connect as reovim_api_direct_remote_ui_connect,
    reovim_upcall_l6a_reovim_api_direct_remote_ui_disconnect as reovim_api_direct_remote_ui_disconnect,
};
pub(super) use crate::{
    command::{
        dispatch::NativeModifiers,
        lookup::{Definition, Modifier},
        operations::Operator,
        ranges::Exarg,
    },
    decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString},
    garray::{GArray, string_len},
    options::{OptionData, OptionString, OptionValue},
    regex::Prog,
    value::{
        Callback, CallbackPayload, List, Value, abi_types::CallbackReader,
        expression::evaluator::parser::ScriptContext, mbyte::Position,
    },
};
use core::{
    cell::{Cell, UnsafeCell},
    ffi::{CStr, c_void},
    ptr,
};

#[inline(always)]
const fn string_optval(data: ApiString) -> OptionValue {
    OptionValue {
        kind: OPT_VAL_STRING,
        data: OptionData {
            string: OptionString {
                data: data.data.cast(),
                size: data.size,
            },
        },
    }
}

#[inline(always)]
const fn empty_callback() -> Callback {
    Callback {
        data: CallbackPayload {
            pointer: ptr::null_mut(),
        },
        kind: 0,
    }
}

#[inline(always)]
const fn empty_callback_reader() -> CallbackReader {
    CallbackReader {
        callback: empty_callback(),
        dict: ptr::null_mut(),
        buffer: GArray {
            len: 0,
            maxlen: 0,
            itemsize: 0,
            growsize: 0,
            data: ptr::null_mut(),
        },
        eof: false,
        buffered: false,
        forward_error: false,
        kind: ptr::null(),
    }
}

#[inline(always)]
const fn api_object_str(string: ApiString) -> ApiObject {
    ApiObject {
        kind: 4, // kObjectTypeString
        data: ApiData { string },
    }
}

#[inline(always)]
const fn empty_api_array() -> ApiArray {
    ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}

/// `EvalFuncData` (`eval_defs.h`), 8 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvalFuncData(usize);

pub use crate::ex_cmds_table::SyncCmdDefs;

#[repr(transparent)]
pub(super) struct SyncModifiers<const N: usize>(pub(super) [Modifier; N]);
// SAFETY: `Modifier` entries point only to immutable `'static` C command-modifier strings.
unsafe impl<const N: usize> Sync for SyncModifiers<N> {}

#[repr(transparent)]
pub(super) struct SyncPtrs<const N: usize>(pub(super) [*const c_void; N]);
// SAFETY: `SyncPtrs` stores immutable function pointers for static Ex command lookup tables.
unsafe impl<const N: usize> Sync for SyncPtrs<N> {}

#[repr(transparent)]
struct SyncStrings<const N: usize>([*mut u8; N]);
// SAFETY: `SyncStrings` stores static NUL-terminated filetype script name pointers read-only.
unsafe impl<const N: usize> Sync for SyncStrings<N> {}

type Getter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8;
type CompleteGetter = unsafe extern "C" fn(*mut c_void, i32) -> *mut u8;

pub(super) const CMD_SIZE: i32 = crate::EX_COMMAND_COUNT;
pub(super) const EXPAND_NOTHING: i32 = 0;
pub(super) const MSG_BUF_LEN: usize = 480;
const MAXPATHL: usize = 4096;
const IOSIZE: usize = 1025;
const DIALOG_MSG_SIZE: usize = 1000;
const VIM_QUESTION: i32 = 4;
const OPT_VAL_STRING: i32 = 2;
const OPT_FILETYPE: i32 = crate::options::ids::K_OPT_FILETYPE;
const OPT_EVENTIGNORE: i32 = crate::options::ids::K_OPT_EVENTIGNORE;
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
fn borrowed_cstr(text: &CStr) -> ApiString {
    ApiString {
        data: text.as_ptr().cast_mut().cast(),
        size: text.to_bytes().len(),
    }
}

#[inline(always)]
const fn cstr_mut_ptr(text: &'static CStr) -> *mut u8 {
    text.as_ptr().cast::<u8>().cast_mut()
}

#[inline(always)]
const fn modifier(name: &'static CStr, minimum: i32, count: i32) -> Modifier {
    Modifier {
        name: name.as_ptr().cast(),
        minimum,
        count,
    }
}

#[inline(always)]
fn borrowed(text: *const u8) -> ApiString {
    if text.is_null() {
        return ApiString {
            data: ptr::null_mut(),
            size: 0,
        };
    }
    ApiString {
        data: text.cast_mut(),
        // SAFETY: Caller passes a valid non-null NUL-terminated byte string.
        size: unsafe { string_len(text) },
    }
}

pub(super) use crate::ex_cmds_table::{CMDIDXS1, CMDIDXS2, CMDNAMES, COMMAND_COUNT};

// Thread-local runtime state of the retired `ex_docmd.c`.
struct ExDocmdRuntimeState {
    quitmore: Cell<i32>,
    ex_pressedreturn: Cell<bool>,
    cmdline_call_depth: Cell<i32>,
    dollar_command: UnsafeCell<[u8; 2]>,
    ex_error_buf: UnsafeCell<[u8; MSG_BUF_LEN]>,
    exmode_plus: UnsafeCell<[u8; 2]>,
    ffu_cb: Cell<Callback>,
    filetype_detect: Cell<i32>,
    filetype_plugin: Cell<i32>,
    filetype_indent: Cell<i32>,
    prev_dir: Cell<*mut u8>,
    commandline_recursive: Cell<i32>,
    #[cfg(windows)]
    filename_nobslash: Cell<*mut u8>,
}

impl ExDocmdRuntimeState {
    const fn new() -> Self {
        Self {
            quitmore: Cell::new(0),
            ex_pressedreturn: Cell::new(false),
            cmdline_call_depth: Cell::new(0),
            dollar_command: UnsafeCell::new([b'$', 0]),
            ex_error_buf: UnsafeCell::new([0; MSG_BUF_LEN]),
            exmode_plus: UnsafeCell::new([b'+', 0]),
            ffu_cb: Cell::new(empty_callback()),
            filetype_detect: Cell::new(-1), // kNone
            filetype_plugin: Cell::new(-1), // kNone
            filetype_indent: Cell::new(-1), // kNone
            prev_dir: Cell::new(ptr::null_mut()),
            commandline_recursive: Cell::new(0),
            #[cfg(windows)]
            filename_nobslash: Cell::new(c" \t\"|".as_ptr().cast::<u8>().cast_mut()),
        }
    }
}

std::thread_local! {
    static EX_DOCMD_STATE: ExDocmdRuntimeState = const { ExDocmdRuntimeState::new() };
}

#[inline]
pub(super) fn quitmore_ptr() -> *mut i32 {
    EX_DOCMD_STATE.with(|s| s.quitmore.as_ptr())
}

#[inline]
pub(super) fn ex_pressedreturn_ptr() -> *mut bool {
    EX_DOCMD_STATE.with(|s| s.ex_pressedreturn.as_ptr())
}

#[inline]
pub(super) fn cmdline_call_depth_ptr() -> *mut i32 {
    EX_DOCMD_STATE.with(|s| s.cmdline_call_depth.as_ptr())
}

#[inline]
pub(super) fn dollar_command_ptr() -> *mut u8 {
    EX_DOCMD_STATE.with(|s| s.dollar_command.get().cast())
}

#[inline]
pub(super) fn ex_error_buf_ptr() -> *mut u8 {
    EX_DOCMD_STATE.with(|s| s.ex_error_buf.get().cast())
}

#[inline]
fn exmode_plus_ptr() -> *mut u8 {
    EX_DOCMD_STATE.with(|s| s.exmode_plus.get().cast())
}

#[inline]
fn ffu_cb_ptr() -> *mut Callback {
    EX_DOCMD_STATE.with(|s| s.ffu_cb.as_ptr())
}

#[inline]
fn filetype_detect_ptr() -> *mut i32 {
    EX_DOCMD_STATE.with(|s| s.filetype_detect.as_ptr())
}

#[inline]
fn filetype_plugin_ptr() -> *mut i32 {
    EX_DOCMD_STATE.with(|s| s.filetype_plugin.as_ptr())
}

#[inline]
fn filetype_indent_ptr() -> *mut i32 {
    EX_DOCMD_STATE.with(|s| s.filetype_indent.as_ptr())
}

#[inline]
fn prev_dir_ptr() -> *mut *mut u8 {
    EX_DOCMD_STATE.with(|s| s.prev_dir.as_ptr())
}

#[inline]
fn commandline_recursive_ptr() -> *mut i32 {
    EX_DOCMD_STATE.with(|s| s.commandline_recursive.as_ptr())
}

#[cfg(windows)]
#[inline]
fn filename_nobslash_ptr() -> *const *mut u8 {
    EX_DOCMD_STATE.with(|s| s.filename_nobslash.as_ptr().cast_const())
}

#[inline]
pub(super) const fn empty_exarg() -> Exarg {
    Exarg {
        arg: ptr::null_mut(),
        args: ptr::null_mut(),
        arglens: ptr::null_mut(),
        argc: 0,
        nextcmd: ptr::null_mut(),
        cmd: ptr::null_mut(),
        cmdlinep: ptr::null_mut(),
        cmdline_tofree: ptr::null_mut(),
        cmdidx: 0,
        argt: 0,
        skip: 0,
        forceit: 0,
        addr_count: 0,
        line1: 0,
        line2: 0,
        addr_type: 0,
        flags: 0,
        do_ecmd_cmd: ptr::null_mut(),
        do_ecmd_lnum: 0,
        append: 0,
        usefilter: 0,
        amount: 0,
        regname: 0,
        force_bin: 0,
        read_edit: 0,
        mkdir_p: 0,
        force_ff: 0,
        force_enc: 0,
        bad_char: 0,
        useridx: 0,
        errmsg: ptr::null_mut(),
        ea_getline: ptr::null(),
        cookie: ptr::null_mut(),
        cstack: ptr::null_mut(),
    }
}

#[inline]
pub(super) const fn empty_value() -> Value {
    Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    }
}

#[inline]
pub(super) const fn empty_match() -> crate::regex::Match {
    crate::regex::Match {
        prog: ptr::null_mut(),
        start: [ptr::null_mut(); 10],
        end: [ptr::null_mut(); 10],
        col: 0,
        ic: false,
    }
}

#[inline]
pub(super) const fn empty_multi_match() -> crate::regex::MultiMatch {
    const ZERO_POS: crate::regex::Pos = crate::regex::Pos { line: 0, col: 0 };
    crate::regex::MultiMatch {
        prog: ptr::null_mut(),
        start: [ZERO_POS; 10],
        end: [ZERO_POS; 10],
        col: 0,
        ic: 0,
        maxcol: 0,
    }
}

#[inline]
pub(super) const fn empty_native_modifiers() -> NativeModifiers {
    NativeModifiers {
        flags: 0,
        split: 0,
        tab: 0,
        filter_pattern: ptr::null_mut(),
        filter_match: core::mem::MaybeUninit::new(empty_match()),
        filter_force: false,
        verbose: 0,
        saved_eventignore: ptr::null_mut(),
        sandbox: 0,
        saved_verbose: 0,
        saved_silent: 0,
        saved_scroll: 0,
        error_silent: 0,
    }
}

#[inline]
pub(super) const fn empty_autocmd_save() -> crate::value::abi_types::AutoCommandSave {
    crate::value::abi_types::AutoCommandSave {
        window_index: 0,
        window_handle: 0,
        new_window: 0,
        previous_window: 0,
        buffer: crate::value::abi_types::BufferReference {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        },
        tab_dir: ptr::null_mut(),
        global_dir: ptr::null_mut(),
        visual: false,
        prompt: 0,
    }
}

pub(super) static cmdmods: SyncModifiers<24> = SyncModifiers([
    modifier(c"aboveleft", 3, 0),
    modifier(c"belowright", 3, 0),
    modifier(c"botright", 2, 0),
    modifier(c"browse", 3, 0),
    modifier(c"confirm", 4, 0),
    modifier(c"filter", 4, 0),
    modifier(c"hide", 3, 0),
    modifier(c"horizontal", 3, 0),
    modifier(c"keepalt", 5, 0),
    modifier(c"keepjumps", 5, 0),
    modifier(c"keepmarks", 3, 0),
    modifier(c"keeppatterns", 5, 0),
    modifier(c"leftabove", 5, 0),
    modifier(c"lockmarks", 3, 0),
    modifier(c"noautocmd", 3, 0),
    modifier(c"noswapfile", 3, 0),
    modifier(c"rightbelow", 6, 0),
    modifier(c"sandbox", 3, 0),
    modifier(c"silent", 3, 0),
    modifier(c"tab", 3, 1),
    modifier(c"topleft", 2, 0),
    modifier(c"unsilent", 3, 0),
    modifier(c"verbose", 4, 1),
    modifier(c"vertical", 4, 0),
]);
pub(crate) use crate::upcalls_features::reovim_upcall_feat_qf_get_cur_idx as qf_get_cur_idx;
pub(super) use crate::upcalls_features::reovim_upcall_feat_qf_get_cur_valid_idx as qf_get_cur_valid_idx;
pub(super) use crate::upcalls_features::reovim_upcall_feat_qf_get_size as qf_get_size;
pub(crate) use crate::upcalls_features::reovim_upcall_feat_qf_get_valid_size as qf_get_valid_size;
#[inline]
pub(super) fn get_highest_fnum() -> i32 {
    crate::storage::buffer_retired::get_highest_fnum()
}
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush as beep_flush;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck as os_breakcheck;
#[inline]
pub(crate) extern "C" fn win_valid(win: *const c_void) -> bool {
    crate::value::window::retired::win_valid(win.cast_mut().cast())
}
use crate::command::ex_cmds_retired::retired_check_fname as check_fname;
pub(super) use crate::completion::ex_getln_retired::c_allbuf_locked as allbuf_locked;
pub(crate) use crate::completion::ex_getln_retired::c_curbuf_locked as curbuf_locked;
pub(crate) use crate::completion::ex_getln_retired::c_text_locked as text_locked;
pub(crate) use crate::filesystem::operations::reovim_os_dirname as os_dirname;
use crate::paths::file_search::vim_chdir;
pub(crate) use crate::regex::entry_skip_regexp as skip_regexp;
pub(super) use crate::storage::buffer_retired::otherfile;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline as update_topline;
pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor as validate_cursor;
use crate::upcalls_l5_input::reovim_upcall_l5i_cb_end_batch as end_batch_changes;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_cb_start_batch as start_batch_changes;
pub(super) use crate::value::window::retired::check_can_set_curbuf_forceit;
pub(crate) use crate::value::window::retired::find_tabpage;
pub(crate) use crate::value::window::retired::valid_tabpage;
pub(crate) use crate::value::window::retired::win_setheight_win;
pub(crate) use crate::value::window::retired::win_setwidth_win;
pub(crate) use crate::value::window::retired::window_layout_locked;
#[inline]
fn get_vim_var_list(index: i32) -> *mut List {
    // SAFETY: Main-thread v: variable index is valid.
    unsafe { (crate::value::expression::evaluator::vars::get_vim_var_list(index)).cast() }
}
pub(super) use crate::arglist::retired::arg_all;
pub(super) use crate::os_time::entry_os_hrtime as os_hrtime;
use crate::paths::file_search::file_name_at_cursor;
pub(super) use crate::storage::buffer_retired::buflist_findnr;
use crate::upcalls_features::reovim_upcall_feat_qf_grep_internal as grep_internal;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_c_suspend as ui_call_suspend;
use crate::value::mbyte::retired::get_encoding_name;
pub(super) use crate::value::mbyte::retired::mb_copy_char;
pub(super) use crate::value::mbyte::retired::utf_head_off;
#[inline]
pub(super) extern "C" fn expand_env_save(src: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated string on the editor main thread.
    unsafe { crate::environment::expand::expand_env_save_c(src.cast_const().cast()) }
}
#[inline]
pub(super) extern "C" fn expand_env_esc(
    srcp: *const u8,
    dst: *mut u8,
    dstlen: i32,
    esc: bool,
    one: bool,
    prefix: *mut u8,
) -> usize {
    // SAFETY: Caller passes valid source/destination buffers on the editor main thread.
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
pub(super) use crate::value::typval_retired::entry_tv_clear as tv_clear;
#[inline]
extern "C" fn save_typeahead(tp: *mut c_void) {
    // SAFETY: Caller passes valid `tasave_T` storage on the editor main thread.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_save_typeahead(tp.cast()) }
}
#[inline]
extern "C" fn restore_typeahead(tp: *mut c_void) {
    // SAFETY: Caller passes previously saved `tasave_T` storage on the editor main thread.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_restore_typeahead(tp.cast()) }
}
pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_setmouse as setmouse;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_ins_typebuf as ins_typebuf;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_empty as stuff_empty;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_typebuf_typed as typebuf_typed;
pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_active as ui_active;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_c_error_exit as ui_call_error_exit;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape as ui_cursor_shape;
#[inline]
pub(super) extern "C" fn add_win_cmd_modifiers(
    buf: *mut u8,
    cmod: *mut c_void,
    multi_mods: *mut bool,
) -> usize {
    // SAFETY: Caller passes valid output buffer, `cmdmod_T`, and `multi_mods` pointers.
    unsafe {
        crate::completion::user_context::usercmd_retired::add_win_cmd_modifiers(
            buf,
            cmod.cast_const().cast(),
            multi_mods,
        )
    }
}
#[inline]
extern "C" fn home_replace(
    buf: *const c_void,
    src: *const u8,
    dst: *mut u8,
    dstlen: usize,
    one: bool,
) -> usize {
    // SAFETY: Caller passes valid buffer/source/destination pointers on the editor main thread.
    unsafe { crate::environment::home::home_replace_c(buf.cast(), src, dst, dstlen, one) }
}
pub(crate) use crate::arglist::retired::check_arg_idx;
pub(super) use crate::autocmd::context::is_aucmd_win;
pub(crate) use crate::completion::ex_getln_retired::c_cmdpreview_get_bufnr as cmdpreview_get_bufnr;
pub(crate) use crate::completion::ex_getln_retired::c_cmdpreview_get_ns as cmdpreview_get_ns;
pub(super) use crate::paths::file_search::vim_findfile_cleanup;
pub(crate) use crate::regex::entry_vim_regfree as vim_regfree;
pub(crate) use crate::storage::buffer_retired::buflist_findpat;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_readbuff as stuffReadbuff;
use crate::upcalls_l6_ui::reovim_upcall_l6u_has as ui_has;
#[inline]
fn create_environment(
    env: *mut c_void,
    clear_env: bool,
    is_terminal: bool,
    is_rpc: bool,
    pty_name: *const u8,
) -> *mut c_void {
    // SAFETY: Main-thread job environment creation with optional dict/pty pointers.
    unsafe {
        (crate::value::expression::evaluator::job_environment::job_environment_funcs_retired::create_environment(env.cast_const().cast(), clear_env, is_terminal, is_rpc, pty_name)).cast()
    }
}
use crate::autocmd::retired::getnextac;
pub(super) use crate::completion::ex_getln_retired::c_ui_ext_cmdline_block_append as ui_ext_cmdline_block_append;
pub(super) use crate::completion::ex_getln_retired::c_ui_ext_cmdline_block_leave as ui_ext_cmdline_block_leave;
use crate::message::emsg;
pub(super) use crate::profile::script_line_end;
pub(super) use crate::profile::script_line_start;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck;

pub(super) use crate::ffi::libc_ext::fclose;
use crate::runtime::retired::exestack;
pub(super) use crate::text::strings_retired::vim_strsave_escaped;

pub(super) use crate::autocmd::retired::check_nomodeline;
pub(super) use crate::event::channel::reovim_channel_find_native;
pub(super) use crate::event::proc::entry_proc_stop as proc_stop;
pub(super) use crate::filesystem::operations::reovim_os_mkdir as os_mkdir;
pub(crate) use crate::fold::retired::entry_hasFolding as hasFolding;
pub(super) use crate::foundations::memory_retired::arena_mem_free;
pub(super) use crate::message::reovim_msg_make as msg_make;
pub(super) use crate::message::reovim_msg_outtrans as msg_outtrans;
pub(super) use crate::message::reovim_msg_puts as msg_puts;
pub(super) use crate::message::reovim_msg_start as msg_start;
pub(crate) use crate::message::reovim_redirecting as redirecting;
pub(super) use crate::message::reovim_verbose_enter_scroll as verbose_enter_scroll;
pub(super) use crate::message::reovim_verbose_leave_scroll as verbose_leave_scroll;
use crate::options::option_retired::c_option_set_callback_func as option_set_callback_func;
use crate::options::retired::get_fileformat_name;
pub(super) use crate::profile_retired::func_line_end;
pub(super) use crate::profile_retired::func_line_exec;
pub(super) use crate::profile_retired::func_line_start;
pub(super) use crate::profile_retired::script_line_exec;
use crate::runtime::retired::c_estack_sfile as estack_sfile;
pub(super) use crate::search::patterns::retired::entry_restore_last_search_pattern as restore_last_search_pattern;
pub(super) use crate::search::patterns::retired::entry_save_last_search_pattern as save_last_search_pattern;
pub(super) use crate::storage::buffer_retired::bt_prompt;
pub(crate) use crate::storage::memline::native::goto_byte;
pub(super) use crate::storage::memline::native::ml_clearmarked;
pub(super) use crate::storage::memline::native::ml_delete;
pub(super) use crate::storage::memline::native::ml_setmarked;
pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as check_cursor;
pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_check as mark_check;
pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark as setpcmark;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_edit_beginline as beginline;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_nm_set_cursor_for_append as set_cursor_for_append_to_line;
pub(super) use crate::upcalls_l6_screen::reovim_upcall_l6s_clearmode as clearmode;
pub(super) use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor_mayforce as setcursor_mayforce;
pub(super) use crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_curbuf as status_redraw_curbuf;
use crate::value::expression::entry_callback_free as callback_free;
use crate::value::expression::evaluator::retired::set_ref_in_callback;
pub(super) use crate::value::expression::evaluator::userfunc::retired::entry_current_func_returned as current_func_returned;
pub(crate) use crate::value::expression::evaluator::userfunc::retired::entry_func_breakpoint as func_breakpoint;
pub(super) use crate::value::expression::evaluator::userfunc::retired::entry_func_dbg_tick as func_dbg_tick;
pub(super) use crate::value::expression::evaluator::userfunc::retired::entry_func_has_abort as func_has_abort;
pub(super) use crate::value::expression::evaluator::userfunc::retired::entry_func_has_ended as func_has_ended;
pub(crate) use crate::value::expression::evaluator::userfunc::retired::entry_func_level as func_level;
pub(crate) use crate::value::expression::evaluator::userfunc::retired::entry_func_name as func_name;
pub(super) use crate::value::expression::evaluator::userfunc::retired::entry_get_scriptlocal_funcname as get_scriptlocal_funcname;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_get_vim_var_str as get_vim_var_str;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_v_exception as v_exception;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_v_throwpoint as v_throwpoint;
use crate::value::fs::retired::entry_modify_fname as modify_fname;
pub(super) use crate::value::typval_retired::entry_tv_dict_add_str as tv_dict_add_str;
#[inline]
fn set_option_direct(opt_idx: i32, value: OptionValue, opt_flags: i32, set_sid: i32) {
    // SAFETY: Caller passes a valid option index and `OptionValue` on the editor main thread.
    unsafe {
        crate::options::option_retired::c_set_option_direct(opt_idx, value, opt_flags, set_sid)
    }
}
use crate::fileio::retired::c_shorten_fnames as shorten_fnames;
use crate::message::reovim_iemsg as iemsg;
#[cfg(windows)]
use crate::os_win_console_retired::os_swap_to_hidden_console;
use crate::storage::memline::native::ml_recover;
pub(crate) use crate::value::typval_retired::entry_tv_get_string as tv_get_string;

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
pub(super) use crate::upcalls_features::reovim_upcall_feat_tag_do_tag as do_tag;
pub(super) use crate::value::window::retired::do_window;
pub(super) use crate::value::window::retired::win_close_othertab;

pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_op_do_join as do_join;

pub(crate) use crate::storage::buffer_retired::do_bufdel;
pub(crate) use crate::storage::buffer_retired::maketitle;
pub(crate) use crate::value::window::retired::close_others;
pub(crate) use crate::value::window::retired::tabpage_move;
pub(crate) use crate::value::window::retired::trigger_tabclosedpre;
pub(crate) use crate::value::window::retired::win_enter;
pub(crate) use crate::value::window::retired::win_goto;
pub(crate) use reovim_display::highlight_group::retired::{do_highlight, load_colors};
/// The one `getexline` identity. `do_cmdline` and friends compare line getters by
/// address (Neovim's `getline_equal(..., getexline)`), and normal mode passes
/// `c_getexline` itself, so this must be the same function, not a wrapper.
const getexline: Getter =
    // SAFETY: `c_getexline` shares the C ABI of `Getter` and never unwinds across C.
    unsafe {
        core::mem::transmute::<unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8, Getter>(
            crate::completion::ex_getln_retired::c_getexline,
        )
    };
pub(crate) use crate::autocmd::retired::do_doautocmd;
use crate::message::reovim_msg_ext_set_kind as msg_ext_set_kind;
use crate::runtime::retired::c_getsourceline as getsourceline;
pub(crate) use crate::runtime::retired::c_source_runtime_vim_lua as source_runtime_vim_lua;
use crate::startup::main_retired::getout;
pub(crate) use crate::storage::buffer_retired::goto_buffer;
pub(crate) use crate::storage::undo::retired::entry_u_undo as u_undo;
use crate::storage::undo::retired::entry_u_write_undo as u_write_undo;
pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_op_delete as op_delete;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_screen_resize as screen_resize;
use crate::value::expression::evaluator::debugger::retired::entry_dbg_breakpoint as dbg_breakpoint;
pub(crate) use crate::value::window::retired::win_split;
#[inline]
pub(crate) extern "C-unwind" fn eval_to_string(
    arg: *mut u8,
    convert: bool,
    use_sandbox: bool,
) -> *mut u8 {
    // SAFETY: Caller passes a NUL-terminated expression string on the editor main thread.
    unsafe {
        crate::value::expression::evaluator::retired::eval_to_string(
            arg.cast(),
            convert,
            use_sandbox,
        )
        .cast()
    }
}
pub(crate) use crate::message::reovim_msg as msg;
#[inline]
fn set_option_value_give_err(opt_idx: i32, value: OptionValue, opt_flags: i32) {
    // SAFETY: Caller passes a valid option index and `OptionValue` on the editor main thread.
    unsafe {
        crate::options::option_retired::c_set_option_value_give_err(opt_idx, value, opt_flags)
    }
}
pub(super) use crate::autocmd::retired::do_augroup;
pub(crate) use crate::autocmd::retired::do_autocmd;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_dig_list as listdigraphs;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_dig_put as putdigraph;
#[inline]
#[allow(clippy::too_many_arguments)]
extern "C-unwind" fn find_pattern_in_path(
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
    // SAFETY: Caller passes a valid pattern slice pointer on the editor main thread.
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
pub(super) use crate::event::loop_state::entry_loop_poll_events as loop_poll_events;
pub(super) use crate::storage::memline::native::ml_preserve;
pub(crate) use crate::storage::undo::retired::entry_u_redo as u_redo;
pub(super) use crate::upcalls_l2::reovim_upcall_l2_shada_write_file as shada_write_file;
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_vpeekc as vpeekc;
pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_make_popup as pum_make_popup;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_var_redir_start as var_redir_start;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_var_redir_stop as var_redir_stop;
pub(crate) use crate::value::window::frame::entry_win_float_remove as win_float_remove;
#[inline]
#[allow(clippy::too_many_arguments)]
pub(super) extern "C-unwind" fn ExpandGeneric(
    pat: *const u8,
    xp: *mut c_void,
    regmatch: *mut c_void,
    matches: *mut *mut *mut u8,
    num_matches: *mut i32,
    func: Option<CompleteGetter>,
    escaped: bool,
) {
    // SAFETY: Caller passes valid expand context, pattern, and output pointers on editor thread;
    // `Option<CompleteGetter>` has the same C ABI representation as a nullable function pointer.
    unsafe {
        crate::completion::retired::ExpandGeneric(
            pat,
            xp,
            regmatch.cast(),
            matches,
            num_matches,
            core::mem::transmute::<
                Option<CompleteGetter>,
                unsafe extern "C" fn(*mut c_void, i32) -> *mut u8,
            >(func),
            escaped,
        )
    }
}
use crate::message::reovim_emsg_multiline as emsg_multiline;
use crate::value::expression::evaluator::retired::callback_call;
#[inline]
pub(crate) extern "C-unwind" fn normal_cmd(oap: *mut Operator, toplevel: bool) {
    // SAFETY: Caller passes a valid `oparg_T` pointer on the editor main thread.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_nm_normal_cmd(oap.cast(), toplevel) }
}
pub(crate) use crate::completion::user_context::usercmd_retired::do_ucmd;
pub(super) use crate::event::channel::reovim_channel_close_native;
pub(super) use crate::event::server::entry_server_start as server_start;
pub(crate) use crate::event::server::entry_server_stop as server_stop;
pub(crate) use crate::ex_eval::retired::c_enter_cleanup as enter_cleanup;
pub(crate) use crate::ex_eval::retired::c_leave_cleanup as leave_cleanup;
pub(super) use crate::message::reovim_msg_clr_eos as msg_clr_eos;
pub(super) use crate::message::reovim_msg_scroll_flush as msg_scroll_flush;
pub(super) use crate::search::patterns::retired::entry_do_search as do_search;
pub(super) use crate::search::patterns::retired::entry_searchit as searchit;
pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_get as mark_get;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_st_may_trigger_modechanged as may_trigger_modechanged;
#[inline]
#[allow(clippy::too_many_arguments)]
fn channel_job_start(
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
    // SAFETY: Caller passes valid job arguments and callback structs matching C layout.
    unsafe {
        crate::event::channel::retired::channel_job_start(
            argv,
            exepath,
            on_stdout,
            on_stderr,
            on_exit,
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
use crate::message::reovim_wait_return as wait_return;
pub(super) use crate::runtime::retired::c_do_finish as do_finish;
use crate::upcalls_l5_input::reovim_upcall_l5i_prompt_ask_yesno as ask_yesno;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_c_restart as ui_call_restart;
pub(super) use crate::value::expression::evaluator::debugger::retired::entry_dbg_check_breakpoint as dbg_check_breakpoint;
pub(super) use crate::value::expression::evaluator::userfunc::retired::entry_do_return as do_return;

// ---------------------------------------------------------------------------
// Static callbacks used by the 23 host tables
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum UiCapability {
    Cmdline = 0,
}

#[inline]
fn has_ui_capability(cap: UiCapability) -> bool {
    // SAFETY: Main-thread UI capability query for a valid `UICapability` variant.
    unsafe { ui_has(cap as i32) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RangeErrorKind {
    InvalidRange,
    NoErrors,
    NoRange,
    ZeroCount,
    InternalInvalidDflAll,
}

impl RangeErrorKind {
    const fn from_raw(kind: i32) -> Self {
        match kind {
            0 => Self::InvalidRange,
            1 => Self::NoErrors,
            2 => Self::NoRange,
            3 => Self::ZeroCount,
            _ => Self::InternalInvalidDflAll,
        }
    }
}

pub(crate) fn reovim_ex_lookup_fatal() {
    crate::message::iemsg_cstr(c"E943: Command table needs to be updated, run 'make'");
    // SAFETY: Fatal internal error exit on editor main thread.
    unsafe {
        getout(1);
    }
}

pub(crate) extern "C-unwind" fn reovim_ex_range_error(kind: i32) -> *mut u8 {
    match RangeErrorKind::from_raw(kind) {
        RangeErrorKind::InvalidRange => crate::startup::globals_retired::e_invrange
            .0
            .as_ptr()
            .cast_mut(),
        RangeErrorKind::NoErrors => crate::startup::globals_retired::e_no_errors
            .0
            .as_ptr()
            .cast_mut(),
        RangeErrorKind::NoRange => crate::startup::globals_retired::e_norange
            .0
            .as_ptr()
            .cast_mut(),
        RangeErrorKind::ZeroCount => crate::startup::globals_retired::e_zerocount
            .0
            .as_ptr()
            .cast_mut(),
        RangeErrorKind::InternalInvalidDflAll => {
            crate::message::iemsg_cstr(
                c"INTERNAL: Cannot use EX_DFLALL with ADDR_NONE, ADDR_UNSIGNED or ADDR_QUICKFIX",
            );
            ptr::null_mut()
        }
    }
}

pub(super) extern "C-unwind" fn reovim_ex_setting_filetype(arg: *const u8) {
    set_option_value_give_err(OPT_FILETYPE, string_optval(borrowed(arg)), OPT_LOCAL);
}

pub(super) fn reovim_lifecycle_confirm_more(n: i32) -> i32 {
    let mut text = [0u8; DIALOG_MSG_SIZE];
    crate::message::format_into_stack_buf(
        &mut text,
        format_args!(
            "{n} more {} to edit.  Quit anyway?",
            if n == 1 { "file" } else { "files" }
        ),
    );
    // SAFETY: Stack buffer `text` is NUL-terminated by `format_into_stack_buf` on the editor thread.
    unsafe {
        crate::message::reovim_vim_dialog_yesno(VIM_QUESTION, ptr::null_mut(), text.as_mut_ptr(), 1)
    }
}

pub(super) fn reovim_filename_oldfiles() -> *mut List {
    get_vim_var_list(VV_OLDFILES)
}

pub(super) use crate::upcalls_runtime::reovim_upcall_rt_estack_sfile as reovim_filename_stack;

/// Typed stack storage matching `expand_T` (`sizeof == 392`, align 8) with typed prefix fields.
#[repr(C, align(8))]
struct ExpandStorage {
    xp_pattern: *mut u8,
    xp_context: i32,
    _tail: [u8; 392 - 16],
}

impl ExpandStorage {
    const fn zeroed() -> Self {
        Self {
            xp_pattern: ptr::null_mut(),
            xp_context: 0,
            _tail: [0; 392 - 16],
        }
    }
}

const _: () = assert!(core::mem::size_of::<ExpandStorage>() == 392);
const _: () = assert!(core::mem::align_of::<ExpandStorage>() == 8);
const _: () = assert!(core::mem::offset_of!(ExpandStorage, xp_context) == 8);
const _: () = assert!(core::mem::size_of::<crate::value::expr_types::StackEntry>() == 32);
const _: () = assert!(core::mem::offset_of!(crate::value::expr_types::StackEntry, line) == 0);

#[inline]
fn exestack_top() -> Option<crate::value::expr_types::StackEntry> {
    // SAFETY: Main-thread `exestack` holds `len` initialized `StackEntry` records in `data`.
    unsafe {
        let stack = &*exestack.get();
        let len = usize::try_from(stack.len).ok()?;
        if stack.data.is_null() || len == 0 {
            return None;
        }
        let entries = core::slice::from_raw_parts(
            stack.data.cast::<crate::value::expr_types::StackEntry>(),
            len,
        );
        entries.last().copied()
    }
}

#[inline]
fn exestack_top_line_ptr() -> *mut i32 {
    // SAFETY: Main-thread `exestack` has at least one active `StackEntry` whose `line` is writable.
    unsafe {
        let stack = &*exestack.get();
        let len = usize::try_from(stack.len).unwrap_or(0);
        if stack.data.is_null() || len == 0 {
            return ptr::null_mut();
        }
        let entry = stack
            .data
            .cast::<crate::value::expr_types::StackEntry>()
            .add(len - 1);
        ptr::addr_of_mut!((*entry).line)
    }
}

pub(crate) fn reovim_filename_source_name() -> *const u8 {
    exestack_top().map_or(ptr::null(), |entry| entry.name.cast_const())
}

pub(super) fn reovim_filename_source_line() -> i32 {
    exestack_top().map_or(0, |entry| entry.line)
}

pub(super) extern "C-unwind" fn reovim_filename_expand_one(
    arg: *mut u8,
    context: i32,
    flags: i32,
    mode: i32,
) -> *mut u8 {
    let mut xp = ExpandStorage::zeroed();
    // SAFETY: `xp` is properly sized/aligned `expand_T` storage and `arg` is a valid C string on the editor thread.
    unsafe {
        ExpandInit(ptr::from_mut(&mut xp).cast::<c_void>());
        xp.xp_context = context;
        ExpandOne(
            ptr::from_mut(&mut xp).cast::<c_void>(),
            arg,
            ptr::null_mut(),
            flags,
            mode,
        )
    }
}

pub(super) fn reovim_normal_command_stack_check(_expected: i32) {}

pub(super) extern "C-unwind" fn reovim_normal_command_multiline(text: *const u8, multiline: bool) {
    // SAFETY: Caller passes a valid NUL-terminated error string on the editor main thread.
    unsafe {
        emsg_multiline(text, s(c"emsg"), HLF_E, multiline);
    }
}

pub(super) fn reovim_ui_command_console() {
    #[cfg(windows)]
    // SAFETY: Windows console swap on the editor main thread.
    unsafe {
        os_swap_to_hidden_console();
    }
}

pub(super) fn reovim_ui_command_log(channel: u64) {
    // SAFETY: Static C string log target on the editor main thread.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiLuaCommand {
    CheckHealth,
    Lsp,
}

impl UiLuaCommand {
    const fn from_raw(kind: i32) -> Self {
        if kind == 0 {
            Self::CheckHealth
        } else {
            Self::Lsp
        }
    }

    const fn chunk(self) -> &'static CStr {
        match self {
            Self::CheckHealth => c"vim.health._check(...)",
            Self::Lsp => c"require'vim._core.ex_cmd'.ex_lsp(...)",
        }
    }
}

pub(super) extern "C-unwind" fn reovim_ui_command_lua(
    kind: i32,
    mods: *const u8,
    modslen: usize,
    arg: *const u8,
    err: *mut ApiError,
) {
    let command = UiLuaCommand::from_raw(kind);
    let arg_obj = api_object_str(borrowed(arg));
    let mods_obj = api_object_str(ApiString {
        data: mods.cast_mut(),
        size: modslen,
    });
    let (mut items, count) = match command {
        UiLuaCommand::CheckHealth => ([mods_obj, arg_obj], 2),
        UiLuaCommand::Lsp => ([arg_obj, arg_obj], 1),
    };
    let args = ApiArray {
        size: count,
        capacity: count,
        items: items.as_mut_ptr(),
    };
    // SAFETY: Static Lua chunk string, valid argument objects, and live `ApiError` pointer on the editor main thread.
    unsafe {
        nlua_exec(
            borrowed_cstr(command.chunk()),
            ptr::null(),
            args,
            K_RET_NIL_BOOL,
            ptr::null_mut(),
            err,
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiCommandError {
    RawMessage,
    InvalidChannel,
    MissingVimruntime,
    InvalidVimruntime,
    InvalidRuntimepath,
    MultilineEmsg,
    LuaError,
}

impl UiCommandError {
    const fn from_raw(kind: i32) -> Self {
        match kind {
            0 => Self::RawMessage,
            1 => Self::InvalidChannel,
            2 => Self::MissingVimruntime,
            3 => Self::InvalidVimruntime,
            4 => Self::InvalidRuntimepath,
            5 => Self::MultilineEmsg,
            _ => Self::LuaError,
        }
    }
}

pub(super) extern "C-unwind" fn reovim_ui_command_error(kind: i32, message: *const u8) {
    match UiCommandError::from_raw(kind) {
        UiCommandError::RawMessage => {
            // SAFETY: Caller passes a valid NUL-terminated or null `message` on the editor main thread.
            unsafe {
                emsg(message);
            }
        }
        UiCommandError::InvalidChannel => {
            if let Ok(text) = CStr::from_bytes_until_nul(&crate::startup::globals_retired::e_invchan.0) {
                crate::message::emsg_cstr(text);
            }
        }
        UiCommandError::MissingVimruntime => {
            crate::message::emsg_cstr(c"E5009: $VIMRUNTIME is empty or unset");
        }
        UiCommandError::InvalidVimruntime => {
            // SAFETY: Caller passes a valid NUL-terminated or null `message` on the editor main thread.
            unsafe {
                crate::message::semsg_fmt(
                    s(c"E5009: Invalid $VIMRUNTIME: %s"),
                    &[crate::message::FormatArg::Str(message)],
                );
            }
        }
        UiCommandError::InvalidRuntimepath => {
            crate::message::emsg_cstr(c"E5009: Invalid 'runtimepath'");
        }
        UiCommandError::MultilineEmsg => {
            // SAFETY: Caller passes a valid NUL-terminated or null `message` on the editor main thread.
            unsafe {
                let bytes = if message.is_null() {
                    b""
                } else {
                    CStr::from_ptr(message.cast()).to_bytes()
                };
                crate::message::semsg_multiline_bytes(s(c"emsg"), bytes);
            }
        }
        UiCommandError::LuaError => {
            // SAFETY: Caller passes a valid NUL-terminated or null `message` on the editor main thread.
            unsafe {
                emsg_multiline(message, s(c"lua_error"), HLF_E, true);
            }
        }
    }
}

pub(crate) extern "C" fn reovim_dispatch_eventignore(value: *const u8) {
    set_option_direct(OPT_EVENTIGNORE, string_optval(borrowed(value)), 0, SID_NONE);
}

pub(crate) extern "C" fn reovim_dispatch_modifiable(buffer: *const c_void) -> bool {
    let Some(buf_ref) = reovim_state::typed_refs::BufferRef::from_raw(buffer.cast_mut()) else {
        return false;
    };
    // SAFETY: Caller passes a valid live `buf_T*`.
    unsafe { buf_ref.as_live().modifiable() != 0 }
}

pub(crate) fn reovim_dispatch_locked_message() -> *const u8 {
    if reovim_base::editor_globals::cmdwin_type() != 0 {
        crate::startup::globals_retired::e_cmdwin.0.as_ptr()
    } else {
        crate::startup::globals_retired::e_textlock.0.as_ptr()
    }
}

pub(super) extern "C" fn reovim_editing_changedtick(buf: *const c_void) -> i64 {
    let Some(buf_ref) = reovim_state::typed_refs::BufferRef::from_raw(buf.cast_mut()) else {
        return 0;
    };
    // SAFETY: Caller passes a valid live `buf_T*`.
    unsafe { buf_ref.as_live().changedtick() }
}

pub(super) fn reovim_editing_cmdline_ui() -> bool {
    has_ui_capability(UiCapability::Cmdline)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditingErrorKind {
    EnteringExMode,
    EmptyBuffer,
    EndOfFile,
    AutocmdClose,
}

impl EditingErrorKind {
    const fn from_raw(kind: i32) -> Self {
        match kind {
            0 => Self::EnteringExMode,
            1 => Self::EmptyBuffer,
            2 => Self::EndOfFile,
            _ => Self::AutocmdClose,
        }
    }

    fn as_ptr(self) -> *const u8 {
        match self {
            Self::EnteringExMode => {
                c"Entering Ex mode.  Type \"visual\" to go to Normal mode."
                    .as_ptr()
                    .cast()
            }
            Self::EmptyBuffer => crate::startup::globals_retired::e_empty_buffer.0.as_ptr(),
            Self::EndOfFile => c"E501: At end-of-file".as_ptr().cast(),
            Self::AutocmdClose => crate::startup::globals_retired::e_autocmd_close.0.as_ptr(),
        }
    }
}

pub extern "C" fn reovim_editing_error_text(kind: i32) -> *const u8 {
    EditingErrorKind::from_raw(kind).as_ptr()
}

pub(super) extern "C-unwind" fn reovim_command_restart_session(args: ApiArray, err: *mut ApiError) {
    // SAFETY: Static Lua chunk string and live `ApiError` pointer on the editor main thread.
    unsafe {
        nlua_exec(
            borrowed_cstr(c"require'vim._core.server'.ex_session_restart(...)"),
            ptr::null(),
            args,
            K_RET_NIL_BOOL,
            ptr::null_mut(),
            err,
        );
    }
}

pub(super) extern "C-unwind" fn reovim_command_restart_canonical(err: *mut ApiError) -> ApiObject {
    // SAFETY: Static Lua chunk string and live `ApiError` pointer on the editor main thread.
    unsafe {
        nlua_exec(
            borrowed_cstr(c"return require('vim._core.server').restart_canonical_addr"),
            ptr::null(),
            empty_api_array(),
            K_RET_OBJECT,
            ptr::null_mut(),
            err,
        )
    }
}

pub(super) fn reovim_command_restart_executable() -> *const u8 {
    // SAFETY: Main-thread v:progpath query.
    unsafe { get_vim_var_str(VV_PROGPATH) }
}

pub(super) fn reovim_command_restart_argv() -> *const List {
    get_vim_var_list(VV_ARGV)
}

pub(super) fn reovim_command_restart_environment() -> *mut c_void {
    create_environment(ptr::null_mut(), false, false, false, ptr::null())
}

pub(super) extern "C-unwind" fn reovim_command_restart_job(
    argv: *mut *mut u8,
    path: *const u8,
    env: *mut c_void,
    forward: bool,
    status: *mut i64,
) -> *mut c_void {
    let on_out = empty_callback_reader();
    let mut on_err = empty_callback_reader();
    on_err.forward_error = forward;
    let on_exit = empty_callback();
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

pub(super) fn reovim_command_execution_ask() -> i32 {
    // SAFETY: Static prompt on the editor main thread.
    unsafe { ask_yesno(s(c"Backwards range given, OK to swap")) }
}

pub(super) fn reovim_commandline_source_name() -> *mut u8 {
    exestack_top().map_or(ptr::null_mut(), |entry| entry.name)
}

pub(super) fn reovim_commandline_source_line() -> *mut i32 {
    exestack_top_line_ptr()
}

pub(super) fn reovim_commandline_has_ui() -> bool {
    has_ui_capability(UiCapability::Cmdline)
}

pub(super) extern "C-unwind" fn reovim_commandline_debug(text: *const u8) {
    // SAFETY: Caller passes a valid NUL-terminated debug command string on the editor thread.
    unsafe {
        do_debug(text.cast_mut());
    }
}

// ---------------------------------------------------------------------------
// Offset / ID / skip-flag tables for the 23 host structs
// ---------------------------------------------------------------------------

pub(super) static reovim_ex_argument_ids: [i32; 11] =
    [205, 382, 410, 415, 344, 197, 151, 135, 139, 138, 136];
pub(super) static reovim_ex_lookup_ids: [i32; 3] = [556, 548, 278];
pub(super) static reovim_ex_range_ids: [i32; 5] = [527, 59, 243, 119, 122];
pub(super) static reovim_ex_operation_ids: [i32; 18] = [
    546, 109, 553, 304, 549, 210, 272, 410, 134, 6, 5, 1, 2, 5, 4, 1, 2, 1,
];
pub(super) static reovim_ex_navigation_ids: [i32; 19] = [
    25, 42, 79, 311, 181, 459, 461, 458, 466, 460, 464, 465, 463, 454, 0, 2, -13821, 10, 462,
];
static reovim_ex_setting_files: SyncStrings<6> = SyncStrings([
    cstr_mut_ptr(c"filetype.lua filetype.vim"),
    cstr_mut_ptr(c"ftplugin.vim"),
    cstr_mut_ptr(c"indent.vim"),
    cstr_mut_ptr(c"ftplugof.vim"),
    cstr_mut_ptr(c"indoff.vim"),
    cstr_mut_ptr(c"ftoff.vim"),
]);
static reovim_ex_setting_ids: [i32; 2] = [57, 35];
pub(super) static reovim_ex_display_ids: [i32; 6] = [432, 434, 50, 40, 20, 105];
static reovim_ex_feature_ids: [i32; 3] = [17, 166, 165];
pub(super) static reovim_ex_file_ids: [i32; 8] = [381, 375, 148, 23, 24, 133, 1, 10];
static reovim_directory_ids: [i32; 5] = [448, 449, 225, 226, 0];
pub(super) static reovim_lifecycle_ids: [i32; 7] = [128, 105, 91, 47, -14845, -15101, 128];
static reovim_filename_ids: [i32; 38] = [
    172, 239, 173, 240, 274, 248, 3, 3, 7, 2, -1, 5, 1, 2, 3, 510, 267, 511, 268, 8192, 8, 2048,
    554, 363, 0, 43, 184, 98, 548, 471, 16, 2065, 256, 2, 2, 99, 2, 1,
];
static reovim_normal_command_ids: [i32; 23] = [
    101, 3, 128, 128, 254, 88, -1, 0, 10, 1, 2, 54, 2048, 4096, 140, 141, 1, 159, 143, 145, 146,
    147, 5,
];
static reovim_ui_command_ids: [i32; 3] = [4, 1, 23];
static reovim_dispatch_ids: [i32; 26] = [
    1, 2, 8, 4, 16, 318, 1281, 6, 8, 32768, 25, 42, 41, 65536, 488, 1048576, 344, 197, 524288,
    16777216, 75, 133, 154, CMD_SIZE, 64, 0,
];
static reovim_parser_ids: [i32; 40] = [
    128, 64, 64, 16, 128, 512, 256, 4096, 1024, 4, 32, 2048, 16, 8192, 1, 2, 4, 8, 2, 8, 1,
    CMD_SIZE, 1, 548, 360, 256, 2, 32, 8, 1, 0, 2147483647, 1024, 32, 12, 1, 0, -1, 1, 6,
];
static reovim_editing_ids: [i32; 34] = [
    3, 532, 1, 4, 16, 79, 128, 1, 1, 40, 1, 508, 509, 291, 462, 456, 517, 1, 1, 8, 420, 519, 442,
    148, 24, 23, 4, 16, 32, 256, 457, 403, 116, 2,
];
pub(super) static reovim_command_restart_ids: [i32; 7] = [4, 1, 6, 5, 2, 128, 105];
pub(super) static reovim_command_execution_ids: [i32; 16] = [
    1, 344, 197, 75, 133, 154, 548, 522, 503, 360, 551, 553, 471, 170, 504, 29,
];

const fn build_skip_flags() -> [u8; CMD_SIZE as usize] {
    let mut flags = [0u8; CMD_SIZE as usize];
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

static reovim_filename_getters: [Option<CompleteGetter>; 4] = [
    Some(get_fileformat_name),
    Some(get_encoding_name),
    Some(reovim_cmd_get_bad_name),
    Some(reovim_cmd_get_argopt_name),
];

// ---------------------------------------------------------------------------
// Sync impls & the 23 exported `reovim_*_host` tables
// ---------------------------------------------------------------------------

pub(crate) mod line_native {
    use super::*;
    pub(crate) fn stack() -> *mut GArray {
        exestack.get()
    }
    pub(crate) const STACK_ENTRY_SIZE: usize = 32;
    pub(crate) const STACK_LINE_OFFSET: usize = 0;
    pub(crate) fn key_typed() -> *mut bool {
        crate::startup::globals_retired::KeyTyped
            .get()
            .cast::<bool>()
    }
    pub(crate) fn loop_getter() -> *const c_void {
        get_loop_line as *const c_void
    }
}

/// Former `SettingHost` callback and scalar fields, called or read directly at their use sites.
pub(crate) mod setting_native {
    use super::*;
    /// Former `SettingHost.did_filetype_offset`.
    pub(crate) const DID_FILETYPE_OFFSET: usize = 7742;
    /// Former `SettingHost.runtime_flags` (`DIP_ALL`).
    pub(crate) const RUNTIME_FLAGS: i32 = 1;
    /// Former `SettingHost.evaluate`.
    pub(crate) use super::eval_to_string as evaluate;
    /// Former `SettingHost.kind`.
    pub(crate) fn kind(kind: *const u8) {
        // SAFETY: `msg_ext_set_kind` accepts a NUL-terminated kind string on the editor thread.
        unsafe { msg_ext_set_kind(kind) }
    }
    #[inline(always)]
    pub(crate) fn detect() -> *mut i32 {
        filetype_detect_ptr()
    }
    #[inline(always)]
    pub(crate) fn plugin() -> *mut i32 {
        filetype_plugin_ptr()
    }
    #[inline(always)]
    pub(crate) fn indent() -> *mut i32 {
        filetype_indent_ptr()
    }
    #[inline(always)]
    pub(crate) fn files() -> *const *mut u8 {
        reovim_ex_setting_files.0.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn search_highlight() -> *const i32 {
        crate::startup::globals_retired::p_hls
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn ids() -> *const i32 {
        reovim_ex_setting_ids.as_ptr()
    }
    pub(crate) fn id(i: usize) -> i32 {
        reovim_ex_setting_ids[i]
    }
}

#[inline]
fn cmdmod_field_ptr(offset: usize) -> *const i32 {
    crate::startup::globals_retired::cmdmod
        .get()
        .cast_const()
        .cast::<u8>()
        .wrapping_add(offset)
        .cast()
}

pub(crate) mod feature_native {
    use super::*;
    pub(crate) fn ids() -> *const i32 {
        reovim_ex_feature_ids.as_ptr()
    }
    pub(crate) fn id(i: usize) -> i32 {
        reovim_ex_feature_ids[i]
    }
    pub(crate) fn secure() -> *mut i32 {
        crate::startup::globals_retired::secure.get().cast::<i32>()
    }
    pub(crate) fn split_tab() -> *const i32 {
        cmdmod_field_ptr(core::mem::offset_of!(NativeModifiers, tab))
    }
    pub(crate) fn postponed_flags() -> *mut i32 {
        crate::startup::globals_retired::postponed_split_flags
            .get()
            .cast::<i32>()
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn find(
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

pub(crate) mod directory_native {
    #[allow(dead_code)]
    pub(crate) use super::os_dirname as dirname;
    use super::*;
    pub(crate) fn ids() -> *const i32 {
        reovim_directory_ids.as_ptr()
    }
    pub(crate) fn id(i: usize) -> i32 {
        reovim_directory_ids[i]
    }
    pub(crate) fn name() -> *mut u8 {
        crate::startup::globals_retired::NameBuff.get().cast::<u8>()
    }
    pub(crate) const CAPACITY: usize = MAXPATHL;
    pub(crate) fn previous() -> *mut *mut u8 {
        prev_dir_ptr()
    }
    pub(crate) fn global() -> *mut *mut u8 {
        crate::startup::globals_retired::globaldir
            .get()
            .cast::<*mut u8>()
    }
    pub(crate) fn reason() -> *mut *mut u8 {
        crate::startup::globals_retired::last_chdir_reason
            .get()
            .cast::<*mut u8>()
    }
    pub(crate) fn home() -> *const i32 {
        crate::startup::globals_retired::p_cdh
            .get()
            .cast_const()
            .cast::<i32>()
    }
    pub(crate) fn verbose() -> *const i64 {
        crate::startup::globals_retired::p_verbose
            .get()
            .cast_const()
            .cast::<i64>()
    }
    pub(crate) fn key_typed() -> *const bool {
        crate::startup::globals_retired::KeyTyped
            .get()
            .cast_const()
            .cast::<bool>()
    }
    pub(crate) fn cpoptions() -> *const *mut u8 {
        crate::startup::globals_retired::p_cpo
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) const NO_SYMLINKS: u8 = 126; // CPO_NOSYMLINKS
    pub(crate) fn chdir(dir: *mut u8) -> i32 {
        // SAFETY: `vim_chdir` accepts a NUL-terminated path string on the editor main thread.
        unsafe { vim_chdir(dir) }
    }
    pub(crate) fn shorten(force: i32) {
        // SAFETY: Main-thread filename shortening via `shorten_fnames`.
        unsafe { shorten_fnames(force) }
    }
}

/// Former `FilenameHost` fields, read directly from the Native globals and callbacks they named.
pub mod filename_native {
    use super::*;
    use crate::value::Callback as ValueCallback;
    pub(crate) fn ids() -> *const i32 {
        reovim_filename_ids.as_ptr()
    }
    pub(crate) fn id(i: usize) -> i32 {
        reovim_filename_ids[i]
    }
    pub(crate) fn dollar_command() -> *mut u8 {
        super::dollar_command_ptr()
    }
    pub(crate) fn io() -> *mut u8 {
        crate::startup::globals_retired::IObuff.get().cast::<u8>()
    }
    pub(crate) const IO_SIZE: usize = IOSIZE;
    pub(crate) fn name() -> *mut u8 {
        crate::startup::globals_retired::NameBuff.get().cast::<u8>()
    }
    pub(crate) const PATH_SIZE: usize = MAXPATHL;
    #[cfg(windows)]
    pub(crate) fn escape_chars() -> *const *mut u8 {
        filename_nobslash_ptr()
    }
    #[cfg(not(windows))]
    pub(crate) fn escape_chars() -> *const *mut u8 {
        crate::startup::globals_retired::escape_chars
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) fn cpoptions() -> *const *mut u8 {
        crate::startup::globals_retired::p_cpo
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) fn wildcard_ignore_case() -> *const i32 {
        crate::startup::globals_retired::p_wic
            .get()
            .cast_const()
            .cast::<i32>()
    }
    pub(crate) fn grep_program() -> *const *mut u8 {
        crate::startup::globals_retired::p_gp
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) fn make_program() -> *const *mut u8 {
        crate::startup::globals_retired::p_mp
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) fn context() -> *mut ScriptContext {
        crate::startup::globals_retired::current_sctx
            .get()
            .cast::<ScriptContext>()
    }
    pub(crate) fn textlock() -> *mut i32 {
        crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>()
    }
    pub(crate) fn find_option() -> *const *mut u8 {
        crate::startup::globals_retired::p_ffu
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) fn find_callback() -> *mut ValueCallback {
        ffu_cb_ptr().cast()
    }
    pub(crate) fn autocmd_name() -> *const *mut u8 {
        crate::startup::globals_retired::autocmd_fname
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) fn autocmd_match() -> *const *mut u8 {
        crate::startup::globals_retired::autocmd_match
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) fn complete_getters() -> *const Option<CompleteGetter> {
        reovim_filename_getters.as_ptr()
    }
    pub(crate) fn grep_internal(cmdidx: i32) -> i32 {
        // SAFETY: Main-thread quickfix grep command dispatch.
        unsafe { super::grep_internal(cmdidx) }
    }
    pub unsafe fn error(text: *const u8) -> bool {
        // SAFETY: Caller passes a valid NUL-terminated error message on the editor main thread.
        unsafe { emsg(text) }
    }
    pub(crate) fn cursor_filename(options: i32, count: i32, lnum: *mut i32) -> *mut u8 {
        // SAFETY: `file_name_at_cursor` runs on the editor main thread with valid `lnum` out-ptr.
        unsafe { file_name_at_cursor(options, count, lnum) }
    }
    pub(crate) use super::reovim_filename_source_name as sourcing_name;
    pub(crate) fn modify(
        src: *mut u8,
        tilde: bool,
        used: *mut usize,
        result: *mut *mut u8,
        owned: *mut *mut u8,
        length: *mut usize,
    ) -> i32 {
        // SAFETY: `modify_fname` runs on the editor main thread with valid output pointers.
        unsafe { modify_fname(src, tilde, used, result, owned, length) }
    }
    pub(crate) fn callback_call(
        callback: *mut ValueCallback,
        argc: i32,
        argv: *mut Value,
        result: *mut Value,
    ) -> bool {
        // SAFETY: `callback_call` invokes a live callback on the editor main thread.
        unsafe { super::callback_call(callback.cast(), argc, argv.cast(), result.cast()) }
    }
    pub(crate) fn set_callback(option: *mut u8, callback: *mut ValueCallback) -> i32 {
        // SAFETY: `option_set_callback_func` updates an option callback on the editor thread.
        unsafe { option_set_callback_func(option, callback) }
    }
    pub(crate) fn free_callback(callback: *mut ValueCallback) {
        // SAFETY: `callback_free` releases a live callback on the editor main thread.
        unsafe { callback_free(callback) }
    }
    pub(crate) fn reference(
        callback: *mut ValueCallback,
        copy: i32,
        ht_stack: *mut c_void,
        list_stack: *mut c_void,
    ) -> bool {
        // SAFETY: `set_ref_in_callback` marks GC references on the editor main thread.
        unsafe { set_ref_in_callback(callback.cast(), copy, ht_stack, list_stack) }
    }
}

/// Former `NormalCommandHost` fields, read directly from the Native globals they named.
pub mod normal_native {
    use super::*;
    #[inline]
    pub(crate) fn ids() -> *const i32 {
        reovim_normal_command_ids.as_ptr()
    }
    pub(crate) fn id(i: usize) -> i32 {
        reovim_normal_command_ids[i]
    }
    #[inline]
    pub(crate) fn state() -> *mut i32 {
        crate::startup::globals_retired::State.get().cast::<i32>()
    }
    #[inline]
    pub(crate) fn finish() -> *mut bool {
        crate::startup::globals_retired::finish_op
            .get()
            .cast::<bool>()
    }
    #[inline]
    pub(crate) fn type_buffer() -> *const crate::value::abi_types::TypeBuffer {
        (crate::startup::globals_retired::typebuf
            .get()
            .cast_const()
            .cast::<u8>())
        .cast()
    }
    #[inline]
    pub(crate) fn from_register() -> *mut bool {
        crate::startup::globals_retired::exec_from_reg
            .get()
            .cast::<bool>()
    }
    #[inline]
    pub(crate) fn maximum_depth() -> *const i64 {
        crate::startup::globals_retired::p_mmd
            .get()
            .cast_const()
            .cast::<i64>()
    }
    #[inline]
    pub(crate) fn postponed_flags() -> *mut i32 {
        crate::startup::globals_retired::postponed_split_flags
            .get()
            .cast::<i32>()
    }
    #[inline]
    pub(crate) fn modifier_split() -> *const i32 {
        cmdmod_field_ptr(core::mem::offset_of!(NativeModifiers, split))
    }
    #[inline]
    pub(crate) fn modifier_tab() -> *const i32 {
        cmdmod_field_ptr(core::mem::offset_of!(NativeModifiers, tab))
    }
    #[inline]
    pub(crate) fn check_stack() -> *mut bool {
        crate::startup::globals_retired::check_cstack
            .get()
            .cast::<bool>()
    }
    #[inline]
    pub(crate) fn save_typeahead(saved: *mut crate::value::abi_types::SavedTypeahead) {
        super::save_typeahead(saved.cast())
    }
    #[inline]
    pub(crate) fn restore_typeahead(saved: *mut crate::value::abi_types::SavedTypeahead) {
        super::restore_typeahead(saved.cast())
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
    pub(crate) fn ids() -> *const i32 {
        reovim_ui_command_ids.as_ptr()
    }
    pub(crate) fn id(i: usize) -> i32 {
        reovim_ui_command_ids[i]
    }
    pub(crate) fn current_ui() -> *const u64 {
        crate::startup::globals_retired::current_ui
            .get()
            .cast_const()
            .cast::<u64>()
    }
    pub(crate) fn exiting() -> *mut bool {
        crate::startup::globals_retired::exiting
            .get()
            .cast::<bool>()
    }
    pub(crate) fn modifiers() -> *mut c_void {
        (crate::startup::globals_retired::cmdmod
            .get()
            .cast::<NativeModifiers>())
        .cast()
    }
    pub(crate) fn modifier_tab() -> *const i32 {
        cmdmod_field_ptr(core::mem::offset_of!(NativeModifiers, tab))
    }
    pub(crate) fn modifier_split() -> *const i32 {
        cmdmod_field_ptr(core::mem::offset_of!(NativeModifiers, split))
    }
    pub(crate) fn runtimepath() -> *const *mut u8 {
        crate::startup::globals_retired::p_rtp
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    pub(crate) fn last_tab() -> *const *mut c_void {
        crate::startup::globals_retired::lastused_tabpage
            .get()
            .cast_const()
            .cast::<*mut c_void>()
    }
    pub(crate) fn interrupted() -> *const bool {
        crate::startup::globals_retired::got_int
            .get()
            .cast_const()
            .cast::<bool>()
    }
    pub(crate) fn detach(channel: u64, force: bool, error: *mut ApiError) {
        // SAFETY: `nvim__chan_set_detach` runs on the editor main thread with valid `error`.
        unsafe { reovim_api_direct_nvim__chan_set_detach(channel, force, error) }
    }
    pub(crate) fn kind(kind: *const u8) {
        super::setting_native::kind(kind);
    }
    pub(crate) fn home_replace(
        buffer: *const c_void,
        source: *const u8,
        destination: *mut u8,
        size: usize,
        one: bool,
    ) -> usize {
        super::home_replace(buffer, source, destination, size, one)
    }
}

/// Former `DispatchHost` fields, read directly from the Native globals they named.
pub mod dispatch_native {
    use super::*;
    #[inline]
    pub(crate) fn modifiers() -> *mut NativeModifiers {
        crate::startup::globals_retired::cmdmod
            .get()
            .cast::<NativeModifiers>()
    }
    #[inline]
    pub(crate) fn id(i: usize) -> i32 {
        reovim_dispatch_ids[i]
    }
    #[inline]
    pub(crate) fn sandbox() -> *mut i32 {
        crate::startup::globals_retired::sandbox.get().cast::<i32>()
    }
    #[inline]
    pub(crate) fn verbose() -> *mut i64 {
        crate::startup::globals_retired::p_verbose
            .get()
            .cast::<i64>()
    }
    #[inline]
    pub(crate) fn error_silent() -> *mut i32 {
        crate::startup::globals_retired::emsg_silent
            .get()
            .cast::<i32>()
    }
    #[inline]
    pub(crate) fn errors() -> *const i32 {
        crate::startup::globals_retired::did_emsg
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline]
    pub(crate) fn eventignore() -> *const *mut u8 {
        crate::startup::globals_retired::p_ei
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
    #[inline]
    pub(crate) fn exmode_plus() -> *mut u8 {
        super::exmode_plus_ptr()
    }
    pub(crate) use super::cmdpreview_get_bufnr as preview_buffer;
    pub(crate) use super::curbuf_locked as buffer_locked;
    pub(crate) use super::text_locked;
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
        ex_pressedreturn_ptr()
    }
    pub(crate) fn ex_getter() -> *const c_void {
        getexline as *const c_void
    }
    pub(crate) use super::mark_check;
    pub(crate) const MARK_LINE_OFFSET: usize = 0;
    pub(crate) use super::check_cursor;
    pub(crate) use super::mark_get;
    pub(crate) const MARK_NUMBER_OFFSET: usize = 12;
    pub(crate) use super::msg as message;
    pub(crate) use super::skip_regexp;
}

pub(crate) mod editing_native {
    use super::*;
    #[inline]
    pub(crate) fn id(index: usize) -> i32 {
        reovim_editing_ids[index]
    }
    #[inline]
    pub(crate) fn pressed_return() -> *mut bool {
        ex_pressedreturn_ptr()
    }
    #[inline]
    pub(crate) fn message_row() -> *mut i32 {
        crate::startup::globals_retired::msg_row.get().cast::<i32>()
    }
    #[inline]
    pub(crate) fn command_row() -> *mut i32 {
        crate::startup::globals_retired::cmdline_row
            .get()
            .cast::<i32>()
    }
    #[inline]
    pub(crate) fn ex_getter() -> Option<Getter> {
        Some(getexline)
    }
    pub(crate) fn can_set_buffer(forceit: i32) -> bool {
        check_can_set_curbuf_forceit(forceit)
    }
    pub(crate) fn leave_cmdline() {
        // SAFETY: Main-thread UI cmdline block leave notification.
        unsafe { ui_ext_cmdline_block_leave() }
    }
    pub(crate) use super::win_split as split;
}

/// Former `CommandlineHost` fields, read directly from Native globals/callbacks.
pub(crate) mod commandline_native {
    use super::*;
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
        commandline_recursive_ptr()
    }
    #[inline]
    pub(crate) fn interrupted() -> *mut bool {
        crate::startup::globals_retired::got_int
            .get()
            .cast::<bool>()
    }
    #[inline]
    pub(crate) fn redraw_disabled() -> *mut i32 {
        crate::startup::globals_retired::RedrawingDisabled
            .get()
            .cast::<i32>()
    }
    #[inline]
    pub(crate) fn no_wait() -> *mut i32 {
        crate::startup::globals_retired::no_wait_return
            .get()
            .cast::<i32>()
    }
    #[inline]
    pub(crate) fn need_wait() -> *mut bool {
        crate::startup::globals_retired::need_wait_return
            .get()
            .cast::<bool>()
    }
    #[inline]
    pub(crate) fn repeat() -> *mut *mut u8 {
        crate::startup::globals_retired::repeat_cmdline
            .get()
            .cast::<*mut u8>()
    }
    #[inline]
    pub(crate) fn last() -> *mut *mut u8 {
        crate::startup::globals_retired::last_cmdline
            .get()
            .cast::<*mut u8>()
    }
    #[inline]
    pub(crate) fn new_last() -> *mut *mut u8 {
        crate::startup::globals_retired::new_last_cmdline
            .get()
            .cast::<*mut u8>()
    }
    #[inline]
    pub(crate) fn find_breakpoint(file: bool, name: *const u8, line: i32) -> i32 {
        // SAFETY: `dbg_find_breakpoint` accepts a NUL-terminated name on the editor main thread.
        unsafe { dbg_find_breakpoint(file, name.cast_mut(), line) }
    }
    #[inline]
    pub(crate) fn breakpoint(name: *const u8, line: i32) {
        dbg_breakpoint(name.cast_mut(), line);
    }
    pub(crate) use crate::message::reovim_wait_return as wait_return;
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

use crate::command::arguments::reovim_cmd_get_bad_opt;
use crate::command::lines::{reovim_cmd_getline_cookie, reovim_cmd_getline_equal};
use crate::command::lookup::{
    reovim_cmd_exists, reovim_cmd_find_ex_command, reovim_cmd_fullcommand,
};
use crate::command::normal::{reovim_restore_current_state, reovim_save_current_state};
use crate::command::parser::reovim_verify_command;
use crate::command::ranges::{
    reovim_cmd_all_range, reovim_cmd_default_range, reovim_cmd_invalid_range,
    reovim_cmd_set_address, reovim_cmd_set_count,
};
use crate::command::redirection::reovim_cmd_dialog_message;
use crate::completion::retired::ExpandOne;
use crate::completion::user::reovim_ends_excmd;
pub(super) use crate::event::multiqueue::entry_multiqueue_process_events as multiqueue_process_events;
pub(super) use crate::event::rpc_channel::retired::rpc_send_call;
pub(super) use crate::fold::retired::entry_foldCreate as foldCreate;
pub(super) use crate::fold::retired::entry_foldManualAllowed as foldManualAllowed;
pub(super) use crate::fold::retired::entry_opFoldRange as opFoldRange;
pub(super) use crate::options::option_retired::c_get_findfunc as get_findfunc;
pub(super) use crate::options::option_retired::c_get_option_sctx as get_option_sctx;
pub(super) use crate::options::option_retired::c_get_scrolloff_value as get_scrolloff_value;
pub(super) use crate::paths::file_search::find_file_in_path;
pub(super) use crate::paths::retired::entry_path_fnamecmp as path_fnamecmp;
pub(super) use crate::paths::retired::entry_path_has_wildcard as path_has_wildcard;
pub(super) use crate::paths::retired::entry_path_try_shorten_fname as path_try_shorten_fname;
pub(super) use crate::paths::retired::entry_pathcmp as pathcmp;
pub(super) use crate::regex::entry_vim_regcomp as vim_regcomp;
pub(super) use crate::storage::change::retired::deleted_lines_mark;
pub(super) use crate::storage::undo::retired::entry_u_clearline as u_clearline;
pub(super) use crate::storage::undo::retired::entry_u_compute_hash as u_compute_hash;
pub(super) use crate::storage::undo::retired::entry_u_read_undo as u_read_undo;
pub(super) use crate::storage::undo::retired::entry_u_save as u_save;
pub(super) use crate::storage::undo::retired::entry_u_savedel as u_savedel;
pub(super) use crate::storage::undo::retired::entry_u_undo_and_forget as u_undo_and_forget;
pub(super) use crate::storage::undo::retired::entry_undo_time as undo_time;
pub(super) use crate::upcalls::ex_lua;
use crate::upcalls::nlua_exec;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_moved as check_cursor_moved;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_cursor_correct as cursor_correct;
pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_cursor_valid as cursor_valid;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_m_win_fill as plines_m_win_fill;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_scrolldown as scrolldown;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_scrollup as scrollup;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_update_curswant as update_curswant;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_checkpcmark as checkpcmark;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_get_visual as mark_get_visual;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_move_to as mark_move_to;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_setmark as setmark;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_op_shift as op_shift;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_nm_do_check_scrollbind as do_check_scrollbind;
pub use crate::upcalls_l5_input::reovim_upcall_l5i_nm_end_visual_mode as end_visual_mode;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_nm_find_ident_under_cursor as find_ident_under_cursor;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_nm_get_vtopline as get_vtopline;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_nm_normal_enter as normal_enter;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_reg_valid_yank as valid_yank_reg;
pub(super) use crate::upcalls_l5_input::{
    reovim_upcall_l5i_reg_do_execreg as do_execreg, reovim_upcall_l5i_reg_do_put as do_put,
    reovim_upcall_l5i_reg_op_yank as op_yank, reovim_upcall_l5i_reg_set_expr_line as set_expr_line,
    reovim_upcall_l5i_reg_write_contents as write_reg_contents,
};
pub(super) use crate::upcalls_l6_grid::reovim_upcall_l6g_stl_draw_tabline as draw_tabline;
use crate::value::expression::evaluator::debugger::retired::entry_dbg_find_breakpoint as dbg_find_breakpoint;
use crate::value::expression::evaluator::debugger::retired::entry_do_debug as do_debug;
pub(super) use crate::value::expression::evaluator::retired::get_copyID;
pub(super) use crate::value::expression::evaluator::retired::skip_expr;
pub(super) use crate::value::expression::text::retired::entry_backslash_halve as backslash_halve;
use crate::value::mbyte::retired::utf8len_tab;
pub(super) use crate::value::window::retired::win_new_tabpage;

// ---------------------------------------------------------------------------
// Exported C entry points (re-exports + thin ABI wrappers)
// ---------------------------------------------------------------------------

pub use crate::command::arguments::{
    reovim_cmd_check_nextcmd as check_nextcmd, reovim_cmd_checkforcmd as checkforcmd,
    reovim_cmd_find_nextcmd as find_nextcmd, reovim_cmd_getargcmd as getargcmd,
    reovim_cmd_skip_arg as skip_cmd_arg,
};
pub use crate::command::commandline::reovim_do_cmdline as do_cmdline;
pub use crate::command::directories::{
    reovim_cmd_change_directory as changedir_func, reovim_cmd_free_directories as free_cd_dir,
};
pub use crate::command::dispatch::{
    reovim_apply_cmdmod as apply_cmdmod, reovim_execute_cmd as execute_cmd,
    reovim_undo_cmdmod as undo_cmdmod,
};
pub use crate::command::display::reovim_update_topline_cursor as update_topline_cursor;
pub use crate::command::editing::{
    reovim_do_exedit as do_exedit, reovim_do_exmode as do_exmode,
    reovim_ex_window_close as ex_win_close,
};
pub use crate::command::filename::{
    reovim_cmdline_variable as find_cmdline_var, reovim_eval_filename as eval_vars,
    reovim_expand_argopt as expand_argopt, reovim_expand_filename as expand_filename,
    reovim_expand_findfunc as expand_findfunc, reovim_expand_sfile as expand_sfile,
    reovim_free_findfunc as free_findfunc_option, reovim_ref_findfunc as set_ref_in_findfunc,
};
pub use crate::command::files::{
    reovim_get_pressedreturn as get_pressedreturn, reovim_set_pressedreturn as set_pressedreturn,
};
pub use crate::command::lifecycle::reovim_cmd_expression_locked as expr_map_locked;
use crate::command::lines::reovim_cmd_loop_line as get_loop_line;
pub use crate::command::lookup::{
    reovim_cmd_get_argt as excmd_get_argt, reovim_cmd_get_cmdidx as excmd_get_cmdidx,
    reovim_cmd_get_name as get_command_name,
};
pub use crate::command::normal::{
    reovim_execute_normal_command as exec_normal_cmd, reovim_handle_did_throw as handle_did_throw,
};
pub(crate) use crate::command::operations::reovim_ex_submagic_preview as ex_submagic_preview;
pub use crate::command::parser::{
    reovim_get_address as get_address, reovim_parse_address as parse_cmd_address,
    reovim_parse_modifiers as parse_command_modifiers,
};
pub use crate::command::redirection::{
    reovim_cmd_dialog_message as dialog_msg, reovim_cmd_mkdir as vim_mkdir_emsg,
    reovim_cmd_open_output as open_exfile,
};
pub use crate::command::services::reovim_do_cmdline_cmd as do_cmdline_cmd;
pub use crate::command::settings::{
    reovim_filetype_maybe_enable as filetype_maybe_enable,
    reovim_filetype_plugin_enable as filetype_plugin_enable,
    reovim_set_no_hlsearch as set_no_hlsearch,
};

const _: () = assert!(core::mem::size_of::<Exarg>() == 192);
const _: () = assert!(core::mem::align_of::<Exarg>() == 8);

pub extern "C-unwind" fn cmd_exists(name: *const u8) -> i32 {
    let mut ea = empty_exarg();
    reovim_cmd_exists(name, (&raw mut ea).cast())
}
#[unsafe(no_mangle)]
pub extern "C-unwind" fn f_fullcommand(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: EvalFuncData,
) {
    let mut ea = empty_exarg();
    reovim_cmd_fullcommand(argvars, rettv, (&raw mut ea).cast());
}
#[unsafe(no_mangle)]
pub extern "C-unwind" fn did_set_findfunc(args: *mut c_void) -> *const u8 {
    reovim_set_findfunc(args)
}
pub extern "C-unwind" fn save_current_state(sst: *mut c_void) -> bool {
    reovim_save_current_state(sst.cast())
}
pub extern "C-unwind" fn restore_current_state(sst: *mut c_void) {
    reovim_restore_current_state(sst.cast());
}

// ---------------------------------------------------------------------------
// Exported `ex_*` command handlers (referenced by `cmdnames[]` or C callers)
// ---------------------------------------------------------------------------

macro_rules! ex_cmd {
    ($name:ident, $target:path) => {
        #[unsafe(no_mangle)]
        pub extern "C-unwind" fn $name(eap: *mut Exarg) {
            $target(eap)
        }
    };
}

ex_cmd!(ex_ni, super::settings::reovim_ex_ni);
ex_cmd!(ex_script_ni, super::settings::reovim_ex_script_ni);
ex_cmd!(ex_splitview, crate::command::editing::reovim_ex_splitview);
ex_cmd!(ex_cd, crate::command::directories::reovim_ex_cd);
ex_cmd!(ex_may_print, super::operations::reovim_ex_may_print);
ex_cmd!(ex_autocmd, crate::command::features::reovim_ex_autocmd);
ex_cmd!(ex_doautocmd, crate::command::features::reovim_ex_doautocmd);
ex_cmd!(ex_bunload, super::navigation::reovim_ex_bunload);
ex_cmd!(ex_buffer, super::navigation::reovim_ex_do_buffer);
ex_cmd!(ex_bmodified, super::navigation::reovim_ex_bmodified);
ex_cmd!(ex_bnext, super::navigation::reovim_ex_bnext);
ex_cmd!(ex_bprevious, super::navigation::reovim_ex_bprevious);
ex_cmd!(ex_brewind, super::navigation::reovim_ex_brewind);
ex_cmd!(ex_blast, super::navigation::reovim_ex_blast);
ex_cmd!(ex_colorscheme, super::settings::reovim_ex_colorscheme);
ex_cmd!(ex_highlight, super::settings::reovim_ex_highlight);
ex_cmd!(ex_quit, crate::command::editing::reovim_ex_quit);
ex_cmd!(ex_cquit, crate::command::ui::reovim_ex_cquit);
ex_cmd!(ex_quitall, crate::command::editing::reovim_ex_quitall);
ex_cmd!(ex_restart, crate::command::restart::reovim_ex_restart);
ex_cmd!(ex_close, super::navigation::reovim_ex_close);
ex_cmd!(ex_pclose, super::navigation::reovim_ex_pclose);
ex_cmd!(ex_tabclose, super::navigation::reovim_ex_tabclose);
ex_cmd!(ex_tabonly, super::navigation::reovim_ex_tabonly);
ex_cmd!(ex_only, super::navigation::reovim_ex_only);
ex_cmd!(ex_hide, super::navigation::reovim_ex_hide);
ex_cmd!(ex_stop, super::lifecycle::reovim_ex_stop);
ex_cmd!(ex_exit, crate::command::editing::reovim_ex_exit);
ex_cmd!(ex_print, super::operations::reovim_ex_print);
ex_cmd!(ex_goto, super::services::reovim_ex_goto);
ex_cmd!(ex_preserve, super::services::reovim_ex_preserve);
ex_cmd!(ex_recover, super::files::reovim_ex_recover);
ex_cmd!(ex_wrongmodifier, super::settings::reovim_ex_wrongmodifier);
ex_cmd!(ex_tabnext, super::navigation::reovim_ex_tabnext);
ex_cmd!(ex_tabmove, super::navigation::reovim_ex_tabmove);
ex_cmd!(ex_detach, crate::command::ui::reovim_ex_detach);
ex_cmd!(ex_connect, crate::command::ui::reovim_ex_connect);
ex_cmd!(ex_mode, super::display::reovim_ex_mode);
ex_cmd!(ex_resize, super::navigation::reovim_ex_resize);
ex_cmd!(ex_find, crate::command::editing::reovim_ex_find);
ex_cmd!(ex_edit, super::files::reovim_ex_edit);
ex_cmd!(ex_nogui, crate::command::ui::reovim_ex_nogui);
ex_cmd!(ex_popup, super::services::reovim_ex_popup);
ex_cmd!(ex_swapname, super::files::reovim_ex_swapname);
ex_cmd!(ex_read, super::files::reovim_ex_read);
ex_cmd!(ex_pwd, crate::command::directories::reovim_ex_pwd);
ex_cmd!(ex_equal, super::operations::reovim_ex_equal);
ex_cmd!(ex_sleep, super::lifecycle::reovim_ex_sleep);
ex_cmd!(ex_winsize, super::navigation::reovim_ex_winsize);
ex_cmd!(ex_wincmd, crate::command::normal::reovim_ex_wincmd);
ex_cmd!(ex_operators, super::operations::reovim_ex_operators);
ex_cmd!(ex_put, super::operations::reovim_ex_put);
ex_cmd!(ex_iput, super::operations::reovim_ex_iput);
ex_cmd!(ex_copymove, super::operations::reovim_ex_copymove);
ex_cmd!(ex_submagic, super::operations::reovim_ex_submagic);
ex_cmd!(ex_join, super::operations::reovim_ex_join);
ex_cmd!(ex_at, crate::command::normal::reovim_ex_at);
ex_cmd!(ex_bang, super::services::reovim_ex_bang);
ex_cmd!(ex_undo, super::operations::reovim_ex_undo);
ex_cmd!(ex_wundo, super::operations::reovim_ex_wundo);
ex_cmd!(ex_rundo, super::operations::reovim_ex_rundo);
ex_cmd!(ex_redo, super::services::reovim_ex_redo);
ex_cmd!(ex_later, super::operations::reovim_ex_later);
ex_cmd!(ex_redir, crate::command::redirection::reovim_ex_redir);
ex_cmd!(ex_redraw, super::display::reovim_ex_redraw);
ex_cmd!(ex_redrawstatus, super::display::reovim_ex_redrawstatus);
ex_cmd!(ex_redrawtabline, super::display::reovim_ex_redrawtabline);
ex_cmd!(ex_mark, super::operations::reovim_ex_mark);
ex_cmd!(ex_normal, crate::command::normal::reovim_ex_normal);
ex_cmd!(ex_startinsert, super::display::reovim_ex_startinsert);
ex_cmd!(ex_stopinsert, super::display::reovim_ex_stopinsert);
ex_cmd!(ex_checkpath, crate::command::features::reovim_ex_checkpath);
ex_cmd!(ex_psearch, crate::command::features::reovim_ex_psearch);
ex_cmd!(ex_findpat, crate::command::features::reovim_ex_findpat);
ex_cmd!(ex_ptag, crate::command::features::reovim_ex_ptag);
ex_cmd!(ex_pedit, crate::command::editing::reovim_ex_preview_edit);
ex_cmd!(ex_pbuffer, super::navigation::reovim_ex_pbuffer);
ex_cmd!(ex_stag, crate::command::features::reovim_ex_stag);
ex_cmd!(ex_tag, crate::command::features::reovim_ex_tag);
ex_cmd!(ex_shada, super::files::reovim_ex_shada);
ex_cmd!(ex_filetype, super::settings::reovim_ex_filetype);
ex_cmd!(ex_setfiletype, super::settings::reovim_ex_setfiletype);
ex_cmd!(ex_digraphs, crate::command::features::reovim_ex_digraphs);
ex_cmd!(ex_nohlsearch, super::settings::reovim_ex_nohlsearch);
ex_cmd!(ex_fold, crate::command::features::reovim_ex_fold);
ex_cmd!(ex_foldopen, crate::command::features::reovim_ex_foldopen);
ex_cmd!(ex_folddo, crate::command::features::reovim_ex_folddo);
ex_cmd!(ex_checkhealth, crate::command::ui::reovim_ex_checkhealth);
ex_cmd!(
    ex_terminal,
    crate::command::shell_controller::reovim_ex_terminal
);
ex_cmd!(ex_lsp, crate::command::ui::reovim_ex_lsp);
ex_cmd!(ex_fclose, super::services::reovim_ex_fclose);

pub extern "C-unwind" fn ex_tabs(_eap: *mut Exarg) {
    reovim_ex_tabs()
}
pub extern "C-unwind" fn ex_syncbind(_eap: *mut Exarg) {
    reovim_ex_syncbind()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_enums_map_raw_discriminants_consistently() {
        assert_eq!(RangeErrorKind::from_raw(0), RangeErrorKind::InvalidRange);
        assert_eq!(RangeErrorKind::from_raw(1), RangeErrorKind::NoErrors);
        assert_eq!(RangeErrorKind::from_raw(2), RangeErrorKind::NoRange);
        assert_eq!(RangeErrorKind::from_raw(3), RangeErrorKind::ZeroCount);
        assert_eq!(
            RangeErrorKind::from_raw(99),
            RangeErrorKind::InternalInvalidDflAll
        );

        assert_eq!(
            EditingErrorKind::from_raw(0),
            EditingErrorKind::EnteringExMode
        );
        assert_eq!(EditingErrorKind::from_raw(1), EditingErrorKind::EmptyBuffer);
        assert_eq!(EditingErrorKind::from_raw(2), EditingErrorKind::EndOfFile);
        assert_eq!(
            EditingErrorKind::from_raw(-1),
            EditingErrorKind::AutocmdClose
        );
        assert!(!EditingErrorKind::EnteringExMode.as_ptr().is_null());
        assert!(!EditingErrorKind::EmptyBuffer.as_ptr().is_null());
        assert!(!EditingErrorKind::EndOfFile.as_ptr().is_null());
        assert!(!EditingErrorKind::AutocmdClose.as_ptr().is_null());

        assert_eq!(UiLuaCommand::from_raw(0), UiLuaCommand::CheckHealth);
        assert_eq!(UiLuaCommand::from_raw(1), UiLuaCommand::Lsp);
        assert_eq!(UiLuaCommand::CheckHealth.chunk(), c"vim.health._check(...)");
        assert_eq!(
            UiLuaCommand::Lsp.chunk(),
            c"require'vim._core.ex_cmd'.ex_lsp(...)"
        );

        assert_eq!(UiCommandError::from_raw(0), UiCommandError::RawMessage);
        assert_eq!(UiCommandError::from_raw(1), UiCommandError::InvalidChannel);
        assert_eq!(
            UiCommandError::from_raw(2),
            UiCommandError::MissingVimruntime
        );
        assert_eq!(
            UiCommandError::from_raw(3),
            UiCommandError::InvalidVimruntime
        );
        assert_eq!(
            UiCommandError::from_raw(4),
            UiCommandError::InvalidRuntimepath
        );
        assert_eq!(UiCommandError::from_raw(5), UiCommandError::MultilineEmsg);
        assert_eq!(UiCommandError::from_raw(6), UiCommandError::LuaError);
        assert_eq!(UiCapability::Cmdline as i32, 0);
    }

    #[test]
    fn safe_constructors_and_skip_flags_match_expected_invariants() {
        let null_str = borrowed(ptr::null());
        assert!(null_str.data.is_null());
        assert_eq!(null_str.size, 0);

        let ex = empty_exarg();
        assert!(ex.arg.is_null());
        assert_eq!(ex.cmdidx, 0);
        assert_eq!(ex.argc, 0);

        let mods = empty_native_modifiers();
        assert_eq!(mods.flags, 0);
        assert!(!mods.filter_force);

        let cb = empty_callback_reader();
        assert!(!cb.eof);
        assert!(!cb.buffered);

        assert_eq!(reovim_parser_skip_flags[3], 1);
        assert_eq!(reovim_parser_skip_flags[555], 1);
        assert_eq!(reovim_parser_skip_flags[0], 0);
        assert_eq!(reovim_parser_skip_flags[1], 0);
        assert_eq!(
            reovim_parser_skip_flags.iter().filter(|&&f| f == 1).count(),
            78
        );
    }
}
