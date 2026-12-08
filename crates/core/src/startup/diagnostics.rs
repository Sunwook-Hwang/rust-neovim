//! Startup help, diagnostics, and the Lua local-config entry point.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::main_retired as host;
use crate::{
    os_signal::signal_stop,
    paths::path_tail,
    upcalls::{nlua_init, nlua_pcall},
    upcalls_l4_eval::reovim_upcall_l4e_list_version as list_version,
};
use core::ffi::c_char;
use core::ptr;

use crate::ffi::libc_ext::fprintf;

use crate::ffi::luajit::{lua_getfield, lua_pushstring, lua_tolstring};

pub(super) unsafe fn print_mainerr(msg: *const c_char, arg: *const c_char, detail: *const c_char) {
    // SAFETY: Caller passes valid NUL-terminated C strings (`arg`/`detail` may be NULL).
    unsafe {
        let stderr = host::c_stderr();
        let name = path_tail(host::argv0().cast());
        signal_stop();
        fprintf(stderr, c"%s: %s".as_ptr().cast(), name, msg);
        for part in [arg, detail] {
            if !part.is_null() {
                fprintf(stderr, c": \"%s\"".as_ptr().cast(), part);
            }
        }
        fprintf(stderr, c"\nMore info with \"".as_ptr().cast());
        fprintf(stderr, c"%s -h\"\n".as_ptr().cast(), name);
    }
}

pub(super) unsafe fn mainerr(msg: *const c_char, arg: *const c_char, detail: *const c_char) -> ! {
    // SAFETY: Caller passes valid NUL-terminated C strings (`arg`/`detail` may be NULL).
    unsafe {
        print_mainerr(msg, arg, detail);
        host::os_exit(1)
    }
}

pub(super) fn version() {
    // SAFETY: Main-thread `--version` initialization and output before exiting.
    unsafe {
        nlua_init(ptr::null_mut(), 0, -1);
        reovim_base::editor_globals::set_info_message(true);
        list_version();
        crate::message::msg_putchar(i32::from(b'\n'));
        reovim_base::editor_globals::set_msg_didout(false);
    }
}

pub(super) fn do_exrc_initialization() {
    // SAFETY: Main-thread Lua state is initialized before sourcing local exrc.
    unsafe {
        let state = host::get_global_lstate().cast::<crate::ffi::luajit::State>();
        debug_assert!(!state.is_null());
        lua_getfield(state, host::LUA_GLOBALSINDEX, c"require".as_ptr().cast());
        lua_pushstring(state, c"vim._core.exrc".as_ptr().cast());
        if nlua_pcall(state, 1, 0) != 0 {
            fprintf(
                host::c_stderr(),
                c"%s\n".as_ptr().cast(),
                lua_tolstring(state, -1, ptr::null_mut()),
            );
        }
    }
}

#[cfg(test)]
fn ubsan_default_options() -> &'static core::ffi::CStr {
    c"print_stacktrace=1"
}

#[cfg(test)]
fn asan_default_options() -> &'static core::ffi::CStr {
    c"handle_abort=1,handle_sigill=1"
}

pub(super) fn usage() {
    // SAFETY: Writes static NUL-terminated help strings to C `stdout` before exiting.
    unsafe {
        let stdout = host::c_stdout();
        signal_stop();
        for line in [
            c"Usage:\n",
            c"  nvim [options] [file ...]\n",
            c"\nOptions:\n",
            c"  --cmd <cmd>           Execute <cmd> before any config\n",
            c"  +<cmd>, -c <cmd>      Execute <cmd> after config and first file\n",
            c"  -l <script> [args...] Execute Lua <script> (with optional args)\n",
            c"  -S <session>          Source <session> after loading the first file\n",
            c"  -s <scriptin>         Read Normal mode commands from <scriptin>\n",
            c"  -u <config>           Use this config file\n",
        ] {
            fprintf(stdout, line.as_ptr().cast());
        }
        fprintf(stdout, c"\n".as_ptr().cast());
        for line in [
            c"  -d                    Diff mode\n",
            c"  -es, -Es              Silent (batch) mode\n",
            c"  -h, --help            Print this help message\n",
            c"  -i <shada>            Use this shada file\n",
            c"  -n                    No swap file, use memory only\n",
            c"  -o[N]                 Open N windows (default: one per file)\n",
            c"  -O[N]                 Open N vertical windows (default: one per file)\n",
            c"  -p[N]                 Open N tab pages (default: one per file)\n",
            c"  -R                    Read-only (view) mode\n",
            c"  -v, --version         Print version information\n",
            c"  -V[N][file]           Verbose [level][file]\n",
        ] {
            fprintf(stdout, line.as_ptr().cast());
        }
        fprintf(stdout, c"\n".as_ptr().cast());
        for line in [
            c"  --                    Only file names after this\n",
            c"  --api-info            Write msgpack-encoded API metadata to stdout\n",
            c"  --clean               \"Factory defaults\" (skip user config and plugins, shada)\n",
            c"  --embed               Use stdin/stdout as a msgpack-rpc channel\n",
            c"  --headless            Don't start a user interface\n",
            c"  --listen <address>    Serve RPC API from this address\n",
            c"  --remote[-subcommand] Execute commands remotely on a server\n",
            c"  --server <address>    Connect to this Nvim server\n",
            c"  --startuptime <file>  Write startup timing messages to <file>\n",
            c"\nSee \":help startup-options\" for all options.\n",
        ] {
            fprintf(stdout, line.as_ptr().cast());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizer_options_are_nul_terminated() {
        assert_eq!(ubsan_default_options(), c"print_stacktrace=1");
        assert_eq!(asan_default_options(), c"handle_abort=1,handle_sigill=1");
    }
}
