//! Compile-time addresses that replaced `WindowHost` pointer fields (batch 21 h2): each const is
//! the address the `reovim_window_host` initializer stored, naming the same global or table. The doc
//! comment is the C initializer expression of the removed field.
#![allow(unused_imports)]
use super::*;

/// `(void **)&lastused_tabpage`
pub(crate) const LAST_TAB: *mut *mut c_void = crate::value::window::eval_retired::lastused_tabpage
    .get()
    .cast();
/// `&p_wh`
pub(crate) const WANTED_HEIGHT: *const i64 = crate::value::window::eval_retired::p_wh
    .get()
    .cast_const()
    .cast();
/// `&p_wmw`
pub(crate) const MIN_WIDTH: *const i64 = crate::value::window::eval_retired::p_wmw
    .get()
    .cast_const()
    .cast();
/// `&p_wiw`
pub(crate) const WANTED_WIDTH: *const i64 = crate::value::window::eval_retired::p_wiw
    .get()
    .cast_const()
    .cast();
/// `&p_stal`
pub(crate) const SHOW_TABLINE: *const i64 = crate::value::window::eval_retired::p_stal
    .get()
    .cast_const()
    .cast();
/// `&tcl_flags`
pub(crate) const TABCLOSE_FLAGS: *const u32 = crate::value::window::eval_retired::tcl_flags
    .get()
    .cast_const()
    .cast();
/// `&skip_win_fix_scroll`
pub(crate) const SKIP_SCROLL_FIX: *const bool =
    crate::value::window::eval_retired::skip_win_fix_scroll
        .get()
        .cast_const()
        .cast();
/// `&p_spk`
pub(crate) const SPLIT_KEEP: *const *mut u8 = crate::value::window::eval_retired::p_spk
    .get()
    .cast_const()
    .cast();
/// `&exiting`
pub(crate) const EXITING: *const bool = crate::value::window::eval_retired::exiting
    .get()
    .cast_const()
    .cast();
/// `&clear_cmdline`
pub const CLEAR_CMDLINE: *mut bool = crate::value::window::eval_retired::clear_cmdline
    .get()
    .cast();
/// `&stop_insert_mode`
pub(crate) const STOP_INSERT: *mut bool = crate::value::window::eval_retired::stop_insert_mode
    .get()
    .cast();
/// `&State`
pub(crate) const STATE: *const i32 = crate::value::window::eval_retired::State
    .get()
    .cast_const()
    .cast();
/// `&starting`
pub(crate) const STARTING: *const i32 = crate::value::window::eval_retired::starting
    .get()
    .cast_const()
    .cast();
/// `e_invarg`
pub(crate) const INVALID_ARGUMENT: *const u8 =
    (&raw const crate::value::window::eval_retired::e_invarg).cast();
/// `&p_ead`
pub(crate) const EQUAL_DIRECTION: *const *mut u8 = crate::value::window::eval_retired::p_ead
    .get()
    .cast_const()
    .cast();
/// `&postponed_split_tab`
pub(crate) const POSTPONED_TAB: *mut i32 = crate::value::window::eval_retired::postponed_split_tab
    .get()
    .cast();
/// `&globaldir`
pub(crate) const GLOBAL_DIR: *mut *mut u8 =
    crate::value::window::eval_retired::globaldir.get().cast();
/// `&last_chdir_reason`
pub(crate) const LAST_CHDIR_REASON: *mut *mut u8 =
    crate::value::window::eval_retired::last_chdir_reason
        .get()
        .cast();
/// `(void **)&aucmd_win_vec.items`
pub(crate) const AUCMD_ITEMS: *mut *mut c_void = crate::value::window::eval_retired::aucmd_win_vec
    .get()
    .wrapping_byte_add(crate::value::window::eval_retired::KV_ITEMS)
    .cast();
/// `&aucmd_win_vec.size`
pub(crate) const AUCMD_COUNT: *const usize = crate::value::window::eval_retired::aucmd_win_vec
    .get()
    .cast_const()
    .wrapping_byte_add(crate::value::window::eval_retired::KV_SIZE)
    .cast();
/// `&global_alist`
pub(crate) const GLOBAL_ALIST: *mut c_void = crate::value::window::eval_retired::global_alist
    .get()
    .cast();
/// `(void **)&au_pending_free_win`
pub(crate) const PENDING_FREE_WIN: *mut *mut c_void =
    crate::value::window::eval_retired::au_pending_free_win
        .get()
        .cast();
/// `&p_confirm`
pub(crate) const CONFIRM: *const i32 = crate::value::window::eval_retired::p_confirm
    .get()
    .cast_const()
    .cast();
/// `&p_write`
pub(crate) const WRITE_ENABLED: *const i32 = crate::value::window::eval_retired::p_write
    .get()
    .cast_const()
    .cast();
/// `&cmdmod.cmod_flags`
pub(crate) const COMMAND_FLAGS: *const i32 = crate::value::window::eval_retired::cmdmod
    .get()
    .cast_const()
    .wrapping_byte_add(crate::value::window::eval_retired::CMOD_FLAGS)
    .cast();
/// `&cmdline_row`
pub(crate) const CMDLINE_ROW_MUT: *mut i32 =
    crate::value::window::eval_retired::cmdline_row.get().cast();
/// `&full_screen`
pub const FULL_SCREEN: *const bool = crate::value::window::eval_retired::full_screen
    .get()
    .cast_const()
    .cast();
/// `&default_grid`
pub(crate) const DEFAULT_GRID: *mut c_void = crate::value::window::eval_retired::default_grid
    .get()
    .cast();
/// `&no_mapping`
pub(crate) const NO_MAPPING: *mut i32 = crate::value::window::eval_retired::no_mapping.get().cast();
/// `&allow_keys`
pub(crate) const ALLOW_KEYS: *mut i32 = crate::value::window::eval_retired::allow_keys.get().cast();
/// `&p_pvh`
pub(crate) const PREVIEW_HEIGHT: *const i64 = crate::value::window::eval_retired::p_pvh
    .get()
    .cast_const()
    .cast();
/// `&mouse_grid`
pub(crate) const MOUSE_GRID: *const i32 = crate::value::window::eval_retired::mouse_grid
    .get()
    .cast_const()
    .cast();
/// `(void **)&lastbuf`
pub(crate) const LAST_BUFFER: *mut *mut c_void =
    crate::value::window::eval_retired::lastbuf.get().cast();
/// `&p_hid`
pub(crate) const HIDDEN_OPTION: *const i32 = crate::value::window::eval_retired::p_hid
    .get()
    .cast_const()
    .cast();
/// `&jop_flags`
pub(crate) const JUMP_OPTIONS: *const u32 = crate::value::window::eval_retired::jop_flags
    .get()
    .cast_const()
    .cast();
/// `&p_fdls`
pub(crate) const FOLDLEVEL_START: *const i64 = crate::value::window::eval_retired::p_fdls
    .get()
    .cast_const()
    .cast();
/// `&updating_screen`
pub(crate) const UPDATING_SCREEN: *const bool = crate::value::window::eval_retired::updating_screen
    .get()
    .cast_const()
    .cast();
/// `&p_acd`
pub(crate) const AUTO_CHDIR_OPTION: *const i32 = crate::value::window::eval_retired::p_acd
    .get()
    .cast_const()
    .cast();
/// `&p_mls`
pub(crate) const MODELINE_LINES: *const i64 = crate::value::window::eval_retired::p_mls
    .get()
    .cast_const()
    .cast();
/// `&secure`
pub(crate) const MODELINE_SECURE: *mut i32 =
    crate::value::window::eval_retired::secure.get().cast();
/// `&current_sctx`
pub(crate) const MODELINE_CONTEXT: *mut crate::value::abi_types::ScriptContext =
    crate::value::window::eval_retired::current_sctx
        .get()
        .cast();
/// `IObuff`
pub(crate) const IO_BUFFER: *mut u8 = crate::value::window::eval_retired::IObuff.get().cast();
/// `(void **)&au_pending_free_buf`
pub(crate) const PENDING_FREE_BUFFER: *mut *mut c_void =
    crate::value::window::eval_retired::au_pending_free_buf
        .get()
        .cast();
/// `&swap_exists_did_quit`
pub(crate) const SWAP_DID_QUIT: *mut bool =
    crate::value::window::eval_retired::swap_exists_did_quit
        .get()
        .cast();
/// `reovim_buffer_skip_help_commands`
pub(crate) const SKIP_HELP_COMMANDS: *const i32 =
    (&raw const crate::value::window::eval_retired::SKIP_HELP_COMMANDS).cast();
/// `&p_report`
pub(crate) const BUFFER_REPORT: *const i64 = crate::value::window::eval_retired::p_report
    .get()
    .cast_const()
    .cast();
/// `&p_title`
pub(crate) const TITLE_ENABLED: *const i32 = crate::value::window::eval_retired::p_title
    .get()
    .cast_const()
    .cast();
/// `&p_icon`
pub(crate) const ICON_ENABLED: *const i32 = crate::value::window::eval_retired::p_icon
    .get()
    .cast_const()
    .cast();
/// `&p_titlelen`
pub(crate) const TITLE_LENGTH: *const i64 = crate::value::window::eval_retired::p_titlelen
    .get()
    .cast_const()
    .cast();
/// `&p_titlestring`
pub(crate) const TITLE_FORMAT: *mut *mut u8 = crate::value::window::eval_retired::p_titlestring
    .get()
    .cast();
/// `&p_iconstring`
pub(crate) const ICON_FORMAT: *mut *mut u8 = crate::value::window::eval_retired::p_iconstring
    .get()
    .cast();
/// `&stl_syntax`
pub(crate) const STATUSLINE_SYNTAX: *const i32 = crate::value::window::eval_retired::stl_syntax
    .get()
    .cast_const()
    .cast();
/// `&need_maketitle`
pub(crate) const NEED_TITLE: *mut bool = crate::value::window::eval_retired::need_maketitle
    .get()
    .cast();
/// `NameBuff`
pub(crate) const LIST_NAME_BUFFER: *mut u8 =
    crate::value::window::eval_retired::NameBuff.get().cast();
/// `&au_new_curbuf`
pub(crate) const AUTOCOMMAND_NEW_BUFFER: *mut c_void =
    crate::value::window::eval_retired::au_new_curbuf
        .get()
        .cast();
/// `&p_wic`
pub(crate) const COMPLETION_IGNORE_CASE: *const i32 = crate::value::window::eval_retired::p_wic
    .get()
    .cast_const()
    .cast();
/// `&p_bex`
pub(crate) const BACKUP_EXTENSION: *mut *mut u8 =
    crate::value::window::eval_retired::p_bex.get().cast();
/// `&p_bdir`
pub(crate) const BACKUP_DIRECTORIES: *mut *mut u8 =
    crate::value::window::eval_retired::p_bdir.get().cast();
/// `&p_bk`
pub(crate) const KEEP_BACKUP: *const i32 = crate::value::window::eval_retired::p_bk
    .get()
    .cast_const()
    .cast();
/// `HAVE_XATTR` (`true` when config.h defines it, else `false`)
pub(crate) const HAS_FILE_XATTR: bool = crate::value::window::eval_retired::HAS_FILE_XATTR;
/// `O_CREAT|O_WRONLY|O_EXCL|O_NOFOLLOW`
pub(crate) const BACKUP_PROBE_OPEN_FLAGS: i32 =
    crate::value::window::eval_retired::BACKUP_PROBE_OPEN_FLAGS;
/// `O_APPEND`
pub(crate) const WRITE_OPEN_APPEND: i32 = crate::value::window::eval_retired::O_APPEND;
/// `O_CREAT`
pub(crate) const WRITE_OPEN_CREATE: i32 = crate::value::window::eval_retired::O_CREAT;
/// `O_TRUNC`
pub(crate) const WRITE_OPEN_TRUNCATE: i32 = crate::value::window::eval_retired::O_TRUNC;
/// `O_CREAT|O_EXCL|O_NOFOLLOW`
pub(crate) const WRITE_PATCH_OPEN_FLAGS: i32 = crate::value::window::eval_retired::PATCH_OPEN_FLAGS;
/// `UV_ENOTSUP`
pub(crate) const WRITE_SYNC_UNSUPPORTED: i32 = crate::value::window::eval_retired::UV_ENOTSUP;
/// `&p_wb`
pub(crate) const WRITE_BACKUP_ENABLED: *const i32 = crate::value::window::eval_retired::p_wb
    .get()
    .cast_const()
    .cast();
/// `&p_pm`
pub(crate) const WRITE_PATCH_MODE: *mut *mut u8 =
    crate::value::window::eval_retired::p_pm.get().cast();
/// `&p_bsk`
pub(crate) const WRITE_BACKUP_SKIP: *mut *mut u8 =
    crate::value::window::eval_retired::p_bsk.get().cast();
/// `&p_ccv`
pub(crate) const WRITE_CHARCONVERT: *mut *mut u8 =
    crate::value::window::eval_retired::p_ccv.get().cast();
/// `&p_fs`
pub(crate) const WRITE_FSYNC_ENABLED: *const i32 = crate::value::window::eval_retired::p_fs
    .get()
    .cast_const()
    .cast();
