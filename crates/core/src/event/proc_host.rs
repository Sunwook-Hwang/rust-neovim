//! Process layout and external backend services.
use super::rstream_host;
use core::ffi::c_void;
pub(super) const UV_PROCESS: usize = 1456;
pub(super) const KIND: usize = 0;
pub(super) const REFCOUNT: usize = 32;
pub(super) const CB: usize = 1408;
pub(super) const CLOSED: usize = 1440;
pub(super) const DETACH: usize = 1441;
pub(super) const FWD_ERR: usize = 1443;
pub(super) const UV_KIND: i32 = 0;
pub(super) const TERM_SIGNAL: i32 = 15;
pub(super) const HUP_SIGNAL: i32 = 1;
#[repr(C)]
pub struct Host {
    pub read: *const rstream_host::Host,
    pub loop_: usize,
    pub data: usize,
    pub pid: usize,
    pub status: usize,
    pub exit_signal: usize,
    pub stopped_time: usize,
    pub argv: usize,
    pub input: usize,
    pub out: usize,
    pub err: usize,
    pub internal_exit_cb: usize,
    pub internal_close_cb: usize,
    pub events: usize,
    pub tearing_down: *mut bool,
    pub exit_delay: *mut i32,
    pub got_int: *mut bool,
    pub exiting: *mut bool,
    pub main_loop: *mut c_void,
    pub ui_channel: *mut u64,
    pub ui_status: *mut i32,
    pub pty_spawn: unsafe extern "C" fn(*mut c_void) -> i32,
    pub pty_close: unsafe extern "C" fn(*mut c_void),
    pub pty_close_master: unsafe extern "C" fn(*mut c_void),
    pub pty_flush: unsafe extern "C" fn(*mut c_void),
    pub pty_teardown: unsafe extern "C" fn(*mut c_void),
    pub tree_kill: unsafe extern "C" fn(i32, i32),
    pub coverage: unsafe extern "C" fn(),
    pub log: unsafe extern "C" fn(*mut c_void, i32),
    pub os_exit: unsafe extern "C" fn(i32),
    pub preserve_exit: unsafe extern "C" fn(),
    pub pty_kind: i32,
    pub kill_signal: i32,
    pub windows: bool,
}
unsafe extern "C" {
    static reovim_proc_host: Host;
    pub(super) fn uv_unref(handle: *mut c_void);
    pub(super) fn uv_recv_buffer_size(handle: *mut c_void, value: *mut i32) -> i32;
}
pub(crate) unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_proc_host }
}
crate::foundations::layout!(
    reovim_event_proc_layout,
    Host {
        read,
        loop_,
        data,
        pid,
        status,
        exit_signal,
        stopped_time,
        argv,
        input,
        out,
        err,
        internal_exit_cb,
        internal_close_cb,
        events,
        tearing_down,
        exit_delay,
        got_int,
        exiting,
        main_loop,
        ui_channel,
        ui_status,
        pty_spawn,
        pty_close,
        pty_close_master,
        pty_flush,
        pty_teardown,
        tree_kill,
        coverage,
        log,
        os_exit,
        preserve_exit,
        pty_kind,
        kill_signal,
        windows
    }
);
