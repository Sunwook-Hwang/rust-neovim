//! Editor event loop and watcher metadata.
pub type Host = u8;

pub(crate) const LOOP_EVENTS: usize = 1072;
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
pub(crate) const TIME_UV: usize = 0;
pub(crate) const TIME_DATA: usize = 152;
pub(crate) const TIME_CB: usize = 160;
pub(crate) const TIME_CLOSE_CB: usize = 168;
pub(crate) const TIME_EVENTS: usize = 176;
pub(crate) const TIME_BLOCKABLE: usize = 184;
pub(crate) const SIGNAL_UV: usize = 0;
pub(crate) const SIGNAL_DATA: usize = 152;
pub(crate) const SIGNAL_CB: usize = 160;
pub(crate) const SIGNAL_CLOSE_CB: usize = 168;
pub(crate) const SIGNAL_EVENTS: usize = 176;
pub(crate) const RUN_ONCE: i32 = 1;
pub(crate) const RUN_NOWAIT: i32 = 2;
pub(crate) const RUN_DEFAULT: i32 = 0;
pub(crate) const BUSY: i32 = -16;
pub(crate) const EXITFREE: bool = cfg!(feature = "exitfree");

pub(crate) mod runtime_hf {
    use crate::allocation::AllocationHost;

    #[inline(always)]
    pub(crate) fn allocation() -> *const AllocationHost {
        &raw const crate::foundations::memory_retired::reovim_allocation_host
    }
}

/// The Native descriptor is immutable and static; callbacks do not cache mutable state.
pub(crate) unsafe fn native_host() -> &'static Host {
    &super::libuv_proc::retired::reovim_event_runtime_host
}
