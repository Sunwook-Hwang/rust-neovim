//! Retired `debugger.c` (REOVIM_RUST_CORE): its C entry points, the file-scope debugger
//! state, and its native callbacks now live here.
//!
//! The ported message callbacks keep C's `_()` calls as identity: the build has no
//! working libintl (`ENABLE_LIBINTL=OFF`, so `_(x)` is `(char *)(x)`).
#![allow(non_upper_case_globals, dead_code)]
use super::{
    Entry, ExCommand, reovim_debug_add, reovim_debug_breakpoint, reovim_debug_check_breakpoint,
    reovim_debug_check_skipped, reovim_debug_command, reovim_debug_delete,
    reovim_debug_find_breakpoint, reovim_debug_greedy, reovim_debug_has_profiling,
    reovim_debug_list, reovim_debug_loop,
};
use crate::garray::GArray;
use core::ffi::c_void;
use core::ptr;

use crate::completion::ex_getln_retired::{
    c_getcmdline_prompt as getcmdline_prompt, c_getexline as getexline,
};
use crate::message::emsg;
pub(super) use crate::paths::retired::entry_fix_fname as fix_fname;
use crate::runtime::retired::{c_estack_sfile as estack_sfile, exestack};
use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline as do_cmdline;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later as redraw_all_later;
pub(super) use crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;
pub(super) use crate::value::expression::text::retired::reovim_text_host;

#[inline]
pub(super) unsafe fn vim_regcomp(expr: *const u8, flags: i32) -> *mut u8 {
    unsafe { crate::regex::entry_vim_regcomp(expr, flags).cast() }
}
#[inline]
pub(super) unsafe fn vim_regexec_prog(
    prog: *mut *mut u8,
    ignore_case: bool,
    line: *const u8,
    col: i32,
) -> bool {
    unsafe { crate::regex::entry_vim_regexec_prog(prog.cast(), ignore_case, line, col) }
}
#[inline]
pub(super) unsafe fn vim_regfree(prog: *mut u8) {
    unsafe { crate::regex::entry_vim_regfree(prog.cast()) }
}

#[inline]
pub(super) fn debug_backtrace_level() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::debug_backtrace_level).cast()
}
#[inline]
pub(super) fn debug_break_level() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::debug_break_level).cast()
}
#[inline]
pub(super) fn ex_nesting_level() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::ex_nesting_level).cast()
}
#[inline]
pub(super) fn got_int() -> *mut bool {
    (&raw mut crate::startup::globals_retired::got_int).cast()
}
#[inline]
pub(super) fn emsg_off() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::emsg_off).cast()
}
#[inline]
pub(super) fn debug_tick() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::debug_tick).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn NameBuff() -> *mut [u8; MAXPATHL] {
    (&raw mut crate::startup::globals_retired::NameBuff).cast()
}
#[inline]
fn curbuf() -> *mut *mut u8 {
    (&raw mut crate::startup::globals_retired::curbuf).cast()
}
#[inline]
fn curwin() -> *mut *mut u8 {
    (&raw mut crate::startup::globals_retired::curwin).cast()
}
#[inline]
pub(super) fn msg_scroll() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::msg_scroll).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn State() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::State).cast()
}
#[inline]
pub(super) fn did_emsg() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::did_emsg).cast()
}
#[inline]
pub(super) fn msg_silent() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::msg_silent).cast()
}
#[inline]
pub(super) fn emsg_silent() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::emsg_silent).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn RedrawingDisabled() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::RedrawingDisabled).cast()
}
#[inline]
pub(super) fn no_wait_return() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::no_wait_return).cast()
}
#[inline]
pub(super) fn ex_normal_busy() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::ex_normal_busy).cast()
}
#[inline]
pub(super) fn cmdline_row() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::cmdline_row).cast()
}
#[inline]
pub(super) fn msg_row() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::msg_row).cast()
}
#[inline]
pub(super) fn lines_left() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::lines_left).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn Rows() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::Rows).cast()
}
#[inline]
pub(super) fn cmd_silent() -> *mut bool {
    (&raw mut crate::startup::globals_retired::cmd_silent).cast()
}
#[inline]
pub(super) fn redir_off() -> *mut bool {
    (&raw mut crate::startup::globals_retired::redir_off).cast()
}
#[inline]
pub(super) fn debug_mode() -> *mut bool {
    (&raw mut crate::startup::globals_retired::debug_mode).cast()
}
#[inline]
pub(super) fn debug_did_msg() -> *mut bool {
    (&raw mut crate::startup::globals_retired::debug_did_msg).cast()
}
#[inline]
pub(super) fn need_wait_return() -> *mut bool {
    (&raw mut crate::startup::globals_retired::need_wait_return).cast()
}
#[inline]
pub(super) fn ignore_script() -> *mut bool {
    (&raw mut crate::startup::globals_retired::ignore_script).cast()
}
#[inline]
fn e_invarg2() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_invarg2).cast()
}
#[inline]
fn e_noname() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_noname).cast()
}
pub(super) use crate::environment::expand::expand_env_save_c as expand_env_save;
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

thread_local! {
    static DEBUG_GREEDY: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    static DEBUG_OLDVAL: core::cell::UnsafeCell<*mut u8> =
        const { core::cell::UnsafeCell::new(ptr::null_mut()) };
    static DEBUG_NEWVAL: core::cell::UnsafeCell<*mut u8> =
        const { core::cell::UnsafeCell::new(ptr::null_mut()) };
    static DEBUG_BREAKPOINT_NAME: core::cell::Cell<*mut u8> =
        const { core::cell::Cell::new(ptr::null_mut()) };
    static DEBUG_BREAKPOINT_LNUM: core::cell::Cell<i32> = const { core::cell::Cell::new(0) };
    static DEBUG_SKIPPED: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    static DEBUG_SKIPPED_NAME: core::cell::Cell<*mut u8> =
        const { core::cell::Cell::new(ptr::null_mut()) };
    static LAST_BREAKP: core::cell::Cell<i32> = const { core::cell::Cell::new(0) };
    static HAS_EXPR_BREAKPOINT: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    static PROF_GA: core::cell::UnsafeCell<GArray> = const {
        core::cell::UnsafeCell::new(GArray {
            len: 0,
            maxlen: 0,
            itemsize: size_of::<Entry>() as i32,
            growsize: 4,
            data: ptr::null_mut(),
        })
    };
    static DEBUG_LAST_COMMAND: core::cell::Cell<i32> = const { core::cell::Cell::new(0) };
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
pub(super) fn debug_oldval_ptr() -> *mut *mut u8 {
    DEBUG_OLDVAL.with(core::cell::UnsafeCell::get)
}
#[inline]
pub(super) fn debug_newval_ptr() -> *mut *mut u8 {
    DEBUG_NEWVAL.with(core::cell::UnsafeCell::get)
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
pub(super) fn prof_ga_ptr() -> *mut GArray {
    PROF_GA.with(core::cell::UnsafeCell::get)
}
#[inline]
pub(super) fn debug_last_command_get() -> i32 {
    DEBUG_LAST_COMMAND.get()
}
#[inline]
pub(super) fn debug_last_command_set(v: i32) {
    DEBUG_LAST_COMMAND.set(v);
}

/// `static garray_T dbg_breakp = { 0, 0, sizeof(struct debuggy), 4, NULL }`.
pub(super) static mut dbg_breakp: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: size_of::<Entry>() as i32,
    growsize: 4,
    data: ptr::null_mut(),
};
const _: () = assert!(size_of::<Entry>() == 48);

/// `reovim_debug_stack_name`: `estack_sfile(ESTACK_NONE)`.
pub unsafe extern "C" fn reovim_debugger_native_stack_name() -> *mut u8 {
    unsafe { estack_sfile(0) }
}
/// `reovim_debug_source_line`: `SOURCING_LNUM`, the `es_lnum` of the last `exestack` entry.
pub unsafe extern "C" fn reovim_debugger_native_source_line() -> i32 {
    unsafe {
        let stack = &raw const exestack;
        let entry = (*stack).data.add(((*stack).len - 1) as usize * ESTACK_SIZE);
        *entry.add(ESTACK_LINE).cast::<i32>()
    }
}
/// `reovim_debug_message`: the debugger's msg/smsg/semsg/emsg calls by kind.
pub unsafe extern "C" fn reovim_debugger_native_message(
    kind: i32,
    number: i32,
    first: *const u8,
    second: *const u8,
) {
    use crate::message::{FormatArg, semsg_fmt, smsg_bytes, smsg_fmt};
    unsafe {
        match kind {
            0 => {
                msg(c"frame is zero".as_ptr().cast(), 0);
            }
            1 => {
                let text = format!("frame at highest level: {number}");
                smsg_bytes(0, text.as_bytes());
            }
            2 => {
                smsg_fmt(
                    0,
                    c"->%d %s".as_ptr().cast(),
                    &[FormatArg::Signed(i64::from(number)), FormatArg::Str(first)],
                );
            }
            3 => {
                smsg_fmt(
                    0,
                    c"  %d %s".as_ptr().cast(),
                    &[FormatArg::Signed(i64::from(number)), FormatArg::Str(first)],
                );
            }
            4 => {
                smsg_fmt(
                    0,
                    c"line %lld: %s".as_ptr().cast(),
                    &[FormatArg::Signed(i64::from(number)), FormatArg::Str(first)],
                );
            }
            5 => {
                smsg_fmt(0, c"cmd: %s".as_ptr().cast(), &[FormatArg::Str(first)]);
            }
            6 => {
                smsg_fmt(
                    0,
                    c"Breakpoint in \"%s%s\" line %lld".as_ptr().cast(),
                    &[
                        FormatArg::Str(first),
                        FormatArg::Str(second),
                        FormatArg::Signed(i64::from(number)),
                    ],
                );
            }
            7 => {
                semsg_fmt(&raw const (*e_invarg2()), &[FormatArg::Str(first)]);
            }
            8 => {
                emsg(&raw const (*e_noname()));
            }
            9 => {
                semsg_fmt(
                    c"E161: Breakpoint not found: %s".as_ptr().cast(),
                    &[FormatArg::Str(first)],
                );
            }
            10 => {
                msg(c"No breakpoints defined".as_ptr().cast(), 0);
            }
            13 => {
                msg(
                    c"Entering Debug mode.  Type \"cont\" to continue."
                        .as_ptr()
                        .cast(),
                    0,
                );
            }
            14 => {
                smsg_fmt(
                    0,
                    c"Oldval = \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(first)],
                );
            }
            15 => {
                smsg_fmt(
                    0,
                    c"Newval = \"%s\"".as_ptr().cast(),
                    &[FormatArg::Str(first)],
                );
            }
            _ => {
                msg(first, 0);
            }
        }
    }
}
/// `reovim_debug_file_name`: `curbuf->b_ffname`.
pub unsafe extern "C" fn reovim_debugger_native_file_name() -> *mut u8 {
    unsafe {
        *(&raw const (*curbuf()))
            .read()
            .add(BUFFER_FULLNAME)
            .cast::<*mut u8>()
    }
}
/// `reovim_debug_cursor_line`: `curwin->w_cursor.lnum`.
pub unsafe extern "C" fn reovim_debugger_native_cursor_line() -> i32 {
    unsafe {
        *(&raw const (*curwin()))
            .read()
            .add(WINDOW_CURSOR)
            .cast::<i32>()
    }
}
/// `reovim_debug_pattern`: `file_pat_to_reg_pat(name, NULL, NULL, false)`.
pub unsafe extern "C" fn reovim_debugger_native_pattern(name: *const u8) -> *mut u8 {
    unsafe { file_pat_to_reg_pat(name, ptr::null(), ptr::null_mut(), 0) }
}
/// `reovim_debug_home`: `home_replace(NULL, name, NameBuff, MAXPATHL, true)`.
pub unsafe extern "C" fn reovim_debugger_native_home(name: *const u8) {
    unsafe {
        home_replace(
            ptr::null_mut(),
            name,
            (&raw mut (*NameBuff())).cast(),
            MAXPATHL,
            true,
        );
    }
}
/// `reovim_debug_list_message`: one `:breaklist` line.
pub unsafe extern "C" fn reovim_debugger_native_list_message(
    expression: bool,
    number: i32,
    kind: *const u8,
    name: *const u8,
    line: i32,
) {
    use crate::message::{FormatArg, smsg_fmt};
    unsafe {
        if expression {
            smsg_fmt(
                0,
                c"%3d  expr %s".as_ptr().cast(),
                &[FormatArg::Signed(i64::from(number)), FormatArg::Str(name)],
            );
        } else {
            smsg_fmt(
                0,
                c"%3d  %s %s  line %lld".as_ptr().cast(),
                &[
                    FormatArg::Signed(i64::from(number)),
                    FormatArg::Str(kind),
                    FormatArg::Str(name),
                    FormatArg::Signed(i64::from(line)),
                ],
            );
        }
    }
}
/// `reovim_debug_prompt`: `getcmdline_prompt('>', NULL, 0, EXPAND_NOTHING, NULL,
/// CALLBACK_NONE, false, NULL)`.
pub unsafe extern "C" fn reovim_debugger_native_prompt() -> *mut u8 {
    unsafe {
        getcmdline_prompt(
            b'>' as i32,
            ptr::null(),
            0,
            0,
            ptr::null(),
            core::mem::zeroed(),
            false,
            ptr::null_mut(),
        )
    }
}
/// Same address as `getexline`: `do_cmdline` recognizes typed Ex lines by getter identity.
const debug_getexline: unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8 = unsafe {
    core::mem::transmute::<unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8, _>(
        getexline,
    )
};
/// `reovim_debug_execute_line`: `do_cmdline((char *)line, getexline, NULL, flags)`.
pub unsafe extern "C" fn reovim_debugger_native_execute_line(line: *const u8, flags: i32) -> i32 {
    unsafe {
        do_cmdline(
            line.cast_mut(),
            Some(debug_getexline),
            ptr::null_mut(),
            flags,
        )
    }
}
/// `reovim_debug_redraw`: `redraw_all_later(kind)`.
pub unsafe extern "C" fn reovim_debugger_native_redraw(kind: i32) {
    unsafe { redraw_all_later(kind) }
}

macro_rules! entry {
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `debugger.c`; same contract as the C function.
        #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
    };
    (internal $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Internal Rust entry point of the retired `debugger.c`.
        pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
    };
}
entry!("do_debug",entry_do_debug,(cmd:*mut u8)->(),reovim_debug_loop(cmd));
entry!("ex_debug",entry_ex_debug,(eap:*mut ExCommand)->(),reovim_debug_command(eap));
entry!(internal "dbg_check_breakpoint",entry_dbg_check_breakpoint,(eap:*mut ExCommand)->(),
    reovim_debug_check_breakpoint(eap));
entry!(internal "dbg_check_skipped",entry_dbg_check_skipped,(eap:*mut ExCommand)->bool,
    reovim_debug_check_skipped(eap));
entry!("ex_breakadd",entry_ex_breakadd,(eap:*mut ExCommand)->(),reovim_debug_add(eap));
entry!("ex_debuggreedy",entry_ex_debuggreedy,(eap:*mut ExCommand)->(),reovim_debug_greedy(eap));
entry!("ex_breakdel",entry_ex_breakdel,(eap:*mut ExCommand)->(),reovim_debug_delete(eap));
entry!("ex_breaklist",entry_ex_breaklist,(_eap:*mut ExCommand)->(),reovim_debug_list());
entry!("dbg_find_breakpoint",entry_dbg_find_breakpoint,(file:bool,fname:*mut u8,after:i32)->i32,
    reovim_debug_find_breakpoint(file,fname,after));
entry!(internal "has_profiling",entry_has_profiling,(file:bool,fname:*mut u8,fp:*mut bool)->bool,
    reovim_debug_has_profiling(file,fname,fp));
entry!(internal "dbg_breakpoint",entry_dbg_breakpoint,(name:*mut u8,lnum:i32)->(),
    reovim_debug_breakpoint(name,lnum));
