//! Windows ConPTY process lifetime, pipe connections and completion notification.
use super::args::{reovim_build_cmd_line, reovim_build_env_block, utf8_to_utf16};
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xmalloc},
    event::{
        libuv_proc::init_proc_object,
        libuv_proc_host,
        loop_state::{read, reovim_event_loop_loop_schedule_fast, write},
        multiqueue::Event,
        proc_host, runtime,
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

type Handle = *mut c_void;
#[repr(C)]
struct Layout {
    size: usize,
    width: usize,
    height: usize,
    conpty: usize,
    finish_wait: usize,
    process: usize,
    connect_size: usize,
    connect_handle: usize,
    uv_once: i32,
    unavailable: i32,
}
unsafe extern "C" {
    static reovim_win_pty: Layout;
    static reovim_allocation_host: AllocationHost;
    fn uv_translate_sys_error(code: i32) -> i32;
    fn uv_pipe_connect(
        req: Handle,
        pipe: Handle,
        name: *const u8,
        cb: unsafe extern "C" fn(Handle, i32),
    );
    fn logmsg(
        level: i32,
        context: *const u8,
        function: *const u8,
        line: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
}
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_init(p: Handle, loop_: Handle, data: Handle) {
    unsafe {
        let l = &reovim_win_pty;
        let ph = proc_host::native_host();
        init_proc_object(p, loop_, data, l.size, ph.pty_kind, ph);
        write(p, l.width, 80u16);
        write(p, l.height, 24u16);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_terminate_cb(p: Handle, _unused: u8) {
    unsafe {
        // The Windows wait callback runs on a different thread from the editor.
        let mut event = Event {
            handler: Some(reovim_pty_proc_finish),
            argv: [ptr::null_mut(); 10],
        };
        event.argv[0] = p;
        reovim_event_loop_loop_schedule_fast(
            read(p, proc_host::native_host().loop_),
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_finish(argv: *mut Handle) {
    unsafe {
        let p = *argv;
        let ph = proc_host::native_host();
        let mut code = 0;
        GetExitCodeProcess(read(p, reovim_win_pty.process), &mut code);
        let signal: i32 = read(p, ph.exit_signal);
        write(
            p,
            ph.status,
            if signal != 0 {
                128 + signal
            } else {
                code as i32
            },
        );
        let cb: unsafe extern "C" fn(Handle) = read(p, ph.internal_exit_cb);
        cb(p);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_connect_cb(req: Handle, status: i32) {
    unsafe {
        debug_assert_eq!(status, 0);
        write(
            req,
            reovim_win_pty.connect_handle,
            ptr::null_mut::<c_void>(),
        );
    }
}
unsafe fn run_once(p: Handle) {
    unsafe {
        let uv = runtime::native_host();
        let loop_ = read::<Handle>(p, proc_host::native_host().loop_);
        (uv.run)(loop_.byte_add(uv.loop_uv), reovim_win_pty.uv_once);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_close_console(stream: Handle, _data: Handle) {
    unsafe {
        let l = &reovim_win_pty;
        let ph = proc_host::native_host();
        let rh = &*ph.read;
        let sh = &*rh.stream;
        let p: Handle = read(stream, sh.internal_data);
        let conpty: Handle = read(p, l.conpty);
        if conpty.is_null() {
            return;
        }
        let output = p.byte_add(ph.out);
        if read::<usize>(output, rh.num_bytes) == 0 {
            TerminateProcess(read(p, l.process), 0);
        }
        let closed = super::close::close_and_drain(conpty, || {
            if read::<bool>(output, rh.did_eof) {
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
                sh.internal_close_cb,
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
unsafe fn connect(p: Handle, s: &mut Startup) {
    unsafe {
        let ph = proc_host::native_host();
        let sh = &*(*ph.read).stream;
        let l = &reovim_win_pty;
        for (i, offset) in [ph.input, ph.out].into_iter().enumerate() {
            let stream = p.byte_add(offset);
            if !read::<bool>(stream, sh.closed) {
                let req = reovim_xmalloc(l.connect_size, &raw const reovim_allocation_host);
                s.connects[i] = req;
                uv_pipe_connect(
                    req,
                    stream.byte_add(sh.uv),
                    s.names[i],
                    reovim_pty_proc_connect_cb,
                );
            }
        }
    }
}
unsafe fn drain_connects(p: Handle, s: &Startup) {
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
unsafe fn spawn(p: Handle, s: &mut Startup) -> Result<(), (Option<&'static CStr>, i32)> {
    unsafe {
        let l = &reovim_win_pty;
        let uv = libuv_proc_host::native_host();
        let ph = proc_host::native_host();
        let argv: *mut *mut u8 = read(p, ph.argv);
        if !reovim_os_has_conpty_working() {
            return Err((None, l.unavailable));
        }
        let [input, output] = &mut s.names;
        s.conpty = reovim_os_conpty_init(input, output, read(p, l.width), read(p, l.height));
        if s.conpty.is_null() {
            return Err((None, l.unavailable));
        }
        connect(p, s);
        let cwd: *const u8 = read(p, uv.proc_cwd);
        if !cwd.is_null() {
            let code = utf8_to_utf16(cwd, -1, &mut s.cwd);
            if code != 0 {
                return Err((Some(c"utf8_to_utf16(proc->cwd) failed"), code));
            }
        }
        let code = reovim_build_cmd_line(argv, &mut s.cmd, (uv.is_cmd)((*argv).cast()));
        if code != 0 {
            return Err((Some(c"build_cmd_line failed"), code));
        }
        let env: Handle = read(p, uv.proc_env);
        if !env.is_null() {
            let code = reovim_build_env_block(env, &mut s.env);
            if code != 0 {
                return Err((Some(c"build_env_block failed"), code));
            }
        }
        if !reovim_os_conpty_spawn(s.conpty, &mut s.process, ptr::null(), s.cmd, s.cwd, s.env) {
            return Err((Some(c"os_conpty_spawn failed"), GetLastError() as i32));
        }
        write(p, ph.pid, GetProcessId(s.process) as i32);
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_spawn(p: Handle) -> i32 {
    unsafe {
        let l = &reovim_win_pty;
        let ph = proc_host::native_host();
        let mut startup = Startup::default();
        let result = spawn(p, &mut startup);
        // Submitted pipe requests retain these buffers until their callbacks run.
        drain_connects(p, &startup);
        let status = match result {
            Ok(()) => {
                let sh = &*(*ph.read).stream;
                write(
                    p.byte_add(ph.out),
                    sh.before_close_cb,
                    reovim_pty_proc_close_console as unsafe extern "C" fn(Handle, Handle),
                );
                write(p, l.conpty, startup.conpty);
                write(p, l.process, startup.process);
                0
            }
            Err((message, code)) => {
                let argv: *mut *mut u8 = read(p, ph.argv);
                logmsg(
                    4,
                    ptr::null(),
                    c"pty_proc_spawn".as_ptr().cast(),
                    line!() as i32,
                    true,
                    c"pty_proc_spawn(%s): %s: error code: %d".as_ptr().cast(),
                    *argv,
                    message.map_or(ptr::null(), CStr::as_ptr),
                    code,
                );
                let status = uv_translate_sys_error(code);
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
            reovim_xfree(p, &raw const reovim_allocation_host);
        }
        status
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_tty_name(_p: Handle) -> *const u8 {
    c"?".as_ptr().cast()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_resize(p: Handle, w: u16, h: u16) {
    unsafe {
        reovim_os_conpty_set_size(read(p, reovim_win_pty.conpty), w, h);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_resume(_p: Handle) {}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_flush_master(_p: Handle) {}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_close_master(_p: Handle) {}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_teardown(_loop: Handle) {}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_pty_proc_close(p: Handle) {
    unsafe {
        let l = &reovim_win_pty;
        let ph = proc_host::native_host();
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
        if let Some(cb) = read::<Option<unsafe extern "C" fn(Handle)>>(p, ph.internal_close_cb) {
            cb(p);
        }
    }
}
