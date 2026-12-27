//! Windows ConPTY process lifetime, pipe connections and completion notification.
use super::args::{build_cmd_line, build_env_block, utf8_to_utf16};
use crate::runtime_rs::uv::legacy;
use crate::{
    allocation::{xfree, xmalloc},
    event::{
        libuv_proc::init_proc_object,
        libuv_proc_host,
        loop_state::{read, schedule_fast, write},
        proc_host, runtime,
        stream::StreamId,
    },
    os_win_conpty::{
        reovim_os_conpty_free, reovim_os_conpty_init, reovim_os_conpty_set_size,
        reovim_os_conpty_spawn, reovim_os_has_conpty_working,
    },
};
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    ptr,
};
use std::rc::Rc;

pub(super) type Handle = *mut c_void;
#[repr(C)]
pub(super) struct Layout {
    pub(super) size: usize,
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) conpty: usize,
    pub(super) finish_wait: usize,
    pub(super) process: usize,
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
unsafe extern "system" fn notify(p: Handle, _unused: u8) {
    // The Windows wait callback runs on a different thread from the editor.
    let ended = Ended(p);
    // SAFETY: The process lives until its exit was reported.
    schedule_fast(move || unsafe { reovim_pty_proc_finish(ended) });
}
/// A process that ended.
struct Ended(Handle);
// SAFETY: Only the thread of the editor looks at the process.
unsafe impl Send for Ended {}
/// # Safety
/// The process is live, and this is the thread of the editor.
unsafe fn reovim_pty_proc_finish(ended: Ended) {
    // SAFETY: As above.
    unsafe {
        let p = ended.0;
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
fn run_once(p: Handle) {
    // SAFETY: `p` is a live `PtyProcess*` with an initialized libuv loop pointer.
    unsafe {
        let loop_ = read::<Handle>(p, proc_host::LOOP);
        legacy::run_loop(legacy::raw_loop(loop_), reovim_win_pty.uv_once);
    }
}
/// Runs right before the output pipe of a pseudo console closes.
///
/// # Safety
/// `p` is a live `PtyProcess`, and `output` its output.
unsafe fn close_console(p: Handle, output: StreamId) {
    // SAFETY: as above.
    unsafe {
        let l = &reovim_win_pty;
        let conpty: Handle = read(p, l.conpty);
        if conpty.is_null() {
            return;
        }
        if output.bytes_read() == 0 {
            TerminateProcess(read(p, l.process), 0);
        }
        let closed = super::close::close_and_drain(conpty, || {
            if output.is_at_end() {
                return false;
            }
            run_once(p);
            true
        });
        if !closed {
            // The output pipe closes as soon as this returns. What runs then owns the reference that the
            // stream has to the process.
            output.on_closed(move || {
                // SAFETY: that reference kept the process until here.
                unsafe {
                    let slot = &mut *p.byte_add(reovim_win_pty.conpty).cast::<Handle>();
                    super::close::finish_after_pipe_close(slot);
                    crate::event::proc::reovim_event_proc_decref(p);
                }
            });
            return;
        }
        write(p, l.conpty, ptr::null_mut::<c_void>());
    }
}

struct Startup {
    conpty: Handle,
    process: Handle,
    names: [*mut u8; 2],
    /// How many pipes are not connected yet.
    connecting: Rc<Cell<usize>>,
    cmd: *mut u16,
    cwd: *mut u16,
    env: Option<Vec<u16>>,
}
impl Default for Startup {
    fn default() -> Self {
        Self {
            conpty: ptr::null_mut(),
            process: ptr::null_mut(),
            names: [ptr::null_mut(); 2],
            connecting: Rc::default(),
            cmd: ptr::null_mut(),
            cwd: ptr::null_mut(),
            env: None,
        }
    }
}
fn connect(p: Handle, s: &mut Startup) {
    // SAFETY: `p` is a live `PtyProcess*` and `s.names` holds valid named-pipe C strings.
    unsafe {
        for (i, offset) in [proc_host::INPUT, proc_host::OUT].into_iter().enumerate() {
            if let Some(stream) = read::<Option<StreamId>>(p, offset) {
                let connecting = s.connecting.clone();
                connecting.set(connecting.get() + 1);
                let status = stream.connect(CStr::from_ptr(s.names[i].cast()), move |status| {
                    debug_assert_eq!(status, 0);
                    connecting.set(connecting.get() - 1);
                });
                debug_assert_eq!(status, 0);
            }
        }
    }
}
fn drain_connects(p: Handle, s: &Startup) {
    while s.connecting.get() != 0 {
        run_once(p);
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
        s.cmd = match build_cmd_line(argv, libuv_proc_host::reovim_libuv_is_cmd((*argv).cast())) {
            Ok(cmd) => cmd,
            Err(code) => return Err((Some(c"build_cmd_line failed"), code)),
        };
        let env: Handle = read(p, libuv_proc_host::PROC_ENV);
        if !env.is_null() {
            s.env = match build_env_block(env) {
                Ok(block) => Some(block),
                Err(code) => return Err((Some(c"build_env_block failed"), code)),
            };
        }
        if !reovim_os_conpty_spawn(
            s.conpty,
            &mut s.process,
            ptr::null(),
            s.cmd,
            s.cwd,
            s.env.as_mut().map_or(ptr::null_mut(), Vec::as_mut_ptr),
        ) {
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
                if let Some(output) = read::<Option<StreamId>>(p, proc_host::OUT) {
                    output.before_close(move || close_console(p, output));
                }
                write(p, l.conpty, startup.conpty);
                write(p, l.process, startup.process);
                0
            }
            Err((message, code)) => {
                let argv: *mut *mut u8 = read(p, proc_host::ARGV);
                crate::logging::log_line(
                    4,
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
            .names
            .map(|p| p.cast())
            .into_iter()
            .chain([startup.cwd.cast(), startup.cmd.cast()])
        {
            xfree(p);
        }
        status
    }
}
pub(crate) fn reovim_pty_proc_tty_name(_p: Handle) -> *const u8 {
    c"?".as_ptr().cast()
}
pub(crate) fn pty_proc_resize_internal(p: Handle, w: u16, h: u16) {
    unsafe {
        reovim_os_conpty_set_size(read(p, reovim_win_pty.conpty), w, h);
    }
}
pub(crate) fn reovim_pty_proc_resume(_p: Handle) {}
pub extern "C" fn reovim_pty_proc_flush_master(_p: Handle) {}
pub(crate) fn reovim_pty_proc_close_master(_p: Handle) {}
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
