//! Synchronous libuv process lifetime and stream collection for shell commands.
use super::{command::MAXPATHL, display, io};
use crate::{
    allocation::xmemdupz,
    event::{
        libuv_proc, libuv_proc_host, loop_state, multiqueue as q, proc as child, proc_host,
        rstream, runtime, stream_host, wstream,
    },
    message as msg,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OutputMode {
    Ignore,
    Collect,
    Forward,
}

struct Request<'a> {
    argv: *mut *mut u8,
    input: &'a [u8],
    output: OutputMode,
    silent: bool,
}
use crate::runtime_rs::uv::error::UvError;
type Reader = unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut c_void, bool) -> usize;
unsafe extern "C" fn collect(
    _: *mut c_void,
    data: *const u8,
    count: usize,
    buf: *mut c_void,
    _: bool,
) -> usize {
    if count == 0 {
        return 0;
    }
    // SAFETY: `buf` points to the live `Vec<u8>` owned by `run`, and `data` has `count` readable bytes.
    unsafe {
        let out = &mut *buf.cast::<Vec<u8>>();
        out.extend_from_slice(core::slice::from_raw_parts(data, count));
    }
    count
}
unsafe extern "C" fn forward(
    stream: *mut c_void,
    data: *const u8,
    count: usize,
    _: *mut c_void,
    eof: bool,
) -> usize {
    if count == 0 {
        return 0;
    }
    // SAFETY: `stream` is a live rstream with `FD` and `data` is readable for `count` bytes.
    let (fd, bytes) = unsafe {
        (
            stream.byte_add(stream_host::FD).cast::<i32>().read(),
            core::slice::from_raw_parts(data, count),
        )
    };
    display::reovim_out_data_cb(fd, bytes, eof)
}
unsafe extern "C" fn write_done(stream: *mut c_void, _: *mut c_void, status: i32) {
    io::reovim_shell_write_cb(stream, status);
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

fn start_streams(proc: &mut LibuvProcStorage, r: &Request<'_>, buf: *mut Vec<u8>) -> bool {
    let has_input = !r.input.is_empty();
    let proc_ptr = proc.as_mut_ptr();
    // SAFETY: `proc_ptr` points to live `OBJECT_SIZE` storage for a spawned child process, and `buf` outlives stream callbacks until `wait` completes.
    unsafe {
        let _h = proc_host::native_host();
        let input = proc_ptr.byte_add(crate::event::proc_host::INPUT);
        if has_input {
            wstream::reovim_event_wstream_wstream_init(input, 0);
        }
        let cb: Option<Reader> = match r.output {
            OutputMode::Forward => Some(forward),
            OutputMode::Collect => Some(collect),
            OutputMode::Ignore => None,
        };
        for offset in [crate::event::proc_host::OUT, crate::event::proc_host::ERR] {
            let stream = proc_ptr.byte_add(offset);
            rstream::reovim_event_rstream_rstream_init(stream);
            rstream::reovim_event_rstream_rstream_start(stream, cb, buf.cast());
        }
        if has_input {
            let data = wstream::reovim_event_wstream_wstream_new_buffer(
                r.input.as_ptr().cast_mut().cast(),
                r.input.len(),
                1,
                None,
            );
            if wstream::reovim_event_wstream_wstream_write(input, data) != 0 {
                child::reovim_event_proc_proc_stop(proc_ptr);
                return false;
            }
            wstream::reovim_event_wstream_wstream_set_write_cb(input, write_done, ptr::null_mut());
        }
        true
    }
}

fn wait(proc: &mut LibuvProcStorage, r: &Request<'_>) -> i32 {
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
        let code = child::reovim_event_proc_proc_wait(proc_ptr, -1, ptr::null_mut());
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
fn run(r: &Request<'_>, proc: &mut LibuvProcStorage) -> (i32, Vec<u8>) {
    let has_input = !r.input.is_empty();
    let mut buf: Vec<u8> = Vec::new();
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
            (&raw mut buf).cast(),
        );
        let queue = *proc_host::proc_hf::main_loop()
            .byte_add(runtime::LOOP_EVENTS)
            .cast::<*mut q::Queue>();
        let events = q::reovim_multiqueue_new_child(queue);
        proc_ptr
            .byte_add(crate::event::proc_host::EVENTS)
            .cast::<*mut q::Queue>()
            .write(events);
        proc_ptr
            .byte_add(crate::event::proc_host::ARGV)
            .cast::<*mut *mut u8>()
            .write(r.argv);
        let status = child::reovim_event_proc_proc_spawn(proc_ptr, has_input, true, true);
        let code = if status != 0 {
            loop_state::reovim_event_loop_loop_poll_events(proc_host::proc_hf::main_loop(), 0);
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
        } else if !start_streams(proc, r, &raw mut buf) {
            -1
        } else {
            let code = wait(proc, r);
            debug_assert!(q::reovim_multiqueue_empty(events));
            code
        };
        q::reovim_multiqueue_free(events);
        (code, buf)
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
    input: &[u8],
    output: OutputMode,
    silent: bool,
) -> (i32, Vec<u8>) {
    #[cfg(windows)]
    let windows = windows::prepare();
    display::reovim_out_data_decide_throttle(0);
    display::reovim_out_data_ring_clear();
    let r = Request {
        argv,
        input,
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
            &[]
        } else {
            core::slice::from_raw_parts(input, len)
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
                xmemdupz(buf.as_ptr().cast(), buf.len()).cast()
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
