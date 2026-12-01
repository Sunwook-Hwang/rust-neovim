//! Unified registration entry point for all `f1`-owned `luv` submodules.
//!
//! D's `crates/core/src/lua/luv/mod.rs` calls `f1::register(l)` once with the
//! `luv` module table on top of the Lua stack.

use crate::ffi::luajit;
use crate::lua::converter::State;

use super::{
    Method, async_handle, check, constants, dns, idle, loop_api, misc, poll, prepare,
    register_functions, tcp, thread, timer, udp, work, wtf8,
};

const STATELESS_FUNCTIONS: &[Method] = &[
    (c"translate_sys_error", constants::luv_translate_sys_error),
    (c"version", misc::luv_version),
    (c"version_string", misc::luv_version_string),
    (c"hrtime", misc::luv_hrtime),
    (c"sleep", misc::luv_sleep),
    (c"uptime", misc::luv_uptime),
    (c"get_total_memory", misc::luv_get_total_memory),
    (c"get_free_memory", misc::luv_get_free_memory),
    (c"get_constrained_memory", misc::luv_get_constrained_memory),
    (c"get_available_memory", misc::luv_get_available_memory),
    (c"resident_set_memory", misc::luv_resident_set_memory),
    (c"loadavg", misc::luv_loadavg),
    (c"cwd", misc::luv_cwd),
    (c"chdir", misc::luv_chdir),
    (c"exepath", misc::luv_exepath),
    (c"os_homedir", misc::luv_os_homedir),
    (c"os_tmpdir", misc::luv_os_tmpdir),
    (c"os_gethostname", misc::luv_os_gethostname),
    (c"os_getpid", misc::luv_os_getpid),
    (c"getpid", misc::luv_os_getpid),
    (c"os_getppid", misc::luv_os_getppid),
    #[cfg(unix)]
    (c"getuid", misc::luv_getuid),
    #[cfg(unix)]
    (c"getgid", misc::luv_getgid),
    #[cfg(unix)]
    (c"setuid", misc::luv_setuid),
    #[cfg(unix)]
    (c"setgid", misc::luv_setgid),
    (c"getrusage", misc::luv_getrusage),
    (c"getrusage_thread", misc::luv_getrusage_thread),
    (c"gettimeofday", misc::luv_gettimeofday),
    (c"clock_gettime", misc::luv_clock_gettime),
    (c"random", misc::luv_random),
    (c"os_getenv", misc::luv_os_getenv),
    (c"os_setenv", misc::luv_os_setenv),
    (c"os_unsetenv", misc::luv_os_unsetenv),
    (c"os_environ", misc::luv_os_environ),
    (c"os_uname", misc::luv_os_uname),
    (c"os_get_passwd", misc::luv_os_get_passwd),
    (c"os_getpriority", misc::luv_os_getpriority),
    (c"os_setpriority", misc::luv_os_setpriority),
    (c"cpu_info", misc::luv_cpu_info),
    (c"interface_addresses", misc::luv_interface_addresses),
    (c"available_parallelism", misc::luv_available_parallelism),
    (c"cpumask_size", misc::luv_cpumask_size),
    (
        c"disable_stdio_inheritance",
        misc::luv_disable_stdio_inheritance,
    ),
    (c"guess_handle", misc::luv_guess_handle),
    (c"get_process_title", misc::luv_get_process_title),
    (c"set_process_title", misc::luv_set_process_title),
    (c"if_indextoname", misc::luv_if_indextoname),
    (c"if_indextoiid", misc::luv_if_indextoiid),
    (c"wtf8_length_as_utf16", wtf8::luv_wtf8_length_as_utf16),
    (c"wtf8_to_utf16", wtf8::luv_wtf8_to_utf16),
    (c"utf16_length_as_wtf8", wtf8::luv_utf16_length_as_wtf8),
    (c"utf16_to_wtf8", wtf8::luv_utf16_to_wtf8),
];

/// Register all `f1`-owned `luv` tables, metatables, and module functions.
///
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        constants::push_constants_table(l);
        luajit::lua_setfield(l, -2, c"constants".as_ptr().cast());
        constants::push_errno_table(l);
        luajit::lua_setfield(l, -2, c"errno".as_ptr().cast());

        register_functions(l, STATELESS_FUNCTIONS);
        timer::register(l);
        idle::register(l);
        check::register(l);
        prepare::register(l);
        async_handle::register(l);
        poll::register(l);
        loop_api::register(l);
        tcp::register(l);
        udp::register(l);
        dns::register(l);
        work::register(l);
        thread::register(l);
    }
}
