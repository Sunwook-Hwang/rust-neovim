//! Retired `quickfix.c` (REOVIM_RUST_CORE): its 40 C entry points, file-scope state,
//! and static C callback shims.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{Stack, command, parser::Format};
pub(super) use crate::fileio::retired::c_shorten_buf_fname as shorten_buf_fname;
pub(super) use crate::filesystem::descriptors::os_open_stdin_fd;
pub(super) use crate::message::reovim_internal_error as internal_error;
pub(super) use crate::storage::undo::retired::entry_u_clearallandblockfree as u_clearallandblockfree;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_alist_exp as get_arglist_exp;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_v_internal_str as set_internal_string_var;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure as check_secure;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_coladvance as coladvance;
use crate::upcalls_l5_edit::reovim_upcall_l5e_op_get_region_bytecount as operators_get_region_bytecount;
pub(super) use crate::upcalls_l6_screen::{
    reovim_upcall_l6s_redraw_buf_later as redraw_buf_later,
    reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later,
};
pub(super) use crate::value::typval_retired::entry_tv_get_string_chk as tv_get_string_chk;
pub(super) use crate::value::window::retired::check_lnums;
use crate::{
    filesystem::{Stat, reovim_os_fileinfo_link},
    regex::{Match, MultiMatch},
    startup::globals_retired,
    storage::buffer,
    upcalls_l4_display::reovim_upcall_l4d_em_splice as extmark_splice,
    value::{
        Callback, CallbackPayload, Payload, Value,
        abi_types::{AutoCommandSave, EvalFuncData, ExCleanup, Exarg},
        typval_retired::reovim_dictionary_number_buffer as dict_num_buf,
    },
};
use core::{
    cell::{Cell, RefCell, UnsafeCell},
    ffi::c_void,
    mem::size_of,
    ptr,
    sync::atomic::{AtomicI32, AtomicU32},
};
use reovim_state::typed_refs::{FieldOffset, LiveBuffer, LiveWindow, WindowTag, win};

#[inline]
pub(super) fn get_region_bytecount(
    buf: *mut c_void,
    start_row: i32,
    end_row: i32,
    start_col: i32,
    end_col: i32,
) -> isize {
    // SAFETY: Caller passes a valid buffer pointer and region coordinates.
    unsafe { operators_get_region_bytecount(buf, start_row, end_row, start_col, end_col) as isize }
}

macro_rules! global_ptr {
    (cell $fn_name:ident, $sym:ident, $ty:ty) => {
        #[inline]
        pub(super) fn $fn_name() -> *mut $ty {
            globals_retired::$sym.get().cast()
        }
    };
}
global_ptr!(cell iobuff_ptr, IObuff, u8);
global_ptr!(cell key_typed_ptr, KeyTyped, bool);
global_ptr!(cell got_int_ptr, got_int, bool);
global_ptr!(cell textlock_ptr, textlock, i32);
global_ptr!(cell p_efm_ptr, p_efm, *mut u8);
global_ptr!(cell p_qftf_ptr, p_qftf, *mut u8);
global_ptr!(cell p_swb_ptr, p_swb, *mut u8);
global_ptr!(cell swb_flags_ptr, swb_flags, u32);
global_ptr!(cell p_hh_ptr, p_hh, i64);
global_ptr!(cell fdo_flags_ptr, fdo_flags, u32);
global_ptr!(cell p_ef_ptr, p_ef, *mut u8);
global_ptr!(cell p_menc_ptr, p_menc, *mut u8);
global_ptr!(cell p_shq_ptr, p_shq, *mut u8);
global_ptr!(cell p_sp_ptr, p_sp, *mut u8);
global_ptr!(cell p_mef_ptr, p_mef, *mut u8);
global_ptr!(cell p_gp_ptr, p_gp, *mut u8);
global_ptr!(cell p_gefm_ptr, p_gefm, *mut u8);
global_ptr!(cell p_cpo_ptr, p_cpo, *mut u8);
global_ptr!(cell p_mls_ptr, p_mls, i64);
global_ptr!(cell p_ic_ptr, p_ic, i32);

#[inline]
pub(super) fn dict_number_buffer_ptr() -> *mut u8 {
    dict_num_buf.get().cast()
}

/// Safe read of the editor main-thread interrupt flag (`got_int`).
#[inline]
pub(super) fn got_int() -> bool {
    // SAFETY: `got_int` is a live main-thread static flag.
    unsafe { ptr::read_volatile(got_int_ptr()) }
}

/// Safe read of the global `firstwin` pointer.
#[inline]
pub(super) fn first_win() -> *mut c_void {
    crate::value::window::host::firstwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr)
}

/// Safe read of the global `curwin` pointer.
#[inline]
pub(super) fn current_win() -> *mut c_void {
    crate::value::window::host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr)
}

/// Safe read of the global `ql_info` quickfix stack pointer.
#[inline]
pub(super) fn global_stack_ptr() -> *mut Stack {
    QF_STATE.with(|s| s.ql_info.get())
}

/// Safe shared borrow of a non-null main-thread `Stack*`.
#[inline]
pub(super) fn stack_ref(s: *const Stack) -> Option<&'static Stack> {
    // SAFETY: Non-null `Stack*` values live on the editor main thread.
    unsafe { s.as_ref() }
}

const WIN_LLIST: FieldOffset<WindowTag, *mut c_void> =
    FieldOffset::new(crate::quickfix::OFF_WIN_LL);

/// Safe read of `w->w_buffer` for a live main-thread `win_T*` (null if `w` is null).
#[inline]
pub(super) fn win_buffer(w: *const c_void) -> *mut c_void {
    // SAFETY: When non-null, `w` is a live main-thread `win_T*`.
    let win = unsafe { LiveWindow::from_raw(w.cast_mut()) };
    win.and_then(LiveWindow::buffer)
        .map_or(ptr::null_mut(), LiveBuffer::as_ptr)
}

/// Safe read of `w->w_next` for a live main-thread `win_T*` (null if `w` is null).
#[inline]
pub(super) fn win_next(w: *const c_void) -> *mut c_void {
    // SAFETY: When non-null, `w` is a live main-thread `win_T*`.
    let win = unsafe { LiveWindow::from_raw(w.cast_mut()) };
    win.and_then(LiveWindow::next)
        .map_or(ptr::null_mut(), LiveWindow::as_ptr)
}

/// Safe read of `w->handle` for a live main-thread `win_T*` (`0` if `w` is null).
#[inline]
pub(super) fn win_handle(w: *const c_void) -> i32 {
    // SAFETY: When non-null, `w` is a live main-thread `win_T*`.
    let win = unsafe { LiveWindow::from_raw(w.cast_mut()) };
    win.map_or(0, LiveWindow::handle)
}

/// Safe read of `w->w_llist` for a live main-thread `win_T*` (null if `w` is null).
#[inline]
pub(super) fn win_ll(w: *const c_void) -> *mut Stack {
    // SAFETY: When non-null, `w` is a live main-thread `win_T*` with `w_llist` at `OFF_WIN_LL`.
    let win = unsafe { LiveWindow::from_raw(w.cast_mut()) };
    win.map_or(ptr::null_mut(), |live| live.read(WIN_LLIST).cast())
}

/// Safe read of `w->w_llist_ref` for a live main-thread `win_T*` (null if `w` is null).
#[inline]
pub(super) fn win_ll_ref(w: *const c_void) -> *mut Stack {
    // SAFETY: When non-null, `w` is a live main-thread `win_T*`.
    let win = unsafe { LiveWindow::from_raw(w.cast_mut()) };
    win.map_or(ptr::null_mut(), |live| live.read(win::LLIST_REF).cast())
}

/// Safe read of `reovim_buffer_type(buf, 2)` (whether `buf` is a quickfix buffer).
#[inline]
pub(super) fn is_qf_buf(buf: *mut c_void) -> bool {
    // SAFETY: `buf` is a live main-thread `buf_T*`.
    unsafe { crate::storage::buffer::reovim_buffer_type(buf, 2) }
}

pub(super) use crate::ffi::libc_ext::{fclose, fdopen, ferror, fgets};

pub const IOSIZE: usize = 1025;
const OPT_VAL_STRING: i32 = 2;
pub(super) const OPT_LOCAL: i32 = 2;
use crate::options::ids::K_OPT_FILETYPE;
const EVENT_BUFREADPOST: i32 = 13;
const EVENT_BUFWINENTER: i32 = 16;
const K_EXTMARK_NO_UNDO: i32 = 2;
const _: () = assert!(size_of::<crate::options::OptionValue>() == 24);

// File-scope state owned by the retired `quickfix.c`.
pub(super) static last_qf_id: AtomicU32 = AtomicU32::new(0);
pub(super) static quickfix_busy: AtomicI32 = AtomicI32::new(0);

/// Thread-local runtime state for the quickfix subsystem (replacing the retired C file-scope globals).
struct QuickfixRuntimeState {
    ql_info_actual: UnsafeCell<Stack>,
    ql_info: Cell<*mut Stack>,
    qf_delq: RefCell<Vec<*mut Stack>>,
    fmt_start_idx: Cell<Option<usize>>,
    qf_last_bufname: RefCell<Option<Vec<u8>>>,
    qf_last_bufref: Cell<buffer::Reference>,
    qf_format_cache: RefCell<Option<(Vec<u8>, Vec<Format>)>>,
    buffer_error_seen: Cell<bool>,
    qftf_cb: Cell<Callback>,
    qf_render_buf: RefCell<Vec<u8>>,
    render_recursive: Cell<bool>,
    command_recursive: Cell<i32>,
    command_title_buffer: UnsafeCell<[u8; IOSIZE]>,
    qf_file_hl_id: Cell<i32>,
    qf_sep_hl_id: Cell<i32>,
    qf_line_hl_id: Cell<i32>,
    make_start: Cell<i32>,
    make_offset: Cell<i32>,
}

impl QuickfixRuntimeState {
    const fn new() -> Self {
        Self {
            ql_info_actual: UnsafeCell::new(Stack::const_empty()),
            ql_info: Cell::new(ptr::null_mut()),
            qf_delq: RefCell::new(Vec::new()),
            fmt_start_idx: Cell::new(None),
            qf_last_bufname: RefCell::new(None),
            qf_last_bufref: Cell::new(buffer::Reference {
                buffer: ptr::null_mut(),
                number: 0,
                free_count: 0,
            }),
            qf_format_cache: RefCell::new(None),
            buffer_error_seen: Cell::new(false),
            qftf_cb: Cell::new(empty_callback()),
            qf_render_buf: RefCell::new(Vec::new()),
            render_recursive: Cell::new(false),
            command_recursive: Cell::new(0),
            command_title_buffer: UnsafeCell::new([0; IOSIZE]),
            qf_file_hl_id: Cell::new(0),
            qf_sep_hl_id: Cell::new(0),
            qf_line_hl_id: Cell::new(0),
            make_start: Cell::new(-1),
            make_offset: Cell::new(0),
        }
    }
}

std::thread_local! {
    static QF_STATE: QuickfixRuntimeState = const { QuickfixRuntimeState::new() };
}

#[inline]
pub(super) fn ql_info_actual_ptr() -> *mut Stack {
    QF_STATE.with(|s| s.ql_info_actual.get())
}

#[inline]
pub(super) fn ql_info_ptr() -> *mut *mut Stack {
    QF_STATE.with(|s| s.ql_info.as_ptr())
}

#[inline]
pub(super) fn push_delete_queue(stack: *mut Stack) {
    QF_STATE.with(|s| s.qf_delq.borrow_mut().push(stack));
}

#[inline]
pub(super) fn pop_delete_queue() -> Option<*mut Stack> {
    QF_STATE.with(|s| s.qf_delq.borrow_mut().pop())
}

#[inline]
pub(super) fn take_fmt_start_idx() -> Option<usize> {
    QF_STATE.with(|s| s.fmt_start_idx.take())
}

#[inline]
pub(super) fn set_fmt_start_idx(idx: Option<usize>) {
    QF_STATE.with(|s| s.fmt_start_idx.set(idx));
}

#[inline]
pub(super) fn clear_last_bufname() {
    QF_STATE.with(|s| *s.qf_last_bufname.borrow_mut() = None);
}

#[inline]
pub(super) fn with_last_bufname_mut<R>(f: impl FnOnce(&mut Option<Vec<u8>>) -> R) -> R {
    QF_STATE.with(|s| f(&mut s.qf_last_bufname.borrow_mut()))
}

#[inline]
pub(super) fn last_bufref_ptr() -> *mut buffer::Reference {
    QF_STATE.with(|s| s.qf_last_bufref.as_ptr())
}

#[inline]
pub(super) fn take_format_cache() -> Option<(Vec<u8>, Vec<Format>)> {
    QF_STATE.with(|s| s.qf_format_cache.borrow_mut().take())
}

#[inline]
pub(super) fn set_format_cache(cache: Option<(Vec<u8>, Vec<Format>)>) {
    QF_STATE.with(|s| *s.qf_format_cache.borrow_mut() = cache);
}

#[inline]
pub(super) fn buffer_error_seen() -> bool {
    QF_STATE.with(|s| s.buffer_error_seen.get())
}

#[inline]
pub(super) fn set_buffer_error_seen(seen: bool) {
    QF_STATE.with(|s| s.buffer_error_seen.set(seen));
}

#[inline]
pub(super) fn qftf_cb_ptr() -> *mut Callback {
    QF_STATE.with(|s| s.qftf_cb.as_ptr())
}

#[inline]
pub(super) fn take_render_buf() -> Vec<u8> {
    QF_STATE.with(|s| core::mem::take(&mut *s.qf_render_buf.borrow_mut()))
}

#[inline]
pub(super) fn return_render_buf(buf: Vec<u8>) {
    QF_STATE.with(|s| *s.qf_render_buf.borrow_mut() = buf);
}

/// Unwind-safe guard that prevents re-entrant `quickfixtextfunc` rendering.
pub(super) struct QfRenderRecursiveGuard;

impl QfRenderRecursiveGuard {
    pub(super) fn try_enter() -> Option<Self> {
        QF_STATE.with(|s| {
            if s.render_recursive.get() {
                None
            } else {
                s.render_recursive.set(true);
                Some(Self)
            }
        })
    }
}

impl Drop for QfRenderRecursiveGuard {
    fn drop(&mut self) {
        QF_STATE.with(|s| s.render_recursive.set(false));
    }
}

#[inline]
pub(super) fn command_recursive_depth() -> i32 {
    QF_STATE.with(|s| s.command_recursive.get())
}

/// Unwind-safe guard that tracks nested quickfix command recursion depth.
pub(super) struct QfCommandRecursiveGuard;

impl QfCommandRecursiveGuard {
    pub(super) fn enter() -> Self {
        QF_STATE.with(|s| s.command_recursive.set(s.command_recursive.get() + 1));
        Self
    }
}

impl Drop for QfCommandRecursiveGuard {
    fn drop(&mut self) {
        QF_STATE.with(|s| s.command_recursive.set(s.command_recursive.get() - 1));
    }
}

#[inline]
pub(super) fn command_title_buffer_ptr() -> *mut u8 {
    QF_STATE.with(|s| s.command_title_buffer.get().cast::<u8>())
}

#[inline]
pub(super) fn hl_file_id() -> i32 {
    QF_STATE.with(|s| s.qf_file_hl_id.get())
}

#[inline]
pub(super) fn hl_sep_id() -> i32 {
    QF_STATE.with(|s| s.qf_sep_hl_id.get())
}

#[inline]
pub(super) fn hl_line_id() -> i32 {
    QF_STATE.with(|s| s.qf_line_hl_id.get())
}

#[inline]
pub(super) fn hl_id_ptrs() -> (*mut i32, *mut i32, *mut i32) {
    QF_STATE.with(|s| {
        (
            s.qf_file_hl_id.as_ptr(),
            s.qf_sep_hl_id.as_ptr(),
            s.qf_line_hl_id.as_ptr(),
        )
    })
}

#[inline]
pub(super) fn make_start() -> i32 {
    QF_STATE.with(|s| s.make_start.get())
}

#[inline]
pub(super) fn set_make_start(start: i32) {
    QF_STATE.with(|s| s.make_start.set(start));
}

#[inline]
pub(super) fn bump_make_offset() -> i32 {
    QF_STATE.with(|s| {
        let next = s.make_offset.get().wrapping_add(19);
        s.make_offset.set(next);
        next
    })
}

#[inline]
pub(super) fn make_offset() -> i32 {
    QF_STATE.with(|s| s.make_offset.get())
}

#[inline]
pub(super) const fn empty_callback() -> Callback {
    Callback {
        data: CallbackPayload {
            pointer: ptr::null_mut(),
        },
        kind: 0,
    }
}

#[inline]
pub(super) const fn empty_value() -> Value {
    Value {
        kind: 0,
        lock: 0,
        data: Payload { number: 0 },
    }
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
pub(super) const fn empty_ex_cleanup() -> ExCleanup {
    ExCleanup {
        pending: 0,
        exception: ptr::null_mut(),
    }
}

#[inline]
pub(super) const fn empty_autocmd_save() -> AutoCommandSave {
    AutoCommandSave {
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

#[inline]
pub(super) const fn empty_match() -> Match {
    Match {
        prog: ptr::null_mut(),
        start: [ptr::null_mut(); 10],
        end: [ptr::null_mut(); 10],
        col: 0,
        ic: false,
    }
}

#[inline]
pub(super) const fn empty_multi_match() -> MultiMatch {
    const ZERO_POS: crate::regex::Pos = crate::regex::Pos { line: 0, col: 0 };
    MultiMatch {
        prog: ptr::null_mut(),
        start: [ZERO_POS; 10],
        end: [ZERO_POS; 10],
        col: 0,
        ic: 0,
        maxcol: 0,
    }
}

// Static callback shims matching the retired `quickfix.c` helpers.
pub(super) use crate::filesystem::buffered::errno_ptr as reovim_qf_input_errno;

pub(super) fn reovim_qf_buffer_filetype() {
    let value = crate::options::OptionValue {
        kind: OPT_VAL_STRING,
        data: crate::options::OptionData {
            string: crate::options::OptionString {
                data: c"qf".as_ptr().cast::<u8>().cast_mut(),
                size: 2,
            },
        },
    };
    // SAFETY: Main-thread local filetype option set to `"qf"`.
    unsafe { crate::options::reovim_set_option_value_give_err(K_OPT_FILETYPE, value, OPT_LOCAL) }
}

pub(super) fn reovim_qf_buffer_autocmd(event: i32, b: *mut c_void) {
    let event_id = if event != 0 {
        EVENT_BUFWINENTER
    } else {
        EVENT_BUFREADPOST
    };
    // SAFETY: `b` is a live quickfix `buf_T*` on the editor main thread.
    unsafe {
        crate::autocmd::apply_autocmds(
            event_id,
            c"quickfix".as_ptr().cast(),
            ptr::null(),
            false,
            b,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn reovim_qf_buffer_splice(
    b: *mut c_void,
    row: i32,
    col: i32,
    old_row: i32,
    old_col: i32,
    old_bytes: isize,
    new_row: i32,
    new_col: i32,
    new_bytes: isize,
) {
    // SAFETY: `b` is a live quickfix `buf_T*` and extmark coordinates are in range.
    unsafe {
        extmark_splice(
            b,
            row,
            col,
            old_row,
            old_col,
            old_bytes,
            new_row,
            new_col,
            new_bytes,
            K_EXTMARK_NO_UNDO,
        )
    }
}

pub(super) fn reovim_qf_make_exists(name: *const u8) -> bool {
    let mut info = Stat::default();
    // SAFETY: Caller passes a valid NUL-terminated path and `info` is initialized `Stat` storage.
    unsafe { reovim_os_fileinfo_link(name, &raw mut info) }
}

// Exported C entry points and stateful startup shim of the retired `quickfix.c`.

/// `const char *did_set_quickfixtextfunc(optset_T *args)`
#[unsafe(export_name = "did_set_quickfixtextfunc")]
pub extern "C" fn did_set_quickfixtextfunc(args: *mut c_void) -> *const u8 {
    command::reovim_qf_command_option(args)
}

/// `void f_getloclist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
#[unsafe(export_name = "f_getloclist")]
pub extern "C" fn f_getloclist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    command::reovim_qf_command_get_location(argvars, rettv);
}

/// `void f_getqflist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
#[unsafe(export_name = "f_getqflist")]
pub extern "C" fn f_getqflist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    command::reovim_qf_command_get_quick(argvars, rettv);
}

/// `void f_setloclist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
#[unsafe(export_name = "f_setloclist")]
pub extern "C" fn f_setloclist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    command::reovim_qf_command_set_location(argvars, rettv);
}

/// `void f_setqflist(typval_T *argvars, typval_T *rettv, EvalFuncData fptr)`
#[unsafe(export_name = "f_setqflist")]
pub extern "C" fn f_setqflist(argvars: *mut Value, rettv: *mut Value, _fptr: EvalFuncData) {
    command::reovim_qf_command_set_quick(argvars, rettv);
}

/// `void qf_init_stack(void)` — initializes the global quickfix stack during editor startup.
pub extern "C" fn qf_init_stack() {
    // SAFETY: Runs on the editor thread during startup with initialized `p_chi`.
    let chistory = unsafe { *globals_retired::p_chi.get().cast_const().cast::<i64>() } as i32;
    super::reovim_qf_init_stack(chistory);
}

#[cfg(test)]
mod runtime_state_tests {
    use super::*;
    use crate::quickfix::render::ScratchBuf;

    #[test]
    fn quickfix_runtime_state_guards_and_scratch_buf_are_safe() {
        set_fmt_start_idx(Some(4));
        assert_eq!(take_fmt_start_idx(), Some(4));
        assert_eq!(take_fmt_start_idx(), None);

        set_buffer_error_seen(true);
        assert!(buffer_error_seen());
        set_buffer_error_seen(false);
        assert!(!buffer_error_seen());

        with_last_bufname_mut(|b| *b = Some(b"foo.rs".to_vec()));
        assert!(with_last_bufname_mut(
            |b| b.as_deref() == Some(&b"foo.rs"[..])
        ));
        clear_last_bufname();
        assert!(with_last_bufname_mut(|b| b.is_none()));

        assert_eq!(command_recursive_depth(), 0);
        {
            let _g1 = QfCommandRecursiveGuard::enter();
            assert_eq!(command_recursive_depth(), 1);
            {
                let _g2 = QfCommandRecursiveGuard::enter();
                assert_eq!(command_recursive_depth(), 2);
            }
            assert_eq!(command_recursive_depth(), 1);
        }
        assert_eq!(command_recursive_depth(), 0);

        {
            let _rg = QfRenderRecursiveGuard::try_enter().expect("first render enter succeeds");
            assert!(QfRenderRecursiveGuard::try_enter().is_none());
        }
        assert!(QfRenderRecursiveGuard::try_enter().is_some());

        {
            let mut s1 = ScratchBuf::take();
            s1.extend_from_slice(b"hello");
            let mut s2 = ScratchBuf::take();
            s2.extend_from_slice(b"reentrant");
            assert_eq!(&s1[..], b"hello");
            assert_eq!(&s2[..], b"reentrant");
        }
        let s3 = ScratchBuf::take();
        assert!(s3.is_empty());
    }

    #[test]
    fn quickfix_null_boundaries_and_state_accessors_are_safe() {
        assert!(first_win().is_null());
        assert!(current_win().is_null());
        assert!(global_stack_ptr().is_null());
        assert!(stack_ref(ptr::null()).is_none());
        assert!(win_buffer(ptr::null()).is_null());
        assert!(win_next(ptr::null()).is_null());
        assert_eq!(win_handle(ptr::null()), 0);
        assert!(win_ll(ptr::null()).is_null());
        assert!(win_ll_ref(ptr::null()).is_null());

        assert!(pop_delete_queue().is_none());
        let p1 = ptr::without_provenance_mut::<Stack>(0x1000);
        let p2 = ptr::without_provenance_mut::<Stack>(0x2000);
        push_delete_queue(p1);
        push_delete_queue(p2);
        assert_eq!(pop_delete_queue(), Some(p2));
        assert_eq!(pop_delete_queue(), Some(p1));
        assert!(pop_delete_queue().is_none());

        assert!(take_format_cache().is_none());
        set_format_cache(Some((
            b"%f:%l:%m".to_vec(),
            vec![Format {
                program: ptr::null_mut(),
                captures: [0; 14],
                prefix: 0,
                flags: 0,
                continue_here: 0,
            }],
        )));
        let cached = take_format_cache().expect("cached format must round-trip");
        assert_eq!(cached.0, b"%f:%l:%m");
        assert_eq!(cached.1.len(), 1);
        assert!(take_format_cache().is_none());

        assert_eq!(make_start(), -1);
        set_make_start(42);
        assert_eq!(make_start(), 42);
        assert_eq!(make_offset(), 0);
        assert_eq!(bump_make_offset(), 19);
        assert_eq!(make_offset(), 19);
        set_make_start(-1);
    }
}
