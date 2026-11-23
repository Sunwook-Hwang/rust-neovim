//! Editor signal watchers, autocommands and ordered swap preservation.
use crate::event::{
    runtime::native_host,
    watchers::{
        reovim_event_signal_signal_watcher_close as close,
        reovim_event_signal_signal_watcher_init as init,
        reovim_event_signal_signal_watcher_start as start,
        reovim_event_signal_signal_watcher_stop as stop,
    },
};
use core::{
    ffi::{CStr, c_char, c_void},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

#[repr(C)]
struct Signal {
    watcher: *mut c_void,
    number: i32,
}

#[repr(C)]
struct Config {
    signals: [Signal; 9],
    io_buf: *mut u8,
    io_size: usize,
    buf_fname: usize,
    vv_dying: i32,
    event: i32,
    unblock: unsafe extern "C" fn() -> i32,
    mask_error: unsafe extern "C" fn(),
    log_deadly: unsafe extern "C" fn(i32, *const c_char),
    log_invalid: unsafe extern "C" fn(i32),
    sync_swap: Option<unsafe extern "C" fn(i32, i32, bool)>,
    clear_hwnd: Option<unsafe extern "C" fn()>,
}
unsafe extern "C" {
    static reovim_os_signal_config: Config;
    static mut main_loop: c_void;
    static mut curbuf: *mut c_void;
    static mut v_dying: i32;
    static mut p_awa: i32;
    fn snprintf(buf: *mut u8, cap: usize, fmt: *const u8, ...) -> i32;
    fn set_vim_var_nr(idx: i32, val: i64);
    fn autowrite_all();
    fn preserve_exit(msg: *const c_char) -> !;
}
unsafe extern "C-unwind" {
    fn apply_autocmds(
        event: i32,
        fname: *const c_char,
        io: *const c_char,
        force: bool,
        buf: *mut c_void,
    ) -> bool;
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_signal_init() {
    unsafe {
        let c = &reovim_os_signal_config;
        if (c.unblock)() != 0 {
            (c.mask_error)();
        }
        for s in &c.signals {
            if !s.watcher.is_null() {
                init(
                    &raw mut main_loop,
                    s.watcher,
                    ptr::null_mut(),
                    native_host(),
                );
            }
        }
        reovim_signal_start();
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_signal_teardown() {
    unsafe {
        reovim_signal_stop();
        for s in &reovim_os_signal_config.signals {
            if !s.watcher.is_null() {
                close(s.watcher, None, native_host());
            }
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_signal_start() {
    unsafe {
        for s in &reovim_os_signal_config.signals {
            if s.number >= 0 {
                start(s.watcher, reovim_on_signal, s.number, native_host());
            }
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_signal_stop() {
    unsafe {
        for (kind, s) in reovim_os_signal_config.signals.iter().enumerate() {
            // The suspend watcher stays active until it is closed by teardown.
            if kind != TSTP && s.number >= 0 {
                stop(s.watcher, native_host());
            }
        }
    }
}
#[unsafe(no_mangle)]
pub(crate) extern "C" fn reovim_signal_reject_deadly() {
    REJECT_DEADLY.store(true, Ordering::Relaxed);
}
#[unsafe(no_mangle)]
pub(crate) extern "C" fn reovim_signal_accept_deadly() {
    REJECT_DEADLY.store(false, Ordering::Relaxed);
}

fn kind(signum: i32) -> Option<usize> {
    unsafe {
        reovim_os_signal_config
            .signals
            .iter()
            .position(|s| s.number >= 0 && s.number == signum)
    }
}
#[unsafe(no_mangle)]
extern "C" fn reovim_signal_name(signum: i32) -> *const c_char {
    kind(signum).map_or(c"Unknown", |i| NAMES[i]).as_ptr()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_deadly_signal(signum: i32) -> ! {
    unsafe {
        let c = &reovim_os_signal_config;
        set_vim_var_nr(c.vv_dying, 1);
        v_dying = 1;
        let name = reovim_signal_name(signum);
        (c.log_deadly)(signum, name);
        snprintf(
            c.io_buf,
            c.io_size,
            c"Nvim: Caught deadly signal '%s'\n".as_ptr().cast(),
            name,
        );
        if p_awa != 0 && signum != c.signals[INT].number && signum != c.signals[TERM].number {
            autowrite_all();
        }
        preserve_exit(c.io_buf.cast())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_on_signal(_watcher: *mut c_void, signum: i32, _data: *mut c_void) {
    unsafe {
        let c = &reovim_os_signal_config;
        debug_assert!(signum >= 0);
        match kind(signum) {
            Some(PWR) => {
                if let Some(sync) = c.sync_swap {
                    sync(0, 0, true);
                }
            }
            Some(PIPE) => {}
            Some(TSTP) => {
                if p_awa != 0 {
                    autowrite_all();
                }
            }
            Some(k @ (HUP | INT | TERM | QUIT)) => {
                if k == HUP
                    && let Some(clear) = c.clear_hwnd
                {
                    clear();
                }
                if !REJECT_DEADLY.load(Ordering::Relaxed) {
                    reovim_deadly_signal(signum);
                }
            }
            Some(k @ (USR1 | WINCH)) => {
                let fname = curbuf.byte_add(c.buf_fname).cast::<*const c_char>().read();
                apply_autocmds(c.event, NAMES[k].as_ptr(), fname, true, curbuf);
            }
            _ => (c.log_invalid)(signum),
        }
    }
}
