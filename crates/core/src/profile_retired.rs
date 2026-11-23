//! Retired `profile.c` (REOVIM_RUST_CORE): its C entry points (`profile_*`, `prof_*`,
//! `func_line_*`, `script_line_*`, `time_*`, `ex_profile` and the `:profile` completion),
//! its globals (`reovim_profile_wait_time`, `reovim_profile_input_wait_time`), its
//! file-scope state, the four host tables (`reovim_profile_host`, `reovim_startup_host`
//! and the two file-static report tables) and the `static` callbacks those tables named
//! now live here. The tables use private mirrors of the C layouts of
//! `reovim_profile_defs.h`: the Rust owners (`profile::ProfileHost`, `profile::ResetHost`,
//! `profile::startup::StartupHost`, `profile::report::ReportHost`) keep their fields
//! private, and the C names link the tables to them. Every scalar field is the value of the
//! original C initializer and every pointer names the same object or function (checked by
//! `tests/render_retired_lua_profile_verify.py`).
#![allow(non_upper_case_globals)]
use crate::garray::GArray;
use crate::profile::{self as owner, startup};
use crate::value::expression::evaluator::parser::ScriptContext;
use core::{ffi::c_void, ptr};

type Clock = unsafe extern "C" fn() -> u64;

// C functions and globals the tables and the callbacks name.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn os_hrtime() -> u64;
    fn xcalloc(count: usize, size: usize) -> *mut c_void;
    fn xmalloc(size: usize) -> *mut c_void;
    fn xfree(pointer: *mut c_void);
    fn get_current_funccal() -> *mut c_void;
    fn func_tbl_get() -> *mut c_void;
    fn get_scriptname(context: ScriptContext, should_free: *mut bool) -> *mut u8;
    fn os_fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    fn vim_fgets(buffer: *mut u8, size: i32, file: *mut c_void) -> bool;
    fn expand_env_save_opt(source: *mut u8, one: bool) -> *mut u8;
    fn ex_breakadd(eap: *mut c_void);
    fn set_vim_var_nr(index: i32, value: i64);
    fn emsg(text: *const u8) -> bool;
    fn semsg(format: *const u8, ...) -> bool;
    // `_()`: the removed static `reovim_profile_translate` was `return _(message);`,
    // which is exactly this remaining C helper.
    fn reovim_text_gettext(message: *const u8) -> *const u8;
    #[cfg_attr(target_os = "macos", link_name = "__stderrp")]
    static stderr: *mut c_void;
    static mut exestack: GArray;
    static mut script_items: GArray;
    static current_sctx: ScriptContext;
    static reovim_array_host: crate::garray::ArrayHost;
    static mut time_fd: *mut c_void;
    static hash_removed: u8;
    static mut IObuff: u8;
    static mut do_profiling: i32;
    static e_notopen: u8;
    // Rust owners in the private `profile::report` module, reached by their C names.
    fn reovim_profile_dump(host: *const ReportHost);
    fn reovim_profile_command(eap: *mut c_void, pause: *mut u64, host: *const ReportHost);
}

/// `ReovimProfileHost`.
#[repr(C)]
struct ProfileHost {
    clock: Clock,
    wait: *const u64,
    source_line: unsafe extern "C" fn() -> i32,
    calloc: unsafe extern "C" fn(usize, usize) -> *mut c_void,
    scripts: *mut GArray,
    context: *const ScriptContext,
    arrays: *const crate::garray::ArrayHost,
    current_call: unsafe extern "C" fn() -> *mut c_void,
}
/// `ReovimStartupHost`.
#[repr(C)]
struct StartupHost {
    clock: Clock,
    file: *mut *mut c_void,
    start: *mut u64,
    previous: *mut u64,
    buffer: *mut *mut u8,
    allocate: unsafe extern "C" fn(usize) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    stderr_stream: unsafe extern "C" fn() -> *mut c_void,
    translate: unsafe extern "C" fn(*const u8) -> *const u8,
    not_open: *const u8,
    buffered_mode: i32,
}
/// `ReovimProfileResetHost`.
#[repr(C)]
struct ResetHost {
    profile: *const ProfileHost,
    table: unsafe extern "C" fn() -> *mut c_void,
    removed: *const u8,
    filename: *mut *mut u8,
    free: unsafe extern "C" fn(*mut c_void),
}
/// `ReovimProfileReportHost`.
#[repr(C)]
struct ReportHost {
    profile: *const ProfileHost,
    reset: *const ResetHost,
    table: unsafe extern "C" fn() -> *mut c_void,
    removed: *const u8,
    filename: *mut *mut u8,
    allocate: unsafe extern "C" fn(usize) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    message_buffer: *mut u8,
    script_name: unsafe extern "C" fn(ScriptContext, *mut bool) -> *mut u8,
    open: unsafe extern "C" fn(*const u8, *const u8) -> *mut c_void,
    read: unsafe extern "C" fn(*mut u8, i32, *mut c_void) -> bool,
    io: *mut u8,
    io_size: i32,
    not_open: unsafe extern "C" fn(*const u8),
    state: *mut i32,
    expand: unsafe extern "C" fn(*mut u8, bool) -> *mut u8,
    set_profiling: unsafe extern "C" fn(i64),
    error: unsafe extern "C" fn(*const u8),
    break_add: unsafe extern "C" fn(*mut c_void),
}
unsafe impl Sync for ProfileHost {}
unsafe impl Sync for StartupHost {}
unsafe impl Sync for ResetHost {}
unsafe impl Sync for ReportHost {}

/// `sizeof(estack_T)`, `offsetof(estack_T, es_lnum)` (runtime_defs.h).
const ESTACK_SIZE: usize = 32;
const ESTACK_LNUM: usize = 0;
/// `VV_PROFILING` (eval_defs.h).
const VV_PROFILING: i32 = 37;
/// `_IOFBF` (stdio.h).
const IOFBF: i32 = 0;
/// `IOSIZE` (globals.h).
const IOSIZE: i32 = 1025;
/// `offsetof(expand_T, xp_context)`, `offsetof(expand_T, xp_pattern)`.
const EXPAND_OFFSETS: [usize; 2] = [8, 0];
/// `EXPAND_PROFILE`, `EXPAND_FILES`, `EXPAND_USER_FUNC`, `EXPAND_NOTHING` (cmdexpand_defs.h).
const EXPAND_CONTEXTS: [i32; 4] = [35, 2, 19, 0];

// Globals and file-scope state of the retired file.

/// `proftime_T reovim_profile_wait_time;` (`prof_wait_time`).
#[unsafe(no_mangle)]
pub static mut reovim_profile_wait_time: u64 = 0;
/// `proftime_T reovim_profile_input_wait_time;` (`wait_time`).
#[unsafe(no_mangle)]
pub static mut reovim_profile_input_wait_time: u64 = 0;
/// `static char reovim_profile_message_buffer[50];`
static mut message_buffer: [u8; 50] = [0; 50];
/// `static char *startuptime_buf = NULL;`
static mut startuptime_buf: *mut u8 = ptr::null_mut();
/// `static char *profile_fname = NULL;`
static mut profile_fname: *mut u8 = ptr::null_mut();
/// `static proftime_T g_start_time;`, `static proftime_T g_prev_time;`
static mut g_start_time: u64 = 0;
static mut g_prev_time: u64 = 0;
/// `static proftime_T pause_time;` of `ex_profile`.
static mut pause_time: u64 = 0;
/// `static enum { PEXP_SUBCMD, PEXP_FUNC } pexpand_what;`
static mut pexpand_what: i32 = 0;
/// `static char *pexpand_cmds[]`.
#[repr(transparent)]
pub struct Commands([*const u8; 8]);
// SAFETY: the array and the literals it points to are never written.
unsafe impl Sync for Commands {}
static pexpand_cmds: Commands = Commands([
    c"continue".as_ptr().cast(),
    c"dump".as_ptr().cast(),
    c"file".as_ptr().cast(),
    c"func".as_ptr().cast(),
    c"pause".as_ptr().cast(),
    c"start".as_ptr().cast(),
    c"stop".as_ptr().cast(),
    ptr::null(),
]);

// `static` C callbacks of the retired file, ported one to one. `reovim_profile_translate`
// was `_(message)`, so the startup table names `reovim_text_gettext`.
/// `SOURCING_LNUM`.
unsafe extern "C" fn reovim_profile_source_line() -> i32 {
    unsafe {
        exestack
            .data
            .add((exestack.len as usize - 1) * ESTACK_SIZE + ESTACK_LNUM)
            .cast::<i32>()
            .read()
    }
}
unsafe extern "C" fn reovim_profile_stderr() -> *mut c_void {
    unsafe { stderr }
}
unsafe extern "C" fn reovim_profile_not_open(name: *const u8) {
    unsafe {
        semsg(reovim_text_gettext(&raw const e_notopen), name);
    }
}
unsafe extern "C" fn reovim_profile_set_flag(value: i64) {
    unsafe { set_vim_var_nr(VV_PROFILING, value) }
}
unsafe extern "C" fn reovim_profile_error(message: *const u8) {
    unsafe {
        emsg(reovim_text_gettext(message));
    }
}

#[unsafe(no_mangle)]
static reovim_profile_host: ProfileHost = ProfileHost {
    clock: os_hrtime,
    wait: &raw const reovim_profile_wait_time,
    source_line: reovim_profile_source_line,
    calloc: xcalloc,
    scripts: &raw mut script_items,
    context: &raw const current_sctx,
    arrays: &raw const reovim_array_host,
    current_call: get_current_funccal,
};

#[unsafe(no_mangle)]
static reovim_startup_host: StartupHost = StartupHost {
    clock: os_hrtime,
    file: &raw mut time_fd,
    start: &raw mut g_start_time,
    previous: &raw mut g_prev_time,
    buffer: &raw mut startuptime_buf,
    allocate: xmalloc,
    free: xfree,
    stderr_stream: reovim_profile_stderr,
    translate: reovim_text_gettext,
    not_open: &raw const e_notopen,
    buffered_mode: IOFBF,
};

#[unsafe(no_mangle)]
static reovim_profile_reset_host: ResetHost = ResetHost {
    profile: &raw const reovim_profile_host,
    table: func_tbl_get,
    removed: &raw const hash_removed,
    filename: &raw mut profile_fname,
    free: xfree,
};

#[unsafe(no_mangle)]
static reovim_profile_report_host: ReportHost = ReportHost {
    profile: &raw const reovim_profile_host,
    reset: &raw const reovim_profile_reset_host,
    table: func_tbl_get,
    removed: &raw const hash_removed,
    filename: &raw mut profile_fname,
    allocate: xmalloc,
    free: xfree,
    message_buffer: (&raw mut message_buffer).cast(),
    script_name: get_scriptname,
    open: os_fopen,
    read: vim_fgets,
    io: &raw mut IObuff,
    io_size: IOSIZE,
    not_open: reovim_profile_not_open,
    state: &raw mut do_profiling,
    expand: expand_env_save_opt,
    set_profiling: reovim_profile_set_flag,
    error: reovim_profile_error,
    break_add: ex_breakadd,
};

#[repr(transparent)]
pub struct Address(*const ());
unsafe impl Sync for Address {}
/// The ported `static` callbacks, in the order the verify test expects.
#[unsafe(no_mangle)]
pub static reovim_profile_native_callbacks: [Address; 5] = [
    Address(reovim_profile_source_line as *const ()),
    Address(reovim_profile_stderr as *const ()),
    Address(reovim_profile_not_open as *const ()),
    Address(reovim_profile_set_flag as *const ()),
    Address(reovim_profile_error as *const ()),
];
/// The file-scope state, in the order the verify test expects.
#[unsafe(no_mangle)]
pub static reovim_profile_native_state: [Address; 9] = [
    Address((&raw const message_buffer).cast()),
    Address((&raw const startuptime_buf).cast()),
    Address((&raw const profile_fname).cast()),
    Address((&raw const g_start_time).cast()),
    Address((&raw const g_prev_time).cast()),
    Address((&raw const pause_time).cast()),
    Address((&raw const pexpand_what).cast()),
    Address((&raw const pexpand_cmds).cast()),
    Address((&raw const reovim_profile_input_wait_time).cast()),
];
/// The constants the callbacks and entry points use, in the order the verify test expects.
#[unsafe(no_mangle)]
pub static reovim_profile_native_constants: [usize; 11] = [
    ESTACK_SIZE,
    ESTACK_LNUM,
    VV_PROFILING as usize,
    EXPAND_OFFSETS[0],
    EXPAND_OFFSETS[1],
    EXPAND_CONTEXTS[0] as usize,
    EXPAND_CONTEXTS[1] as usize,
    EXPAND_CONTEXTS[2] as usize,
    EXPAND_CONTEXTS[3] as usize,
    size_of::<ScriptContext>(),
    50,
];

fn profile() -> *const owner::ProfileHost {
    (&raw const reovim_profile_host).cast()
}
fn startup() -> *const startup::StartupHost {
    (&raw const reovim_startup_host).cast()
}

// Exported C entry points of the retired file.
macro_rules! entry {
    ($name:literal, $port:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the original `profile.c` entry point contract.
        #[unsafe(export_name = $name)]
        pub unsafe extern "C" fn $port($($arg: $ty),*) -> $ret {
            #[allow(unused_unsafe)]
            unsafe { $body }
        }
    };
}
entry!("profile_start", profile_start, () -> u64, owner::reovim_profile_start(os_hrtime));
entry!("profile_end", profile_end, (tm: u64) -> u64, owner::reovim_profile_end(tm, os_hrtime));
entry!("profile_msg", profile_msg, (tm: u64) -> *const u8,
    owner::reovim_profile_msg(tm, (&raw mut message_buffer).cast(), 50));
entry!("profile_setlimit", profile_setlimit, (msec: i64) -> u64,
    owner::reovim_profile_setlimit(msec, os_hrtime));
entry!("profile_passed_limit", profile_passed_limit, (tm: u64) -> bool,
    owner::reovim_profile_passed_limit(tm, os_hrtime));
entry!("profile_zero", profile_zero, () -> u64, owner::reovim_profile_zero());
entry!("profile_divide", profile_divide, (tm: u64, count: i32) -> u64,
    owner::reovim_profile_divide(tm, count));
entry!("profile_add", profile_add, (tm1: u64, tm2: u64) -> u64, owner::reovim_profile_add(tm1, tm2));
entry!("profile_sub", profile_sub, (tm1: u64, tm2: u64) -> u64, owner::reovim_profile_sub(tm1, tm2));
entry!("profile_self", profile_self, (own: u64, total: u64, children: u64) -> u64,
    owner::reovim_profile_self(own, total, children));
entry!("profile_set_wait", profile_set_wait, (wait: u64) -> (),
    owner::reovim_profile_set_wait(wait, &raw mut reovim_profile_wait_time));
entry!("profile_sub_wait", profile_sub_wait, (tm: u64, tma: u64) -> u64,
    owner::reovim_profile_sub_wait(tm, tma, &raw const reovim_profile_wait_time));
entry!("profile_signed", profile_signed, (tm: u64) -> i64, owner::reovim_profile_signed(tm));
entry!("profile_cmp", profile_cmp, (tm1: u64, tm2: u64) -> i32, owner::reovim_profile_cmp(tm1, tm2));
entry!("profile_reset", profile_reset, () -> (),
    owner::reovim_profile_reset((&raw const reovim_profile_reset_host).cast()));
entry!("ex_profile", ex_profile, (eap: *mut c_void) -> (),
    reovim_profile_command(eap, &raw mut pause_time, &raw const reovim_profile_report_host));
entry!("get_profile_name", get_profile_name, (_xp: *mut c_void, idx: i32) -> *mut u8,
    owner::reovim_profile_completion_name(idx, pexpand_what, (&raw const pexpand_cmds).cast()));
entry!("set_context_in_profile_cmd", set_context_in_profile_cmd, (xp: *mut c_void, arg: *const u8) -> (),
    owner::reovim_profile_completion_context(xp, arg, &raw mut pexpand_what,
        EXPAND_OFFSETS.as_ptr(), EXPAND_CONTEXTS.as_ptr()));
entry!("prof_input_start", prof_input_start, () -> (),
    owner::reovim_profile_input_start(&raw mut reovim_profile_input_wait_time, os_hrtime));
entry!("prof_input_end", prof_input_end, () -> (),
    owner::reovim_profile_input_end(&raw mut reovim_profile_input_wait_time,
        &raw mut reovim_profile_wait_time, os_hrtime));
entry!("prof_def_func", prof_def_func, () -> bool, owner::reovim_profile_script_force(profile()));
entry!("func_do_profile", func_do_profile, (fp: *mut c_void) -> (),
    owner::reovim_profile_function_init(fp.cast(), profile()));
entry!("prof_child_enter", prof_child_enter, (tm: *mut u64) -> (),
    owner::reovim_profile_child_enter(tm, profile()));
entry!("prof_child_exit", prof_child_exit, (tm: *mut u64) -> (),
    owner::reovim_profile_child_exit(tm, profile()));
entry!("func_line_start", func_line_start, (cookie: *mut c_void) -> (),
    owner::reovim_profile_function_line_start(cookie, profile()));
entry!("func_line_exec", func_line_exec, (cookie: *mut c_void) -> (),
    owner::reovim_profile_function_line_exec(cookie));
entry!("func_line_end", func_line_end, (cookie: *mut c_void) -> (),
    owner::reovim_profile_function_line_end(cookie, profile()));
entry!("profile_init", profile_init, (si: *mut c_void) -> (),
    owner::reovim_profile_script_init(si, profile()));
entry!("script_prof_save", script_prof_save, (tm: *mut u64) -> (),
    owner::reovim_profile_script_save(tm, profile()));
entry!("script_prof_restore", script_prof_restore, (tm: *const u64) -> (),
    owner::reovim_profile_script_restore(tm, profile()));
entry!("profile_dump", profile_dump, () -> (), reovim_profile_dump(&raw const reovim_profile_report_host));
entry!("script_line_start", script_line_start, () -> (),
    owner::reovim_profile_script_line_start(profile()));
entry!("script_line_exec", script_line_exec, () -> (),
    owner::reovim_profile_script_line_exec(profile()));
entry!("script_line_end", script_line_end, () -> (),
    owner::reovim_profile_script_line_end(profile()));
entry!("time_push", time_push, (rel: *mut u64, start: *mut u64) -> (),
    startup::reovim_startup_push(rel, start, startup()));
entry!("time_pop", time_pop, (tp: u64) -> (), startup::reovim_startup_pop(tp, &raw mut g_prev_time));
entry!("time_start", time_start, (message: *const u8) -> (),
    startup::reovim_startup_start(message, startup()));
entry!("time_msg", time_msg, (mesg: *const u8, start: *const u64) -> (),
    startup::reovim_startup_message(mesg, start, startup()));
entry!("time_init", time_init, (fname: *const u8, proc_name: *const u8) -> (),
    startup::reovim_startup_init(fname, proc_name, startup()));
entry!("time_finish", time_finish, () -> (), startup::reovim_startup_finish(startup()));
