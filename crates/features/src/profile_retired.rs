//! Retired `profile.c` (REOVIM_RUST_CORE): its C entry points (`profile_*`, `prof_*`,
//! `func_line_*`, `script_line_*`, `time_*`, `ex_profile` and the `:profile` completion),
//! its globals (`reovim_profile_wait_time`, `reovim_profile_input_wait_time`), its
//! file-scope state, and the `static` callbacks live here.
#![allow(non_upper_case_globals)]
use crate::profile::{self as owner, startup};
use crate::value::abi_types::ScriptContext;
use core::{ffi::c_void, ptr};
use reovim_base::SyncCell;

// C functions and globals the profile owners and entry points call directly.
pub(crate) use crate::allocation::xcalloc;
pub(crate) use crate::allocation::xfree;
pub(crate) use crate::allocation::xmalloc;
pub(crate) use crate::fileio::stdio::vim_fgets;
pub(crate) use crate::filesystem::descriptors::reovim_os_fopen as os_fopen;
pub(crate) use crate::os_time::entry_os_hrtime as os_hrtime;
#[inline]
pub unsafe fn expand_env_save_opt(source: *mut u8, one: bool) -> *mut u8 {
    unsafe { crate::environment::expand::expand_env_save_opt_c(source.cast_const().cast(), one) }
}
use crate::message::emsg;
use crate::profile::report::{reovim_profile_command, reovim_profile_dump};
use crate::runtime::retired::exestack;
pub(crate) use crate::runtime::retired::{c_get_scriptname as get_scriptname, script_items};
pub(crate) use crate::text::strings_retired::reovim_text_gettext;
pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_x_ex_breakadd as ex_breakadd;
use crate::upcalls_l4_eval::reovim_upcall_l4e_x_set_vim_var_nr as set_vim_var_nr;
pub use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_x_func_tbl_get as func_tbl_get,
    reovim_upcall_l4e_x_get_current_funccal as get_current_funccal,
};

pub use crate::foundations::hashtab_retired::HASH_REMOVED as hash_removed;

use crate::ffi::libc_ext::stderr;

/// `sizeof(estack_T)`, `offsetof(estack_T, es_lnum)` (runtime_defs.h).
const ESTACK_SIZE: usize = 32;
const ESTACK_LNUM: usize = 0;
/// `VV_PROFILING` (eval_defs.h).
const VV_PROFILING: i32 = 37;
/// `_IOFBF` (stdio.h).
pub(crate) const IOFBF: i32 = 0;
/// `IOSIZE` (globals.h).
pub const IOSIZE: i32 = 1025;
/// `offsetof(expand_T, xp_context)`, `offsetof(expand_T, xp_pattern)`.
const EXPAND_OFFSETS: [usize; 2] = [8, 0];
/// `EXPAND_PROFILE`, `EXPAND_FILES`, `EXPAND_USER_FUNC`, `EXPAND_NOTHING` (cmdexpand_defs.h).
const EXPAND_CONTEXTS: [i32; 4] = [35, 2, 19, 0];

// Globals and file-scope state of the retired file.

/// `proftime_T reovim_profile_wait_time;` (`prof_wait_time`).
pub static reovim_profile_wait_time: SyncCell<u64> = SyncCell::new(0);
/// `proftime_T reovim_profile_input_wait_time;` (`wait_time`).
pub static reovim_profile_input_wait_time: SyncCell<u64> = SyncCell::new(0);
/// `static char reovim_profile_message_buffer[50];`
pub(crate) static message_buffer: SyncCell<[u8; 50]> = SyncCell::new([0; 50]);
/// `static char *startuptime_buf = NULL;`
pub(crate) static startuptime_buf: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
/// `static char *profile_fname = NULL;`
pub(crate) static profile_fname: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
/// `static proftime_T g_start_time;`, `static proftime_T g_prev_time;`
pub(crate) static g_start_time: SyncCell<u64> = SyncCell::new(0);
pub(crate) static g_prev_time: SyncCell<u64> = SyncCell::new(0);
/// `static proftime_T pause_time;` of `ex_profile`.
static pause_time: SyncCell<u64> = SyncCell::new(0);
/// `static enum { PEXP_SUBCMD, PEXP_FUNC } pexpand_what;`
static pexpand_what: SyncCell<i32> = SyncCell::new(0);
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
pub(crate) unsafe extern "C" fn reovim_profile_source_line() -> i32 {
    unsafe {
        (*exestack.get())
            .data
            .add(((*exestack.get()).len as usize - 1) * ESTACK_SIZE + ESTACK_LNUM)
            .cast::<i32>()
            .read()
    }
}
pub(crate) unsafe extern "C" fn reovim_profile_stderr() -> *mut c_void {
    unsafe { stderr }
}
pub(crate) unsafe extern "C" fn reovim_profile_not_open(name: *const u8) {
    unsafe {
        crate::message::semsg_fmt(
            reovim_text_gettext(
                (&raw const crate::startup::globals_retired::e_notopen).cast::<u8>(),
            ),
            &[crate::message::FormatArg::Str(name)],
        );
    }
}
pub(crate) unsafe extern "C" fn reovim_profile_set_flag(value: i64) {
    unsafe { set_vim_var_nr(VV_PROFILING, value) }
}
pub(crate) unsafe extern "C" fn reovim_profile_error(message: *const u8) {
    unsafe {
        emsg(reovim_text_gettext(message));
    }
}

#[allow(dead_code)]
#[repr(transparent)]
pub struct Address(*const ());
unsafe impl Sync for Address {}
/// The ported `static` callbacks, in the order the verify test expects.
#[allow(dead_code)]
pub static reovim_profile_native_callbacks: [Address; 5] = [
    Address(reovim_profile_source_line as *const ()),
    Address(reovim_profile_stderr as *const ()),
    Address(reovim_profile_not_open as *const ()),
    Address(reovim_profile_set_flag as *const ()),
    Address(reovim_profile_error as *const ()),
];
/// The file-scope state, in the order the verify test expects.
#[allow(dead_code)]
pub static reovim_profile_native_state: [Address; 9] = [
    Address(message_buffer.get().cast_const().cast()),
    Address(startuptime_buf.get().cast_const().cast()),
    Address(profile_fname.get().cast_const().cast()),
    Address(g_start_time.get().cast_const().cast()),
    Address(g_prev_time.get().cast_const().cast()),
    Address(pause_time.get().cast_const().cast()),
    Address(pexpand_what.get().cast_const().cast()),
    Address((&raw const pexpand_cmds).cast()),
    Address(reovim_profile_input_wait_time.get().cast_const().cast()),
];
/// The constants the callbacks and entry points use, in the order the verify test expects.
#[allow(dead_code)]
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
    owner::reovim_profile_msg(tm, message_buffer.get().cast(), 50));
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
    owner::reovim_profile_set_wait(wait, reovim_profile_wait_time.get()));
entry!("profile_sub_wait", profile_sub_wait, (tm: u64, tma: u64) -> u64,
    owner::reovim_profile_sub_wait(tm, tma, reovim_profile_wait_time.get().cast_const()));
entry!("profile_signed", profile_signed, (tm: u64) -> i64, owner::reovim_profile_signed(tm));
entry!("profile_cmp", profile_cmp, (tm1: u64, tm2: u64) -> i32, owner::reovim_profile_cmp(tm1, tm2));
entry!("profile_reset", profile_reset, () -> (), owner::reovim_profile_reset());
entry!("ex_profile", ex_profile, (eap: *mut c_void) -> (),
    reovim_profile_command(eap.cast(), pause_time.get()));
entry!("get_profile_name", get_profile_name, (_xp: *mut c_void, idx: i32) -> *mut u8,
    owner::reovim_profile_completion_name(idx, *pexpand_what.get(), (&raw const pexpand_cmds).cast()));
entry!("set_context_in_profile_cmd", set_context_in_profile_cmd, (xp: *mut c_void, arg: *const u8) -> (),
    owner::reovim_profile_completion_context(xp, arg, pexpand_what.get(),
        EXPAND_OFFSETS.as_ptr(), EXPAND_CONTEXTS.as_ptr()));
entry!("prof_input_start", prof_input_start, () -> (),
    owner::reovim_profile_input_start(reovim_profile_input_wait_time.get(), os_hrtime));
entry!("prof_input_end", prof_input_end, () -> (),
    owner::reovim_profile_input_end(reovim_profile_input_wait_time.get(),
        reovim_profile_wait_time.get(), os_hrtime));
entry!("prof_def_func", prof_def_func, () -> bool, owner::reovim_profile_script_force());
entry!("func_do_profile", func_do_profile, (fp: *mut c_void) -> (),
    owner::reovim_profile_function_init(fp.cast()));
entry!("prof_child_enter", prof_child_enter, (tm: *mut u64) -> (),
    owner::reovim_profile_child_enter(tm));
entry!("prof_child_exit", prof_child_exit, (tm: *mut u64) -> (),
    owner::reovim_profile_child_exit(tm));
entry!("func_line_start", func_line_start, (cookie: *mut c_void) -> (),
    owner::reovim_profile_function_line_start(cookie));
entry!("func_line_exec", func_line_exec, (cookie: *mut c_void) -> (),
    owner::reovim_profile_function_line_exec(cookie));
entry!("func_line_end", func_line_end, (cookie: *mut c_void) -> (),
    owner::reovim_profile_function_line_end(cookie));
entry!("profile_init", profile_init, (si: *mut c_void) -> (),
    owner::reovim_profile_script_init(si));
entry!("script_prof_save", script_prof_save, (tm: *mut u64) -> (),
    owner::reovim_profile_script_save(tm));
entry!("script_prof_restore", script_prof_restore, (tm: *const u64) -> (),
    owner::reovim_profile_script_restore(tm));
entry!("profile_dump", profile_dump, () -> (), reovim_profile_dump());
entry!("script_line_start", script_line_start, () -> (),
    owner::reovim_profile_script_line_start());
entry!("script_line_exec", script_line_exec, () -> (),
    owner::reovim_profile_script_line_exec());
entry!("script_line_end", script_line_end, () -> (),
    owner::reovim_profile_script_line_end());
entry!("time_push", time_push, (rel: *mut u64, start: *mut u64) -> (),
    startup::reovim_startup_push(rel, start));
entry!("time_pop", time_pop, (tp: u64) -> (), startup::reovim_startup_pop(tp, g_prev_time.get()));
entry!("time_start", time_start, (message: *const u8) -> (),
    startup::reovim_startup_start(message));
entry!("time_msg", time_msg, (mesg: *const u8, start: *const u64) -> (),
    startup::reovim_startup_message(mesg, start));
entry!("time_init", time_init, (fname: *const u8, proc_name: *const u8) -> (),
    startup::reovim_startup_init(fname, proc_name));
entry!("time_finish", time_finish, () -> (), startup::reovim_startup_finish());
