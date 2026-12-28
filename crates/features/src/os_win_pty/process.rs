//! Windows ConPTY process lifetime, pipe connections and completion notification.
use super::args::{build_cmd_line, build_env_block, utf8_to_utf16};
use crate::runtime_rs::uv::legacy;
use crate::{
    allocation::xfree,
    event::{
        loop_state::schedule_fast,
        proc::{ChildPid, ProcId, Pty, PtyStart, StartedPty},
    },
    os_win_conpty::{
        reovim_os_conpty_free, reovim_os_conpty_init, reovim_os_conpty_set_size,
        reovim_os_conpty_spawn, reovim_os_has_conpty_working,
    },
};
use core::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_void},
    ptr,
};
use std::{collections::BTreeMap, ffi::CString, rc::Rc};

pub(super) type Handle = *mut c_void;
const RUN_ONCE: i32 = 1;
const UNAVAILABLE: i32 = -4054;

/// The pseudo console of a process, and the system handles of both.
struct Console {
    conpty: Cell<Handle>,
    finish_wait: Cell<Handle>,
    process: Cell<Handle>,
}

thread_local! {
    /// The consoles whose process was not given back yet, for the notice of its end.
    static CONSOLES: RefCell<BTreeMap<ProcId, Rc<Console>>> = const { RefCell::new(BTreeMap::new()) };
}

struct WinPty {
    id: ProcId,
    console: Rc<Console>,
}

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

unsafe extern "system" fn notify(id: Handle, _unused: u8) {
    // The Windows wait callback runs on a different thread from the editor.
    let id = ProcId::from_bits(id.addr() as u64);
    schedule_fast(move || {
        if let Some(id) = id {
            finish(id);
        }
    });
}

fn finish(id: ProcId) {
    let Some(console) = CONSOLES.with_borrow(|consoles| consoles.get(&id).cloned()) else {
        return;
    };
    let mut code = 0;
    // SAFETY: The handle of the process is open as long as its console is in the table.
    unsafe { GetExitCodeProcess(console.process.get(), &mut code) };
    let signal = id.exit_signal();
    let status = if signal != 0 {
        128 + signal
    } else {
        code as i32
    };
    id.ended(Some(status));
}

fn run_once() {
    // SAFETY: The loop of the editor is live as long as there are processes.
    unsafe {
        let loop_ = crate::startup::globals_retired::main_loop.get().cast();
        legacy::run_loop(legacy::raw_loop(loop_), RUN_ONCE);
    }
}

/// Runs right before the output pipe of a pseudo console closes.
fn close_console(id: ProcId, console: Rc<Console>, output: crate::event::stream::StreamId) {
    let conpty = console.conpty.get();
    if conpty.is_null() {
        return;
    }
    if output.bytes_read() == 0 {
        // SAFETY: The handle of the process is open until its terminal is closed.
        unsafe { TerminateProcess(console.process.get(), 0) };
    }
    // SAFETY: The console is live, and it is given back once.
    let closed = unsafe {
        super::close::close_and_drain(conpty, || {
            if output.is_at_end() {
                return false;
            }
            run_once();
            true
        })
    };
    if !closed {
        // The output pipe closes as soon as this returns, and what runs then reports that to the process.
        output.on_closed(move || {
            let mut conpty = console.conpty.replace(ptr::null_mut());
            super::close::finish_after_pipe_close(&mut conpty);
            id.handle_closed();
        });
        return;
    }
    console.conpty.set(ptr::null_mut());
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
fn connect(start: &PtyStart<'_>, s: &mut Startup) {
    for (name, stream) in s.names.into_iter().zip([start.input, start.out]) {
        if let Some(stream) = stream {
            let connecting = s.connecting.clone();
            connecting.set(connecting.get() + 1);
            // SAFETY: The console gave the names of both pipes, which live until all are connected.
            let name = unsafe { CStr::from_ptr(name.cast()) };
            let status = stream.connect(name, move |status| {
                debug_assert_eq!(status, 0);
                connecting.set(connecting.get() - 1);
            });
            debug_assert_eq!(status, 0);
        }
    }
}
fn drain_connects(s: &Startup) {
    while s.connecting.get() != 0 {
        run_once();
    }
}
fn start_child(
    start: &PtyStart<'_>,
    s: &mut Startup,
) -> Result<Handle, (Option<&'static CStr>, i32)> {
    // SAFETY: The texts live for the calls, and what these give back belongs to `s`.
    unsafe {
        if !reovim_os_has_conpty_working() {
            return Err((None, UNAVAILABLE));
        }
        let [input, output] = &mut s.names;
        s.conpty = reovim_os_conpty_init(input, output, start.width, start.height);
        if s.conpty.is_null() {
            return Err((None, UNAVAILABLE));
        }
        connect(start, s);
        if let Some(cwd) = start.cwd {
            let code = utf8_to_utf16(cwd.as_ptr().cast(), -1, &mut s.cwd);
            if code != 0 {
                return Err((Some(c"utf8_to_utf16(proc->cwd) failed"), code));
            }
        }
        let mut argv = legacy::text_addresses(start.argv);
        s.cmd = match build_cmd_line(argv.as_mut_ptr().cast(), false) {
            Ok(cmd) => cmd,
            Err(code) => return Err((Some(c"build_cmd_line failed"), code)),
        };
        if let Some(env) = start.env {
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
        let mut wait = ptr::null_mut();
        let id = ptr::without_provenance_mut(start.id.to_bits() as usize);
        if RegisterWaitForSingleObject(&mut wait, s.process, notify, id, u32::MAX, 8) == 0 {
            std::process::abort();
        }
        Ok(wait)
    }
}
pub(crate) fn spawn_pty(start: &PtyStart<'_>) -> Result<StartedPty, i32> {
    let mut startup = Startup::default();
    let result = start_child(start, &mut startup);
    // Submitted pipe requests retain these buffers until their callbacks run.
    drain_connects(&startup);
    let result = match result {
        Ok(wait) => {
            let console = Rc::new(Console {
                conpty: Cell::new(startup.conpty),
                finish_wait: Cell::new(wait),
                process: Cell::new(startup.process),
            });
            let id = start.id;
            CONSOLES.with_borrow_mut(|consoles| consoles.insert(id, console.clone()));
            if let Some(output) = start.out {
                let console = console.clone();
                output.before_close(move || close_console(id, console, output));
            }
            // SAFETY: The handle of the new process is open.
            let pid = unsafe { GetProcessId(startup.process) } as i32;
            ChildPid::of_spawn(pid)
                .map(|child| (Box::new(WinPty { id, console }) as Box<dyn Pty>, child))
                .ok_or(UNAVAILABLE)
        }
        Err((message, code)) => {
            crate::logging::log_line(
                4,
                c"pty_proc_spawn",
                line!(),
                true,
                format_args!(
                    "pty_proc_spawn({}): {}: error code: {code}",
                    start
                        .argv
                        .first()
                        .map_or("".into(), |name| name.to_string_lossy()),
                    message.map_or("(null)".into(), CStr::to_string_lossy),
                ),
            );
            // SAFETY: Both belong to this start, which failed.
            unsafe {
                reovim_os_conpty_free(startup.conpty);
                if !startup.process.is_null() {
                    CloseHandle(startup.process);
                }
            }
            Err(UvError::from_sys_error(code).0)
        }
    };
    let names = startup.names.map(|p| p.cast());
    for p in names
        .into_iter()
        .chain([startup.cwd.cast(), startup.cmd.cast()])
    {
        // SAFETY: The buffers of this start, or null.
        unsafe { xfree(p) };
    }
    result
}

impl Pty for WinPty {
    fn resize(&self, width: u16, height: u16) {
        let conpty = self.console.conpty.get();
        if !conpty.is_null() {
            // SAFETY: The console is live until its cell is null.
            unsafe { reovim_os_conpty_set_size(conpty, width, height) };
        }
    }
    fn resume(&self, _child: ChildPid) {}
    fn flush_master(&self) {}
    fn close_master(&self) {}
    fn tty_name(&self) -> Option<CString> {
        None
    }
    fn close(&self, closed: Box<dyn FnOnce()>) {
        CONSOLES.with_borrow_mut(|consoles| consoles.remove(&self.id));
        let wait = self.console.finish_wait.replace(ptr::null_mut());
        let process = self.console.process.replace(ptr::null_mut());
        // SAFETY: Each handle is given back once.
        unsafe {
            if !wait.is_null() {
                UnregisterWaitEx(wait, ptr::null_mut());
            }
            if !process.is_null() {
                CloseHandle(process);
            }
        }
        closed();
    }
}
