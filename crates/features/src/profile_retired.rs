//! Retired `profile.c` (REOVIM_RUST_CORE): its C entry points (`profile_*`, `prof_*`,
//! `func_line_*`, `script_line_*`, `time_*`, `ex_profile` and the `:profile` completion),
//! its globals (`reovim_profile_wait_time`, `reovim_profile_input_wait_time`), its
//! file-scope state, and the `static` callbacks live here.
#![allow(non_upper_case_globals)]
use crate::profile::{self as owner, startup};
use crate::value::abi_types::ScriptContext;
use core::{cell::UnsafeCell, ffi::c_void, ptr};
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
use crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr as set_vim_var_nr;
pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_x_ex_breakadd as ex_breakadd;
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

// Cross-crate ABI statics referenced by `crates/edit/src/input/os.rs` via `.get()`.

/// `proftime_T reovim_profile_wait_time;` (`prof_wait_time`).
pub static reovim_profile_wait_time: SyncCell<u64> = SyncCell::new(0);
/// `proftime_T reovim_profile_input_wait_time;` (`wait_time`).
pub static reovim_profile_input_wait_time: SyncCell<u64> = SyncCell::new(0);

#[inline]
pub(crate) fn profile_wait_time() -> u64 {
    // SAFETY: `reovim_profile_wait_time` is accessed exclusively on the editor thread.
    unsafe { *reovim_profile_wait_time.get() }
}

#[inline]
pub(crate) fn set_profile_wait_time(value: u64) {
    // SAFETY: `reovim_profile_wait_time` is accessed exclusively on the editor thread.
    unsafe {
        *reovim_profile_wait_time.get() = value;
    }
}

#[inline]
pub(crate) fn add_profile_wait_time(delta: u64) {
    // SAFETY: `reovim_profile_wait_time` is accessed exclusively on the editor thread.
    unsafe {
        *reovim_profile_wait_time.get() = (*reovim_profile_wait_time.get()).wrapping_add(delta);
    }
}

/// Editor-thread-local runtime state for `:profile` and `--startuptime`.
pub(crate) struct ProfileRuntimeState {
    pub message_buffer: [u8; 50],
    pub startuptime_buf: *mut u8,
    pub profile_fname: *mut u8,
    pub g_start_time: u64,
    pub g_prev_time: u64,
    pub pause_time: u64,
    pub pexpand_what: i32,
}

impl ProfileRuntimeState {
    const fn new() -> Self {
        Self {
            message_buffer: [0; 50],
            startuptime_buf: ptr::null_mut(),
            profile_fname: ptr::null_mut(),
            g_start_time: 0,
            g_prev_time: 0,
            pause_time: 0,
            pexpand_what: 0,
        }
    }
}

thread_local! {
    static PROFILE_STATE: UnsafeCell<ProfileRuntimeState> =
        const { UnsafeCell::new(ProfileRuntimeState::new()) };
}

#[inline]
pub(crate) fn with_profile_state<R>(f: impl FnOnce(&mut ProfileRuntimeState) -> R) -> R {
    PROFILE_STATE.with(|cell| {
        // SAFETY: `PROFILE_STATE` is thread-local and `f` does not re-enter `with_profile_state`.
        f(unsafe { &mut *cell.get() })
    })
}

#[inline]
pub(crate) fn profile_fname() -> *mut u8 {
    with_profile_state(|s| s.profile_fname)
}

#[inline]
pub(crate) fn set_profile_fname(ptr: *mut u8) {
    with_profile_state(|s| s.profile_fname = ptr);
}

#[inline]
pub(crate) fn startuptime_buf() -> *mut u8 {
    with_profile_state(|s| s.startuptime_buf)
}

#[inline]
pub(crate) fn set_startuptime_buf(ptr: *mut u8) {
    with_profile_state(|s| s.startuptime_buf = ptr);
}

#[inline]
pub(crate) fn g_start_time() -> u64 {
    with_profile_state(|s| s.g_start_time)
}

#[inline]
pub(crate) fn set_g_start_time(v: u64) {
    with_profile_state(|s| s.g_start_time = v);
}

#[inline]
pub(crate) fn g_prev_time() -> u64 {
    with_profile_state(|s| s.g_prev_time)
}

#[inline]
pub(crate) fn set_g_prev_time(v: u64) {
    with_profile_state(|s| s.g_prev_time = v);
}

#[inline]
pub(crate) fn sub_g_prev_time(delta: u64) {
    with_profile_state(|s| s.g_prev_time = s.g_prev_time.wrapping_sub(delta));
}

#[inline]
fn pause_time_ptr() -> *mut u64 {
    PROFILE_STATE.with(|cell| {
        // SAFETY: `PROFILE_STATE` lives for the editor thread; returns raw field pointer for `ex_profile`.
        unsafe { ptr::addr_of_mut!((*cell.get()).pause_time) }
    })
}

#[inline]
fn pexpand_what_ptr() -> *mut i32 {
    PROFILE_STATE.with(|cell| {
        // SAFETY: `PROFILE_STATE` lives for the editor thread; returns raw field pointer for completion.
        unsafe { ptr::addr_of_mut!((*cell.get()).pexpand_what) }
    })
}

#[inline]
fn message_buffer_ptr() -> *mut u8 {
    PROFILE_STATE.with(|cell| {
        // SAFETY: `PROFILE_STATE` lives for the editor thread; returns 50-byte message buffer pointer.
        unsafe { ptr::addr_of_mut!((*cell.get()).message_buffer).cast::<u8>() }
    })
}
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
pub(crate) fn reovim_profile_source_line() -> i32 {
    // SAFETY: Main-thread exestack has at least one active sourcing entry.
    unsafe {
        (*exestack.get())
            .data
            .add(((*exestack.get()).len as usize - 1) * ESTACK_SIZE + ESTACK_LNUM)
            .cast::<i32>()
            .read()
    }
}
pub(crate) fn reovim_profile_stderr() -> *mut c_void {
    // SAFETY: C `stderr` stream global is process-initialized.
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
pub(crate) fn reovim_profile_set_flag(value: i64) {
    // SAFETY: Main-thread v:profiling variable update.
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
            // SAFETY: Caller obeys the original `profile.c` C ABI contract.
            unsafe { $body }
        }
    };
}
macro_rules! entry_safe {
    ($name:literal, $port:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = $name)]
        pub extern "C" fn $port($($arg: $ty),*) -> $ret {
            $body
        }
    };
}
entry_safe!("profile_start", profile_start, () -> u64, {
    // SAFETY: `os_hrtime` is a valid monotonic clock function.
    unsafe { owner::reovim_profile_start(os_hrtime) }
});
entry_safe!("profile_end", profile_end, (tm: u64) -> u64, {
    // SAFETY: `os_hrtime` is a valid monotonic clock function.
    unsafe { owner::reovim_profile_end(tm, os_hrtime) }
});
entry!("profile_msg", profile_msg, (tm: u64) -> *const u8,
    owner::reovim_profile_msg(tm, message_buffer_ptr(), 50));
entry_safe!("profile_setlimit", profile_setlimit, (msec: i64) -> u64, {
    // SAFETY: `os_hrtime` is a valid monotonic clock function.
    unsafe { owner::reovim_profile_setlimit(msec, os_hrtime) }
});
entry_safe!("profile_passed_limit", profile_passed_limit, (tm: u64) -> bool, {
    // SAFETY: `os_hrtime` is a valid monotonic clock function.
    unsafe { owner::reovim_profile_passed_limit(tm, os_hrtime) }
});
entry_safe!("profile_zero", profile_zero, () -> u64, owner::reovim_profile_zero());
entry_safe!("profile_divide", profile_divide, (tm: u64, count: i32) -> u64,
    owner::reovim_profile_divide(tm, count));
entry_safe!("profile_add", profile_add, (tm1: u64, tm2: u64) -> u64, owner::reovim_profile_add(tm1, tm2));
entry_safe!("profile_sub", profile_sub, (tm1: u64, tm2: u64) -> u64, owner::reovim_profile_sub(tm1, tm2));
entry_safe!("profile_self", profile_self, (own: u64, total: u64, children: u64) -> u64,
    owner::reovim_profile_self(own, total, children));
entry_safe!("profile_set_wait", profile_set_wait, (wait: u64) -> (),
    set_profile_wait_time(wait));
entry_safe!("profile_sub_wait", profile_sub_wait, (tm: u64, tma: u64) -> u64,
    tma.wrapping_sub(profile_wait_time().wrapping_sub(tm)));
entry_safe!("profile_signed", profile_signed, (tm: u64) -> i64, owner::reovim_profile_signed(tm));
entry_safe!("profile_cmp", profile_cmp, (tm1: u64, tm2: u64) -> i32, owner::reovim_profile_cmp(tm1, tm2));
entry_safe!("profile_reset", profile_reset, () -> (), owner::reovim_profile_reset());
entry!("ex_profile", ex_profile, (eap: *mut c_void) -> (),
    reovim_profile_command(eap.cast(), pause_time_ptr()));
entry!("get_profile_name", get_profile_name, (_xp: *mut c_void, idx: i32) -> *mut u8,
    owner::reovim_profile_completion_name(idx, with_profile_state(|s| s.pexpand_what), (&raw const pexpand_cmds).cast()));
entry!("set_context_in_profile_cmd", set_context_in_profile_cmd, (xp: *mut c_void, arg: *const u8) -> (),
    owner::reovim_profile_completion_context(xp, arg, pexpand_what_ptr(),
        EXPAND_OFFSETS.as_ptr(), EXPAND_CONTEXTS.as_ptr()));
entry!("prof_input_start", prof_input_start, () -> (),
    owner::reovim_profile_input_start(reovim_profile_input_wait_time.get(), os_hrtime));
entry!("prof_input_end", prof_input_end, () -> (),
    owner::reovim_profile_input_end(reovim_profile_input_wait_time.get(),
        reovim_profile_wait_time.get(), os_hrtime));
entry_safe!("prof_def_func", prof_def_func, () -> bool, owner::reovim_profile_script_force());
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
entry_safe!("profile_dump", profile_dump, () -> (), reovim_profile_dump());
entry_safe!("script_line_start", script_line_start, () -> (),
    owner::reovim_profile_script_line_start());
entry_safe!("script_line_exec", script_line_exec, () -> (),
    owner::reovim_profile_script_line_exec());
entry_safe!("script_line_end", script_line_end, () -> (),
    owner::reovim_profile_script_line_end());
entry!("time_push", time_push, (rel: *mut u64, start: *mut u64) -> (),
    startup::reovim_startup_push(rel, start));
entry_safe!("time_pop", time_pop, (tp: u64) -> (), sub_g_prev_time(tp));
entry!("time_start", time_start, (message: *const u8) -> (),
    startup::reovim_startup_start(message));
entry!("time_msg", time_msg, (mesg: *const u8, start: *const u64) -> (),
    startup::reovim_startup_message(mesg, start));
entry!("time_init", time_init, (fname: *const u8, proc_name: *const u8) -> (),
    startup::reovim_startup_init(fname, proc_name));
entry_safe!("time_finish", time_finish, () -> (), startup::reovim_startup_finish());

#[cfg(test)]
mod runtime_state_tests {
    use super::*;

    #[test]
    fn profile_runtime_state_timers_and_wait_round_trip() {
        let saved_start = g_start_time();
        let saved_prev = g_prev_time();
        let saved_wait = profile_wait_time();

        set_g_start_time(1_000);
        set_g_prev_time(2_500);
        sub_g_prev_time(500);
        assert_eq!(g_start_time(), 1_000);
        assert_eq!(g_prev_time(), 2_000);

        set_profile_wait_time(100);
        add_profile_wait_time(42);
        assert_eq!(profile_wait_time(), 142);

        set_g_start_time(saved_start);
        set_g_prev_time(saved_prev);
        set_profile_wait_time(saved_wait);
    }
}
