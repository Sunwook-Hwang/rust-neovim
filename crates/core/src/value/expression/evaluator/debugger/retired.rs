//! Retired `debugger.c` (REOVIM_RUST_CORE): its C entry points, the file-scope debugger
//! state and the `reovim_debugger_host` / `reovim_debugger_loop_host` tables (file-static
//! in C, exported here for the layout test) now live here. Every scalar is the value of
//! the original C initializer and every pointer names the same object or function
//! (checked by `tests/core_retired_state_cmdhist_debugger_verify.py`).
//!
//! The ported message callbacks keep C's `_()` calls as identity: the build has no
//! working libintl (`ENABLE_LIBINTL=OFF`, so `_(x)` is `(char *)(x)`).
#![allow(non_upper_case_globals)]
use super::{
    Entry, ExCommand, Host, LoopHost, reovim_debug_add, reovim_debug_breakpoint,
    reovim_debug_check_breakpoint, reovim_debug_check_skipped, reovim_debug_command,
    reovim_debug_delete, reovim_debug_find_breakpoint, reovim_debug_greedy,
    reovim_debug_has_profiling, reovim_debug_list, reovim_debug_loop,
};
use crate::garray::GArray;
use crate::value::Callback;
use core::ffi::c_void;
use core::ptr;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_evaluator_host: u8;
    static reovim_text_host: u8;
    static reovim_input_buffer_host: u8;
    static mut debug_backtrace_level: i32;
    static mut debug_break_level: i32;
    static ex_nesting_level: i32;
    static mut got_int: bool;
    static mut emsg_off: i32;
    static mut debug_tick: i32;
    static mut NameBuff: [u8; MAXPATHL];
    static mut exestack: GArray;
    static mut curbuf: *mut u8;
    static mut curwin: *mut u8;
    static mut msg_scroll: i32;
    static mut State: i32;
    static mut did_emsg: i32;
    static mut msg_silent: i32;
    static mut emsg_silent: i32;
    static mut RedrawingDisabled: i32;
    static mut no_wait_return: i32;
    static mut ex_normal_busy: i32;
    static mut cmdline_row: i32;
    static mut msg_row: i32;
    static mut lines_left: i32;
    static mut Rows: i32;
    static mut cmd_silent: bool;
    static mut redir_off: bool;
    static mut debug_mode: bool;
    static mut debug_did_msg: bool;
    static mut need_wait_return: bool;
    static mut ignore_script: bool;
    static e_invarg2: u8;
    static e_noname: u8;

    fn estack_sfile(which: i32) -> *mut u8;
    fn msg(text: *const u8, hl_id: i32) -> bool;
    fn emsg(text: *const u8) -> bool;
    fn do_cmdline_cmd(cmd: *const core::ffi::c_char) -> i32;
    fn vim_regexec_prog(prog: *mut *mut u8, ignore_case: bool, line: *const u8, col: i32) -> bool;
    fn expand_env_save(src: *mut u8) -> *mut u8;
    fn fix_fname(name: *const u8) -> *mut u8;
    fn file_pat_to_reg_pat(
        pat: *const u8,
        pat_end: *const u8,
        allow_dirs: *mut u8,
        no_bslash: i32,
    ) -> *mut u8;
    fn vim_regcomp(expr: *const u8, flags: i32) -> *mut u8;
    fn vim_regfree(prog: *mut u8);
    fn home_replace(buf: *mut c_void, src: *const u8, dst: *mut u8, len: usize, one: bool)
    -> usize;
    fn getcmdline_prompt(
        firstc: i32,
        prompt: *const u8,
        hl_id: i32,
        xp_context: i32,
        xp_arg: *const u8,
        highlight_callback: Callback,
        one_key: bool,
        mouse_used: *mut bool,
    ) -> *mut u8;
    fn do_cmdline(
        cmdline: *mut u8,
        fgetline: unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8,
        cookie: *mut c_void,
        flags: i32,
    ) -> i32;
    fn getexline(c: i32, cookie: *mut c_void, indent: i32, do_concat: bool) -> *mut u8;
    fn redraw_all_later(kind: i32);
    fn msg_starthere();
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
static mut debug_greedy: bool = false;
/// `static char *debug_oldval` / `debug_newval`: old and new value of debug expressions.
static mut debug_oldval: *mut u8 = ptr::null_mut();
static mut debug_newval: *mut u8 = ptr::null_mut();
/// `static char *debug_breakpoint_name` / `static linenr_T debug_breakpoint_lnum`.
static mut debug_breakpoint_name: *mut u8 = ptr::null_mut();
static mut debug_breakpoint_lnum: i32 = 0;
/// `static bool debug_skipped` / `static char *debug_skipped_name`.
static mut debug_skipped: bool = false;
static mut debug_skipped_name: *mut u8 = ptr::null_mut();
/// `static garray_T dbg_breakp = { 0, 0, sizeof(struct debuggy), 4, NULL }`.
static mut dbg_breakp: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: size_of::<Entry>() as i32,
    growsize: 4,
    data: ptr::null_mut(),
};
/// `static int last_breakp`: number of the last defined breakpoint.
static mut last_breakp: i32 = 0;
/// `static bool has_expr_breakpoint`.
static mut has_expr_breakpoint: bool = false;
/// `static garray_T prof_ga = { 0, 0, sizeof(struct debuggy), 4, NULL }`.
static mut prof_ga: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: size_of::<Entry>() as i32,
    growsize: 4,
    data: ptr::null_mut(),
};
/// `static int reovim_debug_last_command`.
static mut reovim_debug_last_command: i32 = 0;
const _: () = assert!(size_of::<Entry>() == 48);

/// `reovim_debug_stack_name`: `estack_sfile(ESTACK_NONE)`.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debugger_native_pattern(name: *const u8) -> *mut u8 {
    unsafe { file_pat_to_reg_pat(name, ptr::null(), ptr::null_mut(), 0) }
}
/// `reovim_debug_home`: `home_replace(NULL, name, NameBuff, MAXPATHL, true)`.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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
/// `reovim_debug_execute_line`: `do_cmdline((char *)line, getexline, NULL, flags)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debugger_native_execute_line(line: *const u8, flags: i32) -> i32 {
    unsafe { do_cmdline(line.cast_mut(), getexline, ptr::null_mut(), flags) }
}
/// `reovim_debug_redraw`: `redraw_all_later(kind)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_debugger_native_redraw(kind: i32) {
    unsafe { redraw_all_later(kind) }
}

// SAFETY: the tables are immutable; their pointers name process-lifetime Native objects.
unsafe impl Sync for Host {}
unsafe impl Sync for LoopHost {}

/// `static const ReovimDebuggerHost reovim_debugger_host` of the retired `debugger.c`.
#[unsafe(no_mangle)]
pub static reovim_debugger_host: Host = Host {
    evaluator: (&raw const reovim_evaluator_host).cast(),
    backtrace: &raw mut debug_backtrace_level,
    break_level: &raw mut debug_break_level,
    nesting: &raw const ex_nesting_level,
    interrupted: &raw mut got_int,
    greedy: &raw mut debug_greedy,
    skipped: &raw mut debug_skipped,
    skipped_name: &raw mut debug_skipped_name,
    breakpoint_name: &raw mut debug_breakpoint_name,
    breakpoint_line: &raw mut debug_breakpoint_lnum,
    breakpoints: &raw const dbg_breakp,
    has_expression: &raw mut has_expr_breakpoint,
    messages_off: &raw mut emsg_off,
    stack_name: reovim_debugger_native_stack_name,
    source_line: reovim_debugger_native_source_line,
    message: reovim_debugger_native_message,
    // SAFETY: `char` and `u8` pointers share one ABI; the field keeps `&do_cmdline_cmd`.
    execute: unsafe {
        core::mem::transmute::<
            unsafe extern "C" fn(*const core::ffi::c_char) -> i32,
            unsafe extern "C" fn(*const u8) -> i32,
        >(do_cmdline_cmd)
    },
    loop_host: &raw const reovim_debugger_loop_host,
    // {K_SPECIAL, KS_EXTRA, KE_SNR}
    snr: [128, 253, 82],
    profiles: &raw mut prof_ga,
    old_value: &raw mut debug_oldval,
    new_value: &raw mut debug_newval,
    matches: vim_regexec_prog,
    text: (&raw const reovim_text_host).cast(),
    // {CMD_profile, CMD_profdel, CMD_breakdel}
    commands: [332, 333, 36],
    last_number: &raw mut last_breakp,
    tick: &raw mut debug_tick,
    file_name: reovim_debugger_native_file_name,
    cursor_line: reovim_debugger_native_cursor_line,
    expand: expand_env_save,
    fix_name: fix_fname,
    pattern: reovim_debugger_native_pattern,
    compile: vim_regcomp,
    free_program: vim_regfree,
    // RE_MAGIC + RE_STRING
    regex_flags: 3,
    home: reovim_debugger_native_home,
    name_buffer: (&raw const NameBuff).cast(),
    list_message: reovim_debugger_native_list_message,
};

/// `static const ReovimDebuggerLoopHost reovim_debugger_loop_host` of the retired `debugger.c`.
#[unsafe(no_mangle)]
pub static reovim_debugger_loop_host: LoopHost = LoopHost {
    debugger: &raw const reovim_debugger_host,
    input: (&raw const reovim_input_buffer_host).cast(),
    integers: [
        &raw mut msg_scroll,
        &raw mut State,
        &raw mut did_emsg,
        &raw mut msg_silent,
        &raw mut emsg_silent,
        &raw mut RedrawingDisabled,
        &raw mut no_wait_return,
        &raw mut ex_normal_busy,
        &raw mut cmdline_row,
        &raw mut msg_row,
        &raw mut lines_left,
        &raw mut Rows,
    ],
    booleans: [
        &raw mut cmd_silent,
        &raw mut redir_off,
        &raw mut debug_mode,
        &raw mut debug_did_msg,
        &raw mut need_wait_return,
        &raw mut ignore_script,
    ],
    last_command: &raw mut reovim_debug_last_command,
    prompt: reovim_debugger_native_prompt,
    start_message: msg_starthere,
    execute_line: reovim_debugger_native_execute_line,
    redraw: reovim_debugger_native_redraw,
    // {MODE_NORMAL, UPD_NOT_VALID, DOCMD_VERBOSE | DOCMD_EXCRESET}
    constants: [1, 40, 17],
};

const HOST: *const Host = &raw const reovim_debugger_host;

macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `debugger.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("do_debug",entry_do_debug,(cmd:*mut u8)->(),reovim_debug_loop(&raw const reovim_debugger_loop_host,cmd));
entry!("ex_debug",entry_ex_debug,(eap:*mut ExCommand)->(),reovim_debug_command(HOST,eap));
entry!("dbg_check_breakpoint",entry_dbg_check_breakpoint,(eap:*mut ExCommand)->(),
    reovim_debug_check_breakpoint(HOST,eap));
entry!("dbg_check_skipped",entry_dbg_check_skipped,(eap:*mut ExCommand)->bool,
    reovim_debug_check_skipped(HOST,eap));
entry!("ex_breakadd",entry_ex_breakadd,(eap:*mut ExCommand)->(),reovim_debug_add(HOST,eap));
entry!("ex_debuggreedy",entry_ex_debuggreedy,(eap:*mut ExCommand)->(),reovim_debug_greedy(HOST,eap));
entry!("ex_breakdel",entry_ex_breakdel,(eap:*mut ExCommand)->(),reovim_debug_delete(HOST,eap));
entry!("ex_breaklist",entry_ex_breaklist,(_eap:*mut ExCommand)->(),reovim_debug_list(HOST));
entry!("dbg_find_breakpoint",entry_dbg_find_breakpoint,(file:bool,fname:*mut u8,after:i32)->i32,
    reovim_debug_find_breakpoint(HOST,file,fname,after));
entry!("has_profiling",entry_has_profiling,(file:bool,fname:*mut u8,fp:*mut bool)->bool,
    reovim_debug_has_profiling(HOST,file,fname,fp));
entry!("dbg_breakpoint",entry_dbg_breakpoint,(name:*mut u8,lnum:i32)->(),
    reovim_debug_breakpoint(HOST,name,lnum));
