//! Minimal controlling-terminal (`TIOCSCTTY`) exec helper for macOS `posix_spawn` PTY startup.
//!
//! Invoked by `reovim-features::os_pty::spawn` inside a freshly created `POSIX_SPAWN_SETSID`
//! session with fd 0/1/2 already dup2'd to the slave PTY and cwd/envp/signals already configured:
//! `rvim-pty-helper <program> <argv0> [argv1...]`
//!
//! Acquires fd 0 as the session's controlling terminal (`/dev/tty`), replaces itself with
//! `<program>` via `execvp` (preserving `argv[0]`, `environ`, and relative `PATH` semantics
//! identically to `forkpty` + `reovim_init_child`), and exits `122` on exec failure.

/// Whether the other side of the terminal at descriptor 0 is closed.
#[cfg(unix)]
fn hung_up() -> bool {
    /// `struct pollfd`: the descriptor, the events to wait for, and those that are there.
    #[repr(C)]
    struct PollFd(i32, i16, i16);
    const POLLIN: i16 = 1;
    const POLLHUP: i16 = 0x10;
    // macOS says nothing of a terminal that no event is asked of.
    let mut fd = PollFd(0, POLLIN, 0);
    // SAFETY: One record is lent for the call, which does not wait.
    let ready = unsafe { reovim_base::libc_ext::poll((&raw mut fd).cast(), 1, 0) };
    ready > 0 && fd.2 & POLLHUP != 0
}

#[cfg(unix)]
fn main() {
    use core::ffi::{c_int, c_ulong};
    use reovim_base::libc_ext::{_exit, execvp, getpid, ioctl, kill};
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    #[cfg(target_os = "macos")]
    const TIOCSCTTY: c_ulong = 0x2000_7461;
    #[cfg(target_os = "linux")]
    const TIOCSCTTY: c_ulong = 0x540E;

    const SIGHUP: i32 = 1;

    let mut raw_args = std::env::args_os();
    let _helper = raw_args.next();
    let Some(program_os) = raw_args.next() else {
        _exit(122);
    };
    let Ok(program) = CString::new(program_os.as_bytes()) else {
        _exit(122);
    };
    let mut c_args: Vec<CString> = Vec::new();
    for arg in raw_args {
        let Ok(cs) = CString::new(arg.as_bytes()) else {
            _exit(122);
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
    }
    // The editor closes its side to end the process. When that was before the terminal belonged to this session,
    // nobody got the SIGHUP, which the parent has set to its default action.
    if hung_up() {
        kill(getpid(), SIGHUP);
    }
    // SAFETY: as above.
    unsafe {
        execvp(program.as_ptr().cast(), ptrs.as_mut_ptr());
        _exit(122);
    }
}

#[cfg(not(unix))]
fn main() {
    std::process::exit(122);
}
