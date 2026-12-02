//! Synchronous libuv process lifetime and stream collection for shell commands.
use super::{
    command::{MAXPATHL, free, reovim_message_core_host, reovim_text_gettext},
    display, io,
};
use crate::{
    allocation::xrealloc,
    decoration::NativeVec,
    event::{
        libuv_proc, libuv_proc_host, loop_state, multiqueue as q, proc as child, proc_host,
        rstream, runtime, wstream,
    },
    message as msg,
    text::reovim_text_strlcpy,
};
use core::{ffi::c_void, mem, ptr};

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
    unsafe { io::reovim_system_data_cb(data, count, buf.cast()) }
}
unsafe extern "C" fn forward(
    stream: *mut c_void,
    data: *const u8,
    count: usize,
    _: *mut c_void,
    eof: bool,
) -> usize {
    unsafe { display::reovim_out_data_cb(stream, data, count, eof) }
}
unsafe extern "C" fn write_done(stream: *mut c_void, _: *mut c_void, status: i32) {
    unsafe {
        let message = reovim_text_gettext(
            c"E5677: Error writing input to shell-command: %s"
                .as_ptr()
                .cast(),
        );
        io::reovim_shell_write_cb(stream, status, message);
    }
}

unsafe fn start_streams(
    proc: *mut c_void,
    r: &Request,
    buf: *mut NativeVec<u8>,
    has_input: bool,
) -> bool {
    unsafe {
        let h = proc_host::native_host();
        let input = proc.byte_add(crate::event::proc_host::INPUT);
        let w = &crate::event::libuv_proc::retired::reovim_wstream_host;
        if has_input {
            wstream::reovim_event_wstream_wstream_init(input, 0, w);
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
            rstream::reovim_event_rstream_rstream_init(stream, proc_host::proc_hf::read());
            rstream::reovim_event_rstream_rstream_start(
                stream,
                cb,
                buf.cast(),
                proc_host::proc_hf::read(),
            );
        }
        if has_input {
            let data = wstream::reovim_event_wstream_wstream_new_buffer(
                r.input.cast_mut().cast(),
                r.len,
                1,
                None,
                w,
            );
            if wstream::reovim_event_wstream_wstream_write(input, data, w) != 0 {
                child::reovim_event_proc_proc_stop(proc, h);
                return false;
            }
            wstream::reovim_event_wstream_wstream_set_write_cb(
                input,
                write_done,
                ptr::null_mut(),
                w,
            );
        }
        true
    }
}

unsafe fn wait(proc: *mut c_void, r: &Request, buf: &mut NativeVec<u8>) -> i32 {
    unsafe {
        let m = &reovim_message_core_host;
        crate::upcalls_l6_ui::reovim_upcall_l6u_busy_start();
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        if r.forward {
            msg::reovim_msg_sb_eol(m);
            msg::reovim_msg_start(m);
            *(&raw mut crate::startup::globals_retired::msg_no_more).cast::<bool>() = true;
            *(&raw mut crate::startup::globals_retired::lines_left).cast::<i32>() = -1;
        }
        let code =
            child::reovim_event_proc_proc_wait(proc, -1, ptr::null_mut(), proc_host::native_host());
        if !*(&raw const crate::startup::globals_retired::got_int).cast::<bool>()
            && display::reovim_out_data_decide_throttle(0)
        {
            display::reovim_out_data_ring(ptr::null(), usize::MAX);
        }
        if r.forward {
            *(&raw mut crate::startup::globals_retired::no_wait_return).cast::<i32>() += 1;
            msg::reovim_msg_end(m);
            *(&raw mut crate::startup::globals_retired::no_wait_return).cast::<i32>() -= 1;
            *(&raw mut crate::startup::globals_retired::msg_no_more).cast::<bool>() = false;
        }
        crate::upcalls_l6_ui::reovim_upcall_l6u_busy_stop();
        if !r.output.is_null() {
            *r.nread = buf.size;
            if buf.size == 0 {
                *r.output = ptr::null_mut();
                free(buf.items);
            } else {
                if buf.size == buf.capacity {
                    buf.capacity *= 2;
                    buf.items = xrealloc(buf.items.cast(), buf.capacity).cast();
                }
                *buf.items.add(buf.size) = 0;
                *r.output = buf.items;
            }
        }
        code
    }
}
unsafe extern "C" fn run(context: *mut c_void, proc: *mut c_void) -> i32 {
    unsafe {
        let r = &*context.cast::<Request>();
        let h = proc_host::native_host();
        let runtime = runtime::native_host();
        let has_input = !r.input.is_null() && r.len > 0;
        let mut buf: NativeVec<u8> = mem::zeroed();
        let mut program = vec![0u8; MAXPATHL];
        reovim_text_strlcpy(program.as_mut_ptr(), *r.argv, MAXPATHL);
        libuv_proc::reovim_event_libuv_proc_init(
            proc,
            proc_host::proc_hf::main_loop(),
            (&raw mut buf).cast(),
            libuv_proc_host::native_host(),
        );
        let queue = *proc_host::proc_hf::main_loop()
            .byte_add(runtime::LOOP_EVENTS)
            .cast::<*mut q::Queue>();
        let events = q::reovim_multiqueue_new_child(queue, runtime::runtime_hf::allocation());
        proc.byte_add(crate::event::proc_host::EVENTS)
            .cast::<*mut q::Queue>()
            .write(events);
        proc.byte_add(crate::event::proc_host::ARGV)
            .cast::<*mut *mut u8>()
            .write(r.argv);
        let status = child::reovim_event_proc_proc_spawn(proc, has_input, true, true, h);
        let code = if status != 0 {
            loop_state::reovim_event_loop_loop_poll_events(
                proc_host::proc_hf::main_loop(),
                0,
                runtime,
            );
            if !r.silent {
                let m = &reovim_message_core_host;
                msg::reovim_msg_puts(
                    reovim_text_gettext(c"\nshell failed to start: ".as_ptr().cast()),
                    m,
                );
                msg::reovim_msg_outtrans(UvError(status).message_ptr(), 0, false, m);
                msg::reovim_msg_puts(c": ".as_ptr().cast(), m);
                msg::reovim_msg_outtrans(program.as_ptr(), 0, false, m);
                msg::reovim_msg_putchar(10, m);
            }
            -1
        } else if !start_streams(proc, r, &mut buf, has_input) {
            -1
        } else {
            let code = wait(proc, r, &mut buf);
            debug_assert!(q::reovim_multiqueue_empty(
                events,
                runtime::runtime_hf::allocation()
            ));
            code
        };
        q::reovim_multiqueue_free(events, runtime::runtime_hf::allocation());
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
    pub(super) unsafe fn prepare() -> (*mut u8, u32, u32) {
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
    pub(super) unsafe fn restore((old, output, input): (*mut u8, u32, u32)) {
        unsafe {
            reovim_restore_env_var(NAME.as_ptr().cast(), old, true);
            SetConsoleOutputCP(output);
            SetConsoleCP(input);
        }
    }
}
pub(super) unsafe extern "C" fn reovim_do_os_system(
    argv: *mut *mut u8,
    input: *const u8,
    len: usize,
    output: *mut *mut u8,
    nread: *mut usize,
    silent: bool,
    forward: bool,
) -> i32 {
    unsafe {
        #[cfg(windows)]
        let windows = windows::prepare();
        display::reovim_out_data_decide_throttle(0);
        display::reovim_out_data_ring(ptr::null(), 0);
        if !nread.is_null() {
            *nread = 0;
        }
        let mut r = Request {
            argv,
            input,
            len,
            output,
            nread,
            silent,
            forward,
        };
        let mut storage = vec![0u128; libuv_proc_host::OBJECT_SIZE.div_ceil(16)];
        let code = run((&raw mut r).cast(), storage.as_mut_ptr().cast());
        #[cfg(windows)]
        windows::restore(windows);
        code
    }
}
unsafe extern "C" fn reovim_os_system(
    argv: *mut *mut u8,
    input: *const u8,
    len: usize,
    output: *mut *mut u8,
    nread: *mut usize,
) -> i32 {
    unsafe { reovim_do_os_system(argv, input, len, output, nread, true, false) }
}

/// # Safety
/// Retains Neovim's `os_system` C entry point contract.
pub unsafe extern "C" fn entry_os_system(
    argv: *mut *mut u8,
    input: *const u8,
    len: usize,
    output: *mut *mut u8,
    nread: *mut usize,
) -> i32 {
    unsafe { reovim_os_system(argv, input, len, output, nread) }
}
