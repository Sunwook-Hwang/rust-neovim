//! Retired `debugger.c` (REOVIM_RUST_CORE): its C entry points, thread-local Safe Rust
//! debugger state, and typed FFI boundary adapters now live here.
//!
//! The ported message callbacks keep C's `_()` calls as identity: the build has no
//! working libintl (`ENABLE_LIBINTL=OFF`, so `_(x)` is `(char *)(x)`).
#![allow(non_upper_case_globals, dead_code)]
use super::{
    BreakKind, BreakTable, BreakpointEntry, ExCommand, OwnedCStr, OwnedRegProg, reovim_debug_add,
    reovim_debug_breakpoint, reovim_debug_check_breakpoint, reovim_debug_check_skipped,
    reovim_debug_command, reovim_debug_delete, reovim_debug_find_breakpoint, reovim_debug_greedy,
    reovim_debug_has_profiling, reovim_debug_list, reovim_debug_loop,
};
use core::cell::{Cell, RefCell};
use core::ffi::{CStr, c_void};
use core::ptr;
use std::ffi::CString;

use crate::completion::ex_getln_retired::{
    c_getcmdline_prompt as getcmdline_prompt, c_getexline as getexline,
};
use crate::message::emsg;
use crate::paths::retired::entry_fix_fname as fix_fname;
use crate::runtime::retired::{c_estack_sfile as estack_sfile, exestack};
use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline as do_cmdline;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later as redraw_all_later;

// RE_MAGIC + RE_STRING
const REGEX_FLAGS: i32 = 3;

pub(super) use crate::regex::entry_vim_regexec_prog as vim_regexec_prog;
pub(super) use crate::regex::entry_vim_regfree as vim_regfree;

#[inline]
pub(super) fn got_int() -> *mut bool {
    crate::startup::globals_retired::got_int.get().cast()
}
#[inline]
pub(super) fn got_int_get() -> bool {
    // SAFETY: `got_int` is a live main-thread boolean editor global.
    unsafe { *got_int() }
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn NameBuff() -> *mut [u8; MAXPATHL] {
    crate::startup::globals_retired::NameBuff.get().cast()
}
#[inline]
fn curbuf() -> *mut *mut u8 {
    crate::startup::globals_retired::curbuf.get().cast()
}
#[inline]
fn curwin() -> *mut *mut u8 {
    crate::startup::globals_retired::curwin.get().cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn State() -> *mut i32 {
    crate::startup::globals_retired::State.get().cast()
}
#[inline]
pub(super) fn did_emsg() -> *mut i32 {
    crate::startup::globals_retired::did_emsg.get().cast()
}
#[inline]
pub(super) fn emsg_silent() -> *mut i32 {
    crate::startup::globals_retired::emsg_silent.get().cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn RedrawingDisabled() -> *mut i32 {
    crate::startup::globals_retired::RedrawingDisabled
        .get()
        .cast()
}
#[inline]
pub(super) fn no_wait_return() -> *mut i32 {
    crate::startup::globals_retired::no_wait_return.get().cast()
}
#[inline]
pub(super) fn cmdline_row() -> *mut i32 {
    crate::startup::globals_retired::cmdline_row.get().cast()
}
#[inline]
pub(super) fn msg_row() -> *mut i32 {
    crate::startup::globals_retired::msg_row.get().cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn Rows() -> *mut i32 {
    crate::startup::globals_retired::Rows.get().cast()
}
#[inline]
pub(super) fn redir_off() -> *mut bool {
    crate::startup::globals_retired::redir_off.get().cast()
}
#[inline]
pub(super) fn need_wait_return() -> *mut bool {
    crate::startup::globals_retired::need_wait_return
        .get()
        .cast()
}
#[inline]
fn e_invarg2() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_invarg2).cast()
}
#[inline]
fn e_noname() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_noname).cast()
}
use crate::environment::expand::expand_env_save_c as expand_env_save;
use crate::environment::home::home_replace_c as home_replace;
use crate::fileio::retired::c_file_pat_to_reg_pat as file_pat_to_reg_pat;
use crate::message::retired::msg::msg;
pub(super) use crate::message::retired::msg::msg_starthere;

// MAXPATHL
const MAXPATHL: usize = 4096;
/// Offsets the ported callbacks read, for the layout test: `offsetof(buf_T, b_ffname)`,
/// `offsetof(win_T, w_cursor)` (`lnum` first), `sizeof(estack_T)`, `offsetof(estack_T, es_lnum)`.
#[allow(dead_code)]
pub static reovim_debugger_native_offsets: [usize; 4] = [160, 136, 32, 0];
const BUFFER_FULLNAME: usize = 160;
const WINDOW_CURSOR: usize = 136;
const ESTACK_SIZE: usize = 32;
const ESTACK_LINE: usize = 0;

/// Typed debugger message catalog (replaces C magic integer message kinds `0..=16`).
pub(super) enum DebugMsg<'a> {
    FrameIsZero,
    FrameAtHighest(i32),
    ActiveFrame {
        level: i32,
        text: &'a CStr,
    },
    InactiveFrame {
        level: i32,
        text: &'a CStr,
    },
    SourceLine {
        line: i32,
        cmd: &'a CStr,
    },
    SourceCmd {
        cmd: &'a CStr,
    },
    BreakpointHit {
        line: i32,
        prefix: &'a CStr,
        name: &'a CStr,
    },
    InvalidArg(&'a CStr),
    NoName,
    NotFound(&'a CStr),
    NoBreakpoints,
    EnteringDebug,
    OldVal(&'a CStr),
    NewVal(&'a CStr),
    Plain(&'a CStr),
}

thread_local! {
    static DEBUG_GREEDY: Cell<bool> = const { Cell::new(false) };
    static DEBUG_OLDVAL: RefCell<Option<OwnedCStr>> = const { RefCell::new(None) };
    static DEBUG_NEWVAL: RefCell<Option<OwnedCStr>> = const { RefCell::new(None) };
    static DEBUG_BREAKPOINT_NAME: Cell<*mut u8> = const { Cell::new(ptr::null_mut()) };
    static DEBUG_BREAKPOINT_LNUM: Cell<i32> = const { Cell::new(0) };
    static DEBUG_SKIPPED: Cell<bool> = const { Cell::new(false) };
    static DEBUG_SKIPPED_NAME: Cell<*mut u8> = const { Cell::new(ptr::null_mut()) };
    static LAST_BREAKP: Cell<i32> = const { Cell::new(0) };
    static HAS_EXPR_BREAKPOINT: Cell<bool> = const { Cell::new(false) };
    static BREAKPOINTS: RefCell<Vec<BreakpointEntry>> = const { RefCell::new(Vec::new()) };
    static PROFILING: RefCell<Vec<BreakpointEntry>> = const { RefCell::new(Vec::new()) };
    static DEBUG_LAST_COMMAND: Cell<i32> = const { Cell::new(0) };
}

#[inline]
pub(super) fn with_table<R>(table: BreakTable, f: impl FnOnce(&[BreakpointEntry]) -> R) -> R {
    match table {
        BreakTable::Breakpoints => BREAKPOINTS.with(|cell| f(&cell.borrow())),
        BreakTable::Profiling => PROFILING.with(|cell| f(&cell.borrow())),
    }
}

#[inline]
pub(super) fn with_table_mut<R>(
    table: BreakTable,
    f: impl FnOnce(&mut Vec<BreakpointEntry>) -> R,
) -> R {
    match table {
        BreakTable::Breakpoints => BREAKPOINTS.with(|cell| f(&mut cell.borrow_mut())),
        BreakTable::Profiling => PROFILING.with(|cell| f(&mut cell.borrow_mut())),
    }
}

#[inline]
pub(super) fn debug_greedy_get() -> bool {
    DEBUG_GREEDY.get()
}
#[inline]
pub(super) fn debug_greedy_set(v: bool) {
    DEBUG_GREEDY.set(v);
}
#[inline]
pub(super) fn set_debug_oldval(val: Option<OwnedCStr>) {
    DEBUG_OLDVAL.with(|cell| *cell.borrow_mut() = val);
}
#[inline]
pub(super) fn take_debug_oldval() -> Option<OwnedCStr> {
    DEBUG_OLDVAL.with(|cell| cell.borrow_mut().take())
}
#[inline]
pub(super) fn set_debug_newval(val: Option<OwnedCStr>) {
    DEBUG_NEWVAL.with(|cell| *cell.borrow_mut() = val);
}
#[inline]
pub(super) fn take_debug_newval() -> Option<OwnedCStr> {
    DEBUG_NEWVAL.with(|cell| cell.borrow_mut().take())
}
#[inline]
pub(super) fn debug_breakpoint_name_get() -> *mut u8 {
    DEBUG_BREAKPOINT_NAME.get()
}
#[inline]
pub(super) fn debug_breakpoint_name_set(v: *mut u8) {
    DEBUG_BREAKPOINT_NAME.set(v);
}
#[inline]
pub(super) fn debug_breakpoint_lnum_get() -> i32 {
    DEBUG_BREAKPOINT_LNUM.get()
}
#[inline]
pub(super) fn debug_breakpoint_lnum_set(v: i32) {
    DEBUG_BREAKPOINT_LNUM.set(v);
}
#[inline]
pub(super) fn debug_skipped_get() -> bool {
    DEBUG_SKIPPED.get()
}
#[inline]
pub(super) fn debug_skipped_set(v: bool) {
    DEBUG_SKIPPED.set(v);
}
#[inline]
pub(super) fn debug_skipped_name_get() -> *mut u8 {
    DEBUG_SKIPPED_NAME.get()
}
#[inline]
pub(super) fn debug_skipped_name_set(v: *mut u8) {
    DEBUG_SKIPPED_NAME.set(v);
}
#[inline]
pub(super) fn next_breakp() -> i32 {
    let next = LAST_BREAKP.get().wrapping_add(1);
    LAST_BREAKP.set(next);
    next
}
#[inline]
pub(super) fn has_expr_breakpoint_set(v: bool) {
    HAS_EXPR_BREAKPOINT.set(v);
}
#[inline]
pub(super) fn debug_last_command_get() -> i32 {
    DEBUG_LAST_COMMAND.get()
}
#[inline]
pub(super) fn debug_last_command_set(v: i32) {
    DEBUG_LAST_COMMAND.set(v);
}

const _: () = assert!(size_of::<super::Entry>() == 48);

/// Safe Rust wrapper around `estack_sfile(ESTACK_NONE)` returning an RAII `OwnedCStr`.
pub(super) fn stack_name() -> Option<OwnedCStr> {
    // SAFETY: `estack_sfile` runs on the main editor thread and returns an `xmalloc`-owned C string or null.
    OwnedCStr::from_raw(unsafe { estack_sfile(0) })
}

/// `reovim_debug_source_line`: `SOURCING_LNUM`, the `es_lnum` of the last `exestack` entry.
pub unsafe extern "C" fn reovim_debugger_native_source_line() -> i32 {
    // SAFETY: `exestack` is a non-empty main-thread grow array whose last entry starts with `es_lnum: i32`.
    unsafe {
        let stack = exestack.get().cast_const();
        let entry = (*stack).data.add(((*stack).len - 1) as usize * ESTACK_SIZE);
        *entry.add(ESTACK_LINE).cast::<i32>()
    }
}

/// Safe Rust query for `SOURCING_LNUM` on the main editor thread.
pub(super) fn source_line() -> i32 {
    // SAFETY: Called on the main editor thread with live `exestack`.
    unsafe { reovim_debugger_native_source_line() }
}

/// Safe Rust message emitter for all debugger messages.
pub(super) fn emit_message(kind: DebugMsg<'_>) {
    use crate::message::{FormatArg, semsg_fmt, smsg_bytes, smsg_fmt};
    // SAFETY: All `&CStr` payloads are valid NUL-terminated strings emitted on the main editor thread.
    unsafe {
        match kind {
            DebugMsg::FrameIsZero => {
                msg(c"frame is zero".as_ptr().cast(), 0);
            }
            DebugMsg::FrameAtHighest(number) => {
                let text = format!("frame at highest level: {number}");
                smsg_bytes(0, text.as_bytes());
            }
            DebugMsg::ActiveFrame { level, text } => {
                smsg_fmt(
                    0,
                    c"->%d %s".as_ptr().cast(),
                    &[
                        FormatArg::Signed(i64::from(level)),
                        FormatArg::Str(text.as_ptr().cast()),
                    ],
                );
            }
            DebugMsg::InactiveFrame { level, text } => {
                smsg_fmt(
                    0,
                    c"  %d %s".as_ptr().cast(),
                    &[
                        FormatArg::Signed(i64::from(level)),
                        FormatArg::Str(text.as_ptr().cast()),
                    ],
                );
            }
            DebugMsg::SourceLine { line, cmd } => {
                smsg_fmt(
                    0,
                    c"line %lld: %s".as_ptr().cast(),
                    &[
                        FormatArg::Signed(i64::from(line)),
                        FormatArg::Str(cmd.as_ptr().cast()),
                    ],
                );
            }
            DebugMsg::SourceCmd { cmd } => {
                smsg_fmt(
                    0,
                    c"cmd: %s".as_ptr().cast(),
                    &[FormatArg::Str(cmd.as_ptr().cast())],
                );
            }
            DebugMsg::BreakpointHit { line, prefix, name } => {
                smsg_fmt(
                    0,
                    c"Breakpoint in \"%s%s\" line %lld".as_ptr().cast(),
                    &[
                        FormatArg::Str(prefix.as_ptr().cast()),
                        FormatArg::Str(name.as_ptr().cast()),
                        FormatArg::Signed(i64::from(line)),
                    ],
                );
            }
            DebugMsg::InvalidArg(arg) => {
                semsg_fmt(
                    &raw const (*e_invarg2()),
                    &[FormatArg::Str(arg.as_ptr().cast())],
                );
            }
            DebugMsg::NoName => {
                emsg(&raw const (*e_noname()));
            }
            DebugMsg::NotFound(arg) => {
                semsg_fmt(
                    c"E161: Breakpoint not found: %s".as_ptr().cast(),
                    &[FormatArg::Str(arg.as_ptr().cast())],
                );
            }
            DebugMsg::NoBreakpoints => {
                msg(c"No breakpoints defined".as_ptr().cast(), 0);
            }
            DebugMsg::EnteringDebug => {
                msg(
                    c"Entering Debug mode.  Type \"cont\" to continue."
                        .as_ptr()
                        .cast(),
                    0,
                );
            }
            DebugMsg::OldVal(val) => {
                smsg_fmt(
                    0,
                    c"Oldval = \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(val.as_ptr().cast())],
                );
            }
            DebugMsg::NewVal(val) => {
                smsg_fmt(
                    0,
                    c"Newval = \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(val.as_ptr().cast())],
                );
            }
            DebugMsg::Plain(text) => {
                msg(text.as_ptr().cast(), 0);
            }
        }
    }
}

/// `reovim_debug_file_name`: `curbuf->b_ffname`.
pub unsafe extern "C" fn reovim_debugger_native_file_name() -> *mut u8 {
    // SAFETY: `curbuf` is a live `buf_T*` on the main editor thread with `b_ffname` at `BUFFER_FULLNAME`.
    unsafe {
        *(&raw const (*curbuf()))
            .read()
            .add(BUFFER_FULLNAME)
            .cast::<*mut u8>()
    }
}

/// `reovim_debug_cursor_line`: `curwin->w_cursor.lnum`.
pub unsafe extern "C" fn reovim_debugger_native_cursor_line() -> i32 {
    // SAFETY: `curwin` is a live `win_T*` on the main editor thread with `w_cursor.lnum` at `WINDOW_CURSOR`.
    unsafe {
        *(&raw const (*curwin()))
            .read()
            .add(WINDOW_CURSOR)
            .cast::<i32>()
    }
}

/// Safe Rust query for `(curbuf->b_ffname, curwin->w_cursor.lnum)` used by `:breakadd here`.
pub(super) fn curbuf_fullname_and_line() -> Option<(CString, i32)> {
    // SAFETY: Called on the main editor thread with live `curbuf` and `curwin`.
    unsafe {
        let fname = reovim_debugger_native_file_name();
        if fname.is_null() {
            return None;
        }
        let bytes = CStr::from_ptr(fname.cast()).to_bytes();
        let line = reovim_debugger_native_cursor_line();
        CString::new(bytes).ok().map(|name| (name, line))
    }
}

/// Safe Rust `expand_env_save` (twice) + optional `fix_fname` for `:breakadd file` patterns.
pub(super) fn expand_file_pattern(pattern: &CStr) -> Option<CString> {
    // SAFETY: `pattern` is NUL-terminated; all C-allocated intermediates are wrapped in RAII `OwnedCStr`.
    unsafe {
        let first = OwnedCStr::from_raw(expand_env_save(pattern.as_ptr().cast_mut().cast()))?;
        let second = OwnedCStr::from_raw(expand_env_save(first.as_ptr().cast_mut()))?;
        if second.as_bytes().first() != Some(&b'*') {
            let fixed = OwnedCStr::from_raw(fix_fname(second.as_ptr().cast_mut()))?;
            CString::new(fixed.as_bytes()).ok()
        } else {
            CString::new(second.as_bytes()).ok()
        }
    }
}

/// Safe Rust `file_pat_to_reg_pat` + `vim_regcomp` returning an RAII `OwnedRegProg`.
pub(super) fn compile_file_pattern(name: &CStr) -> Option<OwnedRegProg> {
    // SAFETY: `name` is NUL-terminated; intermediate pattern string is freed via RAII `OwnedCStr`.
    unsafe {
        let pattern = OwnedCStr::from_raw(file_pat_to_reg_pat(
            name.as_ptr().cast(),
            ptr::null(),
            ptr::null_mut(),
            0,
        ))?;
        OwnedRegProg::from_raw(
            crate::regex::entry_vim_regcomp(pattern.as_ptr(), REGEX_FLAGS).cast(),
        )
    }
}

/// Safe Rust `:breaklist` single-entry formatter (handles `home_replace` for file breakpoints).
pub(super) fn emit_list_entry(number: i32, kind: BreakKind, name: &CStr, line: i32) {
    use crate::message::{FormatArg, smsg_fmt};
    // SAFETY: `name` is a valid NUL-terminated C string; `NameBuff` has `MAXPATHL` writable bytes.
    unsafe {
        if kind == BreakKind::Expr {
            smsg_fmt(
                0,
                c"%3d  expr %s".as_ptr().cast(),
                &[
                    FormatArg::Signed(i64::from(number)),
                    FormatArg::Str(name.as_ptr().cast()),
                ],
            );
            return;
        }
        let display_ptr: *const u8 = if kind == BreakKind::File {
            home_replace(
                ptr::null_mut(),
                name.as_ptr().cast(),
                (&raw mut (*NameBuff())).cast(),
                MAXPATHL,
                true,
            );
            (&raw const (*NameBuff())).cast()
        } else {
            name.as_ptr().cast()
        };
        smsg_fmt(
            0,
            c"%3d  %s %s  line %lld".as_ptr().cast(),
            &[
                FormatArg::Signed(i64::from(number)),
                FormatArg::Str(kind.label_cstr().as_ptr().cast()),
                FormatArg::Str(display_ptr),
                FormatArg::Signed(i64::from(line)),
            ],
        );
    }
}

/// Safe Rust debugger prompt reader returning an RAII `OwnedCStr`.
pub(super) fn prompt_line() -> Option<OwnedCStr> {
    let empty_cb = crate::value::Callback {
        data: crate::value::CallbackPayload {
            pointer: ptr::null_mut(),
        },
        kind: 0,
    };
    // SAFETY: Main-thread debugger prompt invocation with `CALLBACK_NONE`.
    OwnedCStr::from_raw(unsafe {
        getcmdline_prompt(
            b'>' as i32,
            ptr::null(),
            0,
            0,
            ptr::null(),
            empty_cb,
            false,
            ptr::null_mut(),
        )
    })
}

/// Same address as `getexline`: `do_cmdline` recognizes typed Ex lines by getter identity.
const debug_getexline: unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8 =
    // SAFETY: `getexline` shares the C calling convention with `C-unwind` getter slot.
    unsafe {
        core::mem::transmute::<unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8, _>(
            getexline,
        )
    };

/// Safe Rust `do_cmdline((char *)line, getexline, NULL, flags)`.
pub(super) fn execute_line(line: &CStr, flags: i32) -> i32 {
    // SAFETY: `line` is a valid NUL-terminated Ex command string executed on the main thread.
    unsafe {
        do_cmdline(
            line.as_ptr().cast_mut().cast(),
            Some(debug_getexline),
            ptr::null_mut(),
            flags,
        )
    }
}

/// `reovim_debug_redraw`: `redraw_all_later(kind)`.
pub use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later as reovim_debugger_native_redraw;

macro_rules! entry {
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `debugger.c`; same contract as the C function.
        #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{
            // SAFETY: Caller upholds the C entry-point contract of retired `debugger.c`.
            unsafe{$body}
        }
    };
    (safe $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        #[unsafe(export_name = $c)]
        pub extern "C" fn $name($($arg:$ty),*)->$ret{
            $body
        }
    };
    (internal $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Internal Rust entry point of the retired `debugger.c`.
        pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{
            // SAFETY: Caller upholds the internal Rust entry-point contract of retired `debugger.c`.
            unsafe{$body}
        }
    };
}
entry!("do_debug",entry_do_debug,(cmd:*mut u8)->(),reovim_debug_loop(core::ffi::CStr::from_ptr(cmd.cast())));
entry!("ex_debug",entry_ex_debug,(eap:*mut ExCommand)->(),reovim_debug_command(&*eap));
entry!(internal "dbg_check_breakpoint",entry_dbg_check_breakpoint,(eap:*mut ExCommand)->(),
    reovim_debug_check_breakpoint(&*eap));
entry!(internal "dbg_check_skipped",entry_dbg_check_skipped,(eap:*mut ExCommand)->bool,
    reovim_debug_check_skipped(&mut *eap));
entry!("ex_breakadd",entry_ex_breakadd,(eap:*mut ExCommand)->(),reovim_debug_add(&*eap));
entry!("ex_debuggreedy",entry_ex_debuggreedy,(eap:*mut ExCommand)->(),reovim_debug_greedy(&*eap));
entry!("ex_breakdel",entry_ex_breakdel,(eap:*mut ExCommand)->(),reovim_debug_delete(&*eap));
entry!(safe "ex_breaklist",entry_ex_breaklist,(_eap:*mut ExCommand)->(),reovim_debug_list());
entry!("dbg_find_breakpoint",entry_dbg_find_breakpoint,(file:bool,fname:*mut u8,after:i32)->i32,
    reovim_debug_find_breakpoint(file,core::ffi::CStr::from_ptr(fname.cast()),after));
entry!(internal "has_profiling",entry_has_profiling,(file:bool,fname:*mut u8,fp:*mut bool)->bool,
    reovim_debug_has_profiling(file,core::ffi::CStr::from_ptr(fname.cast()),fp.as_mut()));
pub fn entry_dbg_breakpoint(name: *mut u8, lnum: i32) {
    reovim_debug_breakpoint(name, lnum);
}
