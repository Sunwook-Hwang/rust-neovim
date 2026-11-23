//! Loop/watchers borrow Native libuv layout metadata and call its primitives.
use crate::allocation::AllocationHost;
use core::ffi::c_void;
#[repr(C)]
pub struct Host {
    pub allocation: *const AllocationHost,
    pub loop_uv: usize,
    pub loop_events: usize,
    pub loop_thread_events: usize,
    pub loop_fast_events: usize,
    pub children_size: usize,
    pub children_capacity: usize,
    pub children_items: usize,
    pub children_watcher: usize,
    pub children_kill_timer: usize,
    pub poll_timer: usize,
    pub exit_delay_timer: usize,
    pub async_handle: usize,
    pub mutex: usize,
    pub recursive: usize,
    pub closing: usize,
    pub uv_data: usize,
    pub handle_data: usize,
    pub handle_loop: usize,
    pub time_uv: usize,
    pub time_data: usize,
    pub time_cb: usize,
    pub time_close_cb: usize,
    pub time_events: usize,
    pub time_blockable: usize,
    pub signal_uv: usize,
    pub signal_data: usize,
    pub signal_cb: usize,
    pub signal_close_cb: usize,
    pub signal_events: usize,
    pub signal_number: usize,
    pub report_hang: unsafe extern "C" fn(*mut c_void),
    pub run_once: i32,
    pub run_nowait: i32,
    pub run_default: i32,
    pub busy: i32,
    pub exitfree: bool,
}
unsafe extern "C" {
    static reovim_event_runtime_host: Host;
    pub(crate) fn uv_loop_init(loop_: *mut c_void) -> i32;
    pub(crate) fn uv_mutex_init(mutex: *mut c_void) -> i32;
    pub(crate) fn uv_mutex_lock(mutex: *mut c_void);
    pub(crate) fn uv_mutex_unlock(mutex: *mut c_void);
    pub(crate) fn uv_mutex_destroy(mutex: *mut c_void);
    pub(crate) fn uv_async_init(
        loop_: *mut c_void,
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void),
    ) -> i32;
    pub(crate) fn uv_async_send(handle: *mut c_void) -> i32;
    pub(crate) fn uv_signal_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(crate) fn uv_signal_start(
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void, i32),
        signum: i32,
    ) -> i32;
    pub(crate) fn uv_signal_stop(handle: *mut c_void) -> i32;
    pub(crate) fn uv_timer_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(crate) fn uv_timer_start(
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void),
        timeout: u64,
        repeat: u64,
    ) -> i32;
    pub(crate) fn uv_timer_stop(handle: *mut c_void) -> i32;
    pub(crate) fn uv_run(loop_: *mut c_void, mode: i32) -> i32;
    pub(crate) fn uv_stop(loop_: *mut c_void);
    pub(crate) fn uv_close(handle: *mut c_void, cb: Option<unsafe extern "C" fn(*mut c_void)>);
    pub(crate) fn uv_is_closing(handle: *const c_void) -> i32;
    pub(crate) fn uv_loop_close(loop_: *mut c_void) -> i32;
    pub(crate) fn uv_walk(
        loop_: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
        arg: *mut c_void,
    );
}
/// The Native descriptor is immutable and static; callbacks do not cache mutable state.
pub(crate) unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_event_runtime_host }
}
crate::foundations::layout!(
    reovim_event_runtime_layout,
    Host {
        allocation,
        loop_uv,
        loop_events,
        loop_thread_events,
        loop_fast_events,
        children_size,
        children_capacity,
        children_items,
        children_watcher,
        children_kill_timer,
        poll_timer,
        exit_delay_timer,
        async_handle,
        mutex,
        recursive,
        closing,
        uv_data,
        handle_data,
        handle_loop,
        time_uv,
        time_data,
        time_cb,
        time_close_cb,
        time_events,
        time_blockable,
        signal_uv,
        signal_data,
        signal_cb,
        signal_close_cb,
        signal_events,
        signal_number,
        report_hang,
        run_once,
        run_nowait,
        run_default,
        busy,
        exitfree
    }
);
