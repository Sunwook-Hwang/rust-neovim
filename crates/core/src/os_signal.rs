//! Editor signal watchers, autocommands and ordered swap preservation.
use crate::command::buffer_commands::reovim_cmd_autowrite_all;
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
use crate::value::expression::evaluator::vars::reovim_vars_set_number;
use core::{
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

#[repr(C, align(8))]
struct WatcherSlot([u8; 256]);

static mut WATCHERS: [WatcherSlot; 9] = [const { WatcherSlot([0; 256]) }; 9];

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

unsafe extern "C" {
    fn snprintf(buf: *mut u8, cap: usize, fmt: *const u8, ...) -> i32;
    #[cfg(not(windows))]
    fn sigemptyset(set: *mut c_void) -> i32;
    #[cfg(not(windows))]
    fn pthread_sigmask(how: i32, set: *const c_void, oldset: *mut c_void) -> i32;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn ml_sync_all(check_file: i32, check_char: i32, dofsync: bool);
    #[cfg(windows)]
    fn os_clear_hwnd();
}

unsafe fn watcher_ptr(index: usize) -> *mut c_void {
    unsafe { (&raw mut WATCHERS).cast::<WatcherSlot>().add(index).cast() }
}

unsafe fn unblock_signals() -> i32 {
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
    unsafe {
        let mut mask = [0u64; 16];
        sigemptyset(mask.as_mut_ptr().cast());
        pthread_sigmask(3, mask.as_ptr().cast(), ptr::null_mut())
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    unsafe {
        let mut mask = [0u64; 16];
        sigemptyset(mask.as_mut_ptr().cast());
        pthread_sigmask(2, mask.as_ptr().cast(), ptr::null_mut())
    }
}

pub(crate) unsafe fn reovim_signal_init() {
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
                    (&raw mut crate::startup::globals_retired::main_loop).cast(),
                    watcher_ptr(i),
                    ptr::null_mut(),
                    native_host(),
                );
            }
        }
        signal_start();
    }
}

/// # Safety
/// Initializes Neovim's global signal watchers on `main_loop`.
#[unsafe(export_name = "signal_init")]
pub unsafe extern "C" fn signal_init() {
    unsafe { reovim_signal_init() }
}

pub(crate) unsafe fn reovim_signal_teardown() {
    unsafe {
        signal_stop();
        for (i, &num) in SIGNAL_NUMBERS.iter().enumerate() {
            if num >= 0 || i <= TSTP {
                close(watcher_ptr(i), None, native_host());
            }
        }
    }
}

/// # Safety
/// Tears down Neovim's global signal watchers.
#[unsafe(export_name = "signal_teardown")]
pub unsafe extern "C" fn signal_teardown() {
    unsafe { reovim_signal_teardown() }
}

/// # Safety
/// Starts Neovim's global signal watchers.
#[unsafe(export_name = "signal_start")]
pub unsafe extern "C" fn signal_start() {
    unsafe {
        for (i, &num) in SIGNAL_NUMBERS.iter().enumerate() {
            if num >= 0 {
                start(watcher_ptr(i), on_signal, num, native_host());
            }
        }
    }
}

/// # Safety
/// Stops Neovim's global signal watchers (leaving `SIGTSTP` until teardown).
#[unsafe(export_name = "signal_stop")]
pub unsafe extern "C" fn signal_stop() {
    unsafe {
        for (kind, &num) in SIGNAL_NUMBERS.iter().enumerate() {
            // The suspend watcher stays active until it is closed by teardown.
            if kind != TSTP && num >= 0 {
                stop(watcher_ptr(kind), native_host());
            }
        }
    }
}

pub(crate) fn reovim_signal_reject_deadly() {
    REJECT_DEADLY.store(true, Ordering::Relaxed);
}

#[unsafe(export_name = "signal_reject_deadly")]
pub extern "C" fn signal_reject_deadly() {
    reovim_signal_reject_deadly();
}

pub(crate) fn reovim_signal_accept_deadly() {
    REJECT_DEADLY.store(false, Ordering::Relaxed);
}

#[unsafe(export_name = "signal_accept_deadly")]
pub extern "C" fn signal_accept_deadly() {
    reovim_signal_accept_deadly();
}

fn kind(signum: i32) -> Option<usize> {
    SIGNAL_NUMBERS.iter().position(|&n| n >= 0 && n == signum)
}

fn signal_name(signum: i32) -> &'static CStr {
    kind(signum).map_or(c"Unknown", |i| NAMES[i])
}

unsafe fn deadly_signal(signum: i32) -> ! {
    unsafe {
        reovim_vars_set_number(
            VV_DYING,
            1,
            &raw const crate::value::expression::evaluator::vars::retired::reovim_var_runtime_host,
        );
        *(&raw mut crate::startup::globals_retired::v_dying).cast::<i32>() = 1;
        let name = signal_name(signum);
        crate::logging::log_fmt(
            2,
            ptr::null(),
            c"deadly_signal",
            line!(),
            true,
            format_args!("got signal {signum} ({})", name.to_string_lossy()),
        );
        let io_buf = (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>();
        snprintf(
            io_buf,
            IOSIZE,
            c"Nvim: Caught deadly signal '%s'\n".as_ptr().cast(),
            name.as_ptr(),
        );
        if *(&raw const crate::startup::globals_retired::p_awa).cast::<i32>() != 0
            && signum != SIGNAL_NUMBERS[INT]
            && signum != SIGNAL_NUMBERS[TERM]
        {
            reovim_cmd_autowrite_all(crate::command::ex_cmds_retired::reovim_write_host.buffers);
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
                ml_sync_all(0, 0, true);
            }
            Some(PIPE) => {}
            Some(TSTP) => {
                if *(&raw const crate::startup::globals_retired::p_awa).cast::<i32>() != 0 {
                    reovim_cmd_autowrite_all(
                        crate::command::ex_cmds_retired::reovim_write_host.buffers,
                    );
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
                let curbuf =
                    *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>();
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
