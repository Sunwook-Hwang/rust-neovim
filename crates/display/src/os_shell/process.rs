//! Synchronous libuv process lifetime and stream collection for shell commands.
use super::{command::MAXPATHL, display, io};
use crate::{
    event::{
        libuv_proc, libuv_proc_host, loop_state, multiqueue::Queue, proc as child, proc_host,
        runtime, stream::StreamId,
    },
    message as msg,
};
use core::{
    cell::RefCell,
    ffi::{CStr, c_void},
    ptr,
};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OutputMode {
    Ignore,
    Collect,
    Forward,
}

struct Request {
    argv: *mut *mut u8,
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

struct LibuvProcStorage {
    words: Vec<u128>,
}

impl LibuvProcStorage {
    fn new() -> Self {
        Self {
            words: vec![0u128; libuv_proc_host::OBJECT_SIZE.div_ceil(16)],
        }
    }

    fn as_mut_ptr(&mut self) -> *mut c_void {
        self.words.as_mut_ptr().cast()
    }
}

/// The stream of a process whose id stands at `offset` of it.
fn stream_of(proc: &LibuvProcStorage, offset: usize) -> Option<StreamId> {
    let word = proc.words.get(offset / 16)?.to_ne_bytes();
    let bits = word[offset % 16..].first_chunk::<8>()?;
    StreamId::from_bits(u64::from_ne_bytes(*bits))
}

fn start_streams(proc: &mut LibuvProcStorage, r: &Request, buf: &Rc<RefCell<Vec<u8>>>) -> bool {
    for (fd, offset) in [(1, proc_host::OUT), (2, proc_host::ERR)] {
        let Some(stream) = stream_of(proc, offset) else {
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
    if let Some(input) = stream_of(proc, proc_host::INPUT) {
        if input.write(r.input.clone()) != 0 {
            // SAFETY: a spawned process in the storage that its caller keeps until it ended.
            unsafe { child::reovim_event_proc_proc_stop(proc.as_mut_ptr()) };
            return false;
        }
        input.on_written(move |status| io::reovim_shell_write_cb(input, status));
    }
    true
}

fn wait(proc: &mut LibuvProcStorage, r: &Request) -> i32 {
    let forward = r.output == OutputMode::Forward;
    let proc_ptr = proc.as_mut_ptr();
    // SAFETY: `proc_ptr` is a live running child process.
    unsafe {
        crate::upcalls_l6_ui::reovim_upcall_l6u_busy_start();
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        if forward {
            msg::reovim_msg_sb_eol();
            msg::reovim_msg_start();
            reovim_base::editor_globals::set_msg_no_more(true);
            reovim_base::editor_globals::set_lines_left(-1);
        }
        let code = child::reovim_event_proc_proc_wait(proc_ptr, -1, None);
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
}
fn run(r: &Request, proc: &mut LibuvProcStorage) -> (i32, Vec<u8>) {
    let has_input = !r.input.is_empty();
    let buf = Rc::new(RefCell::new(Vec::new()));
    let mut program = vec![0u8; MAXPATHL];
    let proc_ptr = proc.as_mut_ptr();
    // SAFETY: `proc_ptr` points to `OBJECT_SIZE` bytes of aligned storage and `r.argv` is a non-empty NULL-terminated argv array.
    unsafe {
        let _h = proc_host::native_host();
        let _runtime = runtime::native_host();
        reovim_base::text::strlcpy_bytes(&mut program, CStr::from_ptr((*r.argv).cast()).to_bytes());
        libuv_proc::reovim_event_libuv_proc_init(
            proc_ptr,
            proc_host::proc_hf::main_loop(),
            ptr::null_mut(),
        );
        let events = loop_state::main_events().map(Queue::child);
        proc_ptr
            .byte_add(crate::event::proc_host::EVENTS)
            .cast::<Option<Queue>>()
            .write(events);
        proc_ptr
            .byte_add(crate::event::proc_host::ARGV)
            .cast::<*mut *mut u8>()
            .write(r.argv);
        let status = child::reovim_event_proc_proc_spawn(proc_ptr, has_input, true, true);
        let code = if status != 0 {
            loop_state::poll_main_loop(0);
            if !r.silent {
                crate::message::msg_puts_bytes(b"\nshell failed to start: ");
                crate::message::msg_outtrans_bytes(
                    core::ffi::CStr::from_ptr(UvError(status).message_ptr().cast()).to_bytes(),
                    0,
                    false,
                );
                crate::message::msg_puts_bytes(b": ");
                crate::message::msg_outtrans_bytes(
                    CStr::from_bytes_until_nul(&program)
                        .unwrap_or(c"")
                        .to_bytes(),
                    0,
                    false,
                );
                msg::reovim_msg_putchar(10);
            }
            -1
        } else if !start_streams(proc, r, &buf) {
            -1
        } else {
            let code = wait(proc, r);
            debug_assert!(events.is_none_or(Queue::is_empty));
            code
        };
        if let Some(events) = events {
            events.free();
        }
        (code, buf.take())
    }
}
#[cfg(windows)]
mod windows {
    use crate::environment::{reovim_os_getenv, reovim_os_setenv, reovim_restore_env_var};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetConsoleOutputCP() -> u32;
        fn GetConsoleCP() -> u32;
        fn SetConsoleOutputCP(cp: u32) -> i32;
        fn SetConsoleCP(cp: u32) -> i32;
    }
    const NAME: &core::ffi::CStr = c"NoDefaultCurrentDirectoryInExePath";
    pub(super) fn prepare() -> (*mut u8, u32, u32) {
        // SAFETY: Queries/updates Windows console codepage and env var on the main thread.
        unsafe {
            let key = NAME.as_ptr().cast();
            let old = reovim_os_getenv(key);
            reovim_os_setenv(key, c"1".as_ptr().cast(), 1);
            let output = GetConsoleOutputCP();
            let input = GetConsoleCP();
            SetConsoleOutputCP(65001);
            SetConsoleCP(65001);
            (old, output, input)
        }
    }
    pub(super) fn restore((old, output, input): (*mut u8, u32, u32)) {
        // SAFETY: Restores Windows console codepage and env var saved by `prepare`.
        unsafe {
            reovim_restore_env_var(NAME.as_ptr().cast(), old, true);
            SetConsoleOutputCP(output);
            SetConsoleCP(input);
        }
    }
}
pub(super) fn run_system(
    argv: *mut *mut u8,
    input: Vec<u8>,
    output: OutputMode,
    silent: bool,
) -> (i32, Vec<u8>) {
    #[cfg(windows)]
    let windows = windows::prepare();
    display::reovim_out_data_decide_throttle(0);
    display::reovim_out_data_ring_clear();
    let r = Request {
        argv,
        input: Rc::new(input),
        output,
        silent,
    };
    let mut storage = LibuvProcStorage::new();
    let result = run(&r, &mut storage);
    #[cfg(windows)]
    windows::restore(windows);
    result
}
pub unsafe extern "C" fn reovim_os_system(
    argv: *mut *mut u8,
    input: *const u8,
    len: usize,
    output: *mut *mut u8,
    nread: *mut usize,
) -> i32 {
    // SAFETY: Caller passes valid `argv`, optional `input[..len]`, and optional writable `output`/`nread`.
    unsafe {
        let input_slice = if input.is_null() || len == 0 {
            Vec::new()
        } else {
            core::slice::from_raw_parts(input, len).to_vec()
        };
        if !nread.is_null() {
            *nread = 0;
        }
        let mode = if output.is_null() {
            OutputMode::Ignore
        } else {
            OutputMode::Collect
        };
        let (code, buf) = run_system(argv, input_slice, mode, true);
        if !output.is_null() {
            *nread = buf.len();
            *output = if buf.is_empty() {
                ptr::null_mut()
            } else {
                crate::value::duplicate_bytes(&buf)
            };
        }
        code
    }
}

/// # Safety
/// Retains Neovim's `os_system` C entry point contract.
pub use self::reovim_os_system as entry_os_system;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libuv_proc_storage_has_required_size_and_alignment() {
        let mut storage = LibuvProcStorage::new();
        assert!(storage.words.len() * core::mem::size_of::<u128>() >= libuv_proc_host::OBJECT_SIZE);
        assert_eq!(storage.as_mut_ptr().addr() % 16, 0);
    }
}
