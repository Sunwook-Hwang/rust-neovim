//! Direct C entry points and lazily-initialized host structs for retired `diff.c`.
#![allow(unused_imports, private_interfaces)]
use super::{
    anchors::{self, Anchors},
    commands::{self, Commands},
    edit,
    files::Files,
    functions::{self, Highlights},
    inline, options, patch, status,
    update::{self, Update},
    windows::{self, SavedOptions},
};
use crate::value::abi_types::EvalFuncData as Data;
use crate::{storage::memfile, value::Value, value::abi_types::Exarg};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
};
use reovim_base::arena::TabpageId;
use reovim_base::typed_refs::{BufferRef, LiveWindow};
use std::sync::OnceLock;

const DIFF_INTERNAL: i32 = 0x200;
const EVENT_DIFFUPDATED: i32 = 43;
use crate::options::ids::K_OPT_DIFF;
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

unsafe impl Send for Files {}
unsafe impl Sync for Files {}
unsafe impl Send for Anchors {}
unsafe impl Sync for Anchors {}

fn diff_file_error(code: i32) {
    match code {
        0 => {
            crate::message::emsg_cstr(c"E960: Problem creating the internal diff");
        }
        1 => {
            crate::message::emsg_cstr(c"E810: Cannot read or write temp files");
        }
        2 => {
            crate::message::emsg_cstr(c"E97: Cannot create diffs");
        }
        3 => {
            crate::message::emsg_cstr(c"E98: Cannot read diff output");
        }
        4 => {
            if let Ok(msg) =
                std::ffi::CString::new(format!("E96: Cannot diff more than {DB_COUNT} buffers"))
            {
                crate::message::emsg_cstr(&msg);
            }
        }
        5 => {
            crate::message::emsg_cstr(c"E186: No previous directory");
        }
        6 => {
            crate::message::emsg_cstr(c"E816: Cannot read patch output");
        }
        _ => {}
    }
}

fn diff_anchor_error(code: i32) {
    match code {
        0 => {
            crate::message::emsg_cstr(
                c"E1562: Diff anchors cannot be used with hidden diff windows",
            );
        }
        1 => {
            crate::message::emsg_cstr(c"E16: Invalid range");
        }
        2 => {
            if let Ok(msg) = std::ffi::CString::new(format!(
                "E1549: Cannot have more than {MAX_DIFF_ANCHORS} diff anchors"
            )) {
                crate::message::emsg_cstr(&msg);
            }
        }
        3 => {
            crate::message::emsg_cstr(c"E1550: Failed to find all diff anchors");
        }
        _ => {}
    }
}

fn emsg_with_quoted_arg(prefix: &[u8], arg: &[u8]) {
    const MAX_LEN: usize = 1024;
    let nul = arg.iter().position(|&b| b == 0).unwrap_or(arg.len());
    let max_arg = MAX_LEN.saturating_sub(prefix.len() + 1);
    let slice = &arg[..nul.min(max_arg)];
    let mut buf = [0u8; MAX_LEN + 1];
    buf[..prefix.len()].copy_from_slice(prefix);
    buf[prefix.len()..prefix.len() + slice.len()].copy_from_slice(slice);
    buf[prefix.len() + slice.len()] = b'"';
    if let Ok(cstr) = CStr::from_bytes_until_nul(&buf) {
        crate::message::emsg_cstr(cstr);
    }
}

fn diff_command_error(code: i32, arg: &[u8]) {
    match code {
        99 => {
            crate::message::emsg_cstr(c"E99: Current buffer is not in diff mode");
        }
        100 => {
            crate::message::emsg_cstr(c"E100: No other buffer in diff mode");
        }
        101 => {
            crate::message::emsg_cstr(
                c"E101: More than two buffers in diff mode, don't know which one to use",
            );
        }
        102 => emsg_with_quoted_arg(b"E102: Can't find buffer \"", arg),
        103 => emsg_with_quoted_arg(b"E103: Buffer \"", arg),
        787 => {
            crate::message::emsg_cstr(c"E787: Buffer changed unexpectedly");
        }
        793 => {
            crate::message::emsg_cstr(c"E793: No other buffer in diff mode is modifiable");
        }
        _ => {}
    }
}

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

fn diff_files() -> &'static Files {
    FILES.get_or_init(|| Files {
        format: crate::options::BUFFER_FORMAT,
        mem_flags: 40_usize,
        modifiers: crate::startup::globals_retired::cmdmod.get().cast(),
        expr: reovim_base::option_values::DIFFEXPR
            .as_ptr()
            .cast_const()
            .cast(),
        redirect: reovim_base::option_values::SHELLREDIR
            .as_ptr()
            .cast_const()
            .cast(),
        error: diff_file_error,
    })
}

fn diff_anchors() -> &'static Anchors {
    ANCHORS.get_or_init(|| Anchors {
        local: crate::value::window::CLEANUP_B_P_DIA,
        global: reovim_base::option_values::DIFFANCHORS
            .as_ptr()
            .cast_const(),
        error: diff_anchor_error,
    })
}

pub(super) fn diff_update_host() -> &'static Update {
    UPDATE.get_or_init(|| Update {
        files: diff_files(),
        anchors: diff_anchors(),
        memfile: crate::storage::memfile::BUFFER_MEMFILE,
        updated_event: EVENT_DIFFUPDATED,
    })
}

pub(super) fn diff_window_host() -> &'static SavedOptions {
    WINDOW.get_or_init(|| {
        let ptr_sz = size_of::<*mut c_void>();
        let int_sz = size_of::<i32>();
        let opt_int_sz = size_of::<i64>();
        let saved = crate::value::window::WIN_SCROLLBIND + int_sz;
        let scroll = crate::value::window::WIN_SCROLLBIND + 2 * int_sz;
        let cursor = crate::value::window::WIN_CURSORBIND + int_sz;
        let wrap = crate::value::window::WIN_WRAP + int_sz;
        let column = crate::value::window::WIN_FOLDCOLUMN + 2 * ptr_sz;
        let enabled = crate::value::window::WIN_FOLDCOLUMN + 3 * ptr_sz + int_sz;
        let level = crate::value::window::WINDOW_FOLDLEVEL + opt_int_sz;
        let method = crate::value::window::WINDOW_FOLDLEVEL + 2 * opt_int_sz + ptr_sz;
        SavedOptions {
            saved,
            scroll,
            cursor,
            wrap,
            method,
            enabled,
            level,
            column,
            lock: crate::options::BUFFER_READ_LOCK,
            diff_option: K_OPT_DIFF,
            split_command: CMD_SPLIT,
        }
    })
}

pub(super) fn diff_command_host() -> &'static Commands {
    &COMMANDS
}

pub fn diff_buf_adjust(window: LiveWindow<'_>) {
    if !super::reovim_diff_buf_adjust(window) {
        diff_file_error(4);
    }
}

pub unsafe extern "C" fn diff_buf_add(buf: *mut c_void) {
    if !BufferRef::from_raw(buf).is_some_and(super::reovim_diff_buf_add) {
        diff_file_error(4);
    }
}

pub extern "C" fn diff_invalidate(buf: *mut c_void) {
    if let Some(buffer) = BufferRef::from_raw(buf) {
        super::reovim_diff_invalidate(buffer);
    }
}

pub unsafe extern "C-unwind" fn ex_diffupdate(eap: *mut Exarg) {
    // SAFETY: Caller passes null or a valid `Exarg` pointer on the main thread.
    unsafe {
        let force = !eap.is_null() && (*eap).forceit != 0;
        update::reovim_ex_diffupdate(force);
    }
}

pub use super::{
    commands::{reovim_ex_diffgetput as ex_diffgetput, reovim_nv_diffgetput as nv_diffgetput},
    inline::reovim_diff_find_change as diff_find_change,
    patch::reovim_ex_diffpatch as ex_diffpatch,
    status::{
        reovim_diff_check_fill as diff_check_fill,
        reovim_diff_check_with_linestatus as diff_check_with_linestatus,
        reovim_diff_redraw as diff_redraw, reovim_diff_update_line as diff_update_line,
    },
    windows::{reovim_diff_win_options as diff_win_options, reovim_ex_diffsplit as ex_diffsplit},
};

pub extern "C-unwind" fn ex_diffthis(_eap: *mut Exarg) {
    windows::reovim_ex_diffthis()
}

pub unsafe extern "C-unwind" fn ex_diffoff(eap: *mut Exarg) {
    // SAFETY: Caller passes a valid `Exarg` pointer on the main thread.
    unsafe { windows::reovim_ex_diffoff((*eap).forceit != 0) }
}

pub unsafe extern "C" fn diff_set_topline(fromwin: *mut c_void, towin: *mut c_void) {
    super::reovim_diff_set_topline(fromwin, towin)
}

pub extern "C" fn diffanchors_changed(buflocal: bool) -> i32 {
    anchors::reovim_diffanchors_changed(buflocal, diff_anchors())
}

pub extern "C" fn diffopt_changed() -> i32 {
    let dip = reovim_base::option_values::DIFFOPT.read();
    i32::from(options::reovim_diffopt_changed(dip.as_ptr().cast()))
}

pub extern "C" fn diffopt_horizontal() -> bool {
    options::reovim_diffopt_horizontal(reovim_base::diff_state::diff_flags())
}

pub extern "C" fn diffopt_hiddenoff() -> bool {
    options::reovim_diffopt_hiddenoff(reovim_base::diff_state::diff_flags())
}

pub extern "C" fn diffopt_closeoff() -> bool {
    options::reovim_diffopt_closeoff(reovim_base::diff_state::diff_flags())
}

pub extern "C" fn diffopt_filler() -> bool {
    options::reovim_diffopt_filler(reovim_base::diff_state::diff_flags())
}

pub extern "C" fn diff_internal() -> i32 {
    i32::from(
        reovim_base::diff_state::diff_flags() & DIFF_INTERNAL != 0
            && reovim_base::option_values::DIFFEXPR.first_byte() == 0,
    )
}

/// The filler lines above the lines `first..=last` of `win` together.
pub fn diff_fill_between(win: LiveWindow<'_>, first: i32, last: i32) -> i32 {
    super::status::fill_between(win, first, last)
}

pub unsafe extern "C" fn diff_infold(wp: *mut c_void, lnum: i32) -> bool {
    // SAFETY: Caller passes null or a live window pointer.
    let win = unsafe { LiveWindow::from_raw(wp) };
    let context = reovim_base::editor_globals::diff_context();
    win.is_some_and(|win| super::reovim_diff_infold(win, lnum, context))
}

pub extern "C" fn diff_move_to(dir: i32, count: i32) -> i32 {
    i32::from(super::reovim_diff_move_to(dir, count))
}

pub extern "C" fn diff_get_corresponding_line(buf1: *mut c_void, lnum1: i32) -> i32 {
    BufferRef::from_raw(buf1).map_or(lnum1, |buffer| {
        super::reovim_diff_get_corresponding_line(buffer, lnum1)
    })
}

pub unsafe extern "C" fn diff_lnum_win(lnum: i32, wp: *mut c_void) -> i32 {
    // SAFETY: Caller passes null or a live window pointer.
    let win = unsafe { LiveWindow::from_raw(wp) };
    win.map_or(0, |win| super::reovim_diff_lnum_win(lnum, win))
}

pub unsafe extern "C" fn f_diff_filler(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    functions::reovim_f_diff_filler(argvars, rettv)
}

#[allow(non_snake_case)]
pub unsafe extern "C" fn f_diff_hlID(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    static HIGHLIGHTS: Highlights = Highlights {
        added: HLF_ADD,
        changed: HLF_CHD,
        text: HLF_TXD,
        added_text: HLF_TXA,
    };
    functions::reovim_f_diff_hl_id(argvars, rettv, &HIGHLIGHTS)
}
