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
use reovim_base::libc_ext::{_exit, POLL_ONE, PollFd, getpid, ioctl, kill, poll_one};

/// Makes the terminal at descriptor 0 that of this session; false when its other side is closed already.
#[cfg(unix)]
fn take_terminal() -> bool {
    const POLLIN: i16 = 1;
    const POLLHUP: i16 = 0x10;
    #[cfg(target_os = "macos")]
    const TIOCSCTTY: core::ffi::c_ulong = 0x2000_7461;
    #[cfg(target_os = "linux")]
    const TIOCSCTTY: core::ffi::c_ulong = 0x540E;
    // SAFETY: `TIOCSCTTY` takes an integer argument (`0`) and acquires fd 0 as the controlling terminal.
    let _ = unsafe { ioctl(0, TIOCSCTTY, 0i32) };
    // macOS says nothing of a terminal that no event is asked of.
    let mut fd = PollFd {
        fd: 0,
        events: POLLIN,
        revents: 0,
    };
    let ready = poll_one(&mut fd, POLL_ONE, 0);
    ready <= 0 || fd.revents & POLLHUP == 0
}

#[cfg(unix)]
fn main() {
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    const SIGHUP: i32 = 1;

    let mut raw_args = std::env::args_os();
    let _helper = raw_args.next();
    let Some(program) = raw_args.next() else {
        _exit(122);
    };
    let mut cmd = Command::new(&program);
    if let Some(argv0) = raw_args.next() {
        cmd.arg0(argv0);
        cmd.args(raw_args);
    }

    // The editor closes its side to end the process. When that was before the terminal belonged to this session,
    // nobody got the SIGHUP, which the parent has set to its default action.
    if !take_terminal() {
        kill(getpid(), SIGHUP);
    }
    let _ = cmd.exec();
    _exit(122);
}

#[cfg(not(unix))]
fn main() {
    std::process::exit(122);
}
