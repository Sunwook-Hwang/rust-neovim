//! Startup help, diagnostics, and the Lua local-config entry point.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::main_retired as host;
use crate::{
    os_signal::signal_stop,
    paths::path_tail,
    upcalls::{nlua_init, nlua_pcall},
    upcalls_l4_eval::reovim_upcall_l4e_list_version as list_version,
};
use core::ffi::CStr;
use core::ptr;

use std::io::Write;

use crate::ffi::luajit::{lua_getfield, lua_pushstring, lua_tolstring};

pub(super) fn print_mainerr(msg: &CStr, arg: Option<&CStr>, detail: Option<&CStr>) {
    // SAFETY: `host::argv0()` is null or a valid NUL-terminated C string from `main`.
    let name_bytes = unsafe {
        let name = path_tail(host::argv0().cast());
        signal_stop();
        CStr::from_ptr(name.cast()).to_bytes()
    };
    let mut out = std::io::stderr();
    let _ = out.write_all(name_bytes);
    let _ = out.write_all(b": ");
    let _ = out.write_all(msg.to_bytes());
    for part in [arg, detail].into_iter().flatten() {
        let _ = out.write_all(b": \"");
        let _ = out.write_all(part.to_bytes());
        let _ = out.write_all(b"\"");
    }
    let _ = out.write_all(b"\nMore info with \"");
    let _ = out.write_all(name_bytes);
    let _ = out.write_all(b" -h\"\n");
}

pub(super) fn mainerr(msg: &CStr, arg: Option<&CStr>, detail: Option<&CStr>) -> ! {
    print_mainerr(msg, arg, detail);
    // SAFETY: Terminates the process with exit code 1 after reporting a fatal startup error.
    unsafe { host::os_exit(1) }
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
            let err_ptr = lua_tolstring(state, -1, ptr::null_mut());
            if !err_ptr.is_null() {
                let mut out = std::io::stderr();
                let _ = out.write_all(CStr::from_ptr(err_ptr.cast()).to_bytes());
                let _ = out.write_all(b"\n");
            }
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
    // SAFETY: Stops signal handling before writing help text and exiting.
    unsafe {
        signal_stop();
    }
    let mut out = std::io::stdout();
    for line in [
        "Usage:\n",
        "  nvim [options] [file ...]\n",
        "\nOptions:\n",
        "  --cmd <cmd>           Execute <cmd> before any config\n",
        "  +<cmd>, -c <cmd>      Execute <cmd> after config and first file\n",
        "  -l <script> [args...] Execute Lua <script> (with optional args)\n",
        "  -S <session>          Source <session> after loading the first file\n",
        "  -s <scriptin>         Read Normal mode commands from <scriptin>\n",
        "  -u <config>           Use this config file\n",
        "\n",
        "  -d                    Diff mode\n",
        "  -es, -Es              Silent (batch) mode\n",
        "  -h, --help            Print this help message\n",
        "  -i <shada>            Use this shada file\n",
        "  -n                    No swap file, use memory only\n",
        "  -o[N]                 Open N windows (default: one per file)\n",
        "  -O[N]                 Open N vertical windows (default: one per file)\n",
        "  -p[N]                 Open N tab pages (default: one per file)\n",
        "  -R                    Read-only (view) mode\n",
        "  -v, --version         Print version information\n",
        "  -V[N][file]           Verbose [level][file]\n",
        "\n",
        "  --                    Only file names after this\n",
        "  --api-info            Write msgpack-encoded API metadata to stdout\n",
        "  --clean               \"Factory defaults\" (skip user config and plugins, shada)\n",
        "  --embed               Use stdin/stdout as a msgpack-rpc channel\n",
        "  --headless            Don't start a user interface\n",
        "  --listen <address>    Serve RPC API from this address\n",
        "  --remote[-subcommand] Execute commands remotely on a server\n",
        "  --server <address>    Connect to this Nvim server\n",
        "  --startuptime <file>  Write startup timing messages to <file>\n",
        "\nSee \":help startup-options\" for all options.\n",
    ] {
        let _ = out.write_all(line.as_bytes());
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
