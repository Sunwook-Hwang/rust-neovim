//! Retired `debugger.c` (REOVIM_RUST_CORE): its C entry points, the file-scope debugger
//! state, and its native callbacks now live here.
//!
//! The ported message callbacks keep C's `_()` calls as identity: the build has no
//! working libintl (`ENABLE_LIBINTL=OFF`, so `_(x)` is `(char *)(x)`).
#![allow(non_upper_case_globals)]
use super::{
    Entry, ExCommand, reovim_debug_add, reovim_debug_breakpoint, reovim_debug_check_breakpoint,
    reovim_debug_check_skipped, reovim_debug_command, reovim_debug_delete,
    reovim_debug_find_breakpoint, reovim_debug_greedy, reovim_debug_has_profiling,
    reovim_debug_list, reovim_debug_loop,
};
use crate::garray::GArray;
use core::ffi::c_void;
use core::ptr;

use crate::command::ex_docmd_retired::do_cmdline;
pub(super) use crate::command::ex_docmd_retired::do_cmdline_cmd;
use crate::completion::ex_getln_retired::{
    c_getcmdline_prompt as getcmdline_prompt, c_getexline as getexline,
};
pub(super) use crate::input::buffer::retired::reovim_input_buffer_host;
use crate::message::emsg;
pub(super) use crate::paths::retired::entry_fix_fname as fix_fname;
use crate::runtime::retired::{c_estack_sfile as estack_sfile, exestack};
use crate::screen::retired::redraw_all_later;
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

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) static mut debug_backtrace_level: i32;
    pub(super) static mut debug_break_level: i32;
    pub(super) static ex_nesting_level: i32;
    pub(super) static mut got_int: bool;
    pub(super) static mut emsg_off: i32;
    pub(super) static mut debug_tick: i32;
    pub(super) static mut NameBuff: [u8; MAXPATHL];
    static mut curbuf: *mut u8;
    static mut curwin: *mut u8;
    pub(super) static mut msg_scroll: i32;
    pub(super) static mut State: i32;
    pub(super) static mut did_emsg: i32;
    pub(super) static mut msg_silent: i32;
    pub(super) static mut emsg_silent: i32;
    pub(super) static mut RedrawingDisabled: i32;
    pub(super) static mut no_wait_return: i32;
    pub(super) static mut ex_normal_busy: i32;
    pub(super) static mut cmdline_row: i32;
    pub(super) static mut msg_row: i32;
    pub(super) static mut lines_left: i32;
    pub(super) static mut Rows: i32;
    pub(super) static mut cmd_silent: bool;
    pub(super) static mut redir_off: bool;
    pub(super) static mut debug_mode: bool;
    pub(super) static mut debug_did_msg: bool;
    pub(super) static mut need_wait_return: bool;
    pub(super) static mut ignore_script: bool;
    static e_invarg2: u8;
    static e_noname: u8;

    fn msg(text: *const u8, hl_id: i32) -> bool;
    pub(super) fn expand_env_save(src: *mut u8) -> *mut u8;
    fn file_pat_to_reg_pat(
        pat: *const u8,
        pat_end: *const u8,
        allow_dirs: *mut u8,
        no_bslash: i32,
    ) -> *mut u8;
    fn home_replace(buf: *mut c_void, src: *const u8, dst: *mut u8, len: usize, one: bool)
    -> usize;
    pub(super) fn msg_starthere();
}

// MAXPATHL
const MAXPATHL: usize = 4096;
/// Offsets the ported callbacks read, for the layout test: `offsetof(buf_T, b_ffname)`,
/// `offsetof(win_T, w_cursor)` (`lnum` first), `sizeof(estack_T)`, `offsetof(estack_T, es_lnum)`.
#[unsafe(no_mangle)]
pub static reovim_debugger_native_offsets: [usize; 4] = [160, 136, 32, 0];
const BUFFER_FULLNAME: usize = 160;
const WINDOW_CURSOR: usize = 136;
const ESTACK_SIZE: usize = 32;
const ESTACK_LINE: usize = 0;

/// `static bool debug_greedy` of the retired `debugger.c`.
pub(super) static mut debug_greedy: bool = false;
/// `static char *debug_oldval` / `debug_newval`: old and new value of debug expressions.
pub(super) static mut debug_oldval: *mut u8 = ptr::null_mut();
pub(super) static mut debug_newval: *mut u8 = ptr::null_mut();
/// `static char *debug_breakpoint_name` / `static linenr_T debug_breakpoint_lnum`.
pub(super) static mut debug_breakpoint_name: *mut u8 = ptr::null_mut();
pub(super) static mut debug_breakpoint_lnum: i32 = 0;
/// `static bool debug_skipped` / `static char *debug_skipped_name`.
pub(super) static mut debug_skipped: bool = false;
pub(super) static mut debug_skipped_name: *mut u8 = ptr::null_mut();
/// `static garray_T dbg_breakp = { 0, 0, sizeof(struct debuggy), 4, NULL }`.
pub(super) static mut dbg_breakp: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: size_of::<Entry>() as i32,
    growsize: 4,
    data: ptr::null_mut(),
};
/// `static int last_breakp`: number of the last defined breakpoint.
pub(super) static mut last_breakp: i32 = 0;
/// `static bool has_expr_breakpoint`.
pub(super) static mut has_expr_breakpoint: bool = false;
/// `static garray_T prof_ga = { 0, 0, sizeof(struct debuggy), 4, NULL }`.
pub(super) static mut prof_ga: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: size_of::<Entry>() as i32,
    growsize: 4,
    data: ptr::null_mut(),
};
/// `static int reovim_debug_last_command`.
pub(super) static mut reovim_debug_last_command: i32 = 0;
const _: () = assert!(size_of::<Entry>() == 48);

/// `reovim_debug_stack_name`: `estack_sfile(ESTACK_NONE)`.
pub unsafe extern "C" fn reovim_debugger_native_stack_name() -> *mut u8 {
    unsafe { estack_sfile(0) }
}
/// `reovim_debug_source_line`: `SOURCING_LNUM`, the `es_lnum` of the last `exestack` entry.
#[unsafe(no_mangle)]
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
                semsg_fmt(&raw const e_invarg2, &[FormatArg::Str(first)]);
            }
            8 => {
                emsg(&raw const e_noname);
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debugger_native_file_name() -> *mut u8 {
    unsafe {
        *(&raw const curbuf)
            .read()
            .add(BUFFER_FULLNAME)
            .cast::<*mut u8>()
    }
}
/// `reovim_debug_cursor_line`: `curwin->w_cursor.lnum`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debugger_native_cursor_line() -> i32 {
    unsafe { *(&raw const curwin).read().add(WINDOW_CURSOR).cast::<i32>() }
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
            (&raw mut NameBuff).cast(),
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
unsafe extern "C-unwind" fn debug_getexline(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    unsafe { getexline(c, cookie, indent, do_concat) }
}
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

macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `debugger.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("do_debug",entry_do_debug,(cmd:*mut u8)->(),reovim_debug_loop(cmd));
entry!("ex_debug",entry_ex_debug,(eap:*mut ExCommand)->(),reovim_debug_command(eap));
entry!("dbg_check_breakpoint",entry_dbg_check_breakpoint,(eap:*mut ExCommand)->(),
    reovim_debug_check_breakpoint(eap));
entry!("dbg_check_skipped",entry_dbg_check_skipped,(eap:*mut ExCommand)->bool,
    reovim_debug_check_skipped(eap));
entry!("ex_breakadd",entry_ex_breakadd,(eap:*mut ExCommand)->(),reovim_debug_add(eap));
entry!("ex_debuggreedy",entry_ex_debuggreedy,(eap:*mut ExCommand)->(),reovim_debug_greedy(eap));
entry!("ex_breakdel",entry_ex_breakdel,(eap:*mut ExCommand)->(),reovim_debug_delete(eap));
entry!("ex_breaklist",entry_ex_breaklist,(_eap:*mut ExCommand)->(),reovim_debug_list());
entry!("dbg_find_breakpoint",entry_dbg_find_breakpoint,(file:bool,fname:*mut u8,after:i32)->i32,
    reovim_debug_find_breakpoint(file,fname,after));
entry!("has_profiling",entry_has_profiling,(file:bool,fname:*mut u8,fp:*mut bool)->bool,
    reovim_debug_has_profiling(file,fname,fp));
entry!("dbg_breakpoint",entry_dbg_breakpoint,(name:*mut u8,lnum:i32)->(),
    reovim_debug_breakpoint(name,lnum));
