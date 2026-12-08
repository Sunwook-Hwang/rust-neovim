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
use crate::value::abi_types::EvalFuncData as Data;
use crate::{
    options::{field, option_variable},
    storage::memfile,
    value::Value,
    value::abi_types::Exarg,
};
use core::{
    ffi::c_void,
    mem::size_of,
    sync::atomic::{AtomicBool, AtomicI32, Ordering},
};
use reovim_base::SyncCell;
use std::sync::OnceLock;

const DIFF_FILLER: i32 = 0x001;
const DIFF_INTERNAL: i32 = 0x200;
const DIFF_CLOSE_OFF: i32 = 0x400;
const DIFF_LINEMATCH: i32 = 0x1000;
const DIFF_INLINE_CHAR: i32 = 0x8000;
const XDF_INDENT_HEURISTIC: i32 = 1 << 23;
const EVENT_DIFFUPDATED: i32 = 43;
use crate::options::ids::{
    K_OPT_DIFF, K_OPT_DIFFANCHORS, K_OPT_DIFFEXPR, K_OPT_DIFFOPT, K_OPT_SHELLREDIR,
};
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

static DIFF_BUSY: AtomicBool = AtomicBool::new(false);
static DIFF_NEED_UPDATE: AtomicBool = AtomicBool::new(false);
static DIFF_FLAGS: AtomicI32 = AtomicI32::new(
    DIFF_INTERNAL | DIFF_FILLER | DIFF_CLOSE_OFF | DIFF_LINEMATCH | DIFF_INLINE_CHAR,
);
static DIFF_ALGORITHM: AtomicI32 = AtomicI32::new(XDF_INDENT_HEURISTIC);
static LINEMATCH_LINES: AtomicI32 = AtomicI32::new(40);
static DIFF_A_WORKS: AtomicI32 = AtomicI32::new(-1); // kNone
static SIMPLE_DIFFLINE_CHANGE: SyncCell<Change> = SyncCell::new(Change {
    start: [0; SLOTS],
    end: [0; SLOTS],
    start_line: [0; SLOTS],
    end_line: [0; SLOTS],
});

#[inline]
pub(super) fn diff_flags() -> i32 {
    DIFF_FLAGS.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_diff_flags(v: i32) {
    DIFF_FLAGS.store(v, Ordering::Relaxed);
}

#[inline]
pub(super) fn diff_busy() -> bool {
    DIFF_BUSY.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_diff_busy(v: bool) {
    DIFF_BUSY.store(v, Ordering::Relaxed);
}

#[inline]
pub(super) fn diff_pending() -> bool {
    DIFF_NEED_UPDATE.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_diff_pending(v: bool) {
    DIFF_NEED_UPDATE.store(v, Ordering::Relaxed);
}

#[inline]
pub(super) fn diff_algorithm() -> i32 {
    DIFF_ALGORITHM.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_diff_algorithm(v: i32) {
    DIFF_ALGORITHM.store(v, Ordering::Relaxed);
}

#[inline]
pub(super) fn linematch_lines() -> i32 {
    LINEMATCH_LINES.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_linematch_lines(v: i32) {
    LINEMATCH_LINES.store(v, Ordering::Relaxed);
}

#[inline]
pub(super) fn diff_a_works() -> i32 {
    DIFF_A_WORKS.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_diff_a_works(v: i32) {
    DIFF_A_WORKS.store(v, Ordering::Relaxed);
}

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

fn diff_file_error(code: i32) {
    // SAFETY: Emits static error messages via main-thread editor message API.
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

fn diff_anchor_error(code: i32) {
    // SAFETY: Emits static error messages via main-thread editor message API.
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

const DIFF_TABS: DiffTabs = {
    let update = 164_usize;
    let invalid = update - size_of::<i32>();
    let buffers = invalid - SLOTS * size_of::<*mut c_void>();
    let first = buffers - size_of::<*mut c_void>();
    DiffTabs {
        buffers,
        invalid,
        update,
        first,
    }
};

pub(crate) fn diff_tabs() -> &'static DiffTabs {
    &DIFF_TABS
}

fn diff_files() -> &'static Files {
    FILES.get_or_init(|| {
        // SAFETY: Main-thread option lookup for `'diffexpr'` and `'shellredir'`.
        unsafe {
            let expr = option_variable(K_OPT_DIFFEXPR, OPT_GLOBAL).cast();
            let redirect = option_variable(K_OPT_SHELLREDIR, OPT_GLOBAL).cast();
            Files {
                tabs: diff_tabs(),
                format: crate::options::BUFFER_FORMAT,
                mem_flags: 40_usize,
                modifiers: crate::startup::globals_retired::cmdmod.get().cast(),
                expr,
                redirect,
                error: diff_file_error,
            }
        }
    })
}

fn diff_anchors() -> &'static Anchors {
    ANCHORS.get_or_init(|| {
        // SAFETY: Main-thread option lookup for `'diffanchors'` against `curbuf`.
        unsafe {
            let curbuf = *crate::value::window::host::current_buf() as usize;
            let dia_ptr = option_variable(K_OPT_DIFFANCHORS, OPT_LOCAL) as usize;
            let global = option_variable(K_OPT_DIFFANCHORS, OPT_GLOBAL).cast();
            Anchors {
                tabs: diff_tabs(),
                local: dia_ptr - curbuf,
                global,
                error: diff_anchor_error,
            }
        }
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
    // SAFETY: Main-thread initialization of window option offsets and `cmdmod` pointer.
    WINDOW.get_or_init(|| unsafe {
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
            tab_modifier: crate::startup::globals_retired::cmdmod
                .get()
                .cast::<i32>()
                .add(2),
        }
    })
}

pub(super) fn diff_command_host() -> &'static Commands {
    &COMMANDS
}

pub unsafe extern "C" fn diff_buf_adjust(win: *mut c_void) {
    unsafe {
        if !super::reovim_diff_buf_adjust(win, diff_tabs()) {
            diff_file_error(4);
        }
    }
}

pub unsafe extern "C" fn diff_buf_add(buf: *mut c_void) {
    unsafe {
        if !super::reovim_diff_buf_add(buf, diff_tabs()) {
            diff_file_error(4);
        }
    }
}

pub unsafe extern "C" fn diff_invalidate(buf: *mut c_void) {
    unsafe { super::reovim_diff_invalidate(buf, diff_tabs()) }
}

pub unsafe extern "C" fn ex_diffupdate(eap: *mut Exarg) {
    unsafe {
        let force = !eap.is_null() && (*eap).forceit != 0;
        update::reovim_ex_diffupdate(force);
    }
}

pub use super::{
    commands::{reovim_ex_diffgetput as ex_diffgetput, reovim_nv_diffgetput as nv_diffgetput},
    patch::reovim_ex_diffpatch as ex_diffpatch,
    status::{
        reovim_diff_check_fill as diff_check_fill,
        reovim_diff_check_with_linestatus as diff_check_with_linestatus,
        reovim_diff_redraw as diff_redraw, reovim_diff_update_line as diff_update_line,
    },
    windows::{reovim_diff_win_options as diff_win_options, reovim_ex_diffsplit as ex_diffsplit},
};

pub unsafe extern "C" fn ex_diffthis(_eap: *mut Exarg) {
    windows::reovim_ex_diffthis()
}

pub unsafe extern "C" fn ex_diffoff(eap: *mut Exarg) {
    unsafe { windows::reovim_ex_diffoff((*eap).forceit != 0) }
}

pub unsafe extern "C" fn diff_clear(tp: *mut c_void) {
    // SAFETY: Caller passes a live `tabpage_T` pointer with verified `first` offset.
    unsafe {
        let first = field::<*mut Block>(tp, diff_tabs().first);
        super::reovim_diff_clear(&mut *first);
    }
}

pub unsafe extern "C" fn diff_set_topline(fromwin: *mut c_void, towin: *mut c_void) {
    unsafe { super::reovim_diff_set_topline(fromwin, towin, diff_tabs()) }
}

pub unsafe extern "C" fn diffanchors_changed(buflocal: bool) -> i32 {
    anchors::reovim_diffanchors_changed(buflocal, diff_anchors())
}

pub unsafe extern "C" fn diffopt_changed() -> i32 {
    // SAFETY: Main-thread option lookup for `'diffopt'`.
    unsafe {
        let dip = *option_variable(K_OPT_DIFFOPT, OPT_GLOBAL).cast::<*const u8>();
        let mut ctx = reovim_base::editor_globals::diff_context();
        let mut foldcolumn = reovim_base::editor_globals::diff_foldcolumn();
        let changed = options::reovim_diffopt_changed(
            core::ffi::CStr::from_ptr(dip.cast()),
            diff_tabs(),
            &mut ctx,
            &mut foldcolumn,
        );
        reovim_base::editor_globals::set_diff_context(ctx);
        reovim_base::editor_globals::set_diff_foldcolumn(foldcolumn);
        i32::from(changed)
    }
}

pub extern "C" fn diffopt_horizontal() -> bool {
    options::reovim_diffopt_horizontal(DIFF_FLAGS.load(Ordering::Relaxed))
}

pub extern "C" fn diffopt_hiddenoff() -> bool {
    options::reovim_diffopt_hiddenoff(DIFF_FLAGS.load(Ordering::Relaxed))
}

pub extern "C" fn diffopt_closeoff() -> bool {
    options::reovim_diffopt_closeoff(DIFF_FLAGS.load(Ordering::Relaxed))
}

pub extern "C" fn diffopt_filler() -> bool {
    options::reovim_diffopt_filler(DIFF_FLAGS.load(Ordering::Relaxed))
}

pub unsafe extern "C" fn diff_internal() -> i32 {
    // SAFETY: Main-thread option lookup for `'diffexpr'`.
    unsafe {
        let dex = *option_variable(K_OPT_DIFFEXPR, OPT_GLOBAL).cast::<*const u8>();
        i32::from(options::reovim_diff_internal(
            DIFF_FLAGS.load(Ordering::Relaxed),
            core::ffi::CStr::from_ptr(dex.cast()),
        ))
    }
}

pub unsafe extern "C" fn diff_change_parse(
    diffline: &DiffLine,
    change: &Change,
    change_start: *mut i32,
    change_end: *mut i32,
) -> bool {
    // SAFETY: Caller provides valid writable `change_start` and `change_end` pointers.
    unsafe {
        status::reovim_diff_change_parse(
            diffline,
            change,
            &mut *change_start,
            &mut *change_end,
            core::ptr::eq(change, SIMPLE_DIFFLINE_CHANGE.get().cast_const()),
        )
    }
}

pub unsafe extern "C" fn diff_find_change(
    wp: *mut c_void,
    lnum: i32,
    diffline: *mut DiffLine,
) -> bool {
    unsafe { inline::reovim_diff_find_change(wp, lnum, diffline, SIMPLE_DIFFLINE_CHANGE.get()) }
}

pub unsafe extern "C" fn diff_infold(wp: *mut c_void, lnum: i32) -> bool {
    // SAFETY: Caller passes a live window pointer `wp`.
    unsafe {
        super::reovim_diff_infold(
            wp,
            lnum,
            reovim_base::editor_globals::diff_context(),
            diff_tabs(),
        )
    }
}

pub unsafe extern "C" fn diff_move_to(dir: i32, count: i32) -> i32 {
    i32::from(super::reovim_diff_move_to(dir, count, diff_tabs()))
}

pub unsafe extern "C" fn diff_get_corresponding_line(buf1: *mut c_void, lnum1: i32) -> i32 {
    unsafe { super::reovim_diff_get_corresponding_line(buf1, lnum1, diff_tabs()) }
}

pub unsafe extern "C" fn diff_lnum_win(lnum: i32, wp: *mut c_void) -> i32 {
    unsafe { super::reovim_diff_lnum_win(lnum, wp, diff_tabs()) }
}

pub unsafe extern "C" fn f_diff_filler(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller passes valid `argvars` array and writable `rettv`.
    unsafe { functions::reovim_f_diff_filler(argvars, &mut *rettv) }
}

#[allow(non_snake_case)]
pub unsafe extern "C" fn f_diff_hlID(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    static HIGHLIGHTS: Highlights = Highlights {
        added: HLF_ADD,
        changed: HLF_CHD,
        text: HLF_TXD,
        added_text: HLF_TXA,
    };
    // SAFETY: Caller passes valid `argvars` array and writable `rettv`.
    unsafe {
        functions::reovim_f_diff_hl_id(
            argvars,
            &mut *rettv,
            &HIGHLIGHTS,
            SIMPLE_DIFFLINE_CHANGE.get(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_tabs_const_offsets_are_consistent() {
        let t = diff_tabs();
        assert_eq!(t.update, 164);
        assert_eq!(t.invalid, t.update - size_of::<i32>());
        assert_eq!(t.buffers, t.invalid - SLOTS * size_of::<*mut c_void>());
        assert_eq!(t.first, t.buffers - size_of::<*mut c_void>());
    }

    #[test]
    fn atomic_diff_state_round_trips() {
        let saved_flags = diff_flags();
        let saved_alg = diff_algorithm();
        let saved_lm = linematch_lines();
        let saved_busy = diff_busy();
        let saved_pending = diff_pending();
        let saved_ascii = diff_a_works();

        set_diff_flags(DIFF_INTERNAL | DIFF_FILLER);
        assert_eq!(diff_flags(), DIFF_INTERNAL | DIFF_FILLER);
        set_diff_algorithm(1 << 14);
        assert_eq!(diff_algorithm(), 1 << 14);
        set_linematch_lines(80);
        assert_eq!(linematch_lines(), 80);
        set_diff_busy(true);
        assert!(diff_busy());
        set_diff_pending(true);
        assert!(diff_pending());
        set_diff_a_works(1);
        assert_eq!(diff_a_works(), 1);

        set_diff_flags(saved_flags);
        set_diff_algorithm(saved_alg);
        set_linematch_lines(saved_lm);
        set_diff_busy(saved_busy);
        set_diff_pending(saved_pending);
        set_diff_a_works(saved_ascii);
    }
}
