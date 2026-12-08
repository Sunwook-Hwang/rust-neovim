//! Timer and signal callbacks preserve queue versus immediate dispatch.
use super::{
    loop_state::{LiveEventLoop, read, write},
    multiqueue as q, runtime,
};
use crate::runtime_rs::uv::legacy;
use core::{
    ffi::c_void,
    marker::PhantomData,
    ptr::{self, NonNull},
};
pub type TimeCallback = unsafe extern "C" fn(*mut c_void, *mut c_void);
type SignalCallback = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);
fn should_skip_blockable_tick(blockable: bool, queue_is_empty: impl FnOnce() -> bool) -> bool {
    blockable && !queue_is_empty()
}

/// Borrowed typed handle over a live native `TimeWatcher`.
#[derive(Clone, Copy)]
struct LiveTimeWatcher<'a> {
    ptr: NonNull<c_void>,
    _life: PhantomData<&'a mut c_void>,
}

impl<'a> LiveTimeWatcher<'a> {
    /// # Safety
    /// If non-null, `ptr` must point to a live `TimeWatcher` for `'a`.
    #[inline(always)]
    unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr).map(|ptr| Self {
            ptr,
            _life: PhantomData,
        })
    }

    #[inline(always)]
    fn as_ptr(self) -> *mut c_void {
        self.ptr.as_ptr()
    }

    #[inline(always)]
    fn uv_ptr(self) -> *mut c_void {
        self.ptr
            .as_ptr()
            .cast::<u8>()
            .wrapping_add(runtime::TIME_UV)
            .cast()
    }

    #[inline(always)]
    fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveTimeWatcher<'a>` guarantees `self.ptr` is a live `TimeWatcher`.
        unsafe { read(self.ptr.as_ptr(), offset) }
    }

    #[inline(always)]
    fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveTimeWatcher<'a>` guarantees `self.ptr` is a live writable `TimeWatcher`.
        unsafe { write(self.ptr.as_ptr(), offset, value) }
    }
}

/// Borrowed typed handle over a live native `SignalWatcher`.
#[derive(Clone, Copy)]
struct LiveSignalWatcher<'a> {
    ptr: NonNull<c_void>,
    _life: PhantomData<&'a mut c_void>,
}

impl<'a> LiveSignalWatcher<'a> {
    /// # Safety
    /// If non-null, `ptr` must point to a live `SignalWatcher` for `'a`.
    #[inline(always)]
    unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr).map(|ptr| Self {
            ptr,
            _life: PhantomData,
        })
    }

    #[inline(always)]
    fn as_ptr(self) -> *mut c_void {
        self.ptr.as_ptr()
    }

    #[inline(always)]
    fn uv_ptr(self) -> *mut c_void {
        self.ptr
            .as_ptr()
            .cast::<u8>()
            .wrapping_add(runtime::SIGNAL_UV)
            .cast()
    }

    #[inline(always)]
    fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveSignalWatcher<'a>` guarantees `self.ptr` is a live `SignalWatcher`.
        unsafe { read(self.ptr.as_ptr(), offset) }
    }

    #[inline(always)]
    fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveSignalWatcher<'a>` guarantees `self.ptr` is a live writable `SignalWatcher`.
        unsafe { write(self.ptr.as_ptr(), offset, value) }
    }
}

fn build_watcher_event(
    handler: unsafe extern "C" fn(*mut *mut c_void),
    watcher: *mut c_void,
) -> q::Event {
    let mut argv = [ptr::null_mut(); 10];
    argv[0] = watcher;
    q::Event {
        handler: Some(handler),
        argv,
    }
}

pub(crate) unsafe fn dispatch(
    queue: *mut q::Queue,
    handler: unsafe extern "C" fn(*mut *mut c_void),
    watcher: *mut c_void,
) {
    let mut event = build_watcher_event(handler, watcher);
    // SAFETY: Caller passes null or a valid `MultiQueue` and live `watcher` pointer.
    unsafe {
        if queue.is_null() {
            handler(event.argv.as_mut_ptr());
        } else {
            q::reovim_multiqueue_put_event(queue, event);
        }
    }
}

fn time_init(lp: LiveEventLoop<'_>, w: LiveTimeWatcher<'_>, data: *mut c_void) {
    let uv = w.uv_ptr();
    // SAFETY: `lp` and `w` are live handles on the event loop thread.
    unsafe {
        legacy::init_timer(legacy::raw_loop(lp.as_ptr()), uv);
        legacy::set_handle_data(uv, w.as_ptr());
    }
    w.write_field(runtime::TIME_DATA, data);
    w.write_field(runtime::TIME_EVENTS, lp.queue(runtime::LOOP_FAST_EVENTS));
    w.write_field(runtime::TIME_BLOCKABLE, false);
}

fn time_start(w: LiveTimeWatcher<'_>, callback: TimeCallback, timeout: u64, repeat: u64) {
    w.write_field(runtime::TIME_CB, Some(callback));
    // SAFETY: `w` is an initialized `TimeWatcher` on the event loop thread.
    unsafe {
        legacy::start_timer(w.uv_ptr(), legacy::time_watcher_tick, timeout, repeat);
    }
}

fn time_stop(w: LiveTimeWatcher<'_>) {
    // SAFETY: `w` is an initialized `TimeWatcher` on the event loop thread.
    unsafe {
        legacy::stop_timer(w.uv_ptr());
    }
}

fn time_close(w: LiveTimeWatcher<'_>, callback: Option<TimeCallback>) {
    w.write_field(runtime::TIME_CLOSE_CB, callback);
    // SAFETY: `w` is an initialized `TimeWatcher` on the event loop thread.
    unsafe {
        legacy::close_handle(w.uv_ptr(), Some(legacy::time_watcher_closed));
    }
}

unsafe extern "C" fn time_event_native(argv: *mut *mut c_void) {
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the live `TimeWatcher`.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(*argv) else {
            return;
        };
        let callback = w.read_field::<TimeCallback>(runtime::TIME_CB);
        callback(w.as_ptr(), w.read_field(runtime::TIME_DATA));
    }
}

pub(crate) unsafe fn handle_time_watcher_tick(handle: *mut c_void) {
    // SAFETY: Invoked by libuv timer tick with `handle->data` pointing to the `TimeWatcher`.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        let events = w.read_field::<*mut q::Queue>(runtime::TIME_EVENTS);
        if should_skip_blockable_tick(w.read_field::<bool>(runtime::TIME_BLOCKABLE), || {
            events.is_null() || q::reovim_multiqueue_empty(events)
        }) {
            return;
        }
        dispatch(events, time_event_native, w.as_ptr());
    }
}

unsafe extern "C" fn time_close_event_native(argv: *mut *mut c_void) {
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the closing `TimeWatcher`.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(*argv) else {
            return;
        };
        let callback = w.read_field::<TimeCallback>(runtime::TIME_CLOSE_CB);
        callback(w.as_ptr(), w.read_field(runtime::TIME_DATA));
    }
}

pub(crate) unsafe fn handle_time_watcher_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv once the timer handle finishes closing.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        if w.read_field::<Option<TimeCallback>>(runtime::TIME_CLOSE_CB)
            .is_some()
        {
            dispatch(
                w.read_field(runtime::TIME_EVENTS),
                time_close_event_native,
                w.as_ptr(),
            );
        }
    }
}

fn signal_init(lp: LiveEventLoop<'_>, w: LiveSignalWatcher<'_>, data: *mut c_void) {
    let uv = w.uv_ptr();
    // SAFETY: `lp` and `w` are live handles on the event loop thread.
    unsafe {
        legacy::init_signal(legacy::raw_loop(lp.as_ptr()), uv);
        legacy::set_handle_data(uv, w.as_ptr());
    }
    w.write_field(runtime::SIGNAL_DATA, data);
    w.write_field(runtime::SIGNAL_CB, None::<SignalCallback>);
    w.write_field(runtime::SIGNAL_EVENTS, lp.queue(runtime::LOOP_FAST_EVENTS));
}

fn signal_start(w: LiveSignalWatcher<'_>, callback: SignalCallback, number: i32) {
    w.write_field(runtime::SIGNAL_CB, Some(callback));
    // SAFETY: `w` is an initialized `SignalWatcher` on the event loop thread.
    unsafe {
        legacy::start_signal(w.uv_ptr(), legacy::signal_watcher_notification, number);
    }
}

fn signal_stop(w: LiveSignalWatcher<'_>) {
    // SAFETY: `w` is an initialized `SignalWatcher` on the event loop thread.
    unsafe {
        legacy::stop_signal(w.uv_ptr());
    }
}

fn signal_close(w: LiveSignalWatcher<'_>, callback: Option<TimeCallback>) {
    w.write_field(runtime::SIGNAL_CLOSE_CB, callback);
    // SAFETY: `w` is an initialized `SignalWatcher` on the event loop thread.
    unsafe {
        legacy::close_handle(w.uv_ptr(), Some(legacy::signal_watcher_closed));
    }
}

unsafe extern "C" fn signal_event_native(argv: *mut *mut c_void) {
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the live `SignalWatcher`.
    unsafe {
        let Some(w) = LiveSignalWatcher::from_raw(*argv) else {
            return;
        };
        let callback = w.read_field::<SignalCallback>(runtime::SIGNAL_CB);
        callback(
            w.as_ptr(),
            legacy::signal_number(w.uv_ptr()),
            w.read_field(runtime::SIGNAL_DATA),
        );
    }
}

pub(crate) unsafe fn handle_signal_watcher_notification(handle: *mut c_void, _number: i32) {
    // SAFETY: Invoked by libuv on signal delivery with `handle->data` pointing to `SignalWatcher`.
    unsafe {
        let Some(w) = LiveSignalWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        dispatch(
            w.read_field(runtime::SIGNAL_EVENTS),
            signal_event_native,
            w.as_ptr(),
        );
    }
}

pub(crate) unsafe fn handle_signal_watcher_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv once the signal handle finishes closing.
    unsafe {
        let Some(w) = LiveSignalWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        if let Some(callback) = w.read_field::<Option<TimeCallback>>(runtime::SIGNAL_CLOSE_CB) {
            callback(w.as_ptr(), w.read_field(runtime::SIGNAL_DATA));
        }
    }
}

macro_rules! export {
    (init $c_name:literal, $entry:ident, $watcher_ty:ty, $kernel:ident) => {
        export!(@emit $c_name, $entry, (loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void), {
            // SAFETY: Caller passes valid `Loop` and writable watcher storage.
            let (lp, w) = unsafe { (LiveEventLoop::from_raw(loop_), <$watcher_ty>::from_raw(watcher)) };
            let (Some(lp), Some(w)) = (lp, w) else {
                return;
            };
            $kernel(lp, w, data);
        });
    };
    (op $c_name:literal, $entry:ident, $watcher_ty:ty, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        export!(@emit $c_name, $entry, (watcher: *mut c_void $(, $arg: $ty)*), {
            // SAFETY: Caller passes a live initialized watcher on the event loop thread.
            let Some(w) = (unsafe { <$watcher_ty>::from_raw(watcher) }) else {
                return;
            };
            $kernel(w $(, $arg)*);
        });
    };
    (@emit $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*), $body:block) => {
        /// # Safety
        /// Retains Neovim's C watcher entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) $body
    };
}
export!(init "time_watcher_init", entry_time_watcher_init, LiveTimeWatcher<'_>, time_init);
export!(op "time_watcher_start", entry_time_watcher_start, LiveTimeWatcher<'_>, time_start, (callback: TimeCallback, timeout: u64, repeat: u64));
export!(op "time_watcher_stop", entry_time_watcher_stop, LiveTimeWatcher<'_>, time_stop, ());
export!(op "time_watcher_close", entry_time_watcher_close, LiveTimeWatcher<'_>, time_close, (callback: Option<TimeCallback>));
export!(init "signal_watcher_init", entry_signal_watcher_init, LiveSignalWatcher<'_>, signal_init);
export!(op "signal_watcher_start", entry_signal_watcher_start, LiveSignalWatcher<'_>, signal_start, (callback: SignalCallback, number: i32));
export!(op "signal_watcher_stop", entry_signal_watcher_stop, LiveSignalWatcher<'_>, signal_stop, ());
export!(op "signal_watcher_close", entry_signal_watcher_close, LiveSignalWatcher<'_>, signal_close, (callback: Option<TimeCallback>));

pub use entry_signal_watcher_close as reovim_event_signal_signal_watcher_close;
pub use entry_signal_watcher_init as reovim_event_signal_signal_watcher_init;
pub use entry_signal_watcher_start as reovim_event_signal_signal_watcher_start;
pub use entry_signal_watcher_stop as reovim_event_signal_signal_watcher_stop;
pub use entry_time_watcher_close as time_watcher_close;
pub use entry_time_watcher_init as time_watcher_init;
pub use entry_time_watcher_start as time_watcher_start;
pub use entry_time_watcher_stop as time_watcher_stop;

#[cfg(test)]
mod tests {
    use super::{build_watcher_event, should_skip_blockable_tick, time_event_native};
    use core::ptr;

    #[test]
    fn blockable_timer_ticks_skip_only_when_queue_is_nonempty() {
        assert!(!should_skip_blockable_tick(false, || {
            panic!("non-blockable timer must not inspect queue")
        }));
        assert!(!should_skip_blockable_tick(true, || true));
        assert!(should_skip_blockable_tick(true, || false));
    }

    #[test]
    fn build_watcher_event_places_watcher_in_argv0_and_zeroes_rest() {
        let sentinel = ptr::without_provenance_mut(0x1234);
        let event = build_watcher_event(time_event_native, sentinel);
        assert!(event.handler.is_some());
        assert_eq!(event.argv[0], sentinel);
        assert!(event.argv[1..].iter().all(|p| p.is_null()));
    }
}
