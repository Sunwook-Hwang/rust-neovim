//! Timer and signal callbacks preserve queue versus immediate dispatch.
use super::{
    loop_state::{LiveEventLoop, read, write},
    multiqueue as q, runtime,
};
use crate::runtime_rs::uv::legacy;
use core::{
    ffi::c_void,
    marker::PhantomData,
    mem::{MaybeUninit, offset_of},
    ptr::{self, NonNull},
};
pub type TimeCallback = unsafe extern "C" fn(*mut c_void, *mut c_void);
type SignalCallback = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);
fn should_skip_blockable_tick(blockable: bool, queue_is_empty: impl FnOnce() -> bool) -> bool {
    blockable && !queue_is_empty()
}

#[repr(C)]
struct WatcherCommon<Cb> {
    uv: [MaybeUninit<u8>; runtime::TIME_DATA],
    data: *mut c_void,
    cb: Option<Cb>,
    close_cb: Option<TimeCallback>,
    events: *mut q::Queue,
}

#[repr(C)]
struct TimeWatcher {
    common: WatcherCommon<TimeCallback>,
    blockable: bool,
}

#[repr(C)]
struct SignalWatcher {
    common: WatcherCommon<SignalCallback>,
}

trait WatcherKind: Sized {
    type Callback: Copy;
    const CLOSE_TRAMPOLINE: unsafe extern "C" fn(*mut c_void);
    const DATA_OFFSET: usize;
    const CB_OFFSET: usize;
    const CLOSE_CB_OFFSET: usize;
    const EVENTS_OFFSET: usize;
}

impl WatcherKind for TimeWatcher {
    type Callback = TimeCallback;
    const CLOSE_TRAMPOLINE: unsafe extern "C" fn(*mut c_void) = legacy::time_watcher_closed;
    const DATA_OFFSET: usize = offset_of!(Self, common.data);
    const CB_OFFSET: usize = offset_of!(Self, common.cb);
    const CLOSE_CB_OFFSET: usize = offset_of!(Self, common.close_cb);
    const EVENTS_OFFSET: usize = offset_of!(Self, common.events);
}

impl WatcherKind for SignalWatcher {
    type Callback = SignalCallback;
    const CLOSE_TRAMPOLINE: unsafe extern "C" fn(*mut c_void) = legacy::signal_watcher_closed;
    const DATA_OFFSET: usize = offset_of!(Self, common.data);
    const CB_OFFSET: usize = offset_of!(Self, common.cb);
    const CLOSE_CB_OFFSET: usize = offset_of!(Self, common.close_cb);
    const EVENTS_OFFSET: usize = offset_of!(Self, common.events);
}

const _: () = {
    assert!(runtime::TIME_UV == 0);
    assert!(runtime::SIGNAL_UV == 0);
    assert!(TimeWatcher::DATA_OFFSET == runtime::TIME_DATA);
    assert!(TimeWatcher::CB_OFFSET == runtime::TIME_CB);
    assert!(TimeWatcher::CLOSE_CB_OFFSET == runtime::TIME_CLOSE_CB);
    assert!(TimeWatcher::EVENTS_OFFSET == runtime::TIME_EVENTS);
    assert!(offset_of!(TimeWatcher, blockable) == runtime::TIME_BLOCKABLE);
    assert!(SignalWatcher::DATA_OFFSET == runtime::SIGNAL_DATA);
    assert!(SignalWatcher::CB_OFFSET == runtime::SIGNAL_CB);
    assert!(SignalWatcher::CLOSE_CB_OFFSET == runtime::SIGNAL_CLOSE_CB);
    assert!(SignalWatcher::EVENTS_OFFSET == runtime::SIGNAL_EVENTS);
};

/// Borrowed typed handle over a live native watcher (`TimeWatcher` or `SignalWatcher`).
struct LiveWatcher<'a, W> {
    ptr: NonNull<W>,
    _life: PhantomData<&'a mut W>,
}

impl<W> Copy for LiveWatcher<'_, W> {}
impl<W> Clone for LiveWatcher<'_, W> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

type LiveTimeWatcher<'a> = LiveWatcher<'a, TimeWatcher>;
type LiveSignalWatcher<'a> = LiveWatcher<'a, SignalWatcher>;

impl<'a, W: WatcherKind> LiveWatcher<'a, W> {
    /// # Safety
    /// If non-null, `ptr` must point to a live, aligned native watcher `W` for `'a`.
    #[inline(always)]
    unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr.cast::<W>()).map(|ptr| Self {
            ptr,
            _life: PhantomData,
        })
    }

    #[inline(always)]
    fn as_ptr(self) -> *mut c_void {
        self.ptr.as_ptr().cast()
    }

    #[inline(always)]
    fn uv_ptr(self) -> *mut c_void {
        // Compile-time assertions above guarantee `uv` starts at offset 0 of `WatcherCommon`.
        self.ptr.as_ptr().cast()
    }

    #[inline(always)]
    fn read_at<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveWatcher<'a, W>` guarantees `self.ptr` is a live watcher and `offset` is a typed field of `W`.
        unsafe { read(self.ptr.as_ptr().cast(), offset) }
    }

    #[inline(always)]
    fn write_at<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveWatcher<'a, W>` guarantees `self.ptr` is a live writable watcher and `offset` is a typed field of `W`.
        unsafe { write(self.ptr.as_ptr().cast(), offset, value) }
    }

    #[inline(always)]
    fn data(self) -> *mut c_void {
        self.read_at(W::DATA_OFFSET)
    }

    #[inline(always)]
    fn set_data(self, data: *mut c_void) {
        self.write_at(W::DATA_OFFSET, data);
    }

    #[inline(always)]
    fn cb(self) -> Option<W::Callback> {
        self.read_at(W::CB_OFFSET)
    }

    #[inline(always)]
    fn set_cb(self, cb: Option<W::Callback>) {
        self.write_at(W::CB_OFFSET, cb);
    }

    #[inline(always)]
    fn close_cb(self) -> Option<TimeCallback> {
        self.read_at(W::CLOSE_CB_OFFSET)
    }

    #[inline(always)]
    fn set_close_cb(self, cb: Option<TimeCallback>) {
        self.write_at(W::CLOSE_CB_OFFSET, cb);
    }

    #[inline(always)]
    fn events(self) -> *mut q::Queue {
        self.read_at(W::EVENTS_OFFSET)
    }

    #[inline(always)]
    fn set_events(self, events: *mut q::Queue) {
        self.write_at(W::EVENTS_OFFSET, events);
    }

    #[inline(always)]
    fn init_common(self, lp: LiveEventLoop<'_>, data: *mut c_void) {
        self.set_data(data);
        self.set_events(lp.queue(runtime::LOOP_FAST_EVENTS));
    }
}

impl<'a> LiveTimeWatcher<'a> {
    #[inline(always)]
    fn is_blockable(self) -> bool {
        self.read_at(offset_of!(TimeWatcher, blockable))
    }

    #[inline(always)]
    fn set_blockable(self, blockable: bool) {
        self.write_at(offset_of!(TimeWatcher, blockable), blockable);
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
    w.init_common(lp, data);
    w.set_blockable(false);
}

fn time_start(w: LiveTimeWatcher<'_>, callback: TimeCallback, timeout: u64, repeat: u64) {
    w.set_cb(Some(callback));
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

fn watcher_close<W: WatcherKind>(w: LiveWatcher<'_, W>, callback: Option<TimeCallback>) {
    w.set_close_cb(callback);
    // SAFETY: `w` is an initialized watcher on the event loop thread.
    unsafe {
        legacy::close_handle(w.uv_ptr(), Some(W::CLOSE_TRAMPOLINE));
    }
}

unsafe extern "C" fn time_event_native(argv: *mut *mut c_void) {
    if argv.is_null() {
        return;
    }
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the live `TimeWatcher`.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(*argv) else {
            return;
        };
        if let Some(callback) = w.cb() {
            callback(w.as_ptr(), w.data());
        }
    }
}

pub(crate) unsafe fn handle_time_watcher_tick(handle: *mut c_void) {
    // SAFETY: Invoked by libuv timer tick with `handle->data` pointing to the `TimeWatcher`.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        let events = w.events();
        if should_skip_blockable_tick(w.is_blockable(), || {
            events.is_null() || q::reovim_multiqueue_empty(events)
        }) {
            return;
        }
        dispatch(events, time_event_native, w.as_ptr());
    }
}

unsafe extern "C" fn time_close_event_native(argv: *mut *mut c_void) {
    if argv.is_null() {
        return;
    }
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the closing `TimeWatcher`.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(*argv) else {
            return;
        };
        if let Some(callback) = w.close_cb() {
            callback(w.as_ptr(), w.data());
        }
    }
}

pub(crate) unsafe fn handle_time_watcher_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv once the timer handle finishes closing.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        if w.close_cb().is_some() {
            dispatch(w.events(), time_close_event_native, w.as_ptr());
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
    w.init_common(lp, data);
    w.set_cb(None);
}

fn signal_start(w: LiveSignalWatcher<'_>, callback: SignalCallback, number: i32) {
    w.set_cb(Some(callback));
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

unsafe extern "C" fn signal_event_native(argv: *mut *mut c_void) {
    if argv.is_null() {
        return;
    }
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the live `SignalWatcher`.
    unsafe {
        let Some(w) = LiveSignalWatcher::from_raw(*argv) else {
            return;
        };
        if let Some(callback) = w.cb() {
            callback(w.as_ptr(), legacy::signal_number(w.uv_ptr()), w.data());
        }
    }
}

pub(crate) unsafe fn handle_signal_watcher_notification(handle: *mut c_void, _number: i32) {
    // SAFETY: Invoked by libuv on signal delivery with `handle->data` pointing to `SignalWatcher`.
    unsafe {
        let Some(w) = LiveSignalWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        dispatch(w.events(), signal_event_native, w.as_ptr());
    }
}

pub(crate) unsafe fn handle_signal_watcher_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv once the signal handle finishes closing.
    unsafe {
        let Some(w) = LiveSignalWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        if let Some(callback) = w.close_cb() {
            callback(w.as_ptr(), w.data());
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
export!(op "time_watcher_close", entry_time_watcher_close, LiveTimeWatcher<'_>, watcher_close, (callback: Option<TimeCallback>));
export!(init "signal_watcher_init", entry_signal_watcher_init, LiveSignalWatcher<'_>, signal_init);
export!(op "signal_watcher_start", entry_signal_watcher_start, LiveSignalWatcher<'_>, signal_start, (callback: SignalCallback, number: i32));
export!(op "signal_watcher_stop", entry_signal_watcher_stop, LiveSignalWatcher<'_>, signal_stop, ());
export!(op "signal_watcher_close", entry_signal_watcher_close, LiveSignalWatcher<'_>, watcher_close, (callback: Option<TimeCallback>));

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
    use super::{
        SignalWatcher, TimeWatcher, WatcherKind, build_watcher_event, runtime,
        should_skip_blockable_tick, time_event_native,
    };
    use core::{
        mem::{offset_of, size_of},
        ptr,
    };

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

    #[test]
    fn watcher_layouts_match_runtime_offsets() {
        assert_eq!(size_of::<TimeWatcher>(), 192);
        assert_eq!(size_of::<SignalWatcher>(), 184);
        assert_eq!(TimeWatcher::DATA_OFFSET, runtime::TIME_DATA);
        assert_eq!(TimeWatcher::CB_OFFSET, runtime::TIME_CB);
        assert_eq!(TimeWatcher::CLOSE_CB_OFFSET, runtime::TIME_CLOSE_CB);
        assert_eq!(TimeWatcher::EVENTS_OFFSET, runtime::TIME_EVENTS);
        assert_eq!(offset_of!(TimeWatcher, blockable), runtime::TIME_BLOCKABLE);
        assert_eq!(SignalWatcher::DATA_OFFSET, runtime::SIGNAL_DATA);
        assert_eq!(SignalWatcher::CB_OFFSET, runtime::SIGNAL_CB);
        assert_eq!(SignalWatcher::CLOSE_CB_OFFSET, runtime::SIGNAL_CLOSE_CB);
        assert_eq!(SignalWatcher::EVENTS_OFFSET, runtime::SIGNAL_EVENTS);
    }
}
