//! Retired `ex_eval.c` (REOVIM_RUST_CORE): its 34 C entry points, 6 host tables,
//! `cause_abort` state, offset/id arrays, and static C callbacks now live here.
#![allow(unused_imports, non_upper_case_globals, non_snake_case)]
use crate::ex_command::ExCommand;
use crate::value::Value;
use crate::value::expr_types::EvalArg;
use core::sync::atomic::{AtomicBool, Ordering};

pub use super::cleanup::{
    reovim_do_throw as c_do_throw, reovim_enter_cleanup as c_enter_cleanup,
    reovim_leave_cleanup as c_leave_cleanup,
};
pub use super::lifecycle::reovim_discard_current_exception as c_discard_current_exception;
use super::{
    Message,
    commands::{
        reovim_ex_break, reovim_ex_continue, reovim_ex_else, reovim_ex_endfunction,
        reovim_ex_endif, reovim_ex_endwhile, reovim_ex_eval, reovim_ex_if, reovim_ex_throw,
        reovim_ex_try, reovim_ex_while,
    },
    lifecycle::Exception,
    try_commands::{reovim_ex_catch, reovim_ex_endtry, reovim_ex_finally},
};
pub use super::{
    reovim_aborted_in_try as c_aborted_in_try, reovim_aborting as c_aborting,
    reovim_should_abort as c_should_abort, reovim_update_force_abort as c_update_force_abort,
};
use crate::garray::GArray;
pub use crate::regex::entry_skip_regexp_err as skip_regexp_err;
pub use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_handle_did_throw as handle_did_throw;
use core::{ffi::c_void, mem::size_of};
/// The evaluator and `:for` hosts live in L4 `reovim-expr`; the L4 shims below supply them.
type EvaluatorHost = c_void;
type IterationHost = c_void;
use crate::runtime::retired::{c_estack_sfile as estack_sfile, exestack};
use crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str as set_vim_var_string;
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_x_do_return as do_return,
    reovim_upcall_l4e_x_get_return_cmd as get_return_cmd,
};

#[inline]
pub(super) extern "C-unwind" fn tv_list_unref(l: *mut c_void) {
    // SAFETY: `l` is a valid `list_T*` (or null) on the editor main thread.
    unsafe { crate::value::typval_retired::entry_tv_list_unref(l.cast()) }
}
use crate::upcalls_l4_eval::reovim_upcall_l4e_x_dbg_check_skipped;

/// `IOSIZE`
pub(super) const IOSIZE: usize = 1025;
/// `ESTACK_NONE`
const ESTACK_NONE: i32 = 0;
/// `VV_EXCEPTION`, `VV_THROWPOINT`, `VV_STACKTRACE`
const VV_EXCEPTION: i32 = 30;
const VV_THROWPOINT: i32 = 31;
const VV_STACKTRACE: i32 = 93;
/// `offsetof(exarg_T, nextcmd)`
pub(super) const EXARG_NEXTCMD_OFFSET: usize = 32;
/// `sizeof(regmatch_T)` and `offsetof(regmatch_T, regprog)`
const REGMATCH_SIZE: usize = 176;

/// `regmatch_T` (176 bytes, 8-byte aligned; `regprog` at offset 0, `rm_ic` at offset 172).
#[repr(C, align(8))]
struct RegMatch {
    program: *mut c_void,
    rest: [u8; REGMATCH_SIZE - size_of::<*mut c_void>()],
}
const _: () = assert!(size_of::<RegMatch>() == REGMATCH_SIZE);

/// File-scope `static bool cause_abort = false;` from `ex_eval.c`.
static CAUSE_ABORT: AtomicBool = AtomicBool::new(false);

pub(super) const CMD_ELSE: i32 = 140;
pub(super) const CMD_WHILE: i32 = 525;
pub(super) const CMD_ENDWHILE: i32 = 147;

// Static callbacks ported 1:1 from `ex_eval.c`.

/// `find_nextcmd` from reovim-command, with the C ABI the exception host hands out.
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_find_nextcmd as find_nextcmd;

use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_handle_did_throw as reovim_exception_handle_throw;
use crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_return_cmd as reovim_pending_return_command;

/// Where the script is now: its name, which the caller frees and which is null outside of one, and
/// the line.
pub(super) fn source_place() -> (*mut u8, i32) {
    // SAFETY: The bottom entry of the execution stack stays for the life of the editor, so the
    // stack has a last one.
    unsafe {
        let stack = &*exestack.get();
        let entries = stack.data.cast::<crate::value::expr_types::StackEntry>();
        let line = (*entries.add(stack.len as usize - 1)).line;
        (estack_sfile(ESTACK_NONE), line)
    }
}

/// A new list of the running scripts and functions, with one reference for the caller.
pub(super) fn stacktrace() -> *mut c_void {
    // SAFETY: The list is new and live.
    unsafe {
        let list = crate::runtime::retired::c_stacktrace_create();
        crate::value::headers::reovim_header_list_ref(list.cast());
        list.cast()
    }
}

use tv_list_unref as reovim_exception_list_unref;

extern "C-unwind" fn reovim_exception_set_string(kind: i32, value: *const u8, length: isize) {
    // SAFETY: `value` is a valid string pointer (or null when `length == -1`) on the editor main thread.
    unsafe {
        set_vim_var_string(
            if kind == 0 {
                VV_EXCEPTION
            } else {
                VV_THROWPOINT
            },
            value,
            length,
        )
    }
}

extern "C-unwind" fn reovim_exception_set_list(list: *mut c_void) {
    // SAFETY: `list` is a valid `list_T*` (or null) on the editor main thread.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_set_vim_var_list(VV_STACKTRACE, list.cast())
    }
}

/// `v:throwpoint` text: the source name, with its line when there is one.
pub(super) fn format_throwpoint(dest: &mut [u8], name: &core::ffi::CStr, line: i64) -> usize {
    let name = crate::message::FormatArg::Str(name);
    if line != 0 {
        crate::message::format_to_buf(
            dest,
            c"%s, line %lld",
            &[name, crate::message::FormatArg::Signed(line)],
        )
    } else {
        crate::message::format_to_buf(dest, c"%s", &[name])
    }
}

pub(super) fn exception_text(kind: i32) -> &'static core::ffi::CStr {
    match kind {
        0 => c"Exception thrown: %s",
        1 => c"Exception finished: %s",
        2 => c"Exception discarded: %s",
        5 => c"E608: Cannot :throw exceptions with 'Vim' prefix",
        6 => c"E41: Out of memory!",
        7 => c"Exception caught: %s",
        8 => c"%s made pending",
        9 => c"%s resumed",
        10 => c"%s discarded",
        11 => c"Exception",
        12 => c"Error and interrupt",
        13 => c"Error",
        _ => c"Interrupt",
    }
}

use crate::message::reovim_verbose_enter as reovim_exception_verbose_enter;

use crate::message::reovim_verbose_leave as reovim_exception_verbose_leave;

extern "C" fn reovim_exception_interrupt_throws() -> bool {
    true
}

extern "C" fn reovim_pending_interrupt() -> *const u8 {
    reovim_base::errors::E_INTERR.as_ptr().cast()
}

extern "C" fn reovim_pending_errors_throw() -> bool {
    true
}

pub(super) fn reovim_ex_command_debug(e: &mut ExCommand<'_>) -> bool {
    // SAFETY: `e` is the live command record.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_x_dbg_check_skipped(e.as_mut_ptr().cast()) }
}

fn emit_semsg(format: &core::ffi::CStr, args: &[crate::message::FormatArg]) {
    let _ = crate::message::semsg_fmt(format, args);
}

pub(super) fn reovim_ex_command_expression_error(arg: &core::ffi::CStr) {
    emit_semsg(
        c"E15: Invalid expression: \"%s\"",
        &[crate::message::FormatArg::Str(arg)],
    );
}

pub(super) fn reovim_ex_command_endfunction() {
    emit_semsg(c"E193: :endfunction not inside a function", &[]);
}

/// Where the pattern of a `:catch` argument ends: at the delimiter that starts `argument`, or at the
/// end of the text. `None` when that is an error, which was reported.
pub(super) fn pattern_end(argument: &core::ffi::CStr) -> Option<usize> {
    let start = argument.as_ptr().cast_mut().cast::<u8>();
    let delimiter = i32::from(argument.to_bytes().first()?.cast_signed());
    // SAFETY: The argument has a first byte, so the text after it is NUL-terminated too; the
    // result is null or points into that text.
    let end = unsafe { skip_regexp_err(start.add(1), delimiter, 1) };
    (!end.is_null()).then(|| end.addr() - start.addr())
}

/// The compiled pattern of a `:catch`.
pub(super) struct CatchPattern(RegMatch);

impl CatchPattern {
    /// `None` when `pattern` is not valid.
    pub(super) fn compile(pattern: &[u8]) -> Option<Self> {
        // Few patterns are longer than this; the others are copied to the heap.
        let mut short = [0; 64];
        let long;
        let terminated = if let Some(room) = short.get_mut(..=pattern.len()) {
            room[..pattern.len()].copy_from_slice(pattern);
            core::ffi::CStr::from_bytes_with_nul(room).ok()?
        } else {
            long = std::ffi::CString::new(pattern).ok()?;
            &long
        };
        // SAFETY: `terminated` is NUL-terminated; the result is null or a program for this owner.
        let program = unsafe { crate::regex::entry_vim_regcomp(terminated.as_ptr().cast(), 3) };
        (!program.is_null()).then(|| {
            Self(RegMatch {
                program: program.cast(),
                rest: [0; REGMATCH_SIZE - size_of::<*mut c_void>()],
            })
        })
    }

    pub(super) fn matches(&mut self, text: &core::ffi::CStr) -> bool {
        // SAFETY: The record holds a live program, which the matcher may replace by another one.
        unsafe {
            crate::regex::entry_vim_regexec_nl((&raw mut self.0).cast(), text.as_ptr().cast(), 0)
        }
    }
}

impl Drop for CatchPattern {
    fn drop(&mut self) {
        // SAFETY: The program is null or this owner's.
        unsafe { crate::regex::entry_vim_regfree(self.0.program.cast()) };
    }
}

pub(super) fn trailing_characters(text: &core::ffi::CStr) {
    emit_semsg(
        c"E488: Trailing characters: %s",
        &[crate::message::FormatArg::Str(text)],
    );
}

pub(super) fn invalid_argument(text: &core::ffi::CStr) {
    emit_semsg(
        c"E475: Invalid argument: %s",
        &[crate::message::FormatArg::Str(text)],
    );
}

/// Goes on with the `:return` of `value` that waited for a `:finally` clause.
pub(super) fn resume_return(command: &mut ExCommand<'_>, value: *mut Value) {
    // SAFETY: The command record is live, and `value` is null or the value the return handed over.
    unsafe {
        do_return(command.as_mut_ptr().cast(), false, false, value.cast());
    }
}

/// Goes on with the `:finish` that waited for a `:finally` clause.
pub(super) fn resume_finish(command: &mut ExCommand<'_>) {
    // SAFETY: The command record is live.
    unsafe { crate::runtime::retired::c_do_finish(command.as_mut_ptr().cast(), false) }
}

pub mod exc {
    use super::*;
    #[inline(always)]
    pub(crate) fn get_cause_abort() -> bool {
        super::CAUSE_ABORT.load(super::Ordering::Relaxed)
    }
    #[inline(always)]
    pub(crate) fn set_cause_abort(val: bool) {
        super::CAUSE_ABORT.store(val, super::Ordering::Relaxed);
    }
    #[inline(always)]
    pub fn messages() -> *mut *mut *mut Message {
        crate::startup::globals_retired::msg_list
            .get()
            .cast::<*mut *mut Message>()
    }
}

pub mod life {
    use super::*;
    #[inline(always)]
    pub fn caught() -> *mut *mut Exception {
        crate::startup::globals_retired::caught_stack
            .get()
            .cast::<*mut Exception>()
    }
    #[inline(always)]
    pub(crate) fn io() -> *mut u8 {
        crate::startup::globals_retired::IObuff.get().cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn io_size() -> usize {
        IOSIZE
    }
    #[inline(always)]
    pub(crate) fn list_unref() -> extern "C-unwind" fn(*mut c_void) {
        reovim_exception_list_unref
    }
    #[inline(always)]
    pub(crate) fn set_string() -> extern "C-unwind" fn(i32, *const u8, isize) {
        reovim_exception_set_string
    }
    #[inline(always)]
    pub(crate) fn set_list() -> extern "C-unwind" fn(*mut c_void) {
        reovim_exception_set_list
    }
    #[inline(always)]
    pub(crate) fn verbose_enter() -> unsafe extern "C-unwind" fn() {
        reovim_exception_verbose_enter
    }
    #[inline(always)]
    pub(crate) fn verbose_leave() -> unsafe extern "C-unwind" fn() {
        reovim_exception_verbose_leave
    }
    #[inline(always)]
    pub(crate) fn interrupt_throws() -> extern "C" fn() -> bool {
        reovim_exception_interrupt_throws
    }
}

pub mod pend {
    use super::*;
    #[inline(always)]
    pub(crate) fn interrupt_message() -> extern "C" fn() -> *const u8 {
        reovim_pending_interrupt
    }
    #[inline(always)]
    pub(crate) fn errors_throw() -> extern "C" fn() -> bool {
        reovim_pending_errors_throw
    }
}

pub mod clean {
    use super::*;
    #[inline(always)]
    pub(crate) fn policy_checks() -> u8 {
        0
    }
}

// Exported C entry points of the retired `ex_eval.c`.

/// `void ex_endfunction(exarg_T *eap)`
#[unsafe(export_name = "ex_endfunction")]
pub extern "C-unwind" fn c_ex_endfunction(eap: *mut crate::value::abi_types::Exarg) {
    reovim_ex_endfunction(eap.cast());
}
