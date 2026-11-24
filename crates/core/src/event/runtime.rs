//! Loop/watchers borrow Native libuv layout metadata and call its primitives.
use crate::allocation::AllocationHost;
// Native `Loop`/watcher field offsets and libuv/Neovim constants of the build target.
pub(crate) const LOOP_THREAD_EVENTS: usize = 1080;
pub(crate) const LOOP_FAST_EVENTS: usize = 1088;
pub(crate) const CHILDREN_SIZE: usize = 1096;
pub(crate) const CHILDREN_CAPACITY: usize = 1104;
pub(crate) const CHILDREN_ITEMS: usize = 1112;
pub(crate) const CHILDREN_WATCHER: usize = 1120;
pub(crate) const CHILDREN_KILL_TIMER: usize = 1272;
pub(crate) const POLL_TIMER: usize = 1424;
pub(crate) const EXIT_DELAY_TIMER: usize = 1576;
pub(crate) const ASYNC_HANDLE: usize = 1728;
pub(crate) const MUTEX: usize = 1856;
pub(crate) const RECURSIVE: usize = 1920;
pub(crate) const CLOSING: usize = 1924;
pub(crate) const UV_DATA: usize = 0;
pub(crate) const HANDLE_LOOP: usize = 8;
pub(crate) const TIME_UV: usize = 0;
pub(crate) const TIME_DATA: usize = 152;
pub(crate) const TIME_CB: usize = 160;
pub(crate) const TIME_CLOSE_CB: usize = 168;
pub(crate) const TIME_BLOCKABLE: usize = 184;
pub(crate) const SIGNAL_UV: usize = 0;
pub(crate) const SIGNAL_DATA: usize = 152;
pub(crate) const SIGNAL_CB: usize = 160;
pub(crate) const SIGNAL_CLOSE_CB: usize = 168;
pub(crate) const SIGNAL_EVENTS: usize = 176;
pub(crate) const SIGNAL_NUMBER: usize = 104;
pub(crate) const RUN_ONCE: i32 = 1;
pub(crate) const RUN_NOWAIT: i32 = 2;
pub(crate) const BUSY: i32 = -16;
#[repr(C)]
pub struct Host {
    pub allocation: *const AllocationHost,
    pub loop_uv: usize,
    pub loop_events: usize,
    pub handle_data: usize,
    pub time_events: usize,
    pub run_default: i32,
    pub exitfree: bool,
}
pub(crate) use crate::ffi::libuv::{
    uv_async_init, uv_async_send, uv_close, uv_is_closing, uv_loop_close, uv_loop_init,
    uv_mutex_destroy, uv_mutex_init, uv_mutex_lock, uv_mutex_unlock, uv_run, uv_signal_init,
    uv_signal_start, uv_signal_stop, uv_stop, uv_timer_init, uv_timer_start, uv_timer_stop,
    uv_walk,
};
/// The Native descriptor is immutable and static; callbacks do not cache mutable state.
pub(crate) unsafe fn native_host() -> &'static Host {
    &super::libuv_proc::retired::reovim_event_runtime_host
}
crate::foundations::layout!(
    reovim_event_runtime_layout,
    Host {
        allocation,
        loop_uv,
        loop_events,
        handle_data,
        time_events,
        run_default,
        exitfree
    }
);
