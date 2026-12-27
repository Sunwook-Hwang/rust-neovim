//! Editor signal watchers, autocommands and ordered swap preservation.
#![allow(dead_code)]
use crate::event::{
    lifecycle::leave::reovim_preserve_exit, loop_state::fast_events, multiqueue::put_or_run,
};
use crate::runtime_rs::uv::signal::{self as uv, SignalId};
use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_autowrite_all;
use core::{
    cell::Cell,
    ffi::CStr,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

/// A signal that the loop listens to.
struct Watcher {
    uv: Cell<Option<SignalId>>,
    /// Whether it is started. A signal that came before the stop has no number any more when its turn comes.
    started: Cell<bool>,
}

thread_local! {
    static WATCHERS: [Watcher; 9] = const {
        [const {
            Watcher {
                uv: Cell::new(None),
                started: Cell::new(false),
            }
        }; 9]
    };
}

const PIPE: usize = 0;
const HUP: usize = 1;
const INT: usize = 2;
const QUIT: usize = 3;
const TERM: usize = 4;
const TSTP: usize = 5;
const PWR: usize = 6;
const USR1: usize = 7;
const WINCH: usize = 8;

#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const SIGNAL_NUMBERS: [i32; 9] = [13, 1, 2, 3, 15, 18, -1, 30, 28];
#[cfg(any(target_os = "linux", target_os = "android"))]
const SIGNAL_NUMBERS: [i32; 9] = [13, 1, 2, 3, 15, 20, 30, 10, 28];
#[cfg(windows)]
const SIGNAL_NUMBERS: [i32; 9] = [-1, 1, 2, -1, 15, -1, -1, -1, -1];

const IOSIZE: usize = 1025;
const VV_DYING: i32 = 29;
const EVENT_SIGNAL: i32 = 102;

const NAMES: [&CStr; 9] = [
    c"SIGPIPE",
    c"SIGHUP",
    c"SIGINT",
    c"SIGQUIT",
    c"SIGTERM",
    c"SIGTSTP",
    c"SIGPWR",
    c"SIGUSR1",
    c"SIGWINCH",
];

static REJECT_DEADLY: AtomicBool = AtomicBool::new(false);

/// Pure Safe Rust formatter for `"Nvim: Caught deadly signal '<name>'\n\0"` into `dst`.
fn format_deadly_signal_msg(dst: &mut [u8], name: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    for part in [
        b"Nvim: Caught deadly signal '".as_slice(),
        name,
        b"'\n".as_slice(),
    ] {
        let take = part.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&part[..take]);
        pos += take;
    }
    dst[pos] = 0;
    pos
}

#[cfg(not(windows))]
use crate::ffi::libc_ext::{pthread_sigmask, sigemptyset};
#[cfg(windows)]
use crate::os_win_console_retired::os_clear_hwnd;

fn for_each_watcher(mut visit: impl FnMut(usize, i32, &Watcher)) {
    WATCHERS.with(|watchers| {
        for (kind, (watcher, &number)) in watchers.iter().zip(&SIGNAL_NUMBERS).enumerate() {
            visit(kind, number, watcher);
        }
    });
}

/// The turn of a signal that came.
fn received(kind: usize, signum: i32) {
    let started = WATCHERS.with(|watchers| watchers[kind].started.get());
    on_signal(if started { signum } else { 0 });
}

#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const SIG_SETMASK: i32 = 3;
#[cfg(any(target_os = "linux", target_os = "android"))]
const SIG_SETMASK: i32 = 2;

fn unblock_signals() -> i32 {
    #[cfg(windows)]
    {
        0
    }
    #[cfg(not(windows))]
    // SAFETY: the mask is a local array larger than sigset_t, and pthread_sigmask with a null old-set pointer only reads it.
    unsafe {
        let mut mask = [0u64; 16];
        sigemptyset(mask.as_mut_ptr().cast());
        pthread_sigmask(SIG_SETMASK, mask.as_ptr().cast(), ptr::null_mut())
    }
}

pub extern "C" fn reovim_signal_init() {
    if unblock_signals() != 0 {
        crate::logging::log_line(
            4,
            c"signal_init",
            line!(),
            true,
            format_args!("Could not unblock signals, nvim might behave strangely."),
        );
    }
    for_each_watcher(|_, number, watcher| {
        if number >= 0 {
            watcher.uv.set(uv::signal_new().ok());
        }
    });
    signal_start();
}

pub use reovim_signal_init as signal_init;

pub extern "C" fn reovim_signal_teardown() {
    signal_stop();
    for_each_watcher(|_, _, watcher| {
        watcher.started.set(false);
        if let Some(signal) = watcher.uv.take() {
            uv::signal_close(signal);
        }
    });
}

pub use reovim_signal_teardown as signal_teardown;

pub extern "C" fn signal_start() {
    for_each_watcher(|kind, number, watcher| {
        if let Some(signal) = watcher.uv.get() {
            let started = uv::signal_start(signal, number, move |signum| {
                put_or_run(fast_events(), move || received(kind, signum));
            });
            watcher.started.set(started.is_ok());
        }
    });
}

pub extern "C" fn signal_stop() {
    for_each_watcher(|kind, _, watcher| {
        // The suspend watcher stays active until it is closed by teardown.
        if let Some(signal) = watcher.uv.get().filter(|_| kind != TSTP) {
            let _ = uv::signal_stop(signal);
            watcher.started.set(false);
        }
    });
}

pub fn reovim_signal_reject_deadly() {
    REJECT_DEADLY.store(true, Ordering::Relaxed);
}

pub extern "C" fn signal_reject_deadly() {
    reovim_signal_reject_deadly();
}

pub fn reovim_signal_accept_deadly() {
    REJECT_DEADLY.store(false, Ordering::Relaxed);
}

pub extern "C" fn signal_accept_deadly() {
    reovim_signal_accept_deadly();
}

fn kind(signum: i32) -> Option<usize> {
    SIGNAL_NUMBERS.iter().position(|&n| n >= 0 && n == signum)
}

fn signal_name(signum: i32) -> &'static CStr {
    kind(signum).map_or(c"Unknown", |i| NAMES[i])
}

fn deadly_signal(signum: i32) -> ! {
    // SAFETY: Fatal signal handler sets v:dying and exits on the editor thread.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr(VV_DYING, 1);
        reovim_base::editor_globals::set_v_dying(1);
        let name = signal_name(signum);
        crate::logging::log_line(
            2,
            c"deadly_signal",
            line!(),
            true,
            format_args!("got signal {signum} ({})", name.to_string_lossy()),
        );
        let io_buf = crate::startup::globals_retired::IObuff.get().cast::<u8>();
        let io_slice = core::slice::from_raw_parts_mut(io_buf, IOSIZE);
        format_deadly_signal_msg(io_slice, name.to_bytes());
        if reovim_base::option_values::AUTOWRITEALL.get()
            && signum != SIGNAL_NUMBERS[INT]
            && signum != SIGNAL_NUMBERS[TERM]
        {
            reovim_upcall_l4e_cmd_autowrite_all();
        }
        reovim_preserve_exit(io_buf.cast())
    }
}

fn on_signal(signum: i32) {
    debug_assert!(signum >= 0);
    match kind(signum) {
        Some(PWR) => {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            crate::storage::memline::native::ml_sync_all(0, 0, true);
        }
        Some(PIPE) => {}
        Some(TSTP) => {
            if reovim_base::option_values::AUTOWRITEALL.get() {
                reovim_upcall_l4e_cmd_autowrite_all();
            }
        }
        Some(k @ (HUP | INT | TERM | QUIT)) => {
            #[cfg(windows)]
            if k == HUP {
                os_clear_hwnd();
            }
            let _ = k;
            if !REJECT_DEADLY.load(Ordering::Relaxed) {
                deadly_signal(signum);
            }
        }
        Some(k @ (USR1 | WINCH)) => {
            if let Some(curbuf) = crate::value::window::host::curbuf_live() {
                crate::autocmd::fire(
                    crate::autocmd::AutoEvent::new(
                        EVENT_SIGNAL,
                        reovim_base::buffer_store::BufferNumber::of(curbuf),
                    )
                    .named(Some(NAMES[k]))
                    .file(crate::autocmd::AutoText::BufferName)
                    .forced(),
                );
            }
        }
        _ => {
            crate::logging::log_line(
                4,
                c"on_signal",
                line!(),
                true,
                format_args!("invalid signal: {signum}"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::format_deadly_signal_msg;

    #[test]
    fn format_deadly_signal_msg_formats_and_truncates() {
        let mut buf = [0xffu8; 64];
        let n = format_deadly_signal_msg(&mut buf, b"SIGTERM");
        assert_eq!(&buf[..n + 1], b"Nvim: Caught deadly signal 'SIGTERM'\n\0");

        let mut tiny = [0xffu8; 10];
        let n = format_deadly_signal_msg(&mut tiny, b"SIGHUP");
        assert_eq!(&tiny[..n + 1], b"Nvim: Cau\0");
    }

    #[test]
    fn deadly_signal_toggle_and_watcher_slots_are_safe() {
        super::reovim_signal_reject_deadly();
        assert!(super::REJECT_DEADLY.load(super::Ordering::Relaxed));
        super::reovim_signal_accept_deadly();
        assert!(!super::REJECT_DEADLY.load(super::Ordering::Relaxed));

        super::for_each_watcher(|_, _, watcher| {
            assert!(watcher.uv.get().is_none() && !watcher.started.get());
        });
    }
}
