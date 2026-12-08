//! Windows ConPTY process lifetime, pipe connections and completion notification.
use super::args::{reovim_build_cmd_line, reovim_build_env_block, utf8_to_utf16};
use crate::runtime_rs::uv::legacy;
use crate::{
    allocation::{xfree, xmalloc},
    event::{
        libuv_proc::init_proc_object,
        libuv_proc_host,
        loop_state::{read, reovim_event_loop_loop_schedule_fast, write},
        multiqueue::Event,
        proc_host, rstream_host, runtime, stream_host,
    },
    os_win_conpty::{
        reovim_os_conpty_free, reovim_os_conpty_init, reovim_os_conpty_set_size,
        reovim_os_conpty_spawn, reovim_os_has_conpty_working,
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

pub(super) type Handle = *mut c_void;
#[repr(C)]
pub(super) struct Layout {
    pub(super) size: usize,
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) conpty: usize,
    pub(super) finish_wait: usize,
    pub(super) process: usize,
    pub(super) connect_size: usize,
    pub(super) connect_handle: usize,
    pub(super) uv_once: i32,
    pub(super) unavailable: i32,
}
use super::retired::reovim_win_pty;

use crate::runtime_rs::uv::error::UvError;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
    fn GetProcessId(handle: Handle) -> u32;
    fn RegisterWaitForSingleObject(
        wait: *mut Handle,
        object: Handle,
        cb: unsafe extern "system" fn(Handle, u8),
        context: Handle,
        time: u32,
        flags: u32,
    ) -> i32;
    fn UnregisterWaitEx(wait: Handle, event: Handle) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    fn TerminateProcess(handle: Handle, status: u32) -> i32;
    fn GetExitCodeProcess(handle: Handle, exit: *mut u32) -> i32;
}

pub(crate) unsafe extern "C" fn reovim_pty_proc_init(p: Handle, loop_: Handle, data: Handle) {
    unsafe {
        let l = &reovim_win_pty;
        init_proc_object(
            p,
            loop_,
            data,
            l.size,
            proc_host::PTY_KIND,
            proc_host::native_host(),
        );
        write(p, l.width, 80u16);
        write(p, l.height, 24u16);
    }
}
unsafe extern "C" fn reovim_pty_proc_terminate_cb(p: Handle, _unused: u8) {
    unsafe {
        // The Windows wait callback runs on a different thread from the editor.
        let mut event = Event {
            handler: Some(reovim_pty_proc_finish),
            argv: [ptr::null_mut(); 10],
        };
        event.argv[0] = p;
        reovim_event_loop_loop_schedule_fast(
            read(p, proc_host::LOOP),
            event,
            runtime::native_host(),
        );
    }
}
unsafe extern "system" fn notify(data: Handle, unused: u8) {
    unsafe {
        reovim_pty_proc_terminate_cb(data, unused);
    }
}
unsafe extern "C" fn reovim_pty_proc_finish(argv: *mut Handle) {
    unsafe {
        let p = *argv;
        let mut code = 0;
        GetExitCodeProcess(read(p, reovim_win_pty.process), &mut code);
        let signal: i32 = read(p, proc_host::EXIT_SIGNAL);
        write(
            p,
            proc_host::STATUS,
            if signal != 0 {
                128 + signal
            } else {
                code as i32
            },
        );
        let cb: unsafe extern "C" fn(Handle) = read(p, proc_host::INTERNAL_EXIT_CB);
        cb(p);
    }
}
pub(crate) fn handle_win_pty_connect_complete(req: Handle, status: i32) {
    // SAFETY: `req` is a live `uv_connect_t*` callback handle on the editor thread.
    unsafe {
        debug_assert_eq!(status, 0);
        write(
            req,
            reovim_win_pty.connect_handle,
            ptr::null_mut::<c_void>(),
        );
    }
}
fn run_once(p: Handle) {
    // SAFETY: `p` is a live `PtyProcess*` with an initialized libuv loop pointer.
    unsafe {
        let loop_ = read::<Handle>(p, proc_host::LOOP);
        legacy::run_loop(legacy::raw_loop(loop_), reovim_win_pty.uv_once);
    }
}
unsafe extern "C" fn reovim_pty_proc_close_console(stream: Handle, _data: Handle) {
    unsafe {
        let l = &reovim_win_pty;
        let p: Handle = read(stream, stream_host::INTERNAL_DATA);
        let conpty: Handle = read(p, l.conpty);
        if conpty.is_null() {
            return;
        }
        let output = p.byte_add(proc_host::OUT);
        if read::<usize>(output, rstream_host::NUM_BYTES) == 0 {
            TerminateProcess(read(p, l.process), 0);
        }
        let closed = super::close::close_and_drain(conpty, || {
            if read::<bool>(output, rstream_host::DID_EOF) {
                return false;
            }
            run_once(p);
            true
        });
        if !closed {
            // stream_close_handle closes the output pipe as soon as this callback returns.
            // Its ordinary on_proc_stream_close callback owns the stream's process reference.
            write(
                stream,
                stream_host::INTERNAL_CLOSE_CB,
                release_after_pipe_close as unsafe extern "C" fn(Handle, Handle),
            );
            return;
        }
        write(p, l.conpty, ptr::null_mut::<c_void>());
    }
}
unsafe extern "C" fn release_after_pipe_close(stream: Handle, p: Handle) {
    unsafe {
        let slot = &mut *p.byte_add(reovim_win_pty.conpty).cast::<Handle>();
        super::close::finish_after_pipe_close(slot);
        crate::event::proc::reovim_event_proc_on_proc_stream_close(
            stream,
            p,
            proc_host::native_host(),
        );
    }
}

struct Startup {
    conpty: Handle,
    process: Handle,
    names: [*mut u8; 2],
    connects: [Handle; 2],
    cmd: *mut u16,
    cwd: *mut u16,
    env: *mut u16,
}
impl Default for Startup {
    fn default() -> Self {
        Self {
            conpty: ptr::null_mut(),
            process: ptr::null_mut(),
            names: [ptr::null_mut(); 2],
            connects: [ptr::null_mut(); 2],
            cmd: ptr::null_mut(),
            cwd: ptr::null_mut(),
            env: ptr::null_mut(),
        }
    }
}
fn connect(p: Handle, s: &mut Startup) {
    // SAFETY: `p` is a live `PtyProcess*` and `s.names` holds valid named-pipe C strings.
    unsafe {
        let l = &reovim_win_pty;
        for (i, offset) in [proc_host::INPUT, proc_host::OUT].into_iter().enumerate() {
            let stream = p.byte_add(offset);
            if !read::<bool>(stream, stream_host::CLOSED) {
                let req = xmalloc(l.connect_size);
                s.connects[i] = req;
                legacy::connect_pipe(
                    req,
                    stream.byte_add(stream_host::UV),
                    s.names[i],
                    legacy::win_pty_connect_complete,
                );
            }
        }
    }
}
fn drain_connects(p: Handle, s: &Startup) {
    // SAFETY: `p` is a live `PtyProcess*` and `s.connects` holds valid `uv_connect_t*` entries.
    unsafe {
        while s
            .connects
            .iter()
            .any(|&r| !r.is_null() && !read::<Handle>(r, reovim_win_pty.connect_handle).is_null())
        {
            run_once(p);
        }
    }
}
fn spawn(p: Handle, s: &mut Startup) -> Result<(), (Option<&'static CStr>, i32)> {
    // SAFETY: `p` is a live `PtyProcess*` on the editor main thread.
    unsafe {
        let l = &reovim_win_pty;
        let argv: *mut *mut u8 = read(p, proc_host::ARGV);
        if !reovim_os_has_conpty_working() {
            return Err((None, l.unavailable));
        }
        let [input, output] = &mut s.names;
        s.conpty = reovim_os_conpty_init(input, output, read(p, l.width), read(p, l.height));
        if s.conpty.is_null() {
            return Err((None, l.unavailable));
        }
        connect(p, s);
        let cwd: *const u8 = read(p, libuv_proc_host::PROC_CWD);
        if !cwd.is_null() {
            let code = utf8_to_utf16(cwd, -1, &mut s.cwd);
            if code != 0 {
                return Err((Some(c"utf8_to_utf16(proc->cwd) failed"), code));
            }
        }
        let code = reovim_build_cmd_line(
            argv,
            &mut s.cmd,
            libuv_proc_host::reovim_libuv_is_cmd((*argv).cast()),
        );
        if code != 0 {
            return Err((Some(c"build_cmd_line failed"), code));
        }
        let env: Handle = read(p, libuv_proc_host::PROC_ENV);
        if !env.is_null() {
            let code = reovim_build_env_block(env, &mut s.env);
            if code != 0 {
                return Err((Some(c"build_env_block failed"), code));
            }
        }
        if !reovim_os_conpty_spawn(s.conpty, &mut s.process, ptr::null(), s.cmd, s.cwd, s.env) {
            return Err((Some(c"os_conpty_spawn failed"), GetLastError() as i32));
        }
        write(p, proc_host::PID, GetProcessId(s.process) as i32);
        if RegisterWaitForSingleObject(
            p.byte_add(l.finish_wait).cast(),
            s.process,
            notify,
            p,
            u32::MAX,
            8,
        ) == 0
        {
            std::process::abort();
        }
        Ok(())
    }
}
pub unsafe extern "C" fn reovim_pty_proc_spawn(p: Handle) -> i32 {
    unsafe {
        let l = &reovim_win_pty;
        let mut startup = Startup::default();
        let result = spawn(p, &mut startup);
        // Submitted pipe requests retain these buffers until their callbacks run.
        drain_connects(p, &startup);
        let status = match result {
            Ok(()) => {
                write(
                    p.byte_add(proc_host::OUT),
                    stream_host::BEFORE_CLOSE_CB,
                    reovim_pty_proc_close_console as unsafe extern "C" fn(Handle, Handle),
                );
                write(p, l.conpty, startup.conpty);
                write(p, l.process, startup.process);
                0
            }
            Err((message, code)) => {
                let argv: *mut *mut u8 = read(p, proc_host::ARGV);
                crate::logging::log_fmt(
                    4,
                    ptr::null(),
                    c"pty_proc_spawn",
                    line!(),
                    true,
                    format_args!(
                        "pty_proc_spawn({}): {}: error code: {code}",
                        crate::logging::cstr_lossy(*argv),
                        message.map_or("(null)".into(), CStr::to_string_lossy),
                    ),
                );
                let status = UvError::from_sys_error(code).0;
                reovim_os_conpty_free(startup.conpty);
                if !startup.process.is_null() {
                    CloseHandle(startup.process);
                }
                status
            }
        };
        for p in startup
            .connects
            .into_iter()
            .chain(startup.names.map(|p| p.cast()))
            .chain([startup.cwd.cast(), startup.cmd.cast(), startup.env.cast()])
        {
            xfree(p);
        }
        status
    }
}
pub(crate) fn reovim_pty_proc_tty_name(_p: Handle) -> *const u8 {
    c"?".as_ptr().cast()
}
pub unsafe extern "C" fn reovim_pty_proc_resize(p: Handle, w: u16, h: u16) {
    unsafe {
        reovim_os_conpty_set_size(read(p, reovim_win_pty.conpty), w, h);
    }
}
pub(crate) fn reovim_pty_proc_resume(_p: Handle) {}
pub unsafe extern "C" fn reovim_pty_proc_flush_master(_p: Handle) {}
pub(crate) fn reovim_pty_proc_close_master(_p: Handle) {}
pub unsafe extern "C" fn reovim_pty_proc_teardown(_loop: Handle) {}
pub unsafe extern "C" fn reovim_pty_proc_close(p: Handle) {
    unsafe {
        let l = &reovim_win_pty;
        let wait: Handle = read(p, l.finish_wait);
        if !wait.is_null() {
            UnregisterWaitEx(wait, ptr::null_mut());
            write(p, l.finish_wait, ptr::null_mut::<c_void>());
        }
        let process: Handle = read(p, l.process);
        if !process.is_null() {
            CloseHandle(process);
            write(p, l.process, ptr::null_mut::<c_void>());
        }
        if let Some(cb) =
            read::<Option<unsafe extern "C" fn(Handle)>>(p, proc_host::INTERNAL_CLOSE_CB)
        {
            cb(p);
        }
    }
}
