//! Editor signal watchers, autocommands and ordered swap preservation.
#![allow(dead_code)]
use crate::event::{
    lifecycle::leave::reovim_preserve_exit,
    runtime::native_host,
    watchers::{
        reovim_event_signal_signal_watcher_close as close,
        reovim_event_signal_signal_watcher_init as init,
        reovim_event_signal_signal_watcher_start as start,
        reovim_event_signal_signal_watcher_stop as stop,
    },
};
use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_autowrite_all;
use core::{
    cell::UnsafeCell,
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

#[repr(C, align(8))]
struct WatcherSlot([u8; 256]);

thread_local! {
    static WATCHERS: UnsafeCell<[WatcherSlot; 9]> =
        const { UnsafeCell::new([const { WatcherSlot([0; 256]) }; 9]) };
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
const BUF_FNAME_OFFSET: usize = 176;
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

fn watcher_ptr(index: usize) -> *mut c_void {
    assert!(index < 9);
    WATCHERS.with(|cell| {
        // SAFETY: `index < 9` is bounds-checked above; `WATCHERS` lives for the editor thread.
        unsafe { cell.get().cast::<WatcherSlot>().add(index).cast() }
    })
}

fn unblock_signals() -> i32 {
    #[cfg(windows)]
    {
        0
    }
    #[cfg(any(
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly"
    ))]
    // SAFETY: the mask is a local array larger than sigset_t, and pthread_sigmask with a null old-set pointer only reads it.
    unsafe {
        let mut mask = [0u64; 16];
        sigemptyset(mask.as_mut_ptr().cast());
        pthread_sigmask(3, mask.as_ptr().cast(), ptr::null_mut())
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    // SAFETY: the mask is a local array larger than sigset_t, and pthread_sigmask with a null old-set pointer only reads it.
    unsafe {
        let mut mask = [0u64; 16];
        sigemptyset(mask.as_mut_ptr().cast());
        pthread_sigmask(2, mask.as_ptr().cast(), ptr::null_mut())
    }
}

pub extern "C" fn reovim_signal_init() {
    // SAFETY: Runs on the editor thread to register signal watchers on `main_loop`.
    unsafe {
        if unblock_signals() != 0 {
            crate::logging::log_cstr(
                4,
                ptr::null(),
                c"signal_init",
                line!(),
                true,
                c"Could not unblock signals, nvim might behave strangely.",
            );
        }
        for (i, &num) in SIGNAL_NUMBERS.iter().enumerate() {
            if num >= 0 || i <= TSTP {
                init(
                    crate::startup::globals_retired::main_loop.get().cast(),
                    watcher_ptr(i),
                    ptr::null_mut(),
                );
            }
        }
        signal_start();
    }
}

pub use reovim_signal_init as signal_init;

pub extern "C" fn reovim_signal_teardown() {
    signal_stop();
    // SAFETY: Runs on the editor thread to close signal watchers on `main_loop`.
    unsafe {
        for (i, &num) in SIGNAL_NUMBERS.iter().enumerate() {
            if num >= 0 || i <= TSTP {
                close(watcher_ptr(i), None);
            }
        }
    }
}

pub use reovim_signal_teardown as signal_teardown;

pub extern "C" fn signal_start() {
    // SAFETY: Runs on the editor thread to start initialized signal watchers.
    unsafe {
        for (i, &num) in SIGNAL_NUMBERS.iter().enumerate() {
            if num >= 0 {
                start(watcher_ptr(i), on_signal, num);
            }
        }
    }
}

pub extern "C" fn signal_stop() {
    // SAFETY: Runs on the editor thread to stop initialized signal watchers.
    unsafe {
        for (kind, &num) in SIGNAL_NUMBERS.iter().enumerate() {
            // The suspend watcher stays active until it is closed by teardown.
            if kind != TSTP && num >= 0 {
                stop(watcher_ptr(kind));
            }
        }
    }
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
        crate::logging::log_fmt(
            2,
            ptr::null(),
            c"deadly_signal",
            line!(),
            true,
            format_args!("got signal {signum} ({})", name.to_string_lossy()),
        );
        let io_buf = crate::startup::globals_retired::IObuff.get().cast::<u8>();
        let io_slice = core::slice::from_raw_parts_mut(io_buf, IOSIZE);
        format_deadly_signal_msg(io_slice, name.to_bytes());
        if *crate::startup::globals_retired::p_awa
            .get()
            .cast_const()
            .cast::<i32>()
            != 0
            && signum != SIGNAL_NUMBERS[INT]
            && signum != SIGNAL_NUMBERS[TERM]
        {
            reovim_upcall_l4e_cmd_autowrite_all();
        }
        reovim_preserve_exit(io_buf.cast())
    }
}

unsafe extern "C" fn on_signal(_watcher: *mut c_void, signum: i32, _data: *mut c_void) {
    unsafe {
        debug_assert!(signum >= 0);
        match kind(signum) {
            Some(PWR) => {
                #[cfg(any(target_os = "linux", target_os = "android"))]
                crate::storage::memline::native::ml_sync_all(0, 0, true);
            }
            Some(PIPE) => {}
            Some(TSTP) => {
                if *crate::startup::globals_retired::p_awa
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    != 0
                {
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
                let curbuf = *crate::startup::globals_retired::curbuf
                    .get()
                    .cast_const()
                    .cast::<*mut c_void>();
                let fname = curbuf.byte_add(BUF_FNAME_OFFSET).cast::<*const u8>().read();
                crate::autocmd::apply_autocmds(
                    EVENT_SIGNAL,
                    NAMES[k].as_ptr().cast(),
                    fname,
                    true,
                    curbuf,
                );
            }
            _ => {
                crate::logging::log_fmt(
                    4,
                    ptr::null(),
                    c"on_signal",
                    line!(),
                    true,
                    format_args!("invalid signal: {signum}"),
                );
            }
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

        let p0 = super::watcher_ptr(0);
        let p8 = super::watcher_ptr(8);
        assert!(!p0.is_null());
        assert_ne!(p0, p8);
    }
}
