//! Timer and signal callbacks preserve queue versus immediate dispatch.
use super::{loop_state::LiveEventLoop, multiqueue as q, runtime};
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
#[derive(Clone, Copy)]
struct WatcherCommon<Cb: Copy> {
    data: *mut c_void,
    cb: Option<Cb>,
    close_cb: Option<TimeCallback>,
    events: *mut q::Queue,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TimeFields {
    common: WatcherCommon<TimeCallback>,
    blockable: bool,
}

impl From<TimeFields> for WatcherCommon<TimeCallback> {
    fn from(f: TimeFields) -> Self {
        f.common
    }
}

#[repr(C)]
struct TimeWatcher {
    uv: [MaybeUninit<u8>; runtime::TIME_DATA],
    fields: TimeFields,
}

#[repr(C)]
struct SignalWatcher {
    uv: [MaybeUninit<u8>; runtime::SIGNAL_DATA],
    fields: WatcherCommon<SignalCallback>,
}

trait WatcherKind: Sized {
    type Callback: Copy;
    type Fields: Copy + Into<WatcherCommon<Self::Callback>>;
    const FIELDS_OFFSET: usize;
    const INIT_UV: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32;
    const STOP_UV: unsafe extern "C" fn(*mut c_void) -> i32;
    const CLOSE_TRAMPOLINE: unsafe extern "C" fn(*mut c_void);
    fn init_fields(events: *mut q::Queue, data: *mut c_void) -> Self::Fields;
}

impl WatcherKind for TimeWatcher {
    type Callback = TimeCallback;
    type Fields = TimeFields;
    const FIELDS_OFFSET: usize = offset_of!(Self, fields);
    const INIT_UV: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32 = legacy::init_timer;
    const STOP_UV: unsafe extern "C" fn(*mut c_void) -> i32 = legacy::stop_timer;
    const CLOSE_TRAMPOLINE: unsafe extern "C" fn(*mut c_void) = legacy::time_watcher_closed;
    fn init_fields(events: *mut q::Queue, data: *mut c_void) -> Self::Fields {
        TimeFields {
            common: WatcherCommon {
                data,
                cb: None,
                close_cb: None,
                events,
            },
            blockable: false,
        }
    }
}

impl WatcherKind for SignalWatcher {
    type Callback = SignalCallback;
    type Fields = WatcherCommon<SignalCallback>;
    const FIELDS_OFFSET: usize = offset_of!(Self, fields);
    const INIT_UV: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32 = legacy::init_signal;
    const STOP_UV: unsafe extern "C" fn(*mut c_void) -> i32 = legacy::stop_signal;
    const CLOSE_TRAMPOLINE: unsafe extern "C" fn(*mut c_void) = legacy::signal_watcher_closed;
    fn init_fields(events: *mut q::Queue, data: *mut c_void) -> Self::Fields {
        WatcherCommon {
            data,
            cb: None,
            close_cb: None,
            events,
        }
    }
}

const _: () = {
    assert!(runtime::TIME_UV == 0);
    assert!(runtime::SIGNAL_UV == 0);
    assert!(offset_of!(TimeWatcher, fields.common.data) == runtime::TIME_DATA);
    assert!(offset_of!(TimeWatcher, fields.common.cb) == runtime::TIME_CB);
    assert!(offset_of!(TimeWatcher, fields.common.close_cb) == runtime::TIME_CLOSE_CB);
    assert!(offset_of!(TimeWatcher, fields.common.events) == runtime::TIME_EVENTS);
    assert!(offset_of!(TimeWatcher, fields.blockable) == runtime::TIME_BLOCKABLE);
    assert!(offset_of!(SignalWatcher, fields.data) == runtime::SIGNAL_DATA);
    assert!(offset_of!(SignalWatcher, fields.cb) == runtime::SIGNAL_CB);
    assert!(offset_of!(SignalWatcher, fields.close_cb) == runtime::SIGNAL_CLOSE_CB);
    assert!(offset_of!(SignalWatcher, fields.events) == runtime::SIGNAL_EVENTS);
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
    /// If non-null, `ptr` must point to a live, initialized native watcher `W` for `'a`.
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
        // Compile-time assertions above guarantee `uv` starts at offset 0 of `W`.
        self.ptr.as_ptr().cast()
    }

    #[inline(always)]
    fn fields_ptr<T>(self) -> *mut T {
        self.ptr.as_ptr().wrapping_byte_add(W::FIELDS_OFFSET).cast()
    }

    #[inline(always)]
    fn fields(self) -> W::Fields {
        // SAFETY: `LiveWatcher` points to an initialized `W` on the event loop thread; `W::Fields` is `Copy`.
        unsafe { self.fields_ptr::<W::Fields>().read() }
    }

    #[inline(always)]
    fn common(self) -> WatcherCommon<W::Callback> {
        self.fields().into()
    }

    #[inline(always)]
    fn write_common(self, common: WatcherCommon<W::Callback>) {
        // SAFETY: `WatcherCommon` starts at `W::FIELDS_OFFSET` past `uv`; `ptr::write` forms no `&mut` borrow.
        unsafe {
            self.fields_ptr::<WatcherCommon<W::Callback>>()
                .write(common)
        };
    }

    #[inline(always)]
    fn data(self) -> *mut c_void {
        self.common().data
    }

    #[inline(always)]
    fn cb(self) -> Option<W::Callback> {
        self.common().cb
    }

    #[inline(always)]
    fn set_cb(self, cb: Option<W::Callback>) {
        let mut c = self.common();
        c.cb = cb;
        self.write_common(c);
    }

    #[inline(always)]
    fn close_cb(self) -> Option<TimeCallback> {
        self.common().close_cb
    }

    #[inline(always)]
    fn set_close_cb(self, close_cb: Option<TimeCallback>) {
        let mut c = self.common();
        c.close_cb = close_cb;
        self.write_common(c);
    }

    #[inline(always)]
    fn events(self) -> *mut q::Queue {
        self.common().events
    }
}

impl<'a> LiveTimeWatcher<'a> {
    #[inline(always)]
    fn is_blockable(self) -> bool {
        self.fields().blockable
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

fn watcher_init<W: WatcherKind>(
    lp: LiveEventLoop<'_>,
    slot: &mut MaybeUninit<W>,
    data: *mut c_void,
) {
    let raw = slot.as_mut_ptr();
    let fields_ptr = raw.wrapping_byte_add(W::FIELDS_OFFSET).cast::<W::Fields>();
    let uv: *mut c_void = raw.cast();
    // SAFETY: `slot` is writable `W` storage (`uv` at offset 0, `fields` at `FIELDS_OFFSET`), and `lp` is live.
    unsafe {
        fields_ptr.write(W::init_fields(lp.queue(runtime::LOOP_FAST_EVENTS), data));
        (W::INIT_UV)(legacy::raw_loop(lp.as_ptr()), uv);
        legacy::set_handle_data(uv, uv);
    }
}

fn time_start(w: LiveTimeWatcher<'_>, callback: TimeCallback, timeout: u64, repeat: u64) {
    w.set_cb(Some(callback));
    // SAFETY: `w` is an initialized `TimeWatcher` on the event loop thread.
    unsafe {
        legacy::start_timer(w.uv_ptr(), legacy::time_watcher_tick, timeout, repeat);
    }
}

fn watcher_stop<W: WatcherKind>(w: LiveWatcher<'_, W>) {
    // SAFETY: `w` is an initialized watcher on the event loop thread.
    unsafe {
        (W::STOP_UV)(w.uv_ptr());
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

fn signal_start(w: LiveSignalWatcher<'_>, callback: SignalCallback, number: i32) {
    w.set_cb(Some(callback));
    // SAFETY: `w` is an initialized `SignalWatcher` on the event loop thread.
    unsafe {
        legacy::start_signal(w.uv_ptr(), legacy::signal_watcher_notification, number);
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
    (init $c_name:literal, $entry:ident, $raw_ty:ty, $kernel:ident) => {
        export!(@emit $c_name, $entry, (loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void), {
            // SAFETY: Caller passes valid `Loop` and aligned writable `$raw_ty` storage.
            let (lp, slot) = unsafe {
                (LiveEventLoop::from_raw(loop_), watcher.cast::<MaybeUninit<$raw_ty>>().as_mut())
            };
            let (Some(lp), Some(slot)) = (lp, slot) else {
                return;
            };
            $kernel(lp, slot, data);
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
export!(init "time_watcher_init", entry_time_watcher_init, TimeWatcher, watcher_init);
export!(op "time_watcher_start", entry_time_watcher_start, LiveTimeWatcher<'_>, time_start, (callback: TimeCallback, timeout: u64, repeat: u64));
export!(op "time_watcher_stop", entry_time_watcher_stop, LiveTimeWatcher<'_>, watcher_stop, ());
export!(op "time_watcher_close", entry_time_watcher_close, LiveTimeWatcher<'_>, watcher_close, (callback: Option<TimeCallback>));
export!(init "signal_watcher_init", entry_signal_watcher_init, SignalWatcher, watcher_init);
export!(op "signal_watcher_start", entry_signal_watcher_start, LiveSignalWatcher<'_>, signal_start, (callback: SignalCallback, number: i32));
export!(op "signal_watcher_stop", entry_signal_watcher_stop, LiveSignalWatcher<'_>, watcher_stop, ());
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
    use core::{mem::size_of, ptr};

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
        assert_eq!(TimeWatcher::FIELDS_OFFSET, runtime::TIME_DATA);
        assert_eq!(SignalWatcher::FIELDS_OFFSET, runtime::SIGNAL_DATA);
        let data = ptr::without_provenance_mut(0x5678);
        let time = TimeWatcher::init_fields(ptr::null_mut(), data);
        assert_eq!(time.common.data, data);
        assert!(time.common.cb.is_none() && time.common.close_cb.is_none() && !time.blockable);
        let sig = SignalWatcher::init_fields(ptr::null_mut(), data);
        assert_eq!(sig.data, data);
        assert!(sig.cb.is_none() && sig.close_cb.is_none());
    }
}
