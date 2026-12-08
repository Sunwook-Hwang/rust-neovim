//! Synchronous libuv process lifetime and stream collection for shell commands.
use super::{
    command::{MAXPATHL, reovim_text_gettext},
    display, io,
};
use crate::{
    allocation::xmemdupz,
    event::{
        libuv_proc, libuv_proc_host, loop_state, multiqueue as q, proc as child, proc_host,
        rstream, runtime, stream_host, wstream,
    },
    message as msg,
    text::reovim_text_strlcpy,
};
use core::{ffi::c_void, ptr};

struct Request {
    argv: *mut *mut u8,
    input: *const u8,
    len: usize,
    output: *mut *mut u8,
    nread: *mut usize,
    silent: bool,
    forward: bool,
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
    // SAFETY: Caller passes a valid libuv `stream` pointer and gettext string literal is NUL-terminated.
    unsafe {
        let message = reovim_text_gettext(
            c"E5677: Error writing input to shell-command: %s"
                .as_ptr()
                .cast(),
        );
        io::reovim_shell_write_cb(stream, status, message);
    }
}

fn start_streams(proc: *mut c_void, r: &Request, buf: *mut Vec<u8>, has_input: bool) -> bool {
    // SAFETY: `proc` points to a live spawned child process struct and `buf` outlives stream callbacks until `wait` completes.
    unsafe {
        let _h = proc_host::native_host();
        let input = proc.byte_add(crate::event::proc_host::INPUT);
        if has_input {
            wstream::reovim_event_wstream_wstream_init(input, 0);
        }
        let cb: Option<Reader> = if r.forward {
            Some(forward)
        } else if !r.output.is_null() {
            Some(collect)
        } else {
            None
        };
        for offset in [crate::event::proc_host::OUT, crate::event::proc_host::ERR] {
            let stream = proc.byte_add(offset);
            rstream::reovim_event_rstream_rstream_init(stream);
            rstream::reovim_event_rstream_rstream_start(stream, cb, buf.cast());
        }
        if has_input {
            let data = wstream::reovim_event_wstream_wstream_new_buffer(
                r.input.cast_mut().cast(),
                r.len,
                1,
                None,
            );
            if wstream::reovim_event_wstream_wstream_write(input, data) != 0 {
                child::reovim_event_proc_proc_stop(proc);
                return false;
            }
            wstream::reovim_event_wstream_wstream_set_write_cb(input, write_done, ptr::null_mut());
        }
        true
    }
}

fn wait(proc: *mut c_void, r: &Request) -> i32 {
    // SAFETY: `proc` is a live running child process.
    unsafe {
        crate::upcalls_l6_ui::reovim_upcall_l6u_busy_start();
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        if r.forward {
            msg::reovim_msg_sb_eol();
            msg::reovim_msg_start();
            *crate::startup::globals_retired::msg_no_more
                .get()
                .cast::<bool>() = true;
            reovim_base::editor_globals::set_lines_left(-1);
        }
        let code = child::reovim_event_proc_proc_wait(proc, -1, ptr::null_mut());
        if !*crate::startup::globals_retired::got_int
            .get()
            .cast_const()
            .cast::<bool>()
            && display::reovim_out_data_decide_throttle(0)
        {
            display::reovim_out_data_ring_flush();
        }
        if r.forward {
            *crate::startup::globals_retired::no_wait_return
                .get()
                .cast::<i32>() += 1;
            msg::reovim_msg_end();
            *crate::startup::globals_retired::no_wait_return
                .get()
                .cast::<i32>() -= 1;
            *crate::startup::globals_retired::msg_no_more
                .get()
                .cast::<bool>() = false;
        }
        crate::upcalls_l6_ui::reovim_upcall_l6u_busy_stop();
        code
    }
}
fn run(r: &Request, proc: *mut c_void) -> i32 {
    // SAFETY: `proc` points to `OBJECT_SIZE` bytes of aligned storage and `r.argv`/`r.input` follow `Request` contract.
    unsafe {
        let _h = proc_host::native_host();
        let _runtime = runtime::native_host();
        let has_input = !r.input.is_null() && r.len > 0;
        let mut buf: Vec<u8> = Vec::new();
        let mut program = vec![0u8; MAXPATHL];
        reovim_text_strlcpy(program.as_mut_ptr(), *r.argv, MAXPATHL);
        libuv_proc::reovim_event_libuv_proc_init(
            proc,
            proc_host::proc_hf::main_loop(),
            (&raw mut buf).cast(),
        );
        let queue = *proc_host::proc_hf::main_loop()
            .byte_add(runtime::LOOP_EVENTS)
            .cast::<*mut q::Queue>();
        let events = q::reovim_multiqueue_new_child(queue);
        proc.byte_add(crate::event::proc_host::EVENTS)
            .cast::<*mut q::Queue>()
            .write(events);
        proc.byte_add(crate::event::proc_host::ARGV)
            .cast::<*mut *mut u8>()
            .write(r.argv);
        let status = child::reovim_event_proc_proc_spawn(proc, has_input, true, true);
        let code = if status != 0 {
            loop_state::reovim_event_loop_loop_poll_events(proc_host::proc_hf::main_loop(), 0);
            if !r.silent {
                msg::reovim_msg_puts(reovim_text_gettext(
                    c"\nshell failed to start: ".as_ptr().cast(),
                ));
                msg::reovim_msg_outtrans(UvError(status).message_ptr(), 0, false);
                msg::reovim_msg_puts(c": ".as_ptr().cast());
                msg::reovim_msg_outtrans(program.as_ptr(), 0, false);
                msg::reovim_msg_putchar(10);
            }
            -1
        } else if !start_streams(proc, r, &raw mut buf, has_input) {
            -1
        } else {
            let code = wait(proc, r);
            if !r.output.is_null() {
                *r.nread = buf.len();
                if buf.is_empty() {
                    *r.output = ptr::null_mut();
                } else {
                    *r.output = xmemdupz(buf.as_ptr().cast(), buf.len()).cast();
                }
            }
            debug_assert!(q::reovim_multiqueue_empty(events));
            code
        };
        q::reovim_multiqueue_free(events);
        code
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
pub(super) fn reovim_do_os_system(
    argv: *mut *mut u8,
    input: *const u8,
    len: usize,
    output: *mut *mut u8,
    nread: *mut usize,
    silent: bool,
    forward: bool,
) -> i32 {
    // SAFETY: Caller passes valid `argv`, optional `input[..len]`, and optional writable `output`/`nread`.
    unsafe {
        #[cfg(windows)]
        let windows = windows::prepare();
        display::reovim_out_data_decide_throttle(0);
        display::reovim_out_data_ring_clear();
        if !nread.is_null() {
            *nread = 0;
        }
        let r = Request {
            argv,
            input,
            len,
            output,
            nread,
            silent,
            forward,
        };
        let mut storage = vec![0u128; libuv_proc_host::OBJECT_SIZE.div_ceil(16)];
        let code = run(&r, storage.as_mut_ptr().cast());
        #[cfg(windows)]
        windows::restore(windows);
        code
    }
}
pub unsafe extern "C" fn reovim_os_system(
    argv: *mut *mut u8,
    input: *const u8,
    len: usize,
    output: *mut *mut u8,
    nread: *mut usize,
) -> i32 {
    reovim_do_os_system(argv, input, len, output, nread, true, false)
}

/// # Safety
/// Retains Neovim's `os_system` C entry point contract.
pub use self::reovim_os_system as entry_os_system;
