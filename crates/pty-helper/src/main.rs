//! Minimal controlling-terminal (`TIOCSCTTY`) exec helper for macOS `posix_spawn` PTY startup.
//!
//! Invoked by `reovim-features::os_pty::spawn` inside a freshly created `POSIX_SPAWN_SETSID`
//! session with fd 0/1/2 already dup2'd to the slave PTY and cwd/envp/signals already configured:
//! `rvim-pty-helper <program> <argv0> [argv1...]`
//!
//! Acquires fd 0 as the session's controlling terminal (`/dev/tty`), replaces itself with
//! `<program>` via `execvp` (preserving `argv[0]`, `environ`, and relative `PATH` semantics
//! identically to `forkpty` + `reovim_init_child`), and exits `122` on exec failure.

#[cfg(unix)]
fn main() {
    use core::ffi::{c_int, c_ulong};
    use reovim_base::libc_ext::{_exit, execvp, ioctl};
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    #[cfg(target_os = "macos")]
    const TIOCSCTTY: c_ulong = 0x2000_7461;
    #[cfg(target_os = "linux")]
    const TIOCSCTTY: c_ulong = 0x540E;

    let mut raw_args = std::env::args_os();
    let _helper = raw_args.next();
    let Some(program_os) = raw_args.next() else {
        // SAFETY: `_exit` terminates the child immediately without running atexit handlers.
        unsafe { _exit(122) };
    };
    let Ok(program) = CString::new(program_os.as_bytes()) else {
        // SAFETY: `_exit` terminates the child immediately without running atexit handlers.
        unsafe { _exit(122) };
    };
    let mut c_args: Vec<CString> = Vec::new();
    for arg in raw_args {
        let Ok(cs) = CString::new(arg.as_bytes()) else {
            // SAFETY: `_exit` terminates the child immediately without running atexit handlers.
            unsafe { _exit(122) };
        };
        c_args.push(cs);
    }
    if c_args.is_empty() {
        c_args.push(program.clone());
    }
    let mut ptrs: Vec<*mut u8> = Vec::with_capacity(c_args.len() + 1);
    for cs in &c_args {
        ptrs.push(cs.as_ptr().cast_mut().cast());
    }
    ptrs.push(core::ptr::null_mut());

    // SAFETY: fd 0 is the slave PTY opened by `posix_spawn_file_actions_addopen` inside a fresh
    // session (`POSIX_SPAWN_SETSID`), `program` is a valid NUL-terminated C string, and `ptrs` is
    // a NULL-terminated array of valid C strings.
    unsafe {
        let _ = ioctl(0, TIOCSCTTY, 0 as c_int);
        execvp(program.as_ptr().cast(), ptrs.as_mut_ptr());
        _exit(122);
    }
}

#[cfg(not(unix))]
fn main() {
    std::process::exit(122);
}
