//! Startup help, diagnostics, and the Lua local-config entry point.
use core::ffi::{c_char, c_int, c_void};
use core::ptr;

unsafe extern "C" {
    fn path_tail(path: *const u8) -> *mut u8;
    fn signal_stop();
    fn fprintf(file: *mut c_void, format: *const u8, ...) -> c_int;
    fn os_exit(status: i32) -> !;
    fn nlua_init(args: *mut *mut c_char, count: c_int, arg0: c_int);
}

unsafe extern "C-unwind" {
    fn list_version();
    fn msg_putchar(c: c_int);
    fn lua_getfield(state: *mut c_void, index: i32, key: *const u8);
    fn lua_pushstring(state: *mut c_void, value: *const u8);
    fn lua_tolstring(state: *mut c_void, index: i32, length: *mut usize) -> *const u8;
    fn nlua_pcall(state: *mut c_void, nargs: c_int, nresults: c_int) -> c_int;
}

type Translate = unsafe extern "C" fn(*const u8) -> *const u8;

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_print_mainerr(
    argv0: *const u8,
    msg: *const u8,
    arg: *const u8,
    detail: *const u8,
    stderr: *mut c_void,
    translate: Translate,
) {
    unsafe {
        let name = path_tail(argv0);
        signal_stop();
        fprintf(stderr, c"%s: %s".as_ptr().cast(), name, translate(msg));
        for part in [arg, detail] {
            if !part.is_null() {
                fprintf(stderr, c": \"%s\"".as_ptr().cast(), part);
            }
        }
        fprintf(stderr, translate(c"\nMore info with \"".as_ptr().cast()));
        fprintf(stderr, c"%s -h\"\n".as_ptr().cast(), name);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_mainerr(
    msg: *const u8,
    arg: *const u8,
    detail: *const u8,
    print: unsafe extern "C" fn(*const u8, *const u8, *const u8),
) -> ! {
    unsafe {
        print(msg, arg, detail);
        os_exit(1)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_version(info: *mut bool, didout: *mut bool) {
    unsafe {
        nlua_init(ptr::null_mut(), 0, -1);
        *info = true;
        list_version();
        msg_putchar(i32::from(b'\n'));
        *didout = false;
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_do_exrc_initialization(
    state: *mut c_void,
    globals: c_int,
    stderr: *mut c_void,
) {
    unsafe {
        lua_getfield(state, globals, c"require".as_ptr().cast());
        lua_pushstring(state, c"vim._core.exrc".as_ptr().cast());
        if nlua_pcall(state, 1, 0) != 0 {
            fprintf(
                stderr,
                c"%s\n".as_ptr().cast(),
                lua_tolstring(state, -1, ptr::null_mut()),
            );
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn reovim_ubsan_default_options() -> *const c_char {
    c"print_stacktrace=1".as_ptr()
}

#[unsafe(no_mangle)]
extern "C" fn reovim_asan_default_options() -> *const c_char {
    c"handle_abort=1,handle_sigill=1".as_ptr()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_usage(stdout: *mut c_void, translate: Translate) {
    unsafe {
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
            fprintf(stdout, translate(line.as_ptr().cast()));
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
            fprintf(stdout, translate(line.as_ptr().cast()));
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
            fprintf(stdout, translate(line.as_ptr().cast()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ffi::CStr;

    #[test]
    fn sanitizer_options_are_nul_terminated() {
        unsafe {
            assert_eq!(
                CStr::from_ptr(reovim_ubsan_default_options()),
                c"print_stacktrace=1"
            );
            assert_eq!(
                CStr::from_ptr(reovim_asan_default_options()),
                c"handle_abort=1,handle_sigill=1"
            );
        }
    }
}
