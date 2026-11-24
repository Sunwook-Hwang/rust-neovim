//! Retired `ex_eval.c` (REOVIM_RUST_CORE): its 34 C entry points, 6 host tables,
//! `cause_abort` state, offset/id arrays, and static C callbacks now live here.
#![allow(unused_imports, non_upper_case_globals, non_snake_case)]
use crate::value::Value;
use crate::value::expression::evaluator::EvalArg;

use super::{
    ExceptionHost, ExceptionState, Message,
    cleanup::{
        Cleanup, CleanupHost, ConditionalStack, reovim_cleanup_conditionals, reovim_do_throw,
        reovim_enter_cleanup, reovim_leave_cleanup,
    },
    commands::{
        CommandHost, reovim_ex_break, reovim_ex_continue, reovim_ex_else, reovim_ex_endfunction,
        reovim_ex_endif, reovim_ex_endwhile, reovim_ex_eval, reovim_ex_if, reovim_ex_throw,
        reovim_ex_try, reovim_ex_while,
    },
    lifecycle::{
        Exception, LifecycleHost, reovim_discard_current_exception, reovim_do_errthrow,
        reovim_do_intthrow, reovim_get_exception_string,
    },
    pending::{PendingHost, reovim_cause_errthrow, reovim_report_make_pending},
    reovim_aborted_in_try, reovim_aborting, reovim_exception_state_clear,
    reovim_exception_state_restore, reovim_exception_state_save, reovim_free_global_msglist,
    reovim_has_loop_cmd, reovim_rewind_conditionals, reovim_should_abort,
    reovim_update_force_abort,
    try_commands::{TryHost, reovim_ex_catch, reovim_ex_endtry, reovim_ex_finally},
};
use crate::{
    allocation::AllocationHost,
    garray::GArray,
    value::{
        ValueHost,
        control::ControlHost,
        expression::evaluator::{EvaluatorHost, iteration::IterationHost},
    },
};
use core::{ffi::c_void, mem::size_of};

use crate::command::ex_docmd_retired::handle_did_throw;
use crate::foundations::memory_retired::reovim_allocation_host;
use crate::message::emsg;
use crate::regex::entry_skip_regexp_err as skip_regexp_err;
use crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;
use crate::value::typval_retired::reovim_value_control_host;
use crate::value::typval_retired::reovim_value_host;
#[inline]
unsafe fn vim_regcomp(expr: *mut u8, re_flags: i32) -> *mut c_void {
    unsafe { (crate::regex::entry_vim_regcomp(expr.cast_const().cast(), re_flags)).cast() }
}
#[inline]
unsafe fn vim_regexec_nl(rmp: *mut RegMatch, line: *mut u8, col: i32) -> bool {
    unsafe { crate::regex::entry_vim_regexec_nl(rmp.cast(), line.cast_const().cast(), col) }
}
#[inline]
unsafe fn vim_regfree(prog: *mut c_void) {
    unsafe { crate::regex::entry_vim_regfree(prog.cast()) }
}

use crate::runtime::retired::{c_estack_sfile as estack_sfile, exestack};
use crate::value::expression::evaluator::retired::free_for_info;
use crate::value::expression::evaluator::retired::hosts::reovim_iteration_host;
use crate::value::expression::evaluator::userfunc::retired::{
    entry_do_return as do_return, entry_get_return_cmd as get_return_cmd,
};
use crate::value::expression::evaluator::vars::retired::entry_set_vim_var_string as set_vim_var_string;

#[inline]
unsafe fn stacktrace_create() -> *mut c_void {
    unsafe { crate::runtime::retired::c_stacktrace_create().cast() }
}
#[inline]
unsafe fn do_finish(eap: *mut c_void, reanimate: bool) {
    unsafe { crate::runtime::retired::c_do_finish(eap.cast(), reanimate) }
}
#[inline]
unsafe fn tv_list_unref(l: *mut c_void) {
    unsafe { crate::value::typval_retired::entry_tv_list_unref(l.cast()) }
}
#[inline]
unsafe fn set_vim_var_list(idx: i32, val: *mut c_void) {
    unsafe {
        crate::value::expression::evaluator::vars::retired::entry_set_vim_var_list(idx, val.cast())
    }
}

use crate::decoration_provider::reovim_message_core_host;
use crate::options::option_retired::p_vfile;
use crate::value::expression::evaluator::debugger::retired::entry_dbg_check_skipped;

/// `IOSIZE`
const IOSIZE: usize = 1025;
/// `ESTACK_NONE`
const ESTACK_NONE: i32 = 0;
/// `VV_EXCEPTION`, `VV_THROWPOINT`, `VV_STACKTRACE`
const VV_EXCEPTION: i32 = 30;
const VV_THROWPOINT: i32 = 31;
const VV_STACKTRACE: i32 = 93;
/// `sizeof(estack_T)` and `offsetof(estack_T, es_lnum)`
const ESTACK_SIZE: usize = 32;
const ESTACK_LNUM_OFFSET: usize = 0;
/// `offsetof(exarg_T, nextcmd)`
const EXARG_NEXTCMD_OFFSET: usize = 32;
/// `sizeof(regmatch_T)` and `offsetof(regmatch_T, regprog)`
const REGMATCH_SIZE: usize = 176;

/// `regmatch_T` (176 bytes, 8-byte aligned; `regprog` at offset 0, `rm_ic` at offset 172).
#[repr(C, align(8))]
struct RegMatch([u8; REGMATCH_SIZE]);
const _: () = assert!(size_of::<RegMatch>() == REGMATCH_SIZE);

/// File-scope `static bool cause_abort = false;` from `ex_eval.c`.
static mut cause_abort: bool = false;

/// `offsetof(cstack_T, cs_idx / cs_flags / cs_forinfo)`.
static reovim_exception_stack_offsets: [usize; 3] = [1256, 0, 656];

/// `offsetof(exarg_T, arg / cmdidx / skip / errmsg / cstack)`.
static reovim_ex_command_offsets: [usize; 5] = [0, 64, 72, 160, 184];

/// `CMD_else`, `CMD_elseif`, `CMD_while`, `CMD_endwhile`.
static reovim_ex_command_ids: [i32; 4] = [140, 141, 525, 147];

#[cfg(all(
    target_pointer_width = "64",
    not(any(target_vendor = "apple", windows))
))]
const LINE_FORMAT: *const u8 = c"%s, line %ld".as_ptr().cast();
#[cfg(not(all(
    target_pointer_width = "64",
    not(any(target_vendor = "apple", windows))
)))]
const LINE_FORMAT: *const u8 = c"%s, line %lld".as_ptr().cast();

// Static callbacks ported 1:1 from `ex_eval.c`.

unsafe extern "C-unwind" fn reovim_exception_handle_throw() {
    unsafe { handle_did_throw() }
}

unsafe extern "C-unwind" fn reovim_exception_free_for(info: *mut c_void) {
    unsafe { free_for_info(info) }
}

unsafe extern "C" fn reovim_exception_end_error(kind: i32) -> *const u8 {
    match kind {
        0 => c"E170: Missing :endwhile",
        1 => c"E170: Missing :endfor",
        _ => c"E171: Missing :endif",
    }
    .as_ptr()
    .cast()
}

unsafe extern "C-unwind" fn reovim_exception_source() -> *mut u8 {
    unsafe { estack_sfile(ESTACK_NONE) }
}

unsafe extern "C" fn reovim_exception_source_line() -> i32 {
    unsafe {
        let len = exestack.len as usize;
        exestack
            .data
            .cast::<u8>()
            .add((len - 1) * ESTACK_SIZE + ESTACK_LNUM_OFFSET)
            .cast::<i32>()
            .read()
    }
}

unsafe extern "C-unwind" fn reovim_exception_trace() -> *mut c_void {
    unsafe { stacktrace_create() }
}

unsafe extern "C" fn reovim_exception_list_ref(list: *mut c_void) {
    unsafe { crate::value::headers::reovim_header_list_ref(list.cast()) }
}

unsafe extern "C-unwind" fn reovim_exception_list_unref(list: *mut c_void) {
    unsafe { tv_list_unref(list) }
}

unsafe extern "C-unwind" fn reovim_exception_set_string(
    kind: i32,
    value: *const u8,
    length: isize,
) {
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

unsafe extern "C-unwind" fn reovim_exception_set_list(list: *mut c_void) {
    unsafe { set_vim_var_list(VV_STACKTRACE, list) }
}

unsafe extern "C" fn reovim_exception_format_point(
    dest: *mut u8,
    size: usize,
    format: *const u8,
    name: *const u8,
    line: i64,
) -> usize {
    unsafe {
        crate::message::format_to_buf_safelen(
            dest,
            size,
            format,
            &[
                crate::message::FormatArg::Str(name),
                crate::message::FormatArg::Signed(line),
            ],
        )
    }
}

unsafe extern "C" fn reovim_exception_text(kind: i32) -> *const u8 {
    if kind == 3 {
        return LINE_FORMAT;
    }
    match kind {
        0 => c"Exception thrown: %s",
        1 => c"Exception finished: %s",
        2 => c"Exception discarded: %s",
        4 => c"%s",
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
    .as_ptr()
    .cast()
}

unsafe extern "C-unwind" fn reovim_exception_emit(format: *const u8, value: *const u8) {
    unsafe {
        let _ = crate::message::smsg_fmt(0, format, &[crate::message::FormatArg::Str(value)]);
    }
}

unsafe extern "C-unwind" fn reovim_exception_puts(s: *const u8) {
    unsafe { crate::message::reovim_msg_puts(s, &raw const reovim_message_core_host) }
}

unsafe extern "C-unwind" fn reovim_exception_verbose_enter() {
    unsafe { crate::message::reovim_verbose_enter(&raw const reovim_message_core_host) }
}

unsafe extern "C-unwind" fn reovim_exception_verbose_leave() {
    unsafe { crate::message::reovim_verbose_leave(&raw const reovim_message_core_host) }
}

unsafe extern "C-unwind" fn reovim_exception_internal_error(where_: *const u8) {
    unsafe { crate::message::reovim_internal_error(where_, &raw const reovim_message_core_host) }
}

unsafe extern "C-unwind" fn reovim_exception_error(message: *const u8) {
    unsafe {
        let _ = emsg(message);
    }
}

unsafe extern "C-unwind" fn reovim_exception_do_throw(stack: *mut c_void) {
    unsafe { c_do_throw(stack.cast()) }
}

unsafe extern "C" fn reovim_exception_interrupt_throws() -> bool {
    true
}

unsafe extern "C" fn reovim_pending_interrupt() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_interr).cast::<u8>()
}

unsafe extern "C" fn reovim_pending_errors_throw() -> bool {
    true
}

unsafe extern "C-unwind" fn reovim_pending_return_command(value: *mut c_void) -> *mut u8 {
    unsafe { get_return_cmd(value) }
}

unsafe extern "C" fn reovim_pending_format(
    dest: *mut u8,
    size: usize,
    format: *const u8,
    value: *const u8,
) {
    unsafe {
        let _ = crate::message::format_to_buf(
            dest,
            size,
            format,
            &[crate::message::FormatArg::Str(value)],
        );
    }
}

unsafe extern "C-unwind" fn reovim_ex_command_debug(eap: *mut c_void) -> bool {
    unsafe { entry_dbg_check_skipped(eap.cast()) }
}

unsafe extern "C" fn reovim_ex_command_text(kind: i32) -> *const u8 {
    match kind {
        0 => c"E579: :if nesting too deep",
        1 => c"E580: :endif without :if",
        2 => c"E581: :else without :if",
        3 => c"E582: :elseif without :if",
        4 => c"E583: Multiple :else",
        5 => c"E584: :elseif after :else",
        6 => c"E585: :while/:for nesting too deep",
        7 => c"E586: :continue without :while or :for",
        8 => c"E587: :break without :while or :for",
        9 => c"E588: :endwhile without :while",
        10 => c"E588: :endfor without :for",
        11 => c"E732: Using :endfor with :while",
        12 => c"E733: Using :endwhile with :for",
        13 => c"E171: Missing :endif",
        14 => c"E600: Missing :endtry",
        15 => c"E471: Argument required",
        16 => c"E601: :try nesting too deep",
        17 => c"E606: :finally without :try",
        18 => c"E607: Multiple :finally",
        19 => c"E603: :catch without :try",
        20 => c"E604: :catch after :finally",
        _ => c"E602: :endtry without :try",
    }
    .as_ptr()
    .cast()
}

unsafe extern "C-unwind" fn reovim_ex_command_expression_error(arg: *const u8) {
    unsafe {
        let _ = crate::message::semsg_fmt(
            c"E15: Invalid expression: \"%s\"".as_ptr().cast(),
            &[crate::message::FormatArg::Str(arg)],
        );
    }
}

unsafe extern "C-unwind" fn reovim_ex_command_endfunction() {
    unsafe {
        let _ = crate::message::semsg_bytes(b"E193: :endfunction not inside a function");
    }
}

unsafe extern "C-unwind" fn reovim_ex_try_skip_pattern(
    startp: *mut u8,
    delim: i32,
    magic: i32,
) -> *mut u8 {
    unsafe { skip_regexp_err(startp, delim, magic) }
}

unsafe extern "C-unwind" fn reovim_ex_try_compile(pattern: *mut u8, flags: i32) -> *mut c_void {
    unsafe { vim_regcomp(pattern, flags) }
}

unsafe extern "C-unwind" fn reovim_ex_try_matches(
    program: *mut *mut c_void,
    value: *mut u8,
) -> bool {
    unsafe {
        let mut regmatch = RegMatch([0u8; REGMATCH_SIZE]);
        regmatch
            .0
            .as_mut_ptr()
            .cast::<*mut c_void>()
            .write(*program);
        let result = vim_regexec_nl(&raw mut regmatch, value, 0);
        *program = regmatch.0.as_ptr().cast::<*mut c_void>().read();
        result
    }
}

unsafe extern "C" fn reovim_ex_try_free(program: *mut c_void) {
    unsafe { vim_regfree(program) }
}

unsafe extern "C-unwind" fn reovim_ex_try_diagnostic(kind: i32, arg: *mut u8) {
    unsafe {
        let fmt = if kind == 0 {
            c"E488: Trailing characters: %s"
        } else {
            c"E475: Invalid argument: %s"
        };
        let _ =
            crate::message::semsg_fmt(fmt.as_ptr().cast(), &[crate::message::FormatArg::Str(arg)]);
    }
}

unsafe extern "C-unwind" fn reovim_ex_try_return(eap: *mut c_void, value: *mut c_void) {
    unsafe {
        do_return(eap, false, false, value);
    }
}

unsafe extern "C-unwind" fn reovim_ex_try_finish(eap: *mut c_void) {
    unsafe { do_finish(eap, false) }
}

// SAFETY: host tables are immutable and their pointers name process-lifetime objects.
unsafe impl Sync for ExceptionHost {}
unsafe impl Sync for LifecycleHost {}
unsafe impl Sync for PendingHost {}
unsafe impl Sync for CleanupHost {}
unsafe impl Sync for CommandHost {}
unsafe impl Sync for TryHost {}

pub static reovim_ex_exception_host: ExceptionHost = ExceptionHost {
    current: (&raw mut crate::startup::globals_retired::current_exception).cast::<*mut c_void>(),
    thrown: (&raw mut crate::startup::globals_retired::did_throw).cast::<bool>(),
    rethrow: (&raw mut crate::startup::globals_retired::need_rethrow).cast::<bool>(),
    try_level: (&raw mut crate::startup::globals_retired::trylevel).cast::<i32>(),
    errors: (&raw mut crate::startup::globals_retired::did_emsg).cast::<i32>(),
    force_abort: (&raw mut crate::startup::globals_retired::force_abort).cast::<bool>(),
    interrupted: (&raw const crate::startup::globals_retired::got_int).cast::<bool>(),
    silent: (&raw const crate::startup::globals_retired::emsg_silent).cast::<i32>(),
    messages: (&raw mut crate::startup::globals_retired::msg_list).cast::<*mut *mut Message>(),
};

pub static reovim_ex_lifecycle_host: LifecycleHost = LifecycleHost {
    primitive: &raw const reovim_ex_exception_host,
    caught: (&raw mut crate::startup::globals_retired::caught_stack).cast::<*mut Exception>(),
    verbose: (&raw const crate::startup::globals_retired::p_verbose).cast::<i64>(),
    silent: (&raw mut crate::startup::globals_retired::msg_silent).cast::<i32>(),
    no_wait: (&raw mut crate::startup::globals_retired::no_wait_return).cast::<i32>(),
    suppress: (&raw mut crate::startup::globals_retired::suppress_errthrow).cast::<bool>(),
    error: reovim_exception_error,
    do_throw: reovim_exception_do_throw,
};

pub static reovim_ex_pending_host: PendingHost = PendingHost {
    lifecycle: &raw const reovim_ex_lifecycle_host,
};

#[unsafe(no_mangle)]
pub static reovim_ex_cleanup_host: CleanupHost = CleanupHost {
    pending: &raw const reovim_ex_pending_host,
};

pub static reovim_ex_command_host: CommandHost = CommandHost(0);

pub static reovim_ex_try_host: TryHost = TryHost(0);

impl ExceptionHost {
    #[inline(always)]
    pub(crate) fn current(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::current_exception).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn thrown(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::did_throw).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn rethrow(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::need_rethrow).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn try_level(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::trylevel).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn errors(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::did_emsg).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn force_abort(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::force_abort).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn cause_abort(&self) -> *mut bool {
        &raw mut cause_abort
    }
    #[inline(always)]
    pub(crate) fn interrupted(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::got_int).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn silent(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::emsg_silent).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn messages(&self) -> *mut *mut *mut Message {
        (&raw mut crate::startup::globals_retired::msg_list).cast::<*mut *mut Message>()
    }
    #[inline(always)]
    pub(crate) fn allocation(&self) -> *const AllocationHost {
        &raw const reovim_allocation_host
    }
    #[inline(always)]
    pub(crate) fn values(&self) -> *const ValueHost {
        &raw const reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn handle_throw(&self) -> unsafe extern "C-unwind" fn() {
        reovim_exception_handle_throw
    }
    #[inline(always)]
    pub(crate) fn stack_offsets(&self) -> *const usize {
        (&raw const reovim_exception_stack_offsets).cast()
    }
    #[inline(always)]
    pub(crate) fn free_for(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        reovim_exception_free_for
    }
    #[inline(always)]
    pub(crate) fn end_error(&self) -> unsafe extern "C" fn(i32) -> *const u8 {
        reovim_exception_end_error
    }
}

impl LifecycleHost {
    #[inline(always)]
    pub(crate) fn primitive(&self) -> *const ExceptionHost {
        &raw const reovim_ex_exception_host
    }
    #[inline(always)]
    pub(crate) fn caught(&self) -> *mut *mut Exception {
        (&raw mut crate::startup::globals_retired::caught_stack).cast::<*mut Exception>()
    }
    #[inline(always)]
    pub(crate) fn verbose(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_verbose).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn debug(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::debug_break_level).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn silent(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_silent).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn no_wait(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::no_wait_return).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn scroll(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_scroll).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn command_row(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::cmdline_row).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn message_row(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::msg_row).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn verbose_file(&self) -> *const *const u8 {
        (&raw const p_vfile).cast()
    }
    #[inline(always)]
    pub(crate) fn io(&self) -> *mut u8 {
        (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn io_size(&self) -> usize {
        IOSIZE
    }
    #[inline(always)]
    pub(crate) fn suppress(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::suppress_errthrow).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn source_name(&self) -> unsafe extern "C-unwind" fn() -> *mut u8 {
        reovim_exception_source
    }
    #[inline(always)]
    pub(crate) fn source_line(&self) -> unsafe extern "C" fn() -> i32 {
        reovim_exception_source_line
    }
    #[inline(always)]
    pub(crate) fn stacktrace(&self) -> unsafe extern "C-unwind" fn() -> *mut c_void {
        reovim_exception_trace
    }
    #[inline(always)]
    pub(crate) fn list_ref(&self) -> unsafe extern "C" fn(*mut c_void) {
        reovim_exception_list_ref
    }
    #[inline(always)]
    pub(crate) fn list_unref(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        reovim_exception_list_unref
    }
    #[inline(always)]
    pub(crate) fn set_string(&self) -> unsafe extern "C-unwind" fn(i32, *const u8, isize) {
        reovim_exception_set_string
    }
    #[inline(always)]
    pub(crate) fn set_list(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        reovim_exception_set_list
    }
    #[inline(always)]
    pub(crate) fn format_point(
        &self,
    ) -> unsafe extern "C" fn(*mut u8, usize, *const u8, *const u8, i64) -> usize {
        reovim_exception_format_point
    }
    #[inline(always)]
    pub(crate) fn text(&self) -> unsafe extern "C" fn(i32) -> *const u8 {
        reovim_exception_text
    }
    #[inline(always)]
    pub(crate) fn emit(&self) -> unsafe extern "C-unwind" fn(*const u8, *const u8) {
        reovim_exception_emit
    }
    #[inline(always)]
    pub(crate) fn puts(&self) -> unsafe extern "C-unwind" fn(*const u8) {
        reovim_exception_puts
    }
    #[inline(always)]
    pub(crate) fn verbose_enter(&self) -> unsafe extern "C-unwind" fn() {
        reovim_exception_verbose_enter
    }
    #[inline(always)]
    pub(crate) fn verbose_leave(&self) -> unsafe extern "C-unwind" fn() {
        reovim_exception_verbose_leave
    }
    #[inline(always)]
    pub(crate) fn internal_error(&self) -> unsafe extern "C-unwind" fn(*const u8) {
        reovim_exception_internal_error
    }
    #[inline(always)]
    pub(crate) fn error(&self) -> unsafe extern "C-unwind" fn(*const u8) {
        reovim_exception_error
    }
    #[inline(always)]
    pub(crate) fn do_throw(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        reovim_exception_do_throw
    }
    #[inline(always)]
    pub(crate) fn interrupt_throws(&self) -> unsafe extern "C" fn() -> bool {
        reovim_exception_interrupt_throws
    }
}

impl PendingHost {
    #[inline(always)]
    pub(crate) fn lifecycle(&self) -> *const LifecycleHost {
        &raw const reovim_ex_lifecycle_host
    }
    #[inline(always)]
    pub(crate) fn interrupt_message(&self) -> unsafe extern "C" fn() -> *const u8 {
        reovim_pending_interrupt
    }
    #[inline(always)]
    pub(crate) fn errors_throw(&self) -> unsafe extern "C" fn() -> bool {
        reovim_pending_errors_throw
    }
    #[inline(always)]
    pub(crate) fn return_command(&self) -> unsafe extern "C-unwind" fn(*mut c_void) -> *mut u8 {
        reovim_pending_return_command
    }
    #[inline(always)]
    pub(crate) fn format(&self) -> unsafe extern "C" fn(*mut u8, usize, *const u8, *const u8) {
        reovim_pending_format
    }
}

impl CleanupHost {
    #[inline(always)]
    pub(crate) fn pending(&self) -> *const PendingHost {
        &raw const reovim_ex_pending_host
    }
    #[inline(always)]
    pub(crate) fn policy_checks(&self) -> u8 {
        0
    }
}

impl CommandHost {
    #[inline(always)]
    pub(crate) fn cleanup(&self) -> *const CleanupHost {
        &raw const reovim_ex_cleanup_host
    }
    #[inline(always)]
    pub(crate) fn evaluator(&self) -> *const EvaluatorHost {
        &raw const reovim_evaluator_host
    }
    #[inline(always)]
    pub(crate) fn iteration(&self) -> *const IterationHost {
        &raw const reovim_iteration_host
    }
    #[inline(always)]
    pub(crate) fn values(&self) -> *const ControlHost {
        &raw const reovim_value_control_host
    }
    #[inline(always)]
    pub(crate) fn bool_eval(
        &self,
    ) -> unsafe extern "C" fn(
        *const EvaluatorHost,
        *mut u8,
        *mut bool,
        *mut c_void,
        bool,
        bool,
    ) -> bool {
        crate::value::expression::evaluator::reovim_eval_to_bool
    }
    #[inline(always)]
    pub(crate) fn fill(
        &self,
    ) -> unsafe extern "C" fn(*const EvaluatorHost, *mut EvalArg, *mut c_void, bool) {
        crate::value::expression::evaluator::reovim_fill_evalarg_from_eap
    }
    #[inline(always)]
    pub(crate) fn clear(
        &self,
    ) -> unsafe extern "C" fn(*const EvaluatorHost, *mut EvalArg, *mut c_void) {
        crate::value::expression::evaluator::reovim_clear_evalarg
    }
    #[inline(always)]
    pub(crate) fn eval(
        &self,
    ) -> unsafe extern "C" fn(
        *const EvaluatorHost,
        *mut u8,
        *mut Value,
        *mut c_void,
        *mut EvalArg,
    ) -> i32 {
        crate::value::expression::evaluator::reovim_eval0
    }
    #[inline(always)]
    pub(crate) fn string(
        &self,
    ) -> unsafe extern "C" fn(*const EvaluatorHost, *mut u8, *mut c_void, bool) -> *mut u8 {
        crate::value::expression::evaluator::reovim_eval_to_string_skip
    }
    #[inline(always)]
    pub(crate) fn for_eval(
        &self,
    ) -> unsafe extern "C" fn(
        *const IterationHost,
        *const u8,
        *mut bool,
        *mut c_void,
        *mut EvalArg,
    ) -> *mut c_void {
        crate::value::expression::evaluator::iteration::reovim_iteration_eval
    }
    #[inline(always)]
    pub(crate) fn for_next(
        &self,
    ) -> unsafe extern "C" fn(*const IterationHost, *mut c_void, *mut u8) -> bool {
        crate::value::expression::evaluator::iteration::reovim_iteration_next
    }
    #[inline(always)]
    pub(crate) fn for_free(&self) -> unsafe extern "C" fn(*const IterationHost, *mut c_void) {
        crate::value::expression::evaluator::iteration::reovim_iteration_free
    }
    #[inline(always)]
    pub(crate) fn value_clear(
        &self,
    ) -> unsafe extern "C" fn(*const ControlHost, *mut Value) -> i32 {
        crate::value::control::clear::reovim_value_clear_full
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        (&raw const reovim_ex_command_offsets).cast()
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        (&raw const reovim_ex_command_ids).cast()
    }
    #[inline(always)]
    pub(crate) fn did_endif(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::did_endif).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn debug(&self) -> unsafe extern "C-unwind" fn(*mut c_void) -> bool {
        reovim_ex_command_debug
    }
    #[inline(always)]
    pub(crate) fn text(&self) -> unsafe extern "C" fn(i32) -> *const u8 {
        reovim_ex_command_text
    }
    #[inline(always)]
    pub(crate) fn ends(&self) -> unsafe extern "C" fn(i32) -> i32 {
        crate::completion::user::reovim_ends_excmd
    }
    #[inline(always)]
    pub(crate) fn expression_error(&self) -> unsafe extern "C-unwind" fn(*const u8) {
        reovim_ex_command_expression_error
    }
    #[inline(always)]
    pub(crate) fn endfunction_error(&self) -> unsafe extern "C-unwind" fn() {
        reovim_ex_command_endfunction
    }
}

impl TryHost {
    #[inline(always)]
    pub(crate) fn commands(&self) -> *const CommandHost {
        &raw const reovim_ex_command_host
    }
    #[inline(always)]
    pub(crate) fn next_offset(&self) -> usize {
        EXARG_NEXTCMD_OFFSET
    }
    #[inline(always)]
    pub(crate) fn cpoptions(&self) -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::p_cpo).cast::<*mut u8>()
    }
    #[inline(always)]
    pub(crate) fn empty_option(&self) -> *mut u8 {
        (&raw mut crate::startup::globals_retired::empty_string_option).cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn errors_off(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::emsg_off).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn next_command(&self) -> unsafe extern "C" fn(*const u8) -> *mut u8 {
        crate::command::arguments::reovim_cmd_find_nextcmd
    }
    #[inline(always)]
    pub(crate) fn skip_pattern(&self) -> unsafe extern "C-unwind" fn(*mut u8, i32, i32) -> *mut u8 {
        reovim_ex_try_skip_pattern
    }
    #[inline(always)]
    pub(crate) fn compile(&self) -> unsafe extern "C-unwind" fn(*mut u8, i32) -> *mut c_void {
        reovim_ex_try_compile
    }
    #[inline(always)]
    pub(crate) fn matches(&self) -> unsafe extern "C-unwind" fn(*mut *mut c_void, *mut u8) -> bool {
        reovim_ex_try_matches
    }
    #[inline(always)]
    pub(crate) fn free_pattern(&self) -> unsafe extern "C" fn(*mut c_void) {
        reovim_ex_try_free
    }
    #[inline(always)]
    pub(crate) fn diagnostic(&self) -> unsafe extern "C-unwind" fn(i32, *mut u8) {
        reovim_ex_try_diagnostic
    }
    #[inline(always)]
    pub(crate) fn return_value(&self) -> unsafe extern "C-unwind" fn(*mut c_void, *mut c_void) {
        reovim_ex_try_return
    }
    #[inline(always)]
    pub(crate) fn finish(&self) -> unsafe extern "C-unwind" fn(*mut c_void) {
        reovim_ex_try_finish
    }
}

// C entry points of the retired `ex_eval.c`.

/// `bool aborting(void)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "aborting")]
pub unsafe extern "C-unwind" fn c_aborting() -> bool {
    unsafe { reovim_aborting(&raw const reovim_ex_exception_host) }
}

/// `void update_force_abort(void)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "update_force_abort")]
pub unsafe extern "C-unwind" fn c_update_force_abort() {
    unsafe { reovim_update_force_abort(&raw const reovim_ex_exception_host) }
}

/// `bool should_abort(int retcode)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "should_abort")]
pub unsafe extern "C-unwind" fn c_should_abort(retcode: i32) -> bool {
    unsafe { reovim_should_abort(retcode, &raw const reovim_ex_exception_host) }
}

/// `bool aborted_in_try(void)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "aborted_in_try")]
pub unsafe extern "C-unwind" fn c_aborted_in_try() -> bool {
    unsafe { reovim_aborted_in_try(&raw const reovim_ex_exception_host) }
}

/// `bool cause_errthrow(const char *mesg, bool multiline, bool concat, bool severe, bool *ignore)`
///
/// # Safety
/// `mesg` is NUL-terminated and `ignore` is writable.
#[unsafe(export_name = "cause_errthrow")]
pub unsafe extern "C-unwind" fn c_cause_errthrow(
    mesg: *const u8,
    multiline: bool,
    concat: bool,
    severe: bool,
    ignore: *mut bool,
) -> bool {
    unsafe {
        reovim_cause_errthrow(
            mesg,
            multiline,
            concat,
            severe,
            ignore,
            &raw const reovim_ex_pending_host,
        )
    }
}

/// `void free_global_msglist(void)`
///
/// # Safety
/// Runs on the editor thread with a valid `msg_list`.
#[unsafe(export_name = "free_global_msglist")]
pub unsafe extern "C-unwind" fn c_free_global_msglist() {
    unsafe { reovim_free_global_msglist(&raw const reovim_ex_exception_host) }
}

/// `void do_errthrow(cstack_T *cstack, char *cmdname)`
///
/// # Safety
/// Arguments follow the C `do_errthrow` contract.
#[unsafe(export_name = "do_errthrow")]
pub unsafe extern "C-unwind" fn c_do_errthrow(cstack: *mut c_void, cmdname: *mut u8) {
    unsafe { reovim_do_errthrow(cstack, cmdname, &raw const reovim_ex_lifecycle_host) }
}

/// `bool do_intthrow(cstack_T *cstack)`
///
/// # Safety
/// `cstack` is a valid conditional stack.
#[unsafe(export_name = "do_intthrow")]
pub unsafe extern "C-unwind" fn c_do_intthrow(cstack: *mut c_void) -> bool {
    unsafe { reovim_do_intthrow(cstack, &raw const reovim_ex_lifecycle_host) }
}

/// `char *get_exception_string(void *value, except_type_T type, char *cmdname, bool *should_free)`
///
/// # Safety
/// Arguments follow the C `get_exception_string` contract.
#[unsafe(export_name = "get_exception_string")]
pub unsafe extern "C-unwind" fn c_get_exception_string(
    value: *mut c_void,
    kind: i32,
    cmdname: *mut u8,
    should_free: *mut bool,
) -> *mut u8 {
    unsafe {
        reovim_get_exception_string(
            value,
            kind,
            cmdname,
            should_free,
            &raw const reovim_ex_lifecycle_host,
        )
    }
}

/// `void discard_current_exception(void)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "discard_current_exception")]
pub unsafe extern "C-unwind" fn c_discard_current_exception() {
    unsafe { reovim_discard_current_exception(&raw const reovim_ex_lifecycle_host) }
}

/// `void exception_state_save(exception_state_T *estate)`
///
/// # Safety
/// `estate` is writable.
#[unsafe(export_name = "exception_state_save")]
pub unsafe extern "C-unwind" fn c_exception_state_save(estate: *mut ExceptionState) {
    unsafe { reovim_exception_state_save(estate, &raw const reovim_ex_exception_host) }
}

/// `void exception_state_restore(exception_state_T *estate)`
///
/// # Safety
/// `estate` was initialized by `exception_state_save`.
#[unsafe(export_name = "exception_state_restore")]
pub unsafe extern "C-unwind" fn c_exception_state_restore(estate: *mut ExceptionState) {
    unsafe { reovim_exception_state_restore(estate, &raw const reovim_ex_exception_host) }
}

/// `void exception_state_clear(void)`
///
/// # Safety
/// Runs on the editor thread.
#[unsafe(export_name = "exception_state_clear")]
pub unsafe extern "C-unwind" fn c_exception_state_clear() {
    unsafe { reovim_exception_state_clear(&raw const reovim_ex_exception_host) }
}

/// `void report_make_pending(int pending, void *value)`
///
/// # Safety
/// Arguments follow the C `report_make_pending` contract.
#[unsafe(export_name = "report_make_pending")]
pub unsafe extern "C-unwind" fn c_report_make_pending(pending: i32, value: *mut c_void) {
    unsafe { reovim_report_make_pending(pending, value, &raw const reovim_ex_pending_host) }
}

/// `void ex_eval(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_eval")]
pub unsafe extern "C-unwind" fn c_ex_eval(eap: *mut c_void) {
    unsafe { reovim_ex_eval(eap, &raw const reovim_ex_command_host) }
}

/// `void ex_if(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_if")]
pub unsafe extern "C-unwind" fn c_ex_if(eap: *mut c_void) {
    unsafe { reovim_ex_if(eap, &raw const reovim_ex_command_host) }
}

/// `void ex_endif(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_endif")]
pub unsafe extern "C-unwind" fn c_ex_endif(eap: *mut c_void) {
    unsafe { reovim_ex_endif(eap, &raw const reovim_ex_command_host) }
}

/// `void ex_else(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_else")]
pub unsafe extern "C-unwind" fn c_ex_else(eap: *mut c_void) {
    unsafe { reovim_ex_else(eap, &raw const reovim_ex_command_host) }
}

/// `void ex_while(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_while")]
pub unsafe extern "C-unwind" fn c_ex_while(eap: *mut c_void) {
    unsafe { reovim_ex_while(eap, &raw const reovim_ex_command_host) }
}

/// `void ex_continue(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_continue")]
pub unsafe extern "C-unwind" fn c_ex_continue(eap: *mut c_void) {
    unsafe { reovim_ex_continue(eap, &raw const reovim_ex_command_host) }
}

/// `void ex_break(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_break")]
pub unsafe extern "C-unwind" fn c_ex_break(eap: *mut c_void) {
    unsafe { reovim_ex_break(eap, &raw const reovim_ex_command_host) }
}

/// `void ex_endwhile(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_endwhile")]
pub unsafe extern "C-unwind" fn c_ex_endwhile(eap: *mut c_void) {
    unsafe { reovim_ex_endwhile(eap, &raw const reovim_ex_command_host) }
}

/// `void ex_throw(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_throw")]
pub unsafe extern "C-unwind" fn c_ex_throw(eap: *mut c_void) {
    unsafe { reovim_ex_throw(eap, &raw const reovim_ex_command_host) }
}

/// `void do_throw(cstack_T *cstack)`
///
/// # Safety
/// `cstack` is a valid conditional stack.
#[unsafe(export_name = "do_throw")]
pub unsafe extern "C-unwind" fn c_do_throw(cstack: *mut ConditionalStack) {
    unsafe { reovim_do_throw(cstack, &raw const reovim_ex_cleanup_host) }
}

/// `void ex_try(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_try")]
pub unsafe extern "C-unwind" fn c_ex_try(eap: *mut c_void) {
    unsafe { reovim_ex_try(eap, &raw const reovim_ex_command_host) }
}

/// `void ex_catch(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_catch")]
pub unsafe extern "C-unwind" fn c_ex_catch(eap: *mut c_void) {
    unsafe { reovim_ex_catch(eap, &raw const reovim_ex_try_host) }
}

/// `void ex_finally(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_finally")]
pub unsafe extern "C-unwind" fn c_ex_finally(eap: *mut c_void) {
    unsafe { reovim_ex_finally(eap, &raw const reovim_ex_try_host) }
}

/// `void ex_endtry(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_endtry")]
pub unsafe extern "C-unwind" fn c_ex_endtry(eap: *mut c_void) {
    unsafe { reovim_ex_endtry(eap, &raw const reovim_ex_try_host) }
}

/// `void enter_cleanup(cleanup_T *csp)`
///
/// # Safety
/// `csp` is writable cleanup storage.
#[unsafe(export_name = "enter_cleanup")]
pub unsafe extern "C-unwind" fn c_enter_cleanup(csp: *mut Cleanup) {
    unsafe { reovim_enter_cleanup(csp, &raw const reovim_ex_cleanup_host) }
}

/// `void leave_cleanup(cleanup_T *csp)`
///
/// # Safety
/// `csp` was initialized by `enter_cleanup`.
#[unsafe(export_name = "leave_cleanup")]
pub unsafe extern "C-unwind" fn c_leave_cleanup(csp: *mut Cleanup) {
    unsafe { reovim_leave_cleanup(csp, &raw const reovim_ex_cleanup_host) }
}

/// `int cleanup_conditionals(cstack_T *cstack, int searched_cond, int inclusive)`
///
/// # Safety
/// `cstack` is a valid conditional stack.
#[unsafe(export_name = "cleanup_conditionals")]
pub unsafe extern "C-unwind" fn c_cleanup_conditionals(
    cstack: *mut ConditionalStack,
    searched_cond: i32,
    inclusive: i32,
) -> i32 {
    unsafe {
        reovim_cleanup_conditionals(
            cstack,
            searched_cond,
            inclusive,
            &raw const reovim_ex_cleanup_host,
        )
    }
}

/// `void rewind_conditionals(cstack_T *cstack, int idx, int cond_type, int *cond_level)`
///
/// # Safety
/// `cstack` and `cond_level` follow the C `rewind_conditionals` contract.
#[unsafe(export_name = "rewind_conditionals")]
pub unsafe extern "C-unwind" fn c_rewind_conditionals(
    cstack: *mut c_void,
    idx: i32,
    cond_type: i32,
    cond_level: *mut i32,
) {
    unsafe {
        reovim_rewind_conditionals(
            cstack,
            idx,
            cond_type,
            cond_level,
            &raw const reovim_ex_exception_host,
        )
    }
}

/// `void ex_endfunction(exarg_T *eap)`
///
/// # Safety
/// `eap` is a live Ex command argument.
#[unsafe(export_name = "ex_endfunction")]
pub unsafe extern "C-unwind" fn c_ex_endfunction(eap: *mut c_void) {
    unsafe { reovim_ex_endfunction(eap, &raw const reovim_ex_command_host) }
}

/// `bool has_loop_cmd(char *p)`
///
/// # Safety
/// `p` is a NUL-terminated command string.
#[unsafe(export_name = "has_loop_cmd")]
pub unsafe extern "C-unwind" fn c_has_loop_cmd(p: *mut u8) -> bool {
    unsafe { reovim_has_loop_cmd(p, &raw const reovim_ex_exception_host) }
}
