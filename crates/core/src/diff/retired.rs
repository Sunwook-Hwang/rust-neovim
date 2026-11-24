//! Direct C entry points and lazily-initialized host structs for retired `diff.c`.
#![allow(unused_imports, private_interfaces)]
use super::{
    Block, Buffers, DiffTabs, SLOTS,
    anchors::{self, Anchors},
    commands::{self, Commands},
    edit,
    files::Files,
    functions::{self, Highlights},
    inline, options, patch,
    status::{self, Change, DiffLine},
    update::{self, Update},
    windows::{self, SavedOptions},
};
use crate::{
    command::ranges::Exarg,
    cursor::viewport,
    options::{OptionHost, field, option_variable},
    storage::memfile,
    value::{Value, normal_mode::NormalHost, window::WindowHost},
};
use core::{ffi::c_void, mem::size_of};
use std::sync::OnceLock;

const DIFF_FILLER: i32 = 0x001;
const DIFF_INTERNAL: i32 = 0x200;
const DIFF_CLOSE_OFF: i32 = 0x400;
const DIFF_LINEMATCH: i32 = 0x1000;
const DIFF_INLINE_CHAR: i32 = 0x8000;
const XDF_INDENT_HEURISTIC: i32 = 1 << 23;
const UPD_VALID: i32 = 10;
const EVENT_DIFFUPDATED: i32 = 43;
const K_OPT_DIFF: i32 = 70;
const K_OPT_DIFFANCHORS: i32 = 71;
const K_OPT_DIFFEXPR: i32 = 72;
const K_OPT_DIFFOPT: i32 = 73;
const K_OPT_SHELLREDIR: i32 = 260;
const OPT_GLOBAL: i32 = 0x01;
const OPT_LOCAL: i32 = 0x02;
const CMD_SPLIT: i32 = 420;
const CMD_DIFFGET: i32 = 119;
const CMD_DIFFPUT: i32 = 122;
const K_OPT_BO_FLAG_OPERATOR: u32 = 0x4000;
const DB_COUNT: i32 = 8;
const MAX_DIFF_ANCHORS: i32 = 20;

const HLF_ADD: i32 = 30;
const HLF_CHD: i32 = 31;
const HLF_TXD: i32 = 33;
const HLF_TXA: i32 = 34;

static mut DIFF_BUSY: bool = false;
static mut DIFF_NEED_UPDATE: bool = false;
static mut DIFF_FLAGS: i32 =
    DIFF_INTERNAL | DIFF_FILLER | DIFF_CLOSE_OFF | DIFF_LINEMATCH | DIFF_INLINE_CHAR;
static mut DIFF_ALGORITHM: i32 = XDF_INDENT_HEURISTIC;
static mut LINEMATCH_LINES: i32 = 40;
static mut DIFF_A_WORKS: i32 = -1; // kNone
static mut SIMPLE_DIFFLINE_CHANGE: Change = Change {
    start: [0; SLOTS],
    end: [0; SLOTS],
    start_line: [0; SLOTS],
    end_line: [0; SLOTS],
};

unsafe impl Send for DiffTabs {}
unsafe impl Sync for DiffTabs {}
unsafe impl Send for Files {}
unsafe impl Sync for Files {}
unsafe impl Send for Anchors {}
unsafe impl Sync for Anchors {}
unsafe impl Send for Update {}
unsafe impl Sync for Update {}
unsafe impl Send for SavedOptions {}
unsafe impl Sync for SavedOptions {}
unsafe impl Send for Commands {}
unsafe impl Sync for Commands {}

unsafe extern "C" {
    static reovim_normal_mode_host: NormalHost;
    static reovim_option_host: OptionHost;
}

unsafe extern "C" fn diff_file_error(code: i32) {
    unsafe {
        match code {
            0 => {
                crate::message::emsg(c"E960: Problem creating the internal diff".as_ptr().cast());
            }
            1 => {
                crate::message::emsg(c"E810: Cannot read or write temp files".as_ptr().cast());
            }
            2 => {
                crate::message::emsg(c"E97: Cannot create diffs".as_ptr().cast());
            }
            3 => {
                crate::message::emsg(c"E98: Cannot read diff output".as_ptr().cast());
            }
            4 => {
                crate::message::semsg_fmt(
                    c"E96: Cannot diff more than %d buffers".as_ptr().cast(),
                    &[crate::message::FormatArg::Unsigned(DB_COUNT as u64)],
                );
            }
            5 => {
                crate::message::emsg(c"E186: No previous directory".as_ptr().cast());
            }
            6 => {
                crate::message::emsg(c"E816: Cannot read patch output".as_ptr().cast());
            }
            _ => {}
        }
    }
}

unsafe extern "C" fn diff_anchor_error(code: i32) {
    unsafe {
        match code {
            0 => {
                crate::message::emsg(
                    c"E1562: Diff anchors cannot be used with hidden diff windows"
                        .as_ptr()
                        .cast(),
                );
            }
            1 => {
                crate::message::emsg(c"E16: Invalid range".as_ptr().cast());
            }
            2 => {
                crate::message::semsg_fmt(
                    c"E1549: Cannot have more than %d diff anchors"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Unsigned(MAX_DIFF_ANCHORS as u64)],
                );
            }
            3 => {
                crate::message::emsg(c"E1550: Failed to find all diff anchors".as_ptr().cast());
            }
            _ => {}
        }
    }
}

unsafe extern "C" fn diff_command_error(code: i32, arg: *const u8) {
    unsafe {
        match code {
            99 => {
                crate::message::emsg(c"E99: Current buffer is not in diff mode".as_ptr().cast());
            }
            100 => {
                crate::message::emsg(c"E100: No other buffer in diff mode".as_ptr().cast());
            }
            101 => {
                crate::message::emsg(
                    c"E101: More than two buffers in diff mode, don't know which one to use"
                        .as_ptr()
                        .cast(),
                );
            }
            102 => {
                crate::message::semsg_fmt(
                    c"E102: Can't find buffer \"%s\"".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(arg)],
                );
            }
            103 => {
                crate::message::semsg_fmt(
                    c"E103: Buffer \"%s\" is not in diff mode".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(arg)],
                );
            }
            787 => {
                crate::message::emsg(c"E787: Buffer changed unexpectedly".as_ptr().cast());
            }
            793 => {
                crate::message::emsg(
                    c"E793: No other buffer in diff mode is modifiable"
                        .as_ptr()
                        .cast(),
                );
            }
            _ => {}
        }
    }
}

static TABS: OnceLock<DiffTabs> = OnceLock::new();
static FILES: OnceLock<Files> = OnceLock::new();
static ANCHORS: OnceLock<Anchors> = OnceLock::new();
static UPDATE: OnceLock<Update> = OnceLock::new();
static WINDOW: OnceLock<SavedOptions> = OnceLock::new();
static COMMANDS: Commands = Commands {
    get: CMD_DIFFGET,
    put: CMD_DIFFPUT,
    operator_beep: K_OPT_BO_FLAG_OPERATOR,
    error: diff_command_error,
};

pub(crate) unsafe fn diff_tabs() -> &'static DiffTabs {
    TABS.get_or_init(|| unsafe {
        let update = reovim_normal_mode_host.tab_diff_update;
        let invalid = update - size_of::<i32>();
        let buffers = invalid - SLOTS * size_of::<*mut c_void>();
        let first = buffers - size_of::<*mut c_void>();
        DiffTabs {
            view: &raw const crate::cursor::viewport::retired::reovim_viewport_host,
            buffers,
            invalid,
            update,
            first,
            flags: &raw mut DIFF_FLAGS,
            match_limit: &raw const LINEMATCH_LINES,
        }
    })
}

unsafe fn diff_files() -> &'static Files {
    FILES.get_or_init(|| unsafe {
        let expr = option_variable(&reovim_option_host, K_OPT_DIFFEXPR, OPT_GLOBAL).cast();
        let redirect = option_variable(&reovim_option_host, K_OPT_SHELLREDIR, OPT_GLOBAL).cast();
        Files {
            tabs: diff_tabs(),
            format: reovim_option_host.buffer_format,
            mem_flags: reovim_normal_mode_host.buf_ml_flags,
            modifiers: (&raw mut crate::startup::globals_retired::cmdmod).cast(),
            expr,
            redirect,
            ascii_diff: &raw mut DIFF_A_WORKS,
            algorithm: &raw const DIFF_ALGORITHM,
            error: diff_file_error,
        }
    })
}

unsafe fn diff_anchors() -> &'static Anchors {
    ANCHORS.get_or_init(|| unsafe {
        let curbuf = *(*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<WindowHost>())
        .current_buf as usize;
        let dia_ptr = option_variable(&reovim_option_host, K_OPT_DIFFANCHORS, OPT_LOCAL) as usize;
        let global = option_variable(&reovim_option_host, K_OPT_DIFFANCHORS, OPT_GLOBAL).cast();
        Anchors {
            tabs: diff_tabs(),
            local: dia_ptr - curbuf,
            global,
            error: diff_anchor_error,
        }
    })
}

pub(super) unsafe fn diff_update_host() -> &'static Update {
    UPDATE.get_or_init(|| unsafe {
        Update {
            files: diff_files(),
            anchors: diff_anchors(),
            busy: &raw mut DIFF_BUSY,
            pending: &raw mut DIFF_NEED_UPDATE,
            memfile: crate::storage::memfile::reovim_memfile_host.buffer_memfile,
            updated_event: EVENT_DIFFUPDATED,
        }
    })
}

pub(super) unsafe fn diff_window_host() -> &'static SavedOptions {
    WINDOW.get_or_init(|| unsafe {
        let w = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<WindowHost>();
        let ptr_sz = size_of::<*mut c_void>();
        let int_sz = size_of::<i32>();
        let opt_int_sz = size_of::<i64>();
        let saved = w.win_scrollbind + int_sz;
        let scroll = w.win_scrollbind + 2 * int_sz;
        let cursor = w.win_cursorbind + int_sz;
        let wrap = w.win_wrap + int_sz;
        let column = w.win_foldcolumn + 2 * ptr_sz;
        let enabled = w.win_foldcolumn + 3 * ptr_sz + int_sz;
        let level = w.window_foldlevel + opt_int_sz;
        let method = w.window_foldlevel + 2 * opt_int_sz + ptr_sz;
        SavedOptions {
            saved,
            scroll,
            cursor,
            wrap,
            method,
            enabled,
            level,
            column,
            lock: reovim_option_host.buffer_read_lock,
            diff_option: K_OPT_DIFF,
            split_command: CMD_SPLIT,
            tab_modifier: (&raw mut crate::startup::globals_retired::cmdmod)
                .cast::<i32>()
                .add(2),
        }
    })
}

pub(super) fn diff_command_host() -> &'static Commands {
    &COMMANDS
}

#[unsafe(export_name = "diff_buf_delete")]
pub unsafe extern "C" fn diff_buf_delete(buf: *mut c_void) {
    unsafe {
        super::reovim_diff_buf_delete(
            buf,
            diff_tabs(),
            (&raw mut crate::startup::globals_retired::need_diff_redraw).cast(),
            UPD_VALID,
        )
    }
}

#[unsafe(export_name = "diff_buf_adjust")]
pub unsafe extern "C" fn diff_buf_adjust(win: *mut c_void) {
    unsafe {
        if !super::reovim_diff_buf_adjust(win, diff_tabs()) {
            diff_file_error(4);
        }
    }
}

#[unsafe(export_name = "diff_buf_add")]
pub unsafe extern "C" fn diff_buf_add(buf: *mut c_void) {
    unsafe {
        if !super::reovim_diff_buf_add(buf, diff_tabs()) {
            diff_file_error(4);
        }
    }
}

#[unsafe(export_name = "diff_invalidate")]
pub unsafe extern "C" fn diff_invalidate(buf: *mut c_void) {
    unsafe { super::reovim_diff_invalidate(buf, diff_tabs()) }
}

#[unsafe(export_name = "diff_mark_adjust")]
pub unsafe extern "C" fn diff_mark_adjust(
    buf: *mut c_void,
    line1: i32,
    line2: i32,
    amount: i32,
    amount_after: i32,
) {
    unsafe { edit::reovim_diff_mark_adjust(buf, line1, line2, amount, amount_after) }
}

#[unsafe(export_name = "ex_diffupdate")]
pub unsafe extern "C" fn ex_diffupdate(eap: *mut Exarg) {
    unsafe {
        let force = !eap.is_null() && (*eap).forceit != 0;
        update::reovim_ex_diffupdate(force);
    }
}

#[unsafe(export_name = "ex_diffpatch")]
pub unsafe extern "C" fn ex_diffpatch(eap: *mut Exarg) {
    unsafe { patch::reovim_ex_diffpatch(eap) }
}

#[unsafe(export_name = "ex_diffsplit")]
pub unsafe extern "C" fn ex_diffsplit(eap: *mut Exarg) {
    unsafe { windows::reovim_ex_diffsplit(eap) }
}

#[unsafe(export_name = "ex_diffthis")]
pub unsafe extern "C" fn ex_diffthis(_eap: *mut Exarg) {
    unsafe { windows::reovim_ex_diffthis() }
}

#[unsafe(export_name = "diff_win_options")]
pub unsafe extern "C" fn diff_win_options(wp: *mut c_void, addbuf: bool) {
    unsafe { windows::reovim_diff_win_options(wp, addbuf) }
}

#[unsafe(export_name = "ex_diffoff")]
pub unsafe extern "C" fn ex_diffoff(eap: *mut Exarg) {
    unsafe { windows::reovim_ex_diffoff((*eap).forceit != 0) }
}

#[unsafe(export_name = "diff_clear")]
pub unsafe extern "C" fn diff_clear(tp: *mut c_void) {
    unsafe {
        let first = field::<*mut Block>(tp, diff_tabs().first);
        super::reovim_diff_clear(first);
    }
}

#[unsafe(export_name = "diff_linematch")]
pub unsafe extern "C" fn diff_linematch(dp: *const Block) -> bool {
    unsafe {
        let tabs = diff_tabs();
        let buffers = &*field::<Buffers>(*tabs.windows().current_tab, tabs.buffers);
        super::reovim_diff_linematch(
            dp,
            buffers,
            (DIFF_FLAGS & DIFF_LINEMATCH) != 0,
            LINEMATCH_LINES,
        )
    }
}

#[unsafe(export_name = "diff_set_topline")]
pub unsafe extern "C" fn diff_set_topline(fromwin: *mut c_void, towin: *mut c_void) {
    unsafe { super::reovim_diff_set_topline(fromwin, towin, diff_tabs()) }
}

#[unsafe(export_name = "diffanchors_changed")]
pub unsafe extern "C" fn diffanchors_changed(buflocal: bool) -> i32 {
    unsafe { anchors::reovim_diffanchors_changed(buflocal, diff_anchors()) }
}

#[unsafe(export_name = "diffopt_changed")]
pub unsafe extern "C" fn diffopt_changed() -> i32 {
    unsafe {
        let dip =
            *option_variable(&reovim_option_host, K_OPT_DIFFOPT, OPT_GLOBAL).cast::<*const u8>();
        i32::from(options::reovim_diffopt_changed(
            dip,
            diff_tabs(),
            (&raw mut crate::startup::globals_retired::diff_context).cast(),
            (&raw mut crate::startup::globals_retired::diff_foldcolumn).cast(),
            &raw mut LINEMATCH_LINES,
            &raw mut DIFF_ALGORITHM,
        ))
    }
}

#[unsafe(export_name = "diffopt_horizontal")]
pub extern "C" fn diffopt_horizontal() -> bool {
    unsafe { options::reovim_diffopt_horizontal(DIFF_FLAGS) }
}

#[unsafe(export_name = "diffopt_hiddenoff")]
pub extern "C" fn diffopt_hiddenoff() -> bool {
    unsafe { options::reovim_diffopt_hiddenoff(DIFF_FLAGS) }
}

#[unsafe(export_name = "diffopt_closeoff")]
pub extern "C" fn diffopt_closeoff() -> bool {
    unsafe { options::reovim_diffopt_closeoff(DIFF_FLAGS) }
}

#[unsafe(export_name = "diffopt_filler")]
pub extern "C" fn diffopt_filler() -> bool {
    unsafe { options::reovim_diffopt_filler(DIFF_FLAGS) }
}

#[unsafe(export_name = "diff_internal")]
pub unsafe extern "C" fn diff_internal() -> i32 {
    unsafe {
        let dex =
            *option_variable(&reovim_option_host, K_OPT_DIFFEXPR, OPT_GLOBAL).cast::<*const u8>();
        i32::from(options::reovim_diff_internal(DIFF_FLAGS, dex))
    }
}

#[unsafe(export_name = "diff_update_line")]
pub unsafe extern "C" fn diff_update_line(lnum: i32) {
    unsafe { status::reovim_diff_update_line(lnum) }
}

#[unsafe(export_name = "diff_change_parse")]
pub unsafe extern "C" fn diff_change_parse(
    diffline: &DiffLine,
    change: &Change,
    change_start: *mut i32,
    change_end: *mut i32,
) -> bool {
    unsafe {
        status::reovim_diff_change_parse(
            diffline,
            change,
            change_start,
            change_end,
            core::ptr::eq(change, &raw const SIMPLE_DIFFLINE_CHANGE),
        )
    }
}

#[unsafe(export_name = "diff_check_with_linestatus")]
pub unsafe extern "C" fn diff_check_with_linestatus(
    wp: *mut c_void,
    lnum: i32,
    linestatus: *mut i32,
) -> i32 {
    unsafe { status::reovim_diff_check_with_linestatus(wp, lnum, linestatus) }
}

#[unsafe(export_name = "diff_check_fill")]
pub unsafe extern "C" fn diff_check_fill(wp: *mut c_void, lnum: i32) -> i32 {
    unsafe { status::reovim_diff_check_fill(wp, lnum) }
}

#[unsafe(export_name = "diff_find_change")]
pub unsafe extern "C" fn diff_find_change(
    wp: *mut c_void,
    lnum: i32,
    diffline: *mut DiffLine,
) -> bool {
    unsafe { inline::reovim_diff_find_change(wp, lnum, diffline, &raw mut SIMPLE_DIFFLINE_CHANGE) }
}

#[unsafe(export_name = "diff_infold")]
pub unsafe extern "C" fn diff_infold(wp: *mut c_void, lnum: i32) -> bool {
    unsafe {
        super::reovim_diff_infold(
            wp,
            lnum,
            (&raw const crate::startup::globals_retired::diff_context).cast(),
            diff_tabs(),
        )
    }
}

#[unsafe(export_name = "nv_diffgetput")]
pub unsafe extern "C" fn nv_diffgetput(put: bool, count: usize) {
    unsafe { commands::reovim_nv_diffgetput(put, count) }
}

#[unsafe(export_name = "ex_diffgetput")]
pub unsafe extern "C" fn ex_diffgetput(eap: *mut Exarg) {
    unsafe { commands::reovim_ex_diffgetput(eap) }
}

#[unsafe(export_name = "diff_mode_buf")]
pub unsafe extern "C" fn diff_mode_buf(buf: *mut c_void) -> bool {
    unsafe { super::reovim_diff_mode_buf(buf, diff_tabs()) }
}

#[unsafe(export_name = "diff_move_to")]
pub unsafe extern "C" fn diff_move_to(dir: i32, count: i32) -> i32 {
    unsafe { i32::from(super::reovim_diff_move_to(dir, count, diff_tabs())) }
}

#[unsafe(export_name = "diff_get_corresponding_line")]
pub unsafe extern "C" fn diff_get_corresponding_line(buf1: *mut c_void, lnum1: i32) -> i32 {
    unsafe { super::reovim_diff_get_corresponding_line(buf1, lnum1, diff_tabs()) }
}

#[unsafe(export_name = "diff_lnum_win")]
pub unsafe extern "C" fn diff_lnum_win(lnum: i32, wp: *mut c_void) -> i32 {
    unsafe { super::reovim_diff_lnum_win(lnum, wp, diff_tabs()) }
}

#[unsafe(export_name = "diff_redraw")]
pub unsafe extern "C" fn diff_redraw(dofold: bool) {
    unsafe { status::reovim_diff_redraw(dofold) }
}

#[unsafe(export_name = "f_diff_filler")]
pub unsafe extern "C" fn f_diff_filler(
    argvars: *const Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    unsafe { functions::reovim_f_diff_filler(argvars, rettv) }
}

#[unsafe(export_name = "f_diff_hlID")]
pub unsafe extern "C" fn f_diff_hl_id(
    argvars: *const Value,
    rettv: *mut Value,
    _fptr: *mut c_void,
) {
    static HIGHLIGHTS: Highlights = Highlights {
        added: HLF_ADD,
        changed: HLF_CHD,
        text: HLF_TXD,
        added_text: HLF_TXA,
    };
    unsafe {
        functions::reovim_f_diff_hl_id(argvars, rettv, &HIGHLIGHTS, &raw mut SIMPLE_DIFFLINE_CHANGE)
    }
}
