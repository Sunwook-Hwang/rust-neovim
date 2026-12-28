//! Synchronous libuv process lifetime and stream collection for shell commands.
use super::{command::MAXPATHL, display, io};
use crate::{
    event::{
        loop_state,
        multiqueue::Queue,
        proc::{self, ProcId, Start},
    },
    message as msg,
};
use core::{cell::RefCell, ffi::CStr, ptr};
use std::{ffi::CString, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OutputMode {
    Ignore,
    Collect,
    Forward,
}

struct Request {
    argv: Vec<CString>,
    input: Rc<Vec<u8>>,
    output: OutputMode,
    silent: bool,
}
use crate::runtime_rs::uv::error::UvError;
/// Shows the output of a command that comes in at `fd`.
fn forward(fd: i32, bytes: &[u8], eof: bool) -> usize {
    if bytes.is_empty() {
        return 0;
    }
    display::reovim_out_data_cb(fd, bytes, eof)
}

fn start_streams(process: ProcId, r: &Request, buf: &Rc<RefCell<Vec<u8>>>) -> bool {
    let [input, out, err] = proc::streams(Some(process));
    for (fd, stream) in [(1, out), (2, err)] {
        let Some(stream) = stream else {
            continue;
        };
        let buf = buf.clone();
        stream.start(match r.output {
            OutputMode::Forward => Some(Rc::new(move |bytes: &[u8], eof| forward(fd, bytes, eof))),
            OutputMode::Collect => Some(Rc::new(move |bytes: &[u8], _| {
                buf.borrow_mut().extend_from_slice(bytes);
                bytes.len()
            })),
            OutputMode::Ignore => None,
        });
    }
    if let Some(input) = input {
        if input.write(r.input.clone()) != 0 {
            // Its events are freed after this, so its end has to be seen here.
            proc::stop(Some(process));
            proc::wait(Some(process), -1, None);
            return false;
        }
        input.on_written(move |status| io::reovim_shell_write_cb(input, status));
    }
    true
}

fn wait(process: ProcId, r: &Request) -> i32 {
    let forward = r.output == OutputMode::Forward;
    crate::upcalls_l6_ui::reovim_upcall_l6u_busy_start();
    crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    if forward {
        msg::reovim_msg_sb_eol();
        msg::reovim_msg_start();
        reovim_base::editor_globals::set_msg_no_more(true);
        reovim_base::editor_globals::set_lines_left(-1);
    }
    let code = proc::wait(Some(process), -1, None);
    if !reovim_base::editor_globals::got_int() && display::reovim_out_data_decide_throttle(0) {
        display::reovim_out_data_ring_flush();
    }
    if forward {
        reovim_base::editor_globals::adjust_no_wait_return(1);
        msg::reovim_msg_end();
        reovim_base::editor_globals::adjust_no_wait_return(-1);
        reovim_base::editor_globals::set_msg_no_more(false);
    }
    crate::upcalls_l6_ui::reovim_upcall_l6u_busy_stop();
    code
}

fn report_failed_start(program: &CStr, status: i32) {
    let program = program.to_bytes();
    crate::message::msg_puts_bytes(b"\nshell failed to start: ");
    crate::message::msg_outtrans_bytes(UvError(status).text().to_bytes(), 0, false);
    crate::message::msg_puts_bytes(b": ");
    // The message has the name as a path buffer holds it.
    let shown = &program[..program.len().min(MAXPATHL - 1)];
    crate::message::msg_outtrans_bytes(shown, 0, false);
    msg::reovim_msg_putchar(10);
}

fn run(r: &mut Request) -> (i32, Vec<u8>) {
    let buf = Rc::new(RefCell::new(Vec::new()));
    let program = r.argv.first().cloned().unwrap_or_default();
    let events = loop_state::main_events().map(Queue::child);
    let started = ProcId::spawn(Start {
        argv: core::mem::take(&mut r.argv),
        events,
        input: !r.input.is_empty(),
        out: true,
        err: true,
        ..Start::default()
    });
    let code = match started {
        Err(status) => {
            loop_state::poll_main_loop(0);
            if !r.silent {
                report_failed_start(&program, status);
            }
            -1
        }
        Ok(process) => {
            let code = if start_streams(process, r, &buf) {
                wait(process, r)
            } else {
                -1
            };
            debug_assert!(events.is_none_or(Queue::is_empty));
            proc::forget(Some(process));
            code
        }
    };
    if let Some(events) = events {
        events.free();
    }
    (code, buf.take())
}
#[cfg(windows)]
mod windows {
    use crate::environment::access::{getenv_bytes, os_setenv, os_unsetenv};
    use std::ffi::CString;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetConsoleOutputCP() -> u32;
        fn GetConsoleCP() -> u32;
        fn SetConsoleOutputCP(cp: u32) -> i32;
        fn SetConsoleCP(cp: u32) -> i32;
    }
    const NAME: &core::ffi::CStr = c"NoDefaultCurrentDirectoryInExePath";
    pub(super) fn prepare() -> (Option<CString>, u32, u32) {
        let old = getenv_bytes(NAME).and_then(|value| CString::new(value).ok());
        os_setenv(NAME, c"1", true);
        // SAFETY: Queries/updates Windows console codepage and env var on the main thread.
        unsafe {
            let output = GetConsoleOutputCP();
            let input = GetConsoleCP();
            SetConsoleOutputCP(65001);
            SetConsoleCP(65001);
            (old, output, input)
        }
    }
    pub(super) fn restore((old, output, input): (Option<CString>, u32, u32)) {
        match old {
            Some(old) => os_setenv(NAME, &old, true),
            None => os_unsetenv(NAME),
        };
        // SAFETY: Restores the Windows console codepages saved by `prepare`.
        unsafe {
            SetConsoleOutputCP(output);
            SetConsoleCP(input);
        }
    }
}
pub(super) fn run_system(
    argv: Vec<CString>,
    input: Vec<u8>,
    output: OutputMode,
    silent: bool,
) -> (i32, Vec<u8>) {
    #[cfg(windows)]
    let windows = windows::prepare();
    display::reovim_out_data_decide_throttle(0);
    display::reovim_out_data_ring_clear();
    let mut r = Request {
        argv,
        input: Rc::new(input),
        output,
        silent,
    };
    let result = run(&mut r);
    #[cfg(windows)]
    windows::restore(windows);
    result
}
/// Runs `argv` with `input`; gives its exit status and all that it wrote.
pub fn os_system(argv: Vec<CString>, input: Vec<u8>) -> (i32, Vec<u8>) {
    run_system(argv, input, OutputMode::Collect, true)
}
