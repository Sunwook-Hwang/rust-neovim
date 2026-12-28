//! Windows ConPTY process lifetime, pipe connections and completion notification.
use super::args::{build_cmd_line, build_env_block, utf8_to_wide_nul};
use crate::{
    event::{
        loop_state::schedule_fast,
        proc::{ChildPid, ProcId, Pty, PtyStart, StartedPty},
    },
    os_win_conpty::{ConPty, OwnedProcessHandle, reovim_os_has_conpty_working},
    runtime_rs::uv::{
        error::UvError,
        main_loop::{self, RunMode},
    },
};
use core::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_void},
    ptr::{self, NonNull},
};
use std::{collections::BTreeMap, ffi::CString, rc::Rc};

pub(super) type Handle = *mut c_void;
const UNAVAILABLE: i32 = -4054;

#[repr(transparent)]
struct NullPtr(*mut c_void);

const NULL_PTR: NullPtr = NullPtr(ptr::null_mut());

/// Linear Win32 thread-pool wait handle registered by `RegisterWaitForSingleObject`.
#[repr(transparent)]
struct RawRegisteredWait(NonNull<c_void>);

/// RAII owner for a registered Win32 process wait; unregisters before `Console.process` drops.
struct RegisteredWait(Option<RawRegisteredWait>);

impl Drop for RegisteredWait {
    fn drop(&mut self) {
        if let Some(wait) = self.0.take() {
            let _ = UnregisterWaitEx(wait, NULL_PTR);
        }
    }
}

/// The pseudo console of a process, and the system handles of both.
struct Console {
    conpty: RefCell<Option<ConPty>>,
    finish_wait: Cell<Option<RegisteredWait>>,
    process: RefCell<Option<OwnedProcessHandle>>,
}

thread_local! {
    /// The consoles whose process was not given back yet, for the notice of its end.
    static CONSOLES: RefCell<BTreeMap<ProcId, Rc<Console>>> = const { RefCell::new(BTreeMap::new()) };
}

struct WinPty {
    id: ProcId,
    console: Rc<Console>,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn RegisterWaitForSingleObject(
        wait: &mut Option<RawRegisteredWait>,
        object: Handle,
        cb: unsafe extern "system" fn(Handle, u8),
        context: Handle,
        time: u32,
        flags: u32,
    ) -> i32;
    safe fn UnregisterWaitEx(wait: RawRegisteredWait, event: NullPtr) -> i32;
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
    let code = console
        .process
        .borrow()
        .as_ref()
        .map_or(0, OwnedProcessHandle::exit_code);
    let signal = id.exit_signal();
    let status = if signal != 0 {
        128 + signal
    } else {
        code as i32
    };
    id.ended(Some(status));
}

fn run_once() {
    main_loop::run(RunMode::Once);
}

/// Runs right before the output pipe of a pseudo console closes.
fn close_console(id: ProcId, console: Rc<Console>, output: crate::event::stream::StreamId) {
    let Some(conpty) = console.conpty.borrow_mut().take() else {
        return;
    };
    if output.bytes_read() == 0
        && let Some(process) = console.process.borrow().as_ref()
    {
        process.terminate(0);
    }
    if let Err(conpty) = super::close::close_and_drain(conpty, || {
        if output.is_at_end() {
            return false;
        }
        run_once();
        true
    }) {
        // The output pipe closes as soon as this returns, and what runs then reports that to the process.
        output.on_closed(move || {
            drop(conpty);
            id.handle_closed();
        });
    }
}

#[derive(Default)]
struct Startup {
    conpty: Option<ConPty>,
    process: Option<OwnedProcessHandle>,
    names: [Option<CString>; 2],
    /// How many pipes are not connected yet.
    connecting: Rc<Cell<usize>>,
}

fn connect(start: &PtyStart<'_>, s: &mut Startup) {
    for (name, stream) in s.names.iter().zip([start.input, start.out]) {
        if let (Some(name), Some(stream)) = (name.as_deref(), stream) {
            let connecting = s.connecting.clone();
            connecting.set(connecting.get() + 1);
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
) -> Result<RegisteredWait, (Option<&'static CStr>, i32)> {
    if !reovim_os_has_conpty_working() {
        return Err((None, UNAVAILABLE));
    }
    let Some((conpty, in_name, out_name)) = ConPty::new(start.width, start.height) else {
        return Err((None, UNAVAILABLE));
    };
    s.conpty = Some(conpty);
    s.names = [Some(in_name), Some(out_name)];
    connect(start, s);
    let cwd = start.cwd.map(|c| utf8_to_wide_nul(c.to_bytes()));
    let mut cmd = build_cmd_line(start.argv, false);
    let mut env = start.env.map(build_env_block);
    let process = s
        .conpty
        .as_mut()
        .expect("conpty initialized")
        .spawn(&mut cmd, cwd.as_deref(), env.as_deref_mut())
        .map_err(|code| (Some(c"os_conpty_spawn failed"), code as i32))?;
    let mut wait: Option<RawRegisteredWait> = None;
    let id = ptr::without_provenance_mut(start.id.to_bits() as usize);
    // SAFETY: `process.as_raw()` is an open process handle whose lifetime extends until
    // `RegisteredWait` drops in `WinPty::close` (before `process` drops); `notify` decodes the
    // `ProcId` bits in `id`.
    if unsafe { RegisterWaitForSingleObject(&mut wait, process.as_raw(), notify, id, u32::MAX, 8) }
        == 0
    {
        std::process::abort();
    }
    s.process = Some(process);
    Ok(RegisteredWait(wait))
}

pub(crate) fn spawn_pty(start: &PtyStart<'_>) -> Result<StartedPty, i32> {
    let mut startup = Startup::default();
    let result = start_child(start, &mut startup);
    // Submitted pipe requests retain these buffers until their callbacks run.
    drain_connects(&startup);
    match result {
        Ok(wait) => {
            let process = startup.process.take().expect("spawn succeeded");
            let pid = process.pid() as i32;
            let console = Rc::new(Console {
                conpty: RefCell::new(startup.conpty.take()),
                finish_wait: Cell::new(Some(wait)),
                process: RefCell::new(Some(process)),
            });
            let id = start.id;
            CONSOLES.with_borrow_mut(|consoles| consoles.insert(id, console.clone()));
            if let Some(output) = start.out {
                let console = console.clone();
                output.before_close(move || close_console(id, console, output));
            }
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
            Err(UvError::from_sys_error(code).0)
        }
    }
}

impl Pty for WinPty {
    fn resize(&self, width: u16, height: u16) {
        if let Some(conpty) = self.console.conpty.borrow().as_ref() {
            conpty.set_size(width, height);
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
        drop(self.console.finish_wait.take());
        drop(self.console.process.borrow_mut().take());
        closed();
    }
}
