//! Retired `autocmd.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state, the
//! generated `event_names` / `event_hash` / `autocmds` tables of
//! `auevents_name_map.generated.h`, its `static` callbacks and the ten `reovim_autocmd_*_host`
//! tables now live here. Every scalar is the value of the original C initializer and every
//! pointer names the same object or function (checked by
//! `tests/autocmd_retired_autocmd_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    EventName, commands, context, dispatch, engine, execution, groups,
    registration::{self, ActiveCommand},
    registry, triggers,
};
use crate::{
    message::{emsg, msg_putchar},
    script::api_object::{ApiObject, ApiString},
    value::abi_types::{Commands, Config},
    value::{Callback, abi_types::AutoCommandSave},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::SyncCell;
pub use reovim_state::autocmd_facade::retired::{
    aucmd_span_pattern, aupat_is_buflocal, check_nomodeline,
};

#[cfg(windows)]
pub(crate) use crate::startup::globals_retired::p_ssl;

pub(super) use crate::upcalls::{nlua_call_ref, nlua_set_sctx};
// `forward_slash()` (BACKSLASH_IN_FILENAME) is the fileio kernel itself.
use crate::message::retired::msg::{
    give_warning, msg_advance, msg_clr_eos, msg_end, msg_ext_set_kind, msg_outtrans, msg_puts,
    msg_puts_hl, msg_puts_title, msg_start, verbose_enter_scroll, verbose_leave_scroll,
};
pub(super) use crate::message::retired::msg::{verbose_enter, verbose_leave};
#[cfg(windows)]
pub(super) fn forward_slash(name: *mut u8) {
    // SAFETY: Caller passes a valid mutable NUL-terminated path pointer.
    let slice = unsafe {
        let len = reovim_base::text::length(name);
        core::slice::from_raw_parts_mut(name, len)
    };
    reovim_base::paths::forward_slash_bytes(slice);
}

pub(super) use crate::environment::expand::expand_env_save_c as expand_env_save;
pub(super) use crate::os_time::entry_os_now as os_now;
pub(super) use crate::upcalls_l2::reovim_upcall_l2_check_timestamps as check_timestamps;
pub(super) use crate::upcalls_l2::reovim_upcall_l2_file_pat_to_reg_pat as file_pat_to_reg_pat;
pub(super) use crate::upcalls_l2::reovim_upcall_l2_match_file_pat as match_file_pat;
pub(super) use crate::upcalls_l2_storage::reovim_upcall_l2s_buflist_findnr as buflist_findnr;
pub(super) use crate::upcalls_l2_storage::reovim_upcall_l2s_bufref_valid as bufref_valid;
pub(super) use crate::upcalls_l2_storage::reovim_upcall_l2s_do_modelines as do_modelines;
pub(super) use crate::upcalls_l3::reovim_upcall_l3_vim_regcomp as vim_regcomp;
pub(super) use crate::upcalls_l3::reovim_upcall_l3_vim_regfree as vim_regfree;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_estack_push as estack_push;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_should_abort as should_abort;
pub(super) use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_do_cmdline as do_cmdline, reovim_upcall_l4e_expand_sfile as expand_sfile,
    reovim_upcall_l4e_get_pressedreturn as get_pressedreturn,
    reovim_upcall_l4e_set_pressedreturn as set_pressedreturn,
};
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_restore_redobuff as restoreRedobuff;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_save_redobuff as saveRedobuff;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_compl_active as ins_compl_active;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck;
pub(super) use crate::upcalls_l6_api::reovim_upcall_l6a_entry_find_buffer_by_handle as find_buffer_by_handle;
pub(super) use crate::upcalls_l6_api::reovim_upcall_l6a_entry_object_to_vim as object_to_vim;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_c_win_hide as ui_call_win_hide;
pub(super) use crate::upcalls_runtime::reovim_upcall_rt_estack_pop as estack_pop;
pub(super) use crate::value::typval_retired::entry_tv_clear as tv_clear;
pub(super) use crate::value::window::retired::check_lnums;
pub(super) use crate::value::window::retired::check_lnums_nested;
pub(super) use crate::value::window::retired::close_tabpage;
pub(super) use crate::value::window::retired::entering_window;
pub(super) use crate::value::window::retired::goto_tabpage_tp;
pub(super) use crate::value::window::retired::reset_lnums;
pub(super) use crate::value::window::retired::snapshot_windows_scroll_size;
pub(super) use crate::value::window::retired::unuse_tabpage;
pub(super) use crate::value::window::retired::use_tabpage;
pub(super) use crate::value::window::retired::valid_tabpage_win;
pub(super) use crate::value::window::retired::win_alloc_aucmd_win;
pub(super) use crate::value::window::retired::win_append;
pub(super) use crate::value::window::retired::win_enter;
pub(super) use crate::value::window::retired::win_find_by_handle;
pub(super) use crate::value::window::retired::win_fix_current_dir;
pub(super) use crate::value::window::retired::win_goto;
pub(super) use crate::value::window::retired::win_init_empty;
pub(super) use crate::value::window::retired::win_remove;

pub(super) use crate::paths::retired::entry_full_name_save as FullName_save;
pub(super) use crate::paths::retired::entry_path_fnamecmp as path_fnamecmp;
pub(super) use crate::paths::retired::entry_path_tail as path_tail;
pub(super) use crate::upcalls_features::reovim_upcall_feat_prof_child_enter as prof_child_enter;
pub(super) use crate::upcalls_features::reovim_upcall_feat_prof_child_exit as prof_child_exit;
pub(super) use crate::upcalls_l2_storage::reovim_upcall_l2s_bt_prompt as bt_prompt;
pub(super) use crate::upcalls_l3::reovim_upcall_l3_restore_search_patterns as restore_search_patterns;
pub(super) use crate::upcalls_l3::reovim_upcall_l3_save_search_patterns as save_search_patterns;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_e_last_set_msg as last_set_msg;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_v_clear as vars_clear;
pub(super) use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_v_get_nr as get_vim_var_nr, reovim_upcall_l4e_v_get_str as get_vim_var_str,
    reovim_upcall_l4e_v_set_nr as set_vim_var_nr,
};
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as check_cursor;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_pos as check_pos;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_st_get_mode as get_mode;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_st_get_real_state as get_real_state;
pub(super) use crate::upcalls_l6_api::reovim_upcall_l6a_api_clear_error as api_clear_error;
pub(super) use crate::upcalls_l6_api::reovim_upcall_l6a_api_free_object as api_free_object;
pub(super) use crate::upcalls_l6_api::reovim_upcall_l6a_entry_copy_object as copy_object;
pub(super) use crate::upcalls_l6_grid::reovim_upcall_l6g_grid_free as grid_free;
pub(super) use crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_remove_grid as ui_comp_remove_grid;
pub(super) use reovim_expr::value::expression::evaluator::userfunc::retired::{
    entry_restore_funccal as restore_funccal, entry_save_funccal as save_funccal,
};
pub(super) use reovim_expr::value::expression::evaluator::vars::retired::entry_set_cmdarg as set_cmdarg;

pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_p_get_v_event as get_v_event;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_p_restore_v_event as restore_v_event;
pub(super) use crate::value::window::frame::entry_win_config_float as win_config_float;

/// `NUM_EVENTS` of `auevents_enum.generated.h`.
pub(crate) const NUM_EVENTS: usize = 145;
// offsetof(Loop, events), offsetof(typebuf_T, tb_len), offsetof(win_T, w_config)
pub(crate) const LOOP_EVENTS: usize = 1072;
pub(crate) const TYPEBUF_LEN: usize = 24;
pub(super) const WINDOW_CONFIG: usize = reovim_base::typed_refs::win::CONFIG.offset();
// VV_CMDBANG, VV_TERMRESPONSE, kOptEventignore, kOptValTypeString, SID_NONE
pub(super) const VV_CMDBANG: i32 = 33;
pub(super) const VV_TERMRESPONSE: i32 = 11;
const OPT_EVENTIGNORE: i32 = crate::options::ids::K_OPT_EVENTIGNORE;
const OPT_VAL_STRING: i32 = 2;
const SID_NONE: i32 = -6;

const EMPTY_COMMANDS: Commands = Commands {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};

// SAFETY: the tables are immutable; their pointers name process-lifetime Native objects.
unsafe impl Sync for EventName {}

// File-scope state of the retired file and of `auevents_name_map.generated.h`.
/// `static AutoCmdVec autocmds[NUM_EVENTS] = { 0 };`
pub(crate) static autocmds: SyncCell<[Commands; NUM_EVENTS]> =
    SyncCell::new([EMPTY_COMMANDS; NUM_EVENTS]);
/// `static AutoPatCmd *active_apc_list = NULL;`
pub(crate) static active_apc_list: SyncCell<*mut ActiveCommand> = SyncCell::new(ptr::null_mut());
/// `static bool au_need_clean = false;`
pub(crate) static au_need_clean: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
/// `static int autocmd_blocked = 0;`
pub(crate) static autocmd_blocked: core::sync::atomic::AtomicI32 =
    core::sync::atomic::AtomicI32::new(0);
/// `static bool autocmd_nested = false;`
pub(crate) static autocmd_nested: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
/// `static bool termresponse_changed = false;`
pub(crate) static termresponse_changed: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
/// `static int reovim_autocmd_nesting;`
pub(crate) static reovim_autocmd_nesting: core::sync::atomic::AtomicI32 =
    core::sync::atomic::AtomicI32::new(0);
/// `static bool reovim_autocmd_shell_busy;`
pub(crate) static reovim_autocmd_shell_busy: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
/// `static TriState pending_vimresume = kFalse;`
pub(crate) static pending_vimresume: core::sync::atomic::AtomicI32 =
    core::sync::atomic::AtomicI32::new(0);
/// `static bool reovim_autocmd_ui_recursive, reovim_autocmd_focus_recursive;`
pub(crate) static reovim_autocmd_ui_recursive: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
pub(crate) static reovim_autocmd_focus_recursive: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
/// `static Timestamp reovim_autocmd_focus_last_time;`
pub(crate) static reovim_autocmd_focus_last_time: core::sync::atomic::AtomicU64 =
    core::sync::atomic::AtomicU64::new(0);
/// `static int reovim_autocmd_filetype_recursive;`
pub(crate) static reovim_autocmd_filetype_recursive: core::sync::atomic::AtomicI32 =
    core::sync::atomic::AtomicI32::new(0);

#[inline]
pub(crate) fn need_clean() -> bool {
    au_need_clean.load(core::sync::atomic::Ordering::Relaxed)
}

#[inline]
pub(crate) fn set_need_clean(v: bool) {
    au_need_clean.store(v, core::sync::atomic::Ordering::Relaxed);
}

#[inline]
pub(crate) fn nested() -> bool {
    autocmd_nested.load(core::sync::atomic::Ordering::Relaxed)
}

#[inline]
pub(crate) fn set_nested(v: bool) {
    autocmd_nested.store(v, core::sync::atomic::Ordering::Relaxed);
}

#[inline]
pub(crate) fn nesting() -> i32 {
    reovim_autocmd_nesting.load(core::sync::atomic::Ordering::Relaxed)
}

#[inline]
pub(crate) fn inc_nesting() -> i32 {
    reovim_autocmd_nesting.fetch_add(1, core::sync::atomic::Ordering::Relaxed) + 1
}

#[inline]
pub(crate) fn dec_nesting() -> i32 {
    reovim_autocmd_nesting.fetch_sub(1, core::sync::atomic::Ordering::Relaxed) - 1
}

#[inline]
pub(crate) fn shell_busy() -> bool {
    reovim_autocmd_shell_busy.load(core::sync::atomic::Ordering::Relaxed)
}

#[inline]
pub(crate) fn set_shell_busy(v: bool) {
    reovim_autocmd_shell_busy.store(v, core::sync::atomic::Ordering::Relaxed);
}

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
macro_rules! event_table {
    ($(($text:literal, $event:expr)),* $(,)?) => {
        pub static EVENT_NAMES: [EventName; NUM_EVENTS] = [$(name($text, $event)),*];
        static EVENT_NAME_BYTES: [&'static [u8]; NUM_EVENTS] = [$($text.to_bytes()),*];
    };
}

event_table!(
    (c"BufAdd", 0),
    (c"BufCreate", 0),
    (c"BufDelete", -2),
    (c"BufEnter", -3),
    (c"BufFilePost", -4),
    (c"BufFilePre", -5),
    (c"BufHidden", -6),
    (c"BufLeave", -7),
    (c"BufModifiedSet", -8),
    (c"BufNew", -9),
    (c"BufNewFile", -10),
    (c"BufRead", -13),
    (c"BufReadCmd", -12),
    (c"BufReadPost", -13),
    (c"BufReadPre", -14),
    (c"BufUnload", -15),
    (c"BufWinEnter", -16),
    (c"BufWinLeave", -17),
    (c"BufWipeout", -18),
    (c"BufWrite", -22),
    (c"BufWriteCmd", -20),
    (c"BufWritePost", -21),
    (c"BufWritePre", -22),
    (c"ChanInfo", 23),
    (c"ChanOpen", 24),
    (c"CmdlineChanged", 25),
    (c"CmdlineEnter", 26),
    (c"CmdlineLeave", 27),
    (c"CmdlineLeavePre", 28),
    (c"CmdUndefined", 29),
    (c"CmdwinEnter", 30),
    (c"CmdwinLeave", 31),
    (c"ColorScheme", 32),
    (c"ColorSchemePre", 33),
    (c"CompleteChanged", 34),
    (c"CompleteDone", 35),
    (c"CompleteDonePre", 36),
    (c"CursorHold", -37),
    (c"CursorHoldI", -38),
    (c"CursorMoved", -39),
    (c"CursorMovedC", -40),
    (c"CursorMovedI", -41),
    (c"DiagnosticChanged", 42),
    (c"DiffUpdated", 43),
    (c"DirChanged", 44),
    (c"DirChangedPre", 45),
    (c"EncodingChanged", 46),
    (c"ExitPre", 47),
    (c"FileAppendCmd", -48),
    (c"FileAppendPost", -49),
    (c"FileAppendPre", -50),
    (c"FileChangedRO", -51),
    (c"FileChangedShell", -52),
    (c"FileChangedShellPost", -53),
    (c"FileEncoding", 46),
    (c"FileReadCmd", -55),
    (c"FileReadPost", -56),
    (c"FileReadPre", -57),
    (c"FileType", -58),
    (c"FileWriteCmd", -59),
    (c"FileWritePost", -60),
    (c"FileWritePre", -61),
    (c"FilterReadPost", -62),
    (c"FilterReadPre", -63),
    (c"FilterWritePost", -64),
    (c"FilterWritePre", -65),
    (c"FocusGained", 66),
    (c"FocusLost", 67),
    (c"FuncUndefined", 68),
    (c"GUIEnter", 69),
    (c"GUIFailed", 70),
    (c"InsertChange", -71),
    (c"InsertCharPre", -72),
    (c"InsertEnter", -73),
    (c"InsertLeave", -74),
    (c"InsertLeavePre", -75),
    (c"LspAttach", 76),
    (c"LspDetach", 77),
    (c"LspNotify", 78),
    (c"LspProgress", 79),
    (c"LspRequest", 80),
    (c"LspTokenUpdate", 81),
    (c"MarkSet", 82),
    (c"MenuPopup", 83),
    (c"ModeChanged", 84),
    (c"OptionSet", 85),
    (c"PackChanged", 86),
    (c"PackChangedPre", 87),
    (c"Progress", 88),
    (c"QuickFixCmdPost", 89),
    (c"QuickFixCmdPre", 90),
    (c"QuitPre", 91),
    (c"RecordingEnter", -92),
    (c"RecordingLeave", -93),
    (c"RemoteReply", 94),
    (c"SafeState", 95),
    (c"SearchWrapped", -96),
    (c"SessionLoadPost", 97),
    (c"SessionLoadPre", 98),
    (c"SessionWritePost", 99),
    (c"ShellCmdPost", 100),
    (c"ShellFilterPost", -101),
    (c"Signal", 102),
    (c"SourceCmd", 103),
    (c"SourcePost", 104),
    (c"SourcePre", 105),
    (c"SpellFileMissing", 106),
    (c"StdinReadPost", 107),
    (c"StdinReadPre", 108),
    (c"SwapExists", 109),
    (c"Syntax", 110),
    (c"TabClosed", 111),
    (c"TabClosedPre", 112),
    (c"TabEnter", 113),
    (c"TabLeave", 114),
    (c"TabNew", 115),
    (c"TabNewEntered", 116),
    (c"TermChanged", 117),
    (c"TermClose", 118),
    (c"TermEnter", 119),
    (c"TermLeave", 120),
    (c"TermOpen", 121),
    (c"TermRequest", 122),
    (c"TermResponse", 123),
    (c"TextChanged", -124),
    (c"TextChangedI", -125),
    (c"TextChangedP", -126),
    (c"TextChangedT", -127),
    (c"TextYankPost", -128),
    (c"UIEnter", 129),
    (c"UILeave", 130),
    (c"User", 131),
    (c"VimEnter", 132),
    (c"VimLeave", 133),
    (c"VimLeavePre", 134),
    (c"VimResized", 135),
    (c"VimResume", 136),
    (c"VimSuspend", 137),
    (c"WinClosed", -138),
    (c"WinEnter", -139),
    (c"WinLeave", -140),
    (c"WinNew", 141),
    (c"WinNewPre", 142),
    (c"WinResized", -143),
    (c"WinScrolled", -144),
);
pub(crate) static EVENT_HASH: [i32; 145] = [
    131, 0, 9, 102, 110, 115, 141, 11, 47, 82, 91, 129, 130, 3, 7, 19, 23, 24, 58, 69, 88, 113,
    114, 121, 132, 133, 139, 140, 76, 1, 111, 138, 2, 77, 95, 70, 6, 85, 118, 119, 120, 78, 142,
    103, 105, 136, 15, 67, 83, 12, 14, 44, 104, 5, 18, 80, 37, 135, 137, 143, 10, 109, 13, 134, 55,
    57, 94, 122, 66, 84, 86, 117, 124, 20, 22, 4, 16, 17, 30, 31, 79, 43, 38, 39, 144, 32, 73, 74,
    112, 26, 27, 29, 108, 100, 21, 54, 56, 59, 61, 35, 40, 41, 123, 71, 125, 126, 127, 128, 48, 50,
    51, 96, 63, 116, 45, 107, 72, 68, 60, 8, 25, 33, 49, 62, 65, 75, 81, 87, 90, 92, 93, 98, 97,
    101, 64, 28, 46, 34, 36, 89, 99, 52, 106, 42, 53,
];
pub(crate) static ENGINE_FLAGS: [u16; NUM_EVENTS] = [
    0, 0, 0, 128, 0, 0, 0, 256, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 512, 0, 0, 4, 0, 0, 0, 2, 2, 2, 2, 2,
    2, 2, 3, 3, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 2, 2, 0, 0, 0, 4, 0, 0, 8, 16, 0, 0, 0, 0, 34, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 2, 3, 3, 0, 0, 2, 2, 2, 0, 0,
    0, 2, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 66, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 2, 0, 4, 4, 0, 0, 0, 2, 128, 256, 0, 0, 2, 2,
];

/// Safe accessor for the static event name bytes in `EVENT_NAMES[idx]`.
pub(crate) fn event_name_bytes(idx: usize) -> &'static [u8] {
    EVENT_NAME_BYTES[idx]
}

pub(super) fn reovim_autocmd_group_message(kind: i32, name: Option<&CStr>) {
    use crate::message::{FormatArg, semsg_fmt};
    let name_ptr: *const u8 = name.map_or(c"".as_ptr().cast(), |s| s.as_ptr().cast());
    // SAFETY: Format literals are static C strings and `name_ptr` is a valid NUL-terminated C string.
    unsafe {
        match kind {
            0 => {
                semsg_fmt(
                    c"E367: No such group: \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(name_ptr)],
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
                    &[FormatArg::Str(name_ptr)],
                );
            }
            4 => {
                semsg_fmt(
                    c"E216: No such event: %s".as_ptr().cast(),
                    &[FormatArg::Str(name_ptr)],
                );
            }
            5 => {
                semsg_fmt(
                    c"E216: No such group or event: %s".as_ptr().cast(),
                    &[FormatArg::Str(name_ptr)],
                );
            }
            _ => {}
        }
    }
}
pub(super) fn reovim_autocmd_execution_verbose(kind: i32, text: Option<&CStr>) {
    let text_ptr: *const u8 = text.map_or(c"".as_ptr().cast(), |s| s.as_ptr().cast());
    // SAFETY: Format literals are static C strings and `text_ptr` is a valid NUL-terminated C string.
    unsafe {
        match kind {
            0 => verbose_enter(),
            1 => {
                crate::message::smsg_fmt(
                    0,
                    c"Executing %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text_ptr)],
                );
            }
            2 => verbose_leave(),
            3 => verbose_enter_scroll(),
            4 => {
                crate::message::smsg_fmt(
                    0,
                    c"autocommand %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text_ptr)],
                );
                msg_puts(c"\n".as_ptr().cast());
            }
            5 => verbose_leave_scroll(),
            _ => {}
        }
    }
}
/// `set_option_direct(kOptEventignore, CSTR_AS_OPTVAL(text), 0, SID_NONE)`.
pub(super) fn reovim_autocmd_set_ignore(text: Option<&CStr>) {
    let (data, size) = match text {
        None => (ptr::null_mut(), 0),
        Some(s) => (s.as_ptr().cast_mut().cast(), s.to_bytes().len()),
    };
    let value = crate::options::OptionValue {
        kind: OPT_VAL_STRING,
        data: crate::options::OptionData {
            string: crate::options::OptionString { data, size },
        },
    };
    // SAFETY: `value` carries either null/0 or a valid NUL-terminated string for `OPT_EVENTIGNORE`.
    unsafe {
        crate::options::option_retired::c_set_option_direct(OPT_EVENTIGNORE, value, 0, SID_NONE);
    }
}
pub(super) fn reovim_autocmd_command_message(kind: i32, text: Option<&CStr>, number: i32) {
    let text_ptr: *const u8 = text.map_or(c"".as_ptr().cast(), |s| s.as_ptr().cast());
    // SAFETY: Format/message literals are static C strings and `text_ptr` is a valid NUL-terminated C string.
    unsafe {
        match kind {
            0 => msg_start(),
            1 => msg_ext_set_kind(c"list_cmd".as_ptr().cast()),
            2 => msg_puts(text_ptr),
            3 => msg_clr_eos(),
            4 => {
                msg_end();
            }
            5 => msg_putchar(i32::from(b'\n')),
            6 => msg_puts_hl(text_ptr, number, false),
            7 => msg_advance(number),
            8 => {
                msg_outtrans(text_ptr, 0, false);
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
pub(super) fn reovim_autocmd_configure_window(window: *mut c_void) {
    // SAFETY: Caller passes a live `win_T` pointer whose `w_config` field is initialized.
    unsafe {
        win_config_float(
            window,
            window.byte_add(WINDOW_CONFIG).cast::<Config>().read(),
        )
    }
}

pub(super) fn reovim_autocmd_get_bang() -> i64 {
    // SAFETY: Editor main thread with initialized v: variables.
    unsafe { get_vim_var_nr(VV_CMDBANG) }
}

pub(super) fn reovim_autocmd_set_bang(number: i64) {
    // SAFETY: Editor main thread with initialized v: variables.
    unsafe { set_vim_var_nr(VV_CMDBANG, number) }
}

pub(super) fn reovim_autocmd_deep_error() {
    // SAFETY: Static NUL-terminated error message on the main thread.
    unsafe {
        emsg(c"E218: Autocommand nesting too deep".as_ptr().cast());
    }
}

pub(super) fn reovim_autocmd_stack_check(_before: i32) {}

pub(super) fn reovim_autocmd_translate(text: *const u8) -> *const u8 {
    text
}

pub(super) fn reovim_autocmd_response() -> *mut u8 {
    // SAFETY: Editor main thread with initialized v: variables.
    unsafe { get_vim_var_str(VV_TERMRESPONSE) }
}

pub(super) fn reovim_autocmd_dispatch_message(kind: i32, text: Option<&CStr>) {
    let text_ptr: *const u8 = text.map_or(c"".as_ptr().cast(), |s| s.as_ptr().cast());
    // SAFETY: Format strings are static literals; `text_ptr` is a valid NUL-terminated C string.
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
                &[crate::message::FormatArg::Str(text_ptr)],
            );
        }
    }
}

/// `static void deferred_event(void **argv)`.
pub(super) unsafe extern "C" fn deferred_event(argv: *mut *mut c_void) {
    context::reovim_autocmd_deferred(argv)
}
/// `static void vimresume_event(void **argv)`.
pub(super) unsafe extern "C" fn vimresume_event(argv: *mut *mut c_void) {
    triggers::reovim_autocmd_resume(argv, NO_HOST)
}

// The host tables of the retired file, field for field in the order of the C initializers.

/// Host argument of the retained entry points whose host table became empty.
const NO_HOST: *const c_void = ptr::null();

/// The C entry points of the retired file: each one forwards to its Rust kernel with the
/// host the C body passed.
macro_rules! entry_fn {
    ($c:ident ($($arg:ident: $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point contract of the retired `autocmd.c`.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c($($arg: $ty),*) -> $ret {
            $body
        }
    };
}

macro_rules! entries {
    ($($c:ident ($($arg:ident: $ty:ty),*) -> $ret:ty = $kernel:path [$($host:ident)?];)*) => {$(
        entry_fn!($c ($($arg: $ty),*) -> $ret, {
            // SAFETY: Caller obeys the Neovim `autocmd` C ABI.
            unsafe { $kernel($($arg,)* $($host)?) }
        });
    )*};
}

entry_fn!(
    event_nr2name(event: i32) -> *const u8,
    super::reovim_autocmd_event_name(event, NO_HOST)
);
entry_fn!(
    get_event_name_no_group(xp: *mut c_void, idx: i32, win: bool) -> *mut u8,
    groups::reovim_autocmd_event_no_group(xp, idx, win, NO_HOST)
);
entry_fn!(
    augroup_name(group: i32) -> *mut u8,
    groups::reovim_autocmd_group_name(group, NO_HOST)
);
entry_fn!(
    expand_get_augroup_name(xp: *mut c_void, idx: i32) -> *mut u8,
    groups::reovim_autocmd_expand_group(xp, idx, NO_HOST)
);
entry_fn!(
    expand_get_event_name(xp: *mut c_void, idx: i32) -> *mut u8,
    groups::reovim_autocmd_expand_event(xp, idx, NO_HOST)
);
entry_fn!(
    block_autocmds() -> (),
    dispatch::reovim_autocmd_block()
);
entry_fn!(
    is_autocmd_blocked() -> bool,
    dispatch::reovim_autocmd_is_blocked()
);
entry_fn!(
    aucmd_del_for_event_and_group(event: i32, group: i32) -> (),
    registry::reovim_autocmd_delete_group_event(event, group, NO_HOST)
);
entry_fn!(
    au_get_autocmds_for_event(event: i32) -> *mut Commands,
    registry::reovim_autocmd_commands(event, NO_HOST)
);
entry_fn!(
    free_all_autocmds() -> (),
    registry::reovim_autocmd_free_all(NO_HOST)
);
entry_fn!(
    is_aucmd_win(win: *mut c_void) -> bool,
    context::reovim_autocmd_is_window(win)
);
entry_fn!(
    has_event(event: i32) -> bool,
    dispatch::reovim_autocmd_has_event(event)
);
entry_fn!(
    trigger_cursorhold() -> bool,
    dispatch::reovim_autocmd_trigger_cursorhold()
);
entry_fn!(
    unblock_autocmds() -> (),
    dispatch::reovim_autocmd_unblock()
);
entry_fn!(
    autocmd_delete_id(id: i64) -> bool,
    registry::reovim_autocmd_delete_id(id, NO_HOST)
);
entry_fn!(
    do_autocmd(eap: *mut c_void, arg_in: *mut u8, forceit: i32) -> (),
    commands::reovim_autocmd_command(eap, arg_in, forceit, NO_HOST)
);
entry_fn!(
    do_all_autocmd_events(
        pat: *const u8,
        once: bool,
        nested: i32,
        cmd: *const u8,
        del: bool,
        group: i32,
    ) -> (),
    registration::reovim_autocmd_all_events(pat, once, nested, cmd, del, group)
);
entry_fn!(
    do_autocmd_event(
        event: i32,
        pat: *const u8,
        once: bool,
        nested: i32,
        cmd: *const u8,
        del: bool,
        group: i32,
    ) -> i32,
    registration::reovim_autocmd_event_modify(event, pat, once, nested, cmd, del, group)
);
entry_fn!(
    autocmd_register(
        id: i64,
        event: i32,
        pat: *const u8,
        patlen: i32,
        group: i32,
        once: bool,
        nested: bool,
        desc: *const u8,
        handler_cmd: *const u8,
        handler_fn: *mut Callback,
    ) -> i32,
    registration::reovim_autocmd_register(registration::RegisterArgs {
        id,
        event,
        text: pat,
        length: patlen,
        group,
        once,
        nested,
        desc,
        command: handler_cmd,
        callback: handler_fn,
    })
);
entry_fn!(
    ex_doautoall(eap: *mut c_void) -> (),
    context::reovim_autocmd_all_buffers(eap)
);
entry_fn!(
    aucmd_defer(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        group: i32,
        buf: *mut c_void,
        eap: *mut c_void,
        data: *mut ApiObject,
    ) -> (),
    context::reovim_autocmd_defer(event, fname, fname_io, group, buf, eap, data)
);
entry_fn!(
    apply_autocmds(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool,
    dispatch::reovim_autocmd_apply(event, fname, fname_io, force, buf)
);
entry_fn!(
    apply_autocmds_exarg(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
        eap: *mut c_void,
    ) -> bool,
    dispatch::reovim_autocmd_apply_exarg(event, fname, fname_io, force, buf, eap)
);
entry_fn!(
    has_autocmd(event: i32, sfname: *mut u8, buf: *mut c_void) -> bool,
    execution::reovim_autocmd_has_match(event, sfname, buf, NO_HOST)
);
entry_fn!(
    set_context_in_autocmd(xp: *mut c_void, arg: *mut u8, doautocmd: bool) -> *mut u8,
    commands::reovim_autocmd_context(xp, arg, doautocmd, NO_HOST)
);
entry_fn!(
    autocmd_delete_event(group: i32, event: i32, pat: *const u8) -> i32,
    registration::reovim_autocmd_delete_event(group, event, pat)
);
entry_fn!(
    augroup_add(name: *const u8) -> i32,
    groups::reovim_autocmd_group_add(name, NO_HOST)
);
entry_fn!(
    augroup_del(name: *const u8, stupid_legacy_mode: bool) -> (),
    groups::reovim_autocmd_group_delete(name, stupid_legacy_mode, NO_HOST)
);
entry_fn!(
    augroup_find(name: *const u8) -> i32,
    groups::reovim_autocmd_group_find(name, NO_HOST)
);
entry_fn!(
    augroup_exists(name: *const u8) -> bool,
    groups::reovim_autocmd_group_exists(name, NO_HOST)
);
entry_fn!(
    au_exists(arg: *const u8) -> bool,
    groups::reovim_autocmd_exists(arg, NO_HOST)
);

entries! {
    autocmd_init() -> () = commands::reovim_autocmd_queue_init[NO_HOST];
    autocmd_free_all_mem() -> () = commands::reovim_autocmd_queue_free[NO_HOST];
    aubuflocal_remove(buf: *mut c_void) -> () = registration::reovim_autocmd_remove_buffer[NO_HOST];
    do_augroup(arg: *mut u8, del_group: bool) -> () = commands::reovim_autocmd_group_command[NO_HOST];
    event_name2nr(start: *const u8, end: *mut *mut u8) -> i32 = super::reovim_autocmd_event_parse[NO_HOST];
    event_name2nr_str(str: ApiString) -> i32 = super::reovim_autocmd_event_string[NO_HOST];
    event_ignored(event: i32, ei: *mut u8) -> bool = super::reovim_autocmd_event_ignored[NO_HOST];
    check_ei(ei: *mut u8) -> i32 = super::reovim_autocmd_check_ignored[NO_HOST];
    au_event_disable(what: *mut u8) -> *mut u8 = dispatch::reovim_autocmd_disable_event[];
    au_event_restore(old_ei: *mut u8) -> () = dispatch::reovim_autocmd_restore_event[];
    do_doautocmd(arg_start: *mut u8, do_msg: bool, did_something: *mut bool) -> i32 =
        dispatch::reovim_autocmd_do[];
    aucmd_prepbuf(aco: *mut AutoCommandSave, buf: *mut c_void) -> () = context::reovim_autocmd_prepare[];
    aucmd_restbuf(aco: *mut AutoCommandSave) -> () = context::reovim_autocmd_restore[];
    apply_autocmds_retval(event: i32, fname: *mut u8, fname_io: *mut u8, force: bool, buf: *mut c_void,
                          retval: *mut i32) -> bool = dispatch::reovim_autocmd_apply_retval[];
    autocmd_supported(event: *const u8) -> bool = super::reovim_autocmd_supported[NO_HOST];
    aupat_get_buflocal_nr(pat: *const u8, patlen: i32) -> i32 = super::reovim_autocmd_local_number[NO_HOST];
    aupat_normalize_buflocal_pat(dest: *mut u8, pat: *const u8, patlen: i32, buflocal_nr: i32) -> () =
        super::reovim_autocmd_normalize[NO_HOST];
    aucmd_handler_to_string(ac: *mut crate::value::abi_types::Command) -> *mut u8 =
        registry::reovim_autocmd_handler_string[NO_HOST];
    may_trigger_vim_suspend_resume(suspend: bool) -> () = triggers::reovim_autocmd_suspend_resume[NO_HOST];
    do_autocmd_uienter(chanid: u64, attached: bool) -> () = triggers::reovim_autocmd_ui[NO_HOST];
    do_autocmd_focusgained(gained: bool) -> () = triggers::reovim_autocmd_focus[NO_HOST];
    do_filetype_autocmd(buf: *mut c_void, force: bool) -> bool = triggers::reovim_autocmd_filetype[NO_HOST];
}

/// `bool apply_autocmds_group(...)`: the kernels call it directly; `C-unwind` as before.
///
/// # Safety
/// Retains the C entry point contract of the retired `autocmd.c`.
#[allow(clippy::too_many_arguments)]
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
    // SAFETY: Caller obeys the Neovim `apply_autocmds_group` C ABI.
    unsafe { engine::reovim_autocmd_engine(event, fname, fname_io, force, group, buf, eap, data) }
}

/// `char *getnextac(int c, void *cookie, int indent, bool do_concat)`: the `do_cmdline`
/// getter of the engine host, hence `C-unwind` (the `Getter` type).
///
/// # Safety
/// Retains the C entry point contract of the retired `autocmd.c`.
pub unsafe extern "C-unwind" fn getnextac(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    // SAFETY: Caller obeys the Neovim `getnextac` C ABI.
    unsafe { execution::reovim_autocmd_getnext(c, cookie, indent, do_concat, NO_HOST) }
}

/// `void do_termresponse_autocmd(const String sequence)`: `reovim_autocmd_unblock` calls it
/// directly.
///
/// # Safety
/// Retains the C entry point contract of the retired `autocmd.c`.
pub unsafe extern "C-unwind" fn do_termresponse_autocmd(sequence: ApiString) {
    // SAFETY: Caller obeys the Neovim `do_termresponse_autocmd` C ABI.
    unsafe { execution::reovim_autocmd_termresponse(sequence, NO_HOST) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_table_invariants() {
        assert_eq!(EVENT_NAMES.len(), NUM_EVENTS);
        assert_eq!(EVENT_NAME_BYTES.len(), NUM_EVENTS);
        assert_eq!(EVENT_HASH.len(), NUM_EVENTS);
        assert_eq!(ENGINE_FLAGS.len(), NUM_EVENTS);

        for (i, entry) in EVENT_NAMES.iter().enumerate() {
            let bytes = event_name_bytes(i);
            assert_eq!(entry.length, bytes.len());
            assert!(!bytes.is_empty());
        }

        let mut seen = [false; NUM_EVENTS];
        for &idx in &EVENT_HASH {
            let u = idx as usize;
            assert!(!seen[u]);
            seen[u] = true;
        }
        assert!(seen.into_iter().all(|v| v));
    }
}
