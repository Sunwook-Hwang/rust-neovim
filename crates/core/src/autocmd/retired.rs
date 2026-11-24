//! Retired `autocmd.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state, the
//! generated `event_names` / `event_hash` / `autocmds` tables of
//! `auevents_name_map.generated.h`, its `static` callbacks and the ten `reovim_autocmd_*_host`
//! tables now live here. Every scalar is the value of the original C initializer and every
//! pointer names the same object or function (checked by
//! `tests/autocmd_retired_autocmd_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    EventName, MetadataHost,
    commands::{self, CommandHost},
    context::{self, ContextHost, Windows},
    dispatch::{self, DispatchHost},
    engine::{self, EngineHost, Getter},
    execution::{self, ExecutionHost},
    groups::{self, GroupHost},
    registration::{self, ActiveCommand, RegistrationHost},
    registry::{self, RegistryHost},
    triggers::{self, TriggerHost},
};
use crate::{
    allocation::AllocationHost,
    api::{autocmd::Commands, win_config::Config},
    decoration::{ApiError, ApiObject, ApiString},
    garray::{ArrayHost, GArray, string_len},
    hashtab::HashTable,
    input::buffer::SavedRedo,
    maps::Map,
    value::{
        Callback, Dict, Value,
        expression::evaluator::{
            AutoCommandSave, BufferReference, Position,
            parser::{SavedEvent, ScriptContext},
            userfunc::SavedCall,
        },
        mbyte::Position as MbytePosition,
    },
};
use core::{ffi::c_void, ptr};

unsafe extern "C-unwind" {
    // C globals the tables point at.
    static mut p_ei: *mut u8;
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static mut curtab: *mut c_void;
    static mut first_tabpage: *mut c_void;
    static mut firstbuf: *mut c_void;
    static mut firstwin: *mut c_void;
    static mut lastwin: *mut c_void;
    static mut prevwin: *mut c_void;
    static mut autocmd_bufnr: i32;
    static mut autocmd_busy: bool;
    static mut autocmd_no_enter: i32;
    static mut autocmd_no_leave: i32;
    static mut autocmd_fname: *mut u8;
    static mut autocmd_fname_full: bool;
    static mut autocmd_match: *mut u8;
    static mut au_pending_free_buf: *mut c_void;
    static mut au_pending_free_win: *mut c_void;
    static mut aucmd_win_vec: Windows;
    static mut deferred_events: *mut crate::event::multiqueue::Queue;
    static mut did_cursorhold: bool;
    static mut last_mode: [u8; 4];
    static mut last_cursormoved_win: *mut c_void;
    static mut last_cursormoved: Position;
    static mut current_sctx: ScriptContext;
    static mut exestack: GArray;
    static mut p_verbose: i64;
    static mut globaldir: *mut u8;
    static mut p_acd: i32;
    static mut VIsual_active: bool;
    static mut VIsual: MbytePosition;
    static mut window_handles: Map;
    static mut RedrawingDisabled: i32;
    static mut do_profiling: i32;
    static mut KeyTyped: bool;
    static mut need_maketitle: bool;
    static mut did_emsg: i32;
    static mut got_int: bool;
    static mut reg_recording: i32;
    static mut typebuf: u8;
    static mut msg_col: i32;
    static mut main_loop: u8;
    static mut starting: i32;
    static mut secure: i32;
    #[cfg(windows)]
    static mut p_ssl: i32;
    static reovim_expression_host: crate::value::expression::ExpressionHost;
    static reovim_array_host: ArrayHost;
    static reovim_allocation_host: AllocationHost;

    // C functions the tables point at (signatures are the host field types).
    fn vim_regfree(prog: *mut c_void);
    fn buflist_findnr(number: i32) -> *mut c_void;
    fn file_pat_to_reg_pat(
        pat: *const u8,
        end: *const u8,
        allow: *mut i8,
        no_bslash: i32,
    ) -> *mut u8;
    fn vim_regcomp(pattern: *const u8, flags: i32) -> *mut c_void;
    fn get_mode(buffer: *mut u8);
    fn unuse_tabpage(tab: *mut c_void);
    fn use_tabpage(tab: *mut c_void);
    fn snapshot_windows_scroll_size();
    fn nlua_set_sctx(context: *mut ScriptContext);
    fn bt_prompt(buffer: *mut c_void) -> bool;
    fn win_alloc_aucmd_win(index: i32);
    fn win_init_empty(window: *mut c_void);
    fn win_append(after: *mut c_void, window: *mut c_void, tab: *mut c_void);
    fn win_enter(window: *mut c_void, undo_sync: bool);
    fn goto_tabpage_tp(tab: *mut c_void, trigger_enter: bool, trigger_leave: bool);
    fn win_goto(window: *mut c_void);
    fn win_remove(window: *mut c_void, tab: *mut c_void);
    fn ui_comp_remove_grid(grid: *mut c_void);
    fn ui_call_win_hide(grid: i64);
    fn grid_free(grid: *mut c_void);
    fn valid_tabpage_win(tab: *mut c_void) -> i32;
    fn close_tabpage(tab: *mut c_void);
    fn win_find_by_handle(handle: i32) -> *mut c_void;
    fn entering_window(window: *mut c_void);
    fn vars_clear(table: *mut HashTable);
    fn win_fix_current_dir();
    fn check_cursor(window: *mut c_void);
    fn check_pos(buffer: *mut c_void, position: *mut MbytePosition);
    fn set_bufref(reference: *mut BufferReference, buffer: *mut c_void);
    fn bufref_valid(reference: *mut BufferReference) -> bool;
    fn do_modelines(flags: i32);
    fn find_buffer_by_handle(buffer: i64, err: *mut ApiError) -> *mut c_void;
    fn copy_object(object: ApiObject, arena: *mut c_void) -> ApiObject;
    fn api_free_object(object: ApiObject);
    fn object_to_vim(object: ApiObject, value: *mut Value, err: *mut ApiError);
    fn api_clear_error(err: *mut ApiError);
    fn get_v_event(saved: *mut SavedEvent) -> *mut Dict;
    fn restore_v_event(dict: *mut Dict, saved: *mut SavedEvent);
    fn tv_clear(value: *mut Value);
    fn estack_push(kind: i32, name: *mut u8, line: i32) -> *mut c_void;
    fn estack_pop();
    fn prof_child_enter(time: *mut u64);
    fn prof_child_exit(time: *mut u64);
    fn save_funccal(saved: *mut SavedCall);
    fn restore_funccal();
    fn save_search_patterns();
    fn restore_search_patterns();
    fn saveRedobuff(saved: *mut SavedRedo);
    fn restoreRedobuff(saved: *mut SavedRedo);
    fn set_cmdarg(eap: *mut c_void, old: *mut u8) -> *mut u8;
    fn check_lnums(do_curwin: bool);
    fn check_lnums_nested(do_curwin: bool);
    fn reset_lnums();
    fn get_pressedreturn() -> bool;
    fn set_pressedreturn(value: bool);
    fn do_cmdline(command: *mut u8, getline: Getter, cookie: *mut c_void, flags: i32) -> i32;
    fn match_file_pat(
        pattern: *mut u8,
        program: *mut *mut c_void,
        fname: *mut u8,
        sfname: *mut u8,
        tail: *mut u8,
        allow_dirs: i32,
    ) -> bool;
    fn path_tail(fname: *const u8) -> *mut u8;
    #[cfg(windows)]
    fn forward_slash(fname: *mut u8);
    fn line_breakcheck();
    fn nlua_call_ref(
        reference: i32,
        name: *const u8,
        args: crate::decoration::ApiArray,
        mode: i32,
        arena: *mut c_void,
        err: *mut ApiError,
    ) -> ApiObject;
    fn should_abort(retcode: i32) -> bool;
    fn aborting() -> bool;
    fn get_real_state() -> i32;
    fn ins_compl_active() -> bool;
    fn last_set_msg(context: ScriptContext);
    fn expand_env_save(source: *mut u8) -> *mut u8;
    fn expand_sfile(source: *mut u8) -> *mut u8;
    fn os_now() -> u64;
    fn check_timestamps(focus: i32) -> i32;
    fn msg_ext_set_kind(kind: *const u8);
    fn msg_puts_hl(text: *const u8, highlight: i32, history: bool);

}

unsafe extern "C" {
    // C functions the ported `static` callbacks call, and the host functions that are declared
    // `extern "C"` elsewhere in the crate (named through `same_abi!` below).
    fn path_fnamecmp(a: *const u8, b: *const u8) -> i32;
    fn FullName_save(fname: *const u8, force: bool) -> *mut u8;
    fn verbose_enter();
    fn verbose_leave();
    fn verbose_enter_scroll();
    fn verbose_leave_scroll();
    fn strncasecmp(left: *const u8, right: *const u8, length: usize) -> i32;
    fn strcasecmp(left: *const u8, right: *const u8) -> i32;
    fn emsg(text: *const u8) -> bool;
    // semsg/smsg moved to crate::message::{semsg_fmt, smsg_fmt}
    fn give_warning(text: *const core::ffi::c_char, highlight: bool, history: bool);
    fn msg_start();
    fn msg_puts(text: *const u8);
    fn msg_clr_eos();
    fn msg_end() -> bool;
    fn msg_putchar(c: i32);
    fn msg_advance(column: i32);
    fn msg_outtrans(text: *const u8, highlight: i32, history: bool) -> i32;
    fn msg_puts_title(text: *const u8);
    fn get_vim_var_nr(index: i32) -> i64;
    fn set_vim_var_nr(index: i32, value: i64);
    fn get_vim_var_str(index: i32) -> *mut u8;
    fn set_option_direct(option: i32, value: OptVal, flags: i32, sid: i32);
    fn win_config_float(window: *mut c_void, config: Config);
}

/// A C function declared `extern "C"` (as elsewhere in the crate) named by a host field typed
/// `extern "C-unwind"`: the same C ABI, so the field keeps naming the very function the C
/// initializer named.
macro_rules! same_abi {
    ($path:path, ($($arg:ty),*) $(-> $ret:ty)?) => {
        // SAFETY: identical calling convention and argument/return layouts.
        unsafe {
            core::mem::transmute::<unsafe extern "C" fn($($arg),*) $(-> $ret)?,
                                   unsafe extern "C-unwind" fn($($arg),*) $(-> $ret)?>($path)
        }
    };
}

/// `NUM_EVENTS` of `auevents_enum.generated.h`.
const NUM_EVENTS: usize = 145;
// offsetof(Loop, events), offsetof(typebuf_T, tb_len), offsetof(win_T, w_config)
const LOOP_EVENTS: usize = 1072;
const TYPEBUF_LEN: usize = 24;
const WINDOW_CONFIG: usize = 10424;
// VV_CMDBANG, VV_TERMRESPONSE, kOptEventignore, kOptValTypeString, SID_NONE
const VV_CMDBANG: i32 = 33;
const VV_TERMRESPONSE: i32 = 11;
const OPT_EVENTIGNORE: i32 = 88;
const OPT_VAL_STRING: i32 = 2;
const SID_NONE: i32 = -6;

/// `OptVal` holding a `String` (`CSTR_AS_OPTVAL`), 24 bytes as in C.
#[repr(C)]
struct OptVal {
    kind: i32,
    data: ApiString,
}

// SAFETY: the tables are immutable; their pointers name process-lifetime Native objects.
unsafe impl Sync for EventName {}
unsafe impl Sync for MetadataHost {}
unsafe impl Sync for RegistryHost {}
unsafe impl Sync for GroupHost {}
unsafe impl Sync for RegistrationHost {}
unsafe impl Sync for ContextHost {}
unsafe impl Sync for EngineHost {}
unsafe impl Sync for ExecutionHost {}
unsafe impl Sync for DispatchHost {}
unsafe impl Sync for CommandHost {}
unsafe impl Sync for TriggerHost {}

// File-scope state of the retired file and of `auevents_name_map.generated.h`.
/// `static AutoCmdVec autocmds[NUM_EVENTS] = { 0 };`
static mut autocmds: [Commands; NUM_EVENTS] = unsafe { core::mem::zeroed() };
/// `static AutoPatCmd *active_apc_list = NULL;`
static mut active_apc_list: *mut ActiveCommand = ptr::null_mut();
/// `static int next_augroup_id = 1;`
static mut next_augroup_id: i32 = 1;
/// `static const char *deleted_augroup = NULL;`
static mut deleted_augroup: *const u8 = ptr::null();
/// `static int current_augroup = AUGROUP_DEFAULT;`
static mut current_augroup: i32 = -1;
/// `static bool au_need_clean = false;`
static mut au_need_clean: bool = false;
/// `static int autocmd_blocked = 0;`
static mut autocmd_blocked: i32 = 0;
/// `static bool autocmd_nested = false;`
static mut autocmd_nested: bool = false;
/// `static bool autocmd_include_groups = false;`
static mut autocmd_include_groups: bool = false;
/// `static bool termresponse_changed = false;`
static mut termresponse_changed: bool = false;
/// `static Map(String, int) map_augroup_name_to_id = MAP_INIT;`
static mut map_augroup_name_to_id: Map = unsafe { core::mem::zeroed() };
/// `static Map(int, String) map_augroup_id_to_name = MAP_INIT;`
static mut map_augroup_id_to_name: Map = unsafe { core::mem::zeroed() };
/// `static int reovim_autocmd_nesting;`
static mut reovim_autocmd_nesting: i32 = 0;
/// `static bool reovim_autocmd_shell_busy;`
static mut reovim_autocmd_shell_busy: bool = false;
/// `static TriState pending_vimresume = kFalse;`
static mut pending_vimresume: i32 = 0;
/// `static bool reovim_autocmd_ui_recursive, reovim_autocmd_focus_recursive;`
static mut reovim_autocmd_ui_recursive: bool = false;
static mut reovim_autocmd_focus_recursive: bool = false;
/// `static Timestamp reovim_autocmd_focus_last_time;`
static mut reovim_autocmd_focus_last_time: u64 = 0;
/// `static int reovim_autocmd_filetype_recursive;`
static mut reovim_autocmd_filetype_recursive: i32 = 0;

/// `{len, name, event}` entry of `event_names`.
const fn name(text: &'static core::ffi::CStr, event: i32) -> EventName {
    EventName {
        length: text.count_bytes(),
        name: text.as_ptr().cast(),
        event,
    }
}

// `event_names`, `event_hash` (auevents_name_map.generated.h) and
// `reovim_autocmd_engine_flags` of the retired file, value for value.
static EVENT_NAMES: [EventName; NUM_EVENTS] = [
    name(c"BufAdd", 0),
    name(c"BufCreate", 0),
    name(c"BufDelete", -2),
    name(c"BufEnter", -3),
    name(c"BufFilePost", -4),
    name(c"BufFilePre", -5),
    name(c"BufHidden", -6),
    name(c"BufLeave", -7),
    name(c"BufModifiedSet", -8),
    name(c"BufNew", -9),
    name(c"BufNewFile", -10),
    name(c"BufRead", -13),
    name(c"BufReadCmd", -12),
    name(c"BufReadPost", -13),
    name(c"BufReadPre", -14),
    name(c"BufUnload", -15),
    name(c"BufWinEnter", -16),
    name(c"BufWinLeave", -17),
    name(c"BufWipeout", -18),
    name(c"BufWrite", -22),
    name(c"BufWriteCmd", -20),
    name(c"BufWritePost", -21),
    name(c"BufWritePre", -22),
    name(c"ChanInfo", 23),
    name(c"ChanOpen", 24),
    name(c"CmdlineChanged", 25),
    name(c"CmdlineEnter", 26),
    name(c"CmdlineLeave", 27),
    name(c"CmdlineLeavePre", 28),
    name(c"CmdUndefined", 29),
    name(c"CmdwinEnter", 30),
    name(c"CmdwinLeave", 31),
    name(c"ColorScheme", 32),
    name(c"ColorSchemePre", 33),
    name(c"CompleteChanged", 34),
    name(c"CompleteDone", 35),
    name(c"CompleteDonePre", 36),
    name(c"CursorHold", -37),
    name(c"CursorHoldI", -38),
    name(c"CursorMoved", -39),
    name(c"CursorMovedC", -40),
    name(c"CursorMovedI", -41),
    name(c"DiagnosticChanged", 42),
    name(c"DiffUpdated", 43),
    name(c"DirChanged", 44),
    name(c"DirChangedPre", 45),
    name(c"EncodingChanged", 46),
    name(c"ExitPre", 47),
    name(c"FileAppendCmd", -48),
    name(c"FileAppendPost", -49),
    name(c"FileAppendPre", -50),
    name(c"FileChangedRO", -51),
    name(c"FileChangedShell", -52),
    name(c"FileChangedShellPost", -53),
    name(c"FileEncoding", 46),
    name(c"FileReadCmd", -55),
    name(c"FileReadPost", -56),
    name(c"FileReadPre", -57),
    name(c"FileType", -58),
    name(c"FileWriteCmd", -59),
    name(c"FileWritePost", -60),
    name(c"FileWritePre", -61),
    name(c"FilterReadPost", -62),
    name(c"FilterReadPre", -63),
    name(c"FilterWritePost", -64),
    name(c"FilterWritePre", -65),
    name(c"FocusGained", 66),
    name(c"FocusLost", 67),
    name(c"FuncUndefined", 68),
    name(c"GUIEnter", 69),
    name(c"GUIFailed", 70),
    name(c"InsertChange", -71),
    name(c"InsertCharPre", -72),
    name(c"InsertEnter", -73),
    name(c"InsertLeave", -74),
    name(c"InsertLeavePre", -75),
    name(c"LspAttach", 76),
    name(c"LspDetach", 77),
    name(c"LspNotify", 78),
    name(c"LspProgress", 79),
    name(c"LspRequest", 80),
    name(c"LspTokenUpdate", 81),
    name(c"MarkSet", 82),
    name(c"MenuPopup", 83),
    name(c"ModeChanged", 84),
    name(c"OptionSet", 85),
    name(c"PackChanged", 86),
    name(c"PackChangedPre", 87),
    name(c"Progress", 88),
    name(c"QuickFixCmdPost", 89),
    name(c"QuickFixCmdPre", 90),
    name(c"QuitPre", 91),
    name(c"RecordingEnter", -92),
    name(c"RecordingLeave", -93),
    name(c"RemoteReply", 94),
    name(c"SafeState", 95),
    name(c"SearchWrapped", -96),
    name(c"SessionLoadPost", 97),
    name(c"SessionLoadPre", 98),
    name(c"SessionWritePost", 99),
    name(c"ShellCmdPost", 100),
    name(c"ShellFilterPost", -101),
    name(c"Signal", 102),
    name(c"SourceCmd", 103),
    name(c"SourcePost", 104),
    name(c"SourcePre", 105),
    name(c"SpellFileMissing", 106),
    name(c"StdinReadPost", 107),
    name(c"StdinReadPre", 108),
    name(c"SwapExists", 109),
    name(c"Syntax", 110),
    name(c"TabClosed", 111),
    name(c"TabClosedPre", 112),
    name(c"TabEnter", 113),
    name(c"TabLeave", 114),
    name(c"TabNew", 115),
    name(c"TabNewEntered", 116),
    name(c"TermChanged", 117),
    name(c"TermClose", 118),
    name(c"TermEnter", 119),
    name(c"TermLeave", 120),
    name(c"TermOpen", 121),
    name(c"TermRequest", 122),
    name(c"TermResponse", 123),
    name(c"TextChanged", -124),
    name(c"TextChangedI", -125),
    name(c"TextChangedP", -126),
    name(c"TextChangedT", -127),
    name(c"TextYankPost", -128),
    name(c"UIEnter", 129),
    name(c"UILeave", 130),
    name(c"User", 131),
    name(c"VimEnter", 132),
    name(c"VimLeave", 133),
    name(c"VimLeavePre", 134),
    name(c"VimResized", 135),
    name(c"VimResume", 136),
    name(c"VimSuspend", 137),
    name(c"WinClosed", -138),
    name(c"WinEnter", -139),
    name(c"WinLeave", -140),
    name(c"WinNew", 141),
    name(c"WinNewPre", 142),
    name(c"WinResized", -143),
    name(c"WinScrolled", -144),
];
static EVENT_HASH: [i32; 145] = [
    131, 0, 9, 102, 110, 115, 141, 11, 47, 82, 91, 129, 130, 3, 7, 19, 23, 24, 58, 69, 88, 113,
    114, 121, 132, 133, 139, 140, 76, 1, 111, 138, 2, 77, 95, 70, 6, 85, 118, 119, 120, 78, 142,
    103, 105, 136, 15, 67, 83, 12, 14, 44, 104, 5, 18, 80, 37, 135, 137, 143, 10, 109, 13, 134, 55,
    57, 94, 122, 66, 84, 86, 117, 124, 20, 22, 4, 16, 17, 30, 31, 79, 43, 38, 39, 144, 32, 73, 74,
    112, 26, 27, 29, 108, 100, 21, 54, 56, 59, 61, 35, 40, 41, 123, 71, 125, 126, 127, 128, 48, 50,
    51, 96, 63, 116, 45, 107, 72, 68, 60, 8, 25, 33, 49, 62, 65, 75, 81, 87, 90, 92, 93, 98, 97,
    101, 64, 28, 46, 34, 36, 89, 99, 52, 106, 42, 53,
];
static ENGINE_FLAGS: [u16; NUM_EVENTS] = [
    0, 0, 0, 128, 0, 0, 0, 256, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 512, 0, 0, 4, 0, 0, 0, 2, 2, 2, 2, 2,
    2, 2, 3, 3, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 2, 2, 0, 0, 0, 4, 0, 0, 8, 16, 0, 0, 0, 0, 34, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 2, 3, 3, 0, 0, 2, 2, 2, 0, 0,
    0, 2, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 66, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 2, 0, 4, 4, 0, 0, 0, 2, 128, 256, 0, 0, 2, 2,
];

// `static` C callbacks of the retired file, ported one to one. `_()` does not translate in
// this build (no HAVE_WORKING_LIBINTL), so the texts are the C literals.

/// `STRNICMP(a, b, n)`: `strncasecmp`.
unsafe extern "C-unwind" fn reovim_autocmd_compare_case(
    a: *const u8,
    b: *const u8,
    n: usize,
) -> i32 {
    unsafe { strncasecmp(a, b, n) }
}
/// `semsg(_(e_duparg2), pattern)`.
unsafe extern "C-unwind" fn reovim_autocmd_duplicate_error(pattern: *const u8) {
    unsafe {
        crate::message::semsg_fmt(
            c"E983: Duplicate argument: %s".as_ptr().cast(),
            &[crate::message::FormatArg::Str(pattern)],
        );
    }
}
/// `STRICMP(a, b)`: `strcasecmp`.
unsafe extern "C-unwind" fn reovim_autocmd_group_compare(a: *const u8, b: *const u8) -> i32 {
    unsafe { strcasecmp(a, b) }
}
/// `_("--Deleted--")`.
unsafe extern "C-unwind" fn reovim_autocmd_deleted_text() -> *const u8 {
    c"--Deleted--".as_ptr().cast()
}
unsafe extern "C-unwind" fn reovim_autocmd_group_message(kind: i32, name: *const u8) {
    unsafe {
        use crate::message::{FormatArg, semsg_fmt};
        match kind {
            0 => {
                semsg_fmt(
                    c"E367: No such group: \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            1 => {
                emsg(c"E936: Cannot delete the current group".as_ptr().cast());
            }
            2 => give_warning(
                c"W19: Deleting augroup that is still in use"
                    .as_ptr()
                    .cast(),
                true,
                true,
            ),
            3 => {
                semsg_fmt(
                    c"E215: Illegal character after *: %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            4 => {
                semsg_fmt(
                    c"E216: No such event: %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            5 => {
                semsg_fmt(
                    c"E216: No such group or event: %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            _ => {}
        }
    }
}
unsafe extern "C-unwind" fn reovim_autocmd_invalid_buffer(number: i32) {
    unsafe {
        crate::message::semsg_fmt(
            c"E680: <buffer=%d>: invalid buffer number ".as_ptr().cast(),
            &[crate::message::FormatArg::Signed(i64::from(number))],
        );
    }
}
unsafe extern "C-unwind" fn reovim_autocmd_verbose_message(event: *const u8, number: i32) {
    unsafe {
        crate::message::smsg_fmt(
            0,
            c"auto-removing autocommand: %s <buffer=%d>".as_ptr().cast(),
            &[
                crate::message::FormatArg::Str(event),
                crate::message::FormatArg::Signed(i64::from(number)),
            ],
        );
    }
}
/// `win_config_float(win, win->w_config)`.
unsafe extern "C-unwind" fn reovim_autocmd_configure_window(window: *mut c_void) {
    unsafe {
        win_config_float(
            window,
            window.byte_add(WINDOW_CONFIG).cast::<Config>().read(),
        )
    }
}
/// `get_vim_var_nr(VV_CMDBANG)`.
unsafe extern "C-unwind" fn reovim_autocmd_get_bang() -> i64 {
    unsafe { get_vim_var_nr(VV_CMDBANG) }
}
/// `set_vim_var_nr(VV_CMDBANG, n)`.
unsafe extern "C-unwind" fn reovim_autocmd_set_bang(number: i64) {
    unsafe { set_vim_var_nr(VV_CMDBANG, number) }
}
/// `emsg(_(e_autocommand_nesting_too_deep))`.
unsafe extern "C-unwind" fn reovim_autocmd_deep_error() {
    unsafe {
        emsg(c"E218: Autocommand nesting too deep".as_ptr().cast());
    }
}
/// Without ABORT_ON_INTERNAL_ERROR (not defined by this build) the C body is `(void)before`.
unsafe extern "C-unwind" fn reovim_autocmd_stack_check(_before: i32) {}
/// `_(text)`.
unsafe extern "C-unwind" fn reovim_autocmd_translate(text: *const u8) -> *const u8 {
    text
}
unsafe extern "C-unwind" fn reovim_autocmd_execution_verbose(kind: i32, text: *const u8) {
    unsafe {
        match kind {
            0 => verbose_enter(),
            1 => {
                crate::message::smsg_fmt(
                    0,
                    c"Executing %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            2 => verbose_leave(),
            3 => verbose_enter_scroll(),
            4 => {
                crate::message::smsg_fmt(
                    0,
                    c"autocommand %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
                msg_puts(c"\n".as_ptr().cast());
            }
            5 => verbose_leave_scroll(),
            _ => {}
        }
    }
}
/// `get_vim_var_str(VV_TERMRESPONSE)`.
unsafe extern "C-unwind" fn reovim_autocmd_response() -> *mut u8 {
    unsafe { get_vim_var_str(VV_TERMRESPONSE) }
}
/// `set_option_direct(kOptEventignore, CSTR_AS_OPTVAL(text), 0, SID_NONE)`.
unsafe extern "C-unwind" fn reovim_autocmd_set_ignore(text: *mut u8) {
    unsafe {
        let size = if text.is_null() { 0 } else { string_len(text) };
        let value = OptVal {
            kind: OPT_VAL_STRING,
            data: ApiString { data: text, size },
        };
        set_option_direct(OPT_EVENTIGNORE, value, 0, SID_NONE);
    }
}
unsafe extern "C-unwind" fn reovim_autocmd_dispatch_message(kind: i32, text: *const u8) {
    unsafe {
        if kind == 0 {
            emsg(
                c"E217: Can't execute autocommands for ALL events"
                    .as_ptr()
                    .cast(),
            );
        } else {
            crate::message::smsg_fmt(
                0,
                c"No matching autocommands: %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str(text)],
            );
        }
    }
}
unsafe extern "C-unwind" fn reovim_autocmd_command_message(
    kind: i32,
    text: *const u8,
    number: i32,
) {
    unsafe {
        match kind {
            0 => msg_start(),
            1 => msg_ext_set_kind(c"list_cmd".as_ptr().cast()),
            2 => msg_puts(text),
            3 => msg_clr_eos(),
            4 => {
                msg_end();
            }
            5 => msg_putchar(i32::from(b'\n')),
            6 => msg_puts_hl(text, number, false),
            7 => msg_advance(number),
            8 => {
                msg_outtrans(text, 0, false);
            }
            9 => msg_puts_title(c"\n--- Autocommands ---".as_ptr().cast()),
            // _(e_argreq), _(e_cannot_define_autocommands_for_all_events)
            10 => {
                emsg(c"E471: Argument required".as_ptr().cast());
            }
            11 => {
                emsg(
                    c"E1155: Cannot define autocommands for ALL events"
                        .as_ptr()
                        .cast(),
                );
            }
            _ => {}
        }
    }
}
/// `static void deferred_event(void **argv)`.
unsafe extern "C" fn deferred_event(argv: *mut *mut c_void) {
    unsafe { context::reovim_autocmd_deferred(argv, &raw const reovim_autocmd_context_host) }
}
/// `static void vimresume_event(void **argv)`.
unsafe extern "C" fn vimresume_event(argv: *mut *mut c_void) {
    unsafe { triggers::reovim_autocmd_resume(argv, &raw const reovim_autocmd_trigger_host) }
}

// The host tables of the retired file, field for field in the order of the C initializers.

/// `reovim_autocmd_metadata_host` of the retired `autocmd.c`.
#[unsafe(no_mangle)]
pub static reovim_autocmd_metadata_host: MetadataHost = MetadataHost {
    names: (&raw const EVENT_NAMES).cast(),
    indices: (&raw const EVENT_HASH).cast(),
    count: NUM_EVENTS as i32,
    ignored: &raw const p_ei,
    current_buffer: &raw const curbuf,
    // offsetof(buf_T, b_fnum), offsetof(buf_T, handle)
    buffer_number: 0,
    buffer_handle: 0,
    autocmd_buffer: &raw const autocmd_bufnr,
    compare_case: reovim_autocmd_compare_case,
    duplicate_error: reovim_autocmd_duplicate_error,
};

/// `reovim_autocmd_registry_host` of the retired `autocmd.c`.
#[unsafe(no_mangle)]
pub static reovim_autocmd_registry_host: RegistryHost = RegistryHost {
    commands: (&raw mut autocmds).cast(),
    count: NUM_EVENTS as i32,
    busy: &raw const autocmd_busy,
    need_clean: &raw mut au_need_clean,
    arrays: &raw const reovim_array_host,
    expression: &raw const reovim_expression_host,
    free_regex: vim_regfree,
    names: &raw mut map_augroup_name_to_id,
    ids: &raw mut map_augroup_id_to_name,
};

/// `reovim_autocmd_group_host` of the retired `autocmd.c`.
#[unsafe(no_mangle)]
pub static reovim_autocmd_group_host: GroupHost = GroupHost {
    registry: &raw const reovim_autocmd_registry_host,
    metadata: &raw const reovim_autocmd_metadata_host,
    current: &raw mut current_augroup,
    next: &raw mut next_augroup_id,
    deleted: &raw mut deleted_augroup,
    include: &raw const autocmd_include_groups,
    compare: reovim_autocmd_group_compare,
    path_compare: same_abi!(path_fnamecmp, (*const u8, *const u8) -> i32),
    message: reovim_autocmd_group_message,
    deleted_text: reovim_autocmd_deleted_text,
};

/// `reovim_autocmd_registration_host` of the retired `autocmd.c`.
#[unsafe(no_mangle)]
pub static reovim_autocmd_registration_host: RegistrationHost = RegistrationHost {
    groups: &raw const reovim_autocmd_group_host,
    // EVENT_MODECHANGED, EVENT_CURSORMOVED, EVENT_CURSORMOVEDI, EVENT_WINSCROLLED,
    // EVENT_WINRESIZED
    events: [84, 39, 41, 144, 143],
    mode: (&raw mut last_mode).cast(),
    window: &raw const curwin,
    last_window: &raw mut last_cursormoved_win,
    last_cursor: &raw mut last_cursormoved,
    // offsetof(win_T, w_cursor)
    cursor: 136,
    tab: &raw const curtab,
    first_tab: &raw const first_tabpage,
    // offsetof(tabpage_T, tp_next)
    next_tab: 8,
    script: &raw const current_sctx,
    stack: &raw const exestack,
    // sizeof(estack_T), offsetof(estack_T, es_lnum)
    stack_item: 32,
    stack_line: 0,
    active: &raw const active_apc_list,
    verbose: &raw const p_verbose,
    find_buffer: buflist_findnr,
    invalid_buffer: reovim_autocmd_invalid_buffer,
    pattern_regex: file_pat_to_reg_pat,
    compile: vim_regcomp,
    get_mode,
    unuse_tab: unuse_tabpage,
    use_tab: use_tabpage,
    snapshot: snapshot_windows_scroll_size,
    lua_context: nlua_set_sctx,
    verbose_enter: same_abi!(verbose_enter, ()),
    verbose_message: reovim_autocmd_verbose_message,
    verbose_leave: same_abi!(verbose_leave, ()),
};

/// `reovim_autocmd_context_host` of the retired `autocmd.c`.
#[unsafe(no_mangle)]
pub static reovim_autocmd_context_host: ContextHost = ContextHost {
    engine: &raw const reovim_autocmd_engine_host,
    command_host: &raw const reovim_autocmd_command_host,
    windows: &raw mut aucmd_win_vec,
    previous: &raw mut prevwin,
    global_dir: &raw mut globaldir,
    auto_dir: &raw mut p_acd,
    visual: &raw mut VIsual_active,
    visual_position: &raw mut VIsual,
    buffers: &raw const firstbuf,
    last_window: &raw const lastwin,
    handles: &raw mut window_handles,
    // offsetof(buf_T, b_prompt_insert / b_s / b_ml.ml_mfp / b_ml.ml_line_count / handle)
    buffer: [11220, 11264, 16, 8, 0],
    // offsetof(win_T, handle / w_s / w_localdir / w_grid_alloc), offsetof(ScreenGrid, chars /
    // handle), offsetof(win_T, w_vars / w_topline / w_topfill)
    window: [0, 16, 792, 10320, 8, 0, 4152, 364, 372],
    // offsetof(tabpage_T, tp_localdir), offsetof(exarg_T, arg), OPT_NOWIN
    tab_dir: 224,
    argument: 0,
    modeline_no_window: 16,
    prompt: bt_prompt,
    allocate_window: win_alloc_aucmd_win,
    init_window: win_init_empty,
    append: win_append,
    configure: reovim_autocmd_configure_window,
    enter: win_enter,
    goto_tab: goto_tabpage_tp,
    goto_window: win_goto,
    remove: win_remove,
    comp_remove: ui_comp_remove_grid,
    hide: ui_call_win_hide,
    grid_free,
    valid_tab: valid_tabpage_win,
    close_tab: close_tabpage,
    find_window: win_find_by_handle,
    entering: entering_window,
    clear_vars: vars_clear,
    fix_directory: win_fix_current_dir,
    cursor: check_cursor,
    position: check_pos,
    set_reference: set_bufref,
    valid_reference: bufref_valid,
    modelines: do_modelines,
    find_buffer: find_buffer_by_handle,
    copy_object,
    free_object: api_free_object,
    object_to_value: object_to_vim,
    clear_error: api_clear_error,
    get_event: get_v_event,
    restore_event: restore_v_event,
    clear_value: tv_clear,
    handler: deferred_event,
};

/// `reovim_autocmd_engine_host` of the retired `autocmd.c`.
#[unsafe(no_mangle)]
pub static reovim_autocmd_engine_host: EngineHost = EngineHost {
    execution: &raw const reovim_autocmd_execution_host,
    dispatch: &raw const reovim_autocmd_dispatch_host,
    allocation: &raw const reovim_allocation_host,
    nesting: &raw mut reovim_autocmd_nesting,
    shell_busy: &raw mut reovim_autocmd_shell_busy,
    filename: &raw mut autocmd_fname,
    filename_full: &raw mut autocmd_fname_full,
    busy: &raw mut autocmd_busy,
    no_enter: &raw const autocmd_no_enter,
    no_leave: &raw const autocmd_no_leave,
    flags: (&raw const ENGINE_FLAGS).cast(),
    // offsetof(buf_T, b_changed / b_did_filetype / b_keep_filetype / b_au_did_filetype /
    // b_nwindows / b_ffname / b_sfname / b_p_syn / b_p_ft / b_next)
    buffer: [208, 7742, 7743, 7744, 136, 160, 168, 10688, 10416, 120],
    // offsetof(win_T, w_buffer / w_p_eiw / w_next), offsetof(tabpage_T, tp_firstwin)
    window: [8, 840, 112],
    tab_first: 40,
    first_window: &raw const firstwin,
    pending_buffer: &raw mut au_pending_free_buf,
    pending_window: &raw mut au_pending_free_win,
    redraw_disabled: &raw mut RedrawingDisabled,
    profiling: &raw const do_profiling,
    key_typed: &raw mut KeyTyped,
    need_title: &raw mut need_maketitle,
    did_emsg: &raw mut did_emsg,
    // MAXPATHL, ETYPE_AUCMD, DOCMD_NOWAIT | DOCMD_VERBOSE | DOCMD_REPEAT,
    // offsetof(exarg_T, forceit)
    max_path: 4096,
    stack_type: 3,
    cmd_flags: 7,
    force_offset: 76,
    stack_push: estack_push,
    stack_pop: estack_pop,
    stack_check: reovim_autocmd_stack_check,
    profile_enter: prof_child_enter,
    profile_exit: prof_child_exit,
    save_call: save_funccal,
    restore_call: restore_funccal,
    save_search: save_search_patterns,
    restore_search: restore_search_patterns,
    save_redo: saveRedobuff,
    restore_redo: restoreRedobuff,
    cmdarg: set_cmdarg,
    get_bang: reovim_autocmd_get_bang,
    set_bang: reovim_autocmd_set_bang,
    check_lines: check_lnums,
    check_nested_lines: check_lnums_nested,
    reset_lines: reset_lnums,
    get_return: get_pressedreturn,
    set_return: set_pressedreturn,
    command: do_cmdline,
    getter: getnextac,
    deep_error: reovim_autocmd_deep_error,
};

/// `reovim_autocmd_execution_host` of the retired `autocmd.c`.
#[unsafe(no_mangle)]
pub static reovim_autocmd_execution_host: ExecutionHost = ExecutionHost {
    registration: &raw const reovim_autocmd_registration_host,
    interrupted: &raw const got_int,
    nested: &raw mut autocmd_nested,
    script: &raw mut current_sctx,
    // offsetof(estack_T, es_name), offsetof(estack_T, es_info)
    stack_name: 8,
    stack_info: 24,
    matched: &raw const autocmd_match,
    number: &raw const autocmd_bufnr,
    response_changed: &raw mut termresponse_changed,
    // EVENT_TERMRESPONSE
    response_event: 123,
    match_file: match_file_pat,
    full_name: same_abi!(FullName_save, (*const u8, bool) -> *mut u8),
    tail: path_tail,
    // `forward_slash` with BACKSLASH_IN_FILENAME (MSWIN), else NULL.
    #[cfg(windows)]
    forward: Some(forward_slash),
    #[cfg(not(windows))]
    forward: None,
    translate: reovim_autocmd_translate,
    verbose: reovim_autocmd_execution_verbose,
    breakcheck: line_breakcheck,
    lua: nlua_call_ref,
    apply: apply_autocmds_group,
};

/// `apply_autocmds_group` as the `DispatchHost::apply` field type, which spells the `data`
/// argument `void *`: the same function and ABI.
type DispatchApply = unsafe extern "C-unwind" fn(
    i32,
    *mut u8,
    *mut u8,
    bool,
    i32,
    *mut c_void,
    *mut c_void,
    *mut c_void,
) -> bool;
type GroupApply = unsafe extern "C-unwind" fn(
    i32,
    *mut u8,
    *mut u8,
    bool,
    i32,
    *mut c_void,
    *mut c_void,
    *mut ApiObject,
) -> bool;

/// `reovim_autocmd_dispatch_host` of the retired `autocmd.c`.
#[unsafe(no_mangle)]
pub static reovim_autocmd_dispatch_host: DispatchHost = DispatchHost {
    groups: &raw const reovim_autocmd_group_host,
    blocked: &raw mut autocmd_blocked,
    response_changed: &raw mut termresponse_changed,
    did_hold: &raw const did_cursorhold,
    recording: &raw const reg_recording,
    type_length: (&raw const typebuf).wrapping_byte_add(TYPEBUF_LEN).cast(),
    // EVENT_CURSORHOLD, EVENT_CURSORHOLDI, EVENT_TERMRESPONSE, MODE_NORMAL_BUSY, MODE_INSERT
    events: [37, 38, 123],
    normal: 4097,
    insert: 16,
    // SAFETY: identical calling convention and argument layouts (see `DispatchApply`).
    apply: unsafe {
        core::mem::transmute::<GroupApply, DispatchApply>(apply_autocmds_group as GroupApply)
    },
    should_abort,
    aborting,
    state: get_real_state,
    completing: ins_compl_active,
    response: reovim_autocmd_response,
    termresponse: do_termresponse_autocmd,
    set_ignore: reovim_autocmd_set_ignore,
    message: reovim_autocmd_dispatch_message,
    engine: &raw const reovim_autocmd_engine_host,
};

/// `reovim_autocmd_command_host` of the retired `autocmd.c`.
#[unsafe(no_mangle)]
pub static reovim_autocmd_command_host: CommandHost = CommandHost {
    registration: &raw const reovim_autocmd_registration_host,
    interrupted: &raw const got_int,
    column: &raw const msg_col,
    verbose: &raw const p_verbose,
    // HLF_E, HLF_T, HLF_8; EXPAND_EVENTS, EXPAND_FILES, EXPAND_NOTHING
    highlights: [6, 23, 1],
    contexts: [10, 2, 0],
    // offsetof(exarg_T, nextcmd), offsetof(expand_T, xp_context), offsetof(expand_T, xp_pattern)
    next_command: 32,
    context: 8,
    pattern: 0,
    // `&p_ssl` with BACKSLASH_IN_FILENAME (MSWIN), else NULL.
    #[cfg(windows)]
    shellslash: &raw mut p_ssl,
    #[cfg(not(windows))]
    shellslash: ptr::null_mut(),
    message: reovim_autocmd_command_message,
    last_set: last_set_msg,
    expand_env: expand_env_save,
    expand_script: expand_sfile,
    allocation: &raw const reovim_allocation_host,
    // &main_loop.events
    parent: (&raw const main_loop).wrapping_byte_add(LOOP_EVENTS).cast(),
    deferred: &raw mut deferred_events,
};

/// `reovim_autocmd_trigger_host` of the retired `autocmd.c`.
#[unsafe(no_mangle)]
pub static reovim_autocmd_trigger_host: TriggerHost = TriggerHost {
    context: &raw const reovim_autocmd_context_host,
    pending: &raw mut pending_vimresume,
    starting: &raw const starting,
    secure: &raw mut secure,
    ui_recursive: &raw mut reovim_autocmd_ui_recursive,
    focus_recursive: &raw mut reovim_autocmd_focus_recursive,
    last_time: &raw mut reovim_autocmd_focus_last_time,
    filetype_recursive: &raw mut reovim_autocmd_filetype_recursive,
    // EVENT_VIMRESUME, EVENT_VIMSUSPEND, EVENT_UIENTER, EVENT_UILEAVE, EVENT_FOCUSGAINED,
    // EVENT_FOCUSLOST, EVENT_FILETYPE; NO_SCREEN; offsetof(buf_T, b_fname)
    events: [136, 137, 129, 130, 66, 67, 58],
    no_screen: 2,
    filename: 176,
    now: os_now,
    check_timestamps,
    resume_handler: vimresume_event,
};

const METADATA: *const MetadataHost = &raw const reovim_autocmd_metadata_host;
const REGISTRY: *const RegistryHost = &raw const reovim_autocmd_registry_host;
const GROUPS: *const GroupHost = &raw const reovim_autocmd_group_host;
const REGISTRATION: *const RegistrationHost = &raw const reovim_autocmd_registration_host;
const CONTEXT: *const ContextHost = &raw const reovim_autocmd_context_host;
const ENGINE: *const EngineHost = &raw const reovim_autocmd_engine_host;
const EXECUTION: *const ExecutionHost = &raw const reovim_autocmd_execution_host;
const DISPATCH: *const DispatchHost = &raw const reovim_autocmd_dispatch_host;
const COMMANDS: *const CommandHost = &raw const reovim_autocmd_command_host;
const TRIGGERS: *const TriggerHost = &raw const reovim_autocmd_trigger_host;

/// The C entry points of the retired file: each one forwards to its Rust kernel with the
/// host the C body passed.
macro_rules! entries {
    ($($c:ident ($($arg:ident: $ty:ty),*) -> $ret:ty = $kernel:path [$host:ident];)*) => {$(
        /// # Safety
        /// Retains the C entry point contract of the retired `autocmd.c`.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* $host) }
        }
    )*};
}

entries! {
    autocmd_init() -> () = commands::reovim_autocmd_queue_init[COMMANDS];
    autocmd_free_all_mem() -> () = commands::reovim_autocmd_queue_free[COMMANDS];
    aucmd_del_for_event_and_group(event: i32, group: i32) -> () =
        registry::reovim_autocmd_delete_group_event[REGISTRY];
    au_get_autocmds_for_event(event: i32) -> *mut Commands = registry::reovim_autocmd_commands[REGISTRY];
    aubuflocal_remove(buf: *mut c_void) -> () = registration::reovim_autocmd_remove_buffer[REGISTRATION];
    augroup_add(name: *const u8) -> i32 = groups::reovim_autocmd_group_add[GROUPS];
    augroup_del(name: *const u8, stupid_legacy_mode: bool) -> () =
        groups::reovim_autocmd_group_delete[GROUPS];
    augroup_find(name: *const u8) -> i32 = groups::reovim_autocmd_group_find[GROUPS];
    augroup_name(group: i32) -> *mut u8 = groups::reovim_autocmd_group_name[GROUPS];
    augroup_exists(name: *const u8) -> bool = groups::reovim_autocmd_group_exists[GROUPS];
    do_augroup(arg: *mut u8, del_group: bool) -> () = commands::reovim_autocmd_group_command[COMMANDS];
    free_all_autocmds() -> () = registry::reovim_autocmd_free_all[REGISTRY];
    is_aucmd_win(win: *mut c_void) -> bool = context::reovim_autocmd_is_window[CONTEXT];
    event_name2nr(start: *const u8, end: *mut *mut u8) -> i32 = super::reovim_autocmd_event_parse[METADATA];
    event_name2nr_str(str: ApiString) -> i32 = super::reovim_autocmd_event_string[METADATA];
    event_nr2name(event: i32) -> *const u8 = super::reovim_autocmd_event_name[METADATA];
    event_ignored(event: i32, ei: *mut u8) -> bool = super::reovim_autocmd_event_ignored[METADATA];
    check_ei(ei: *mut u8) -> i32 = super::reovim_autocmd_check_ignored[METADATA];
    au_event_disable(what: *mut u8) -> *mut u8 = dispatch::reovim_autocmd_disable_event[DISPATCH];
    au_event_restore(old_ei: *mut u8) -> () = dispatch::reovim_autocmd_restore_event[DISPATCH];
    do_autocmd(eap: *mut c_void, arg_in: *mut u8, forceit: i32) -> () =
        commands::reovim_autocmd_command[COMMANDS];
    do_all_autocmd_events(pat: *const u8, once: bool, nested: i32, cmd: *const u8, del: bool, group: i32) -> () =
        registration::reovim_autocmd_all_events[REGISTRATION];
    do_autocmd_event(event: i32, pat: *const u8, once: bool, nested: i32, cmd: *const u8, del: bool, group: i32) -> i32 =
        registration::reovim_autocmd_event_modify[REGISTRATION];
    autocmd_register(id: i64, event: i32, pat: *const u8, patlen: i32, group: i32, once: bool, nested: bool,
                     desc: *const u8, handler_cmd: *const u8, handler_fn: *mut Callback) -> i32 =
        registration::reovim_autocmd_register[REGISTRATION];
    aucmd_span_pattern(pat: *const u8, start: *mut *const u8) -> usize =
        super::reovim_autocmd_pattern_span[METADATA];
    do_doautocmd(arg_start: *mut u8, do_msg: bool, did_something: *mut bool) -> i32 =
        dispatch::reovim_autocmd_do[DISPATCH];
    ex_doautoall(eap: *mut c_void) -> () = context::reovim_autocmd_all_buffers[CONTEXT];
    check_nomodeline(argp: *mut *mut u8) -> bool = super::reovim_autocmd_nomodeline[METADATA];
    aucmd_prepbuf(aco: *mut AutoCommandSave, buf: *mut c_void) -> () = context::reovim_autocmd_prepare[CONTEXT];
    aucmd_restbuf(aco: *mut AutoCommandSave) -> () = context::reovim_autocmd_restore[CONTEXT];
    aucmd_defer(event: i32, fname: *mut u8, fname_io: *mut u8, group: i32, buf: *mut c_void, eap: *mut c_void,
                data: *mut ApiObject) -> () = context::reovim_autocmd_defer[CONTEXT];
    apply_autocmds(event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, buf: *mut c_void) -> bool =
        dispatch::reovim_autocmd_apply[DISPATCH];
    apply_autocmds_exarg(event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, buf: *mut c_void,
                         eap: *mut c_void) -> bool = dispatch::reovim_autocmd_apply_exarg[DISPATCH];
    apply_autocmds_retval(event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, buf: *mut c_void,
                          retval: *mut i32) -> bool = dispatch::reovim_autocmd_apply_retval[DISPATCH];
    has_event(event: i32) -> bool = dispatch::reovim_autocmd_has_event[DISPATCH];
    trigger_cursorhold() -> bool = dispatch::reovim_autocmd_trigger_cursorhold[DISPATCH];
    block_autocmds() -> () = dispatch::reovim_autocmd_block[DISPATCH];
    unblock_autocmds() -> () = dispatch::reovim_autocmd_unblock[DISPATCH];
    is_autocmd_blocked() -> bool = dispatch::reovim_autocmd_is_blocked[DISPATCH];
    has_autocmd(event: i32, sfname: *mut u8, buf: *mut c_void) -> bool =
        execution::reovim_autocmd_has_match[EXECUTION];
    expand_get_augroup_name(xp: *mut c_void, idx: i32) -> *mut u8 = groups::reovim_autocmd_expand_group[GROUPS];
    set_context_in_autocmd(xp: *mut c_void, arg: *mut u8, doautocmd: bool) -> *mut u8 =
        commands::reovim_autocmd_context[COMMANDS];
    expand_get_event_name(xp: *mut c_void, idx: i32) -> *mut u8 = groups::reovim_autocmd_expand_event[GROUPS];
    get_event_name_no_group(xp: *mut c_void, idx: i32, win: bool) -> *mut u8 =
        groups::reovim_autocmd_event_no_group[GROUPS];
    autocmd_supported(event: *const u8) -> bool = super::reovim_autocmd_supported[METADATA];
    au_exists(arg: *const u8) -> bool = groups::reovim_autocmd_exists[GROUPS];
    aupat_is_buflocal(pat: *const u8, patlen: i32) -> bool = super::reovim_autocmd_local_pattern[METADATA];
    aupat_get_buflocal_nr(pat: *const u8, patlen: i32) -> i32 = super::reovim_autocmd_local_number[METADATA];
    aupat_normalize_buflocal_pat(dest: *mut u8, pat: *const u8, patlen: i32, buflocal_nr: i32) -> () =
        super::reovim_autocmd_normalize[METADATA];
    autocmd_delete_event(group: i32, event: i32, pat: *const u8) -> i32 =
        registration::reovim_autocmd_delete_event[REGISTRATION];
    autocmd_delete_id(id: i64) -> bool = registry::reovim_autocmd_delete_id[REGISTRY];
    aucmd_handler_to_string(ac: *mut crate::api::autocmd::Command) -> *mut u8 =
        registry::reovim_autocmd_handler_string[REGISTRY];
    may_trigger_vim_suspend_resume(suspend: bool) -> () = triggers::reovim_autocmd_suspend_resume[TRIGGERS];
    do_autocmd_uienter(chanid: u64, attached: bool) -> () = triggers::reovim_autocmd_ui[TRIGGERS];
    do_autocmd_focusgained(gained: bool) -> () = triggers::reovim_autocmd_focus[TRIGGERS];
    do_filetype_autocmd(buf: *mut c_void, force: bool) -> bool = triggers::reovim_autocmd_filetype[TRIGGERS];
}

/// `bool apply_autocmds_group(...)`: also the `apply` field of two hosts, hence `C-unwind`.
///
/// # Safety
/// Retains the C entry point contract of the retired `autocmd.c`.
#[allow(clippy::too_many_arguments)]
#[unsafe(export_name = "apply_autocmds_group")]
pub unsafe extern "C-unwind" fn apply_autocmds_group(
    event: i32,
    fname: *mut u8,
    fname_io: *mut u8,
    force: bool,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut ApiObject,
) -> bool {
    unsafe {
        engine::reovim_autocmd_engine(event, fname, fname_io, force, group, buf, eap, data, ENGINE)
    }
}

/// `char *getnextac(int c, void *cookie, int indent, bool do_concat)`: the `do_cmdline`
/// getter of the engine host, hence `C-unwind` (the `Getter` type).
///
/// # Safety
/// Retains the C entry point contract of the retired `autocmd.c`.
#[unsafe(export_name = "getnextac")]
pub unsafe extern "C-unwind" fn getnextac(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    unsafe { execution::reovim_autocmd_getnext(c, cookie, indent, do_concat, EXECUTION) }
}

/// `void do_termresponse_autocmd(const String sequence)`: the `termresponse` field of the
/// dispatch host, hence `C-unwind`.
///
/// # Safety
/// Retains the C entry point contract of the retired `autocmd.c`.
#[unsafe(export_name = "do_termresponse_autocmd")]
pub unsafe extern "C-unwind" fn do_termresponse_autocmd(sequence: ApiString) {
    unsafe { execution::reovim_autocmd_termresponse(sequence, EXECUTION) }
}
