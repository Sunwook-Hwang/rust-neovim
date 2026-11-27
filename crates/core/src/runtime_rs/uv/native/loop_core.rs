//! Native `uv_loop_t` event loop core (`uv_loop_*`, `uv_run`, `uv_stop`, `uv_walk`, `uv_now`, `uv_metrics_*`).

use core::cmp::Ordering as CmpOrdering;
use core::ffi::{c_int, c_void};
use core::ptr;
use core::sync::atomic::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::sync::{Arc, Mutex};

use crate::ffi::libc_ext;

use super::callbacks::{NativeAsync, NativeCheck, NativeIdle, NativePrepare};
use super::handle::{HANDLE_CLOSED, NativeHandleHeader};
use super::os::uv_hrtime;
use super::reactor::{Poller, ReadyEvent};
use super::req::AfterWorkCb;
use super::timer::NativeTimer;

const EINVAL: i32 = 22;
const EBUSY: i32 = 16;

const UV_RUN_DEFAULT: i32 = 0;
const UV_RUN_ONCE: i32 = 1;
const UV_RUN_NOWAIT: i32 = 2;

const UV_METRICS_IDLE_TIME: i32 = 1;
const TOKEN_WAKEUP: usize = usize::MAX;

#[cfg(target_os = "macos")]
const O_NONBLOCK: c_int = 0x0004;
#[cfg(target_os = "linux")]
const O_NONBLOCK: c_int = 0o4000;
const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const F_SETFD: c_int = 2;
const FD_CLOEXEC: c_int = 1;

pub(crate) struct Completion {
    pub(crate) req: usize,
    pub(crate) status: i32,
    pub(crate) after_cb: Option<AfterWorkCb>,
}

/// Thread-safe completion queue and wakeup pipe write-end shared via `Arc<Mutex<_>>`
/// between `LoopInner`, worker threads, and `NativeAsync` handles so cross-thread
/// `post_completion` / `uv_async_send` can never UAF `LoopInner` during `uv_loop_close`.
pub(crate) struct SharedLoopSync {
    pub(crate) completions: Vec<Completion>,
    pub(crate) wakeup_wr: c_int,
    pub(crate) closed: bool,
}

pub(crate) fn wake_shared(sync: &Arc<Mutex<SharedLoopSync>>) {
    let guard = sync
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !guard.closed {
        let byte: u8 = 1;
        // SAFETY: `guard.wakeup_wr` is live while `!guard.closed` under the mutex.
        unsafe {
            let _ = libc_ext::write(guard.wakeup_wr, (&raw const byte).cast(), 1);
        }
    }
}

pub(crate) fn post_completion_shared(sync: &Arc<Mutex<SharedLoopSync>>, item: Completion) {
    let mut guard = sync
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.completions.push(item);
    if !guard.closed {
        let byte: u8 = 1;
        // SAFETY: `guard.wakeup_wr` is live while `!guard.closed` under the mutex.
        unsafe {
            let _ = libc_ext::write(guard.wakeup_wr, (&raw const byte).cast(), 1);
        }
    }
}

pub(crate) type FdReadyCb = unsafe fn(*mut c_void, ReadyEvent);

pub(crate) struct FdWatcher {
    pub(crate) fd: c_int,
    pub(crate) handle: *mut c_void,
    pub(crate) cb: FdReadyCb,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct TimerEntry {
    expiry_ms: u64,
    start_id: u64,
    generation: u64,
    handle: usize,
}

impl Ord for TimerEntry {
    fn cmp(&self, other: &Self) -> CmpOrdering {
        // Reverse order for min-heap
        other
            .expiry_ms
            .cmp(&self.expiry_ms)
            .then_with(|| other.start_id.cmp(&self.start_id))
    }
}

impl PartialOrd for TimerEntry {
    fn partial_cmp(&self, other: &Self) -> Option<CmpOrdering> {
        Some(self.cmp(other))
    }
}

#[repr(C)]
struct UvMetrics {
    loop_count: u64,
    events: u64,
    events_waiting: u64,
    reserved: [*mut c_void; 13],
}

pub(crate) struct LoopInner {
    poller: Poller,
    wakeup_rd: c_int,
    now_ms: u64,
    stop_flag: bool,
    track_idle_time: bool,
    idle_time_ns: u64,
    loop_count: u64,
    events_total: u64,
    events_waiting: u64,
    active_handles: u32,
    active_reqs: u32,
    next_timer_id: u64,
    handles: Vec<*mut NativeHandleHeader>,
    closing: Vec<*mut NativeHandleHeader>,
    timers: BinaryHeap<TimerEntry>,
    stale_timers: usize,
    idles: Vec<*mut c_void>,
    prepares: Vec<*mut c_void>,
    checks: Vec<*mut c_void>,
    asyncs: Vec<*mut c_void>,
    fd_watchers: HashMap<usize, FdWatcher>,
    sync: Arc<Mutex<SharedLoopSync>>,
    ready_buf: Vec<ReadyEvent>,
}

impl Drop for LoopInner {
    fn drop(&mut self) {
        let mut guard = self
            .sync
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.closed = true;
        // SAFETY: `wakeup_wr` and `wakeup_rd` are owned by `LoopInner`; closing `wakeup_wr`
        // under `self.sync` guarantees no worker writes to a closed fd.
        unsafe {
            let _ = libc_ext::close(guard.wakeup_wr);
            let _ = libc_ext::close(self.wakeup_rd);
        }
    }
}

/// Embedded `uv_loop_t` header (offset 0 = `data`, fits easily within 1072 bytes).
#[repr(C)]
pub(crate) struct NativeLoop {
    pub(crate) data: *mut c_void,
    pub(crate) state: *mut LoopInner,
}

const _: () = assert!(core::mem::size_of::<NativeLoop>() <= 1072);

fn set_nonblock_cloexec(fd: c_int) {
    // SAFETY: `fd` is a freshly created pipe descriptor.
    unsafe {
        let _ = libc_ext::fcntl(fd, F_SETFD, FD_CLOEXEC);
        let flags = libc_ext::fcntl(fd, F_GETFL, 0);
        if flags >= 0 {
            let _ = libc_ext::fcntl(fd, F_SETFL, flags | O_NONBLOCK);
        }
    }
}

impl NativeLoop {
    #[inline]
    unsafe fn inner(&self) -> &LoopInner {
        // SAFETY: `self.state` is live between `uv_loop_init` and `uv_loop_close`.
        unsafe { &*self.state }
    }

    #[inline]
    unsafe fn inner_mut(&mut self) -> &mut LoopInner {
        // SAFETY: `self.state` is live between `uv_loop_init` and `uv_loop_close`.
        unsafe { &mut *self.state }
    }

    pub(crate) fn now_ms(&self) -> u64 {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe { self.inner().now_ms }
    }

    pub(crate) fn update_time(&mut self) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe {
            self.inner_mut().now_ms = uv_hrtime() / 1_000_000;
        }
    }

    pub(crate) fn next_timer_id(&mut self) -> u64 {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe {
            let inner = self.inner_mut();
            inner.next_timer_id = inner.next_timer_id.wrapping_add(1);
            inner.next_timer_id
        }
    }

    pub(crate) fn push_timer(
        &mut self,
        expiry_ms: u64,
        start_id: u64,
        generation: u64,
        handle: *mut c_void,
    ) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe {
            self.inner_mut().timers.push(TimerEntry {
                expiry_ms,
                start_id,
                generation,
                handle: handle.addr(),
            });
        }
    }

    pub(crate) fn note_stale_timer(&mut self) {
        // SAFETY: `self` is an initialized `NativeLoop`; all handles remaining in `timers`
        // are guaranteed live because `enqueue_closing` eagerly removes closed timers.
        unsafe {
            let inner = self.inner_mut();
            inner.stale_timers = inner.stale_timers.saturating_add(1);
            if inner.stale_timers >= 64 && inner.stale_timers * 2 >= inner.timers.len() {
                inner.timers.retain(|entry| {
                    let t = &*(entry.handle as *const NativeTimer);
                    t.header.is_active() && t.generation == entry.generation
                });
                inner.stale_timers = 0;
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn timer_heap_len(&self) -> usize {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe { self.inner().timers.len() }
    }

    pub(crate) fn inc_active_handles(&mut self) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe {
            let inner = self.inner_mut();
            inner.active_handles = inner.active_handles.saturating_add(1);
        }
    }

    pub(crate) fn dec_active_handles(&mut self) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe {
            let inner = self.inner_mut();
            inner.active_handles = inner.active_handles.saturating_sub(1);
        }
    }

    pub(crate) fn inc_active_reqs(&mut self) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe {
            let inner = self.inner_mut();
            inner.active_reqs = inner.active_reqs.saturating_add(1);
        }
    }

    pub(crate) fn register_handle(&mut self, h: *mut NativeHandleHeader) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe { self.inner_mut().handles.push(h) };
    }

    pub(crate) fn enqueue_closing(&mut self, h: *mut NativeHandleHeader) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe {
            let inner = self.inner_mut();
            let ptr = h.cast::<c_void>();
            let addr = ptr.addr();
            inner.idles.retain(|&x| x != ptr);
            inner.prepares.retain(|&x| x != ptr);
            inner.checks.retain(|&x| x != ptr);
            inner.asyncs.retain(|&x| x != ptr);
            let removed_fds: Vec<c_int> = inner
                .fd_watchers
                .values()
                .filter(|w| w.handle == ptr)
                .map(|w| w.fd)
                .collect();
            inner.fd_watchers.retain(|_, w| w.handle != ptr);
            for fd in removed_fds {
                inner.poller.remove(fd);
            }
            let before = inner.timers.len();
            inner.timers.retain(|e| e.handle != addr);
            let removed = before.saturating_sub(inner.timers.len());
            inner.stale_timers = inner.stale_timers.saturating_sub(removed);
            inner.closing.push(h);
        }
    }

    pub(crate) fn add_idle(&mut self, h: *mut c_void) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe { self.inner_mut().idles.push(h) };
    }
    pub(crate) fn remove_idle(&mut self, h: *mut c_void) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe { self.inner_mut().idles.retain(|&x| x != h) };
    }
    pub(crate) fn add_prepare(&mut self, h: *mut c_void) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe { self.inner_mut().prepares.push(h) };
    }
    pub(crate) fn remove_prepare(&mut self, h: *mut c_void) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe { self.inner_mut().prepares.retain(|&x| x != h) };
    }
    pub(crate) fn add_check(&mut self, h: *mut c_void) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe { self.inner_mut().checks.push(h) };
    }
    pub(crate) fn remove_check(&mut self, h: *mut c_void) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe { self.inner_mut().checks.retain(|&x| x != h) };
    }
    pub(crate) fn add_async(&mut self, h: *mut c_void) {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe { self.inner_mut().asyncs.push(h) };
    }

    pub(crate) fn shared_sync(&self) -> Arc<Mutex<SharedLoopSync>> {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe { Arc::clone(&self.inner().sync) }
    }

    /// Thread-safe wakeup of the poller via the non-blocking self-pipe.
    #[allow(dead_code)]
    pub(crate) fn wake(&self) {
        if self.state.is_null() {
            return;
        }
        // SAFETY: `self.state` is live; `wake_shared` writes under `SharedLoopSync` lock.
        unsafe { wake_shared(&(*self.state).sync) };
    }

    /// Thread-safe completion push from the worker threadpool.
    #[allow(dead_code)]
    pub(crate) fn post_completion(&self, item: Completion) {
        if self.state.is_null() {
            return;
        }
        // SAFETY: `self.state` is live; `post_completion_shared` pushes and wakes under one lock.
        unsafe { post_completion_shared(&(*self.state).sync, item) };
    }

    /// Register or update an fd watcher on this loop's `Poller`.
    #[allow(dead_code)]
    pub(crate) fn watch_fd(
        &mut self,
        fd: c_int,
        token: usize,
        readable: bool,
        writable: bool,
        mut watcher: FdWatcher,
    ) -> Result<(), i32> {
        watcher.fd = fd;
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe {
            let inner = self.inner_mut();
            inner.poller.set_interest(fd, token, readable, writable)?;
            if readable || writable {
                inner.fd_watchers.insert(token, watcher);
            } else {
                inner.fd_watchers.remove(&token);
            }
        }
        Ok(())
    }

    fn drain_wakeup(&self) {
        // SAFETY: `wakeup_rd` is non-blocking; drain all coalesced wakeup bytes.
        unsafe {
            let fd = self.inner().wakeup_rd;
            let mut buf = [0u8; 64];
            while libc_ext::read(fd, buf.as_mut_ptr().cast(), buf.len()) > 0 {}
        }
    }

    fn is_alive(&self) -> bool {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe {
            let inner = self.inner();
            inner.active_handles > 0 || inner.active_reqs > 0 || !inner.closing.is_empty()
        }
    }

    fn compute_timeout(&mut self) -> i32 {
        // SAFETY: `self` is an initialized `NativeLoop`.
        unsafe {
            let inner = self.inner_mut();
            if inner.stop_flag
                || !inner.idles.is_empty()
                || !inner.closing.is_empty()
                || inner
                    .sync
                    .lock()
                    .map(|q| !q.completions.is_empty())
                    .unwrap_or(false)
            {
                return 0;
            }
            if inner.active_handles == 0 && inner.active_reqs == 0 {
                return 0;
            }
            // Prune stale timer entries at heap top
            while let Some(&top) = inner.timers.peek() {
                let t = &*(top.handle as *const NativeTimer);
                if !t.header.is_active() || t.generation != top.generation {
                    inner.timers.pop();
                    continue;
                }
                if top.expiry_ms <= inner.now_ms {
                    return 0;
                }
                let diff = top.expiry_ms - inner.now_ms;
                return diff.min(i32::MAX as u64) as i32;
            }
            -1
        }
    }

    unsafe fn run_timers(&mut self) {
        // SAFETY: Runs on the owning loop thread.
        unsafe {
            // Snapshot the timer counter on entry so `timeout == 0` timers started/restarted
            // inside a timer callback are deferred to the next loop iteration (matching libuv).
            let max_start_id = self.inner().next_timer_id;
            let mut deferred = Vec::new();
            loop {
                let next = {
                    let inner = self.inner_mut();
                    let Some(&top) = inner.timers.peek() else {
                        break;
                    };
                    let t = &*(top.handle as *const NativeTimer);
                    if !t.header.is_active() || t.generation != top.generation {
                        inner.timers.pop();
                        inner.stale_timers = inner.stale_timers.saturating_sub(1);
                        continue;
                    }
                    if top.expiry_ms > inner.now_ms {
                        break;
                    }
                    inner.timers.pop();
                    if top.start_id > max_start_id {
                        deferred.push(top);
                        continue;
                    }
                    top
                };
                let t_ptr = next.handle as *mut NativeTimer;
                let t = &mut *t_ptr;
                let cb = t.cb;
                t.header.set_active(false);
                if t.repeat_ms > 0
                    && !t.header.is_closing()
                    && let Some(cb_fn) = cb
                {
                    let _ =
                        super::timer::uv_timer_start(t_ptr.cast(), cb_fn, t.repeat_ms, t.repeat_ms);
                }
                if let Some(cb_fn) = cb {
                    cb_fn(t_ptr.cast());
                }
            }
            if !deferred.is_empty() {
                let inner = self.inner_mut();
                for entry in deferred {
                    let hdr_ptr = entry.handle as *mut NativeHandleHeader;
                    // Verify the timer was not closed/stopped/restarted by a sibling callback
                    // in this tick before reinserting into the heap (prevents UAF).
                    if inner.handles.contains(&hdr_ptr) {
                        let t = &*(entry.handle as *const NativeTimer);
                        if !t.header.is_closing()
                            && t.header.is_active()
                            && t.generation == entry.generation
                        {
                            inner.timers.push(entry);
                        }
                    }
                }
            }
        }
    }

    unsafe fn run_completions(&mut self) {
        // SAFETY: Runs on the owning loop thread.
        unsafe {
            let drained: Vec<Completion> = {
                let mut q = self
                    .inner()
                    .sync
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                core::mem::take(&mut q.completions)
            };
            for item in drained {
                let inner = self.inner_mut();
                inner.active_reqs = inner.active_reqs.saturating_sub(1);
                if let Some(cb) = item.after_cb {
                    cb(item.req as *mut c_void, item.status);
                }
            }
        }
    }

    unsafe fn run_asyncs(&mut self) {
        // SAFETY: Runs on the owning loop thread; snapshot handles before invoking callbacks.
        unsafe {
            let snapshot: Vec<*mut c_void> = self.inner().asyncs.clone();
            for ptr in snapshot {
                let a = &*(ptr.cast::<NativeAsync>());
                if !a.header.is_closing()
                    && a.pending.swap(false, Ordering::AcqRel)
                    && let Some(cb) = a.cb
                {
                    cb(ptr);
                }
            }
        }
    }

    unsafe fn run_simple_list(list: Vec<*mut c_void>) {
        // SAFETY: Runs on the owning loop thread.
        unsafe {
            for ptr in list {
                let hdr = &*(ptr.cast::<NativeHandleHeader>());
                if hdr.is_active() && !hdr.is_closing() {
                    // `NativeIdle`, `NativePrepare`, `NativeCheck` share the exact same layout.
                    if let Some(cb) = (*(ptr.cast::<NativeIdle>())).cb {
                        cb(ptr);
                    }
                }
            }
        }
    }

    unsafe fn run_closing(&mut self) {
        // SAFETY: Runs on the owning loop thread.
        unsafe {
            let closing = core::mem::take(&mut self.inner_mut().closing);
            for hdr_ptr in closing {
                self.inner_mut().handles.retain(|&h| h != hdr_ptr);
                let cb = (*hdr_ptr).close_cb.take();
                (*hdr_ptr).flags.fetch_or(HANDLE_CLOSED, Ordering::AcqRel);
                if (*hdr_ptr).kind == 1 {
                    // Take the `Arc<Mutex<SharedLoopSync>>` under the lock, then drop the
                    // `Mutex` slot before `close_cb` frees the `NativeAsync` storage.
                    let async_ptr = hdr_ptr.cast::<NativeAsync>();
                    let detached = (*async_ptr)
                        .sync
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .take();
                    drop(detached);
                    ptr::drop_in_place(&raw mut (*async_ptr).sync);
                }
                if let Some(close_cb) = cb {
                    close_cb(hdr_ptr.cast());
                }
            }
        }
    }
}

pub(crate) fn uv_loop_size() -> usize {
    core::mem::size_of::<NativeLoop>().max(64)
}

/// # Safety
/// `loop_` must point to writable `NativeLoop` storage.
pub(crate) unsafe fn uv_loop_init(loop_: *mut c_void) -> i32 {
    if loop_.is_null() {
        return -EINVAL;
    }
    let poller = match Poller::new() {
        Ok(p) => p,
        Err(e) => return e,
    };
    let mut fds = [0 as c_int; 2];
    // SAFETY: `pipe` initializes `fds[0..2]`.
    if unsafe { libc_ext::pipe(fds.as_mut_ptr()) } != 0 {
        return -EINVAL;
    }
    set_nonblock_cloexec(fds[0]);
    set_nonblock_cloexec(fds[1]);
    if let Err(e) = poller.set_interest(fds[0], TOKEN_WAKEUP, true, false) {
        // SAFETY: Closing freshly created pipe descriptors on init error.
        unsafe {
            let _ = libc_ext::close(fds[0]);
            let _ = libc_ext::close(fds[1]);
        }
        return e;
    }
    let inner = Box::into_raw(Box::new(LoopInner {
        poller,
        wakeup_rd: fds[0],
        now_ms: uv_hrtime() / 1_000_000,
        stop_flag: false,
        track_idle_time: false,
        idle_time_ns: 0,
        loop_count: 0,
        events_total: 0,
        events_waiting: 0,
        active_handles: 0,
        active_reqs: 0,
        next_timer_id: 0,
        handles: Vec::new(),
        closing: Vec::new(),
        timers: BinaryHeap::new(),
        stale_timers: 0,
        idles: Vec::new(),
        prepares: Vec::new(),
        checks: Vec::new(),
        asyncs: Vec::new(),
        fd_watchers: HashMap::new(),
        sync: Arc::new(Mutex::new(SharedLoopSync {
            completions: Vec::new(),
            wakeup_wr: fds[1],
            closed: false,
        })),
        ready_buf: Vec::with_capacity(64),
    }));
    // SAFETY: Caller provides writable `NativeLoop` storage.
    unsafe {
        loop_.cast::<NativeLoop>().write(NativeLoop {
            data: ptr::null_mut(),
            state: inner,
        });
    }
    0
}

/// # Safety
/// `loop_` must point to an initialized `NativeLoop`.
pub(crate) unsafe fn uv_loop_close(loop_: *mut c_void) -> i32 {
    if loop_.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized `NativeLoop`.
    unsafe {
        let lp = &mut *loop_.cast::<NativeLoop>();
        if lp.state.is_null() {
            return 0;
        }
        if !lp.inner().handles.is_empty() || lp.inner().active_reqs > 0 {
            return -EBUSY;
        }
        let _ = Box::from_raw(lp.state);
        lp.state = ptr::null_mut();
    }
    0
}

/// # Safety
/// `loop_` must point to an initialized `NativeLoop`.
pub(crate) unsafe fn uv_loop_alive(loop_: *const c_void) -> i32 {
    if loop_.is_null() {
        return 0;
    }
    // SAFETY: Caller supplies an initialized `NativeLoop`.
    unsafe { i32::from((*loop_.cast::<NativeLoop>()).is_alive()) }
}

/// # Safety
/// `loop_` must point to an initialized `NativeLoop`.
pub(crate) unsafe fn uv_stop(loop_: *mut c_void) {
    if loop_.is_null() {
        return;
    }
    // SAFETY: Caller supplies an initialized `NativeLoop`.
    unsafe {
        (*loop_.cast::<NativeLoop>()).inner_mut().stop_flag = true;
    }
}

/// # Safety
/// `loop_` must point to an initialized `NativeLoop`.
pub(crate) unsafe fn uv_now(loop_: *const c_void) -> u64 {
    if loop_.is_null() {
        return 0;
    }
    // SAFETY: Caller supplies an initialized `NativeLoop`.
    unsafe { (*loop_.cast::<NativeLoop>()).now_ms() }
}

/// # Safety
/// `loop_` must point to an initialized `NativeLoop`.
pub(crate) unsafe fn uv_update_time(loop_: *mut c_void) {
    if loop_.is_null() {
        return;
    }
    // SAFETY: Caller supplies an initialized `NativeLoop`.
    unsafe { (*loop_.cast::<NativeLoop>()).update_time() }
}

/// # Safety
/// `loop_` must point to an initialized `NativeLoop`.
pub(crate) unsafe fn uv_backend_fd(loop_: *const c_void) -> i32 {
    if loop_.is_null() {
        return -1;
    }
    // SAFETY: Caller supplies an initialized `NativeLoop`.
    unsafe { (*loop_.cast::<NativeLoop>()).inner().poller.backend_fd() }
}

/// # Safety
/// `loop_` must point to an initialized `NativeLoop`.
pub(crate) unsafe fn uv_backend_timeout(loop_: *const c_void) -> i32 {
    if loop_.is_null() {
        return 0;
    }
    // SAFETY: Caller supplies an initialized `NativeLoop`.
    unsafe { (*loop_.cast::<NativeLoop>().cast_mut()).compute_timeout() }
}

/// # Safety
/// `loop_` must point to an initialized `NativeLoop`.
pub(crate) unsafe fn uv_walk(
    loop_: *mut c_void,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
    arg: *mut c_void,
) {
    if loop_.is_null() {
        return;
    }
    // SAFETY: Snapshot handles so callbacks can safely close/mutate handles during walk.
    unsafe {
        let handles = (*loop_.cast::<NativeLoop>()).inner().handles.clone();
        for h in handles {
            cb(h.cast(), arg);
        }
    }
}

/// # Safety
/// `loop_` must point to an initialized `NativeLoop`.
pub(crate) unsafe fn uv_loop_configure_option(loop_: *mut c_void, option: i32) -> i32 {
    if loop_.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized `NativeLoop`.
    unsafe {
        let lp = &mut *loop_.cast::<NativeLoop>();
        match option {
            UV_METRICS_IDLE_TIME => {
                lp.inner_mut().track_idle_time = true;
                0
            }
            _ => -EINVAL,
        }
    }
}

/// # Safety
/// `loop_` must point to an initialized `NativeLoop`.
pub(crate) unsafe fn uv_metrics_idle_time(loop_: *mut c_void) -> u64 {
    if loop_.is_null() {
        return 0;
    }
    // SAFETY: Caller supplies an initialized `NativeLoop`.
    unsafe { (*loop_.cast::<NativeLoop>()).inner().idle_time_ns }
}

/// # Safety
/// `loop_` must be an initialized `NativeLoop`; `metrics` must point to writable `uv_metrics_t`.
pub(crate) unsafe fn uv_metrics_info(loop_: *mut c_void, metrics: *mut c_void) -> i32 {
    if loop_.is_null() || metrics.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies valid `NativeLoop` and `UvMetrics` storage.
    unsafe {
        let inner = (*loop_.cast::<NativeLoop>()).inner();
        metrics.cast::<UvMetrics>().write(UvMetrics {
            loop_count: inner.loop_count,
            events: inner.events_total,
            events_waiting: inner.events_waiting,
            reserved: [ptr::null_mut(); 13],
        });
    }
    0
}

/// # Safety
/// `loop_` must point to an initialized `NativeLoop`.
pub(crate) unsafe fn uv_run(loop_: *mut c_void, mode: i32) -> i32 {
    if loop_.is_null() {
        return -EINVAL;
    }
    // SAFETY: Runs the event loop tick sequence on the owning thread.
    unsafe {
        let lp = &mut *loop_.cast::<NativeLoop>();
        let mut r = lp.is_alive();
        if r {
            lp.update_time();
        }
        while r && !lp.inner().stop_flag {
            lp.inner_mut().loop_count = lp.inner().loop_count.wrapping_add(1);
            lp.run_timers();
            lp.run_completions();
            let idles = lp.inner().idles.clone();
            NativeLoop::run_simple_list(idles);
            let prepares = lp.inner().prepares.clone();
            NativeLoop::run_simple_list(prepares);

            let timeout = if mode == UV_RUN_NOWAIT {
                0
            } else {
                lp.compute_timeout()
            };

            let track = lp.inner().track_idle_time;
            let poll_start = if track { uv_hrtime() } else { 0 };
            let mut ready = core::mem::take(&mut lp.inner_mut().ready_buf);
            let _ = lp.inner().poller.poll(timeout, &mut ready);
            if track {
                lp.inner_mut().idle_time_ns = lp
                    .inner()
                    .idle_time_ns
                    .saturating_add(uv_hrtime().saturating_sub(poll_start));
            }
            let ev_count = ready.len() as u64;
            lp.inner_mut().events_waiting = ev_count;
            lp.inner_mut().events_total = lp.inner().events_total.wrapping_add(ev_count);

            let mut woke = false;
            for ev in &ready {
                if ev.token == TOKEN_WAKEUP {
                    woke = true;
                } else if let Some(w) = lp.inner().fd_watchers.get(&ev.token) {
                    let (handle, cb) = (w.handle, w.cb);
                    cb(handle, *ev);
                }
            }
            lp.inner_mut().ready_buf = ready;
            if woke {
                lp.drain_wakeup();
            }
            // Always drain pending asyncs and completions after poll (even when `poll(0)` or
            // another fd returned before the wakeup pipe byte was observed).
            lp.run_asyncs();
            lp.run_completions();

            lp.update_time();
            let checks = lp.inner().checks.clone();
            NativeLoop::run_simple_list(checks);
            lp.run_closing();

            if mode == UV_RUN_ONCE {
                lp.update_time();
                lp.run_timers();
            }
            r = lp.is_alive();
            if mode == UV_RUN_ONCE || mode == UV_RUN_NOWAIT {
                break;
            }
        }
        if lp.inner().stop_flag {
            lp.inner_mut().stop_flag = false;
        }
        i32::from(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{MaybeUninit, offset_of};
    use core::sync::atomic::{AtomicUsize, Ordering as AOrd};

    use super::super::callbacks::*;
    use super::super::handle::*;
    use super::super::req::*;
    use super::super::timer::*;

    #[test]
    fn abi_header_offsets_match_libuv() {
        assert_eq!(offset_of!(NativeLoop, data), 0);
        assert_eq!(offset_of!(NativeHandleHeader, data), 0);
        assert_eq!(offset_of!(NativeReqHeader, data), 0);
    }

    #[test]
    fn timers_idle_prepare_check_async_and_work_run_end_to_end() {
        static TIMER_HITS: AtomicUsize = AtomicUsize::new(0);
        static ORDER: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
        static ASYNC_HIT: AtomicUsize = AtomicUsize::new(0);
        static WORK_DONE: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "C" fn on_timer(h: *mut c_void) {
            let n = TIMER_HITS.fetch_add(1, AOrd::SeqCst) + 1;
            if n >= 2 {
                // SAFETY: `h` is a live `NativeTimer`.
                unsafe {
                    uv_timer_stop(h);
                    uv_close(h, None);
                }
            }
        }
        unsafe extern "C" fn on_idle(h: *mut c_void) {
            ORDER.lock().unwrap().push("idle");
            // SAFETY: `h` is a live `NativeIdle`.
            unsafe {
                uv_idle_stop(h);
                uv_close(h, None);
            }
        }
        unsafe extern "C" fn on_prepare(h: *mut c_void) {
            ORDER.lock().unwrap().push("prepare");
            // SAFETY: `h` is a live `NativePrepare`.
            unsafe {
                uv_prepare_stop(h);
                uv_close(h, None);
            }
        }
        unsafe extern "C" fn on_check(h: *mut c_void) {
            ORDER.lock().unwrap().push("check");
            // SAFETY: `h` is a live `NativeCheck`.
            unsafe {
                uv_check_stop(h);
                uv_close(h, None);
            }
        }
        unsafe extern "C" fn on_async(h: *mut c_void) {
            ASYNC_HIT.fetch_add(1, AOrd::SeqCst);
            // SAFETY: `h` is a live `NativeAsync`.
            unsafe { uv_close(h, None) };
        }
        unsafe extern "C" fn on_work(_r: *mut c_void) {
            WORK_DONE.fetch_add(10, AOrd::SeqCst);
        }
        unsafe extern "C" fn on_after_work(_r: *mut c_void, status: i32) {
            assert_eq!(status, 0);
            WORK_DONE.fetch_add(1, AOrd::SeqCst);
        }

        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut timer = MaybeUninit::<NativeTimer>::zeroed();
        let mut idle = MaybeUninit::<NativeIdle>::zeroed();
        let mut prep = MaybeUninit::<NativePrepare>::zeroed();
        let mut chk = MaybeUninit::<NativeCheck>::zeroed();
        let mut async_h = MaybeUninit::<NativeAsync>::zeroed();
        let mut work = MaybeUninit::<NativeWorkReq>::zeroed();

        // SAFETY: All stack handles outlive `uv_run` and `uv_loop_close`.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);
            assert_eq!(uv_loop_configure_option(lp_ptr, UV_METRICS_IDLE_TIME), 0);
            assert!(uv_backend_fd(lp_ptr) >= 0);

            assert_eq!(uv_timer_init(lp_ptr, timer.as_mut_ptr().cast()), 0);
            assert_eq!(uv_timer_start(timer.as_mut_ptr().cast(), on_timer, 1, 2), 0);
            assert_eq!(uv_timer_get_repeat(timer.as_ptr().cast()), 2);

            assert_eq!(uv_idle_init(lp_ptr, idle.as_mut_ptr().cast()), 0);
            assert_eq!(uv_idle_start(idle.as_mut_ptr().cast(), on_idle), 0);
            assert_eq!(uv_prepare_init(lp_ptr, prep.as_mut_ptr().cast()), 0);
            assert_eq!(uv_prepare_start(prep.as_mut_ptr().cast(), on_prepare), 0);
            assert_eq!(uv_check_init(lp_ptr, chk.as_mut_ptr().cast()), 0);
            assert_eq!(uv_check_start(chk.as_mut_ptr().cast(), on_check), 0);

            assert_eq!(
                uv_async_init(lp_ptr, async_h.as_mut_ptr().cast(), on_async),
                0
            );
            let async_addr = async_h.as_mut_ptr().addr();
            let sender = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(5));
                assert_eq!(uv_async_send(async_addr as *mut c_void), 0);
            });

            assert_eq!(
                uv_queue_work(
                    lp_ptr,
                    work.as_mut_ptr().cast(),
                    on_work,
                    Some(on_after_work)
                ),
                0
            );

            // Loop must be EBUSY while handles are open
            assert_eq!(uv_loop_close(lp_ptr), -EBUSY);
            assert_eq!(uv_run(lp_ptr, UV_RUN_DEFAULT), 0);
            sender.join().unwrap();
            assert_eq!(uv_loop_close(lp_ptr), 0);
        }

        assert_eq!(TIMER_HITS.load(AOrd::SeqCst), 2);
        assert_eq!(*ORDER.lock().unwrap(), vec!["idle", "prepare", "check"]);
        assert_eq!(ASYNC_HIT.load(AOrd::SeqCst), 1);
        assert_eq!(WORK_DONE.load(AOrd::SeqCst), 11);
    }

    #[test]
    fn ref_unref_walk_stop_and_fd_watcher_work_end_to_end() {
        static FD_READ_HIT: AtomicUsize = AtomicUsize::new(0);
        static WALK_COUNT: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "C" fn noop_timer(_h: *mut c_void) {}
        unsafe extern "C" fn on_walk(_h: *mut c_void, _arg: *mut c_void) {
            WALK_COUNT.fetch_add(1, AOrd::SeqCst);
        }
        unsafe fn on_fd_ready(ctx: *mut c_void, ev: ReadyEvent) {
            if ev.readable {
                FD_READ_HIT.fetch_add(1, AOrd::SeqCst);
                // SAFETY: `ctx` is `*mut NativeLoop`.
                unsafe { uv_stop(ctx) };
            }
        }

        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut timer = MaybeUninit::<NativeTimer>::zeroed();
        let mut fds = [0 as c_int; 2];

        // SAFETY: All stack handles and fds are cleaned up before return.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);
            assert_eq!(uv_timer_init(lp_ptr, timer.as_mut_ptr().cast()), 0);
            assert_eq!(
                uv_timer_start(timer.as_mut_ptr().cast(), noop_timer, 60_000, 0),
                0
            );
            assert_eq!(uv_loop_alive(lp_ptr), 1);
            assert!(uv_timer_get_due_in(timer.as_ptr().cast()) > 0);
            assert_eq!(uv_has_ref(timer.as_ptr().cast()), 1);

            // Unreffing the sole active timer makes the loop non-alive immediately
            uv_unref(timer.as_mut_ptr().cast());
            assert_eq!(uv_has_ref(timer.as_ptr().cast()), 0);
            assert_eq!(uv_loop_alive(lp_ptr), 0);
            assert_eq!(uv_run(lp_ptr, UV_RUN_DEFAULT), 0);

            // Re-ref and test uv_walk + poller fd watcher readiness
            uv_ref(timer.as_mut_ptr().cast());
            WALK_COUNT.store(0, AOrd::SeqCst);
            uv_walk(lp_ptr, on_walk, ptr::null_mut());
            assert_eq!(WALK_COUNT.load(AOrd::SeqCst), 1);

            assert_eq!(libc_ext::pipe(fds.as_mut_ptr()), 0);
            set_nonblock_cloexec(fds[0]);
            set_nonblock_cloexec(fds[1]);
            let byte: u8 = 42;
            assert_eq!(libc_ext::write(fds[1], (&raw const byte).cast(), 1), 1);

            let token = 0x1234usize;
            (*lp_ptr.cast::<NativeLoop>())
                .watch_fd(
                    fds[0],
                    token,
                    true,
                    false,
                    FdWatcher {
                        fd: fds[0],
                        handle: lp_ptr,
                        cb: on_fd_ready,
                    },
                )
                .unwrap();

            assert_eq!(uv_run(lp_ptr, UV_RUN_ONCE), 1);
            assert_eq!(FD_READ_HIT.load(AOrd::SeqCst), 1);

            let _ = (*lp_ptr.cast::<NativeLoop>()).watch_fd(
                fds[0],
                token,
                false,
                false,
                FdWatcher {
                    fd: fds[0],
                    handle: ptr::null_mut(),
                    cb: on_fd_ready,
                },
            );
            let _ = libc_ext::close(fds[0]);
            let _ = libc_ext::close(fds[1]);

            uv_close(timer.as_mut_ptr().cast(), None);
            assert_eq!(uv_run(lp_ptr, UV_RUN_NOWAIT), 0);
            assert_eq!(uv_loop_close(lp_ptr), 0);
        }
    }

    #[test]
    fn close_frees_heap_handles_without_uaf_on_next_tick() {
        static CLOSED_COUNT: AtomicUsize = AtomicUsize::new(0);
        static SURVIVOR_HITS: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "C" fn noop(_h: *mut c_void) {}
        unsafe extern "C" fn on_survivor(h: *mut c_void) {
            SURVIVOR_HITS.fetch_add(1, AOrd::SeqCst);
            // SAFETY: `h` is a live `NativeTimer`.
            unsafe { uv_close(h, None) };
        }
        unsafe extern "C-unwind" fn free_timer(h: *mut c_void) {
            CLOSED_COUNT.fetch_add(1, AOrd::SeqCst);
            // SAFETY: `h` was allocated via `Box::into_raw(Box::new(MaybeUninit::<NativeTimer>::zeroed()))`.
            unsafe { drop(Box::from_raw(h.cast::<NativeTimer>())) };
        }
        unsafe extern "C-unwind" fn free_idle(h: *mut c_void) {
            CLOSED_COUNT.fetch_add(1, AOrd::SeqCst);
            // SAFETY: `h` was allocated via `Box::into_raw`.
            unsafe { drop(Box::from_raw(h.cast::<NativeIdle>())) };
        }
        unsafe extern "C-unwind" fn free_prepare(h: *mut c_void) {
            CLOSED_COUNT.fetch_add(1, AOrd::SeqCst);
            // SAFETY: `h` was allocated via `Box::into_raw`.
            unsafe { drop(Box::from_raw(h.cast::<NativePrepare>())) };
        }
        unsafe extern "C-unwind" fn free_check(h: *mut c_void) {
            CLOSED_COUNT.fetch_add(1, AOrd::SeqCst);
            // SAFETY: `h` was allocated via `Box::into_raw`.
            unsafe { drop(Box::from_raw(h.cast::<NativeCheck>())) };
        }
        unsafe extern "C-unwind" fn free_async(h: *mut c_void) {
            CLOSED_COUNT.fetch_add(1, AOrd::SeqCst);
            // SAFETY: `h` was allocated via `Box::into_raw`.
            unsafe { drop(Box::from_raw(h.cast::<NativeAsync>())) };
        }

        CLOSED_COUNT.store(0, AOrd::SeqCst);
        SURVIVOR_HITS.store(0, AOrd::SeqCst);

        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut survivor = MaybeUninit::<NativeTimer>::zeroed();

        // SAFETY: All heap handles are freed in their respective `close_cb`s.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);

            let t_box =
                Box::into_raw(Box::new(MaybeUninit::<NativeTimer>::zeroed())).cast::<c_void>();
            let i_box =
                Box::into_raw(Box::new(MaybeUninit::<NativeIdle>::zeroed())).cast::<c_void>();
            let p_box =
                Box::into_raw(Box::new(MaybeUninit::<NativePrepare>::zeroed())).cast::<c_void>();
            let c_box =
                Box::into_raw(Box::new(MaybeUninit::<NativeCheck>::zeroed())).cast::<c_void>();
            let a_box =
                Box::into_raw(Box::new(MaybeUninit::<NativeAsync>::zeroed())).cast::<c_void>();

            assert_eq!(uv_timer_init(lp_ptr, t_box), 0);
            assert_eq!(uv_timer_start(t_box, noop, 5_000, 0), 0);
            assert_eq!(uv_idle_init(lp_ptr, i_box), 0);
            assert_eq!(uv_idle_start(i_box, noop), 0);
            assert_eq!(uv_prepare_init(lp_ptr, p_box), 0);
            assert_eq!(uv_prepare_start(p_box, noop), 0);
            assert_eq!(uv_check_init(lp_ptr, c_box), 0);
            assert_eq!(uv_check_start(c_box, noop), 0);
            assert_eq!(uv_async_init(lp_ptr, a_box, noop), 0);

            // Close all five handles; `run_closing` frees their heap memory at end of tick 1.
            uv_close(t_box, Some(free_timer));
            uv_close(i_box, Some(free_idle));
            uv_close(p_box, Some(free_prepare));
            uv_close(c_box, Some(free_check));
            uv_close(a_box, Some(free_async));
            assert_eq!(uv_run(lp_ptr, UV_RUN_NOWAIT), 0);
            assert_eq!(CLOSED_COUNT.load(AOrd::SeqCst), 5);
            assert_eq!((*lp_ptr.cast::<NativeLoop>()).timer_heap_len(), 0);

            // Tick 2 with a fresh timer must not touch any freed handle pointer.
            assert_eq!(uv_timer_init(lp_ptr, survivor.as_mut_ptr().cast()), 0);
            assert_eq!(
                uv_timer_start(survivor.as_mut_ptr().cast(), on_survivor, 0, 0),
                0
            );
            assert_eq!(uv_run(lp_ptr, UV_RUN_DEFAULT), 0);
            assert_eq!(SURVIVOR_HITS.load(AOrd::SeqCst), 1);
            assert_eq!(uv_loop_close(lp_ptr), 0);
        }
    }

    #[test]
    fn callback_closing_self_and_sibling_handle_skips_closed_sibling() {
        static SIBLING_HITS: AtomicUsize = AtomicUsize::new(0);
        static FIRST_HITS: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "C" fn on_first(h: *mut c_void) {
            FIRST_HITS.fetch_add(1, AOrd::SeqCst);
            // SAFETY: `data` stores the sibling `*mut c_void`.
            unsafe {
                let sibling = uv_handle_get_data(h);
                uv_close(sibling, None);
                uv_close(h, None);
            }
        }
        unsafe extern "C" fn on_sibling(_h: *mut c_void) {
            SIBLING_HITS.fetch_add(1, AOrd::SeqCst);
        }

        FIRST_HITS.store(0, AOrd::SeqCst);
        SIBLING_HITS.store(0, AOrd::SeqCst);

        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut first = MaybeUninit::<NativeIdle>::zeroed();
        let mut sibling = MaybeUninit::<NativeIdle>::zeroed();

        // SAFETY: Stack handles live past `uv_loop_close`.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);
            assert_eq!(uv_idle_init(lp_ptr, first.as_mut_ptr().cast()), 0);
            assert_eq!(uv_idle_init(lp_ptr, sibling.as_mut_ptr().cast()), 0);
            uv_handle_set_data(first.as_mut_ptr().cast(), sibling.as_mut_ptr().cast());
            assert_eq!(uv_idle_start(first.as_mut_ptr().cast(), on_first), 0);
            assert_eq!(uv_idle_start(sibling.as_mut_ptr().cast(), on_sibling), 0);

            assert_eq!(uv_run(lp_ptr, UV_RUN_DEFAULT), 0);
            assert_eq!(FIRST_HITS.load(AOrd::SeqCst), 1);
            assert_eq!(SIBLING_HITS.load(AOrd::SeqCst), 0);
            assert_eq!(uv_loop_close(lp_ptr), 0);
        }
    }

    #[test]
    fn concurrent_work_cancel_is_race_free() {
        use core::sync::atomic::AtomicBool;
        static RELEASE: AtomicBool = AtomicBool::new(false);
        static WORK_RAN: AtomicUsize = AtomicUsize::new(0);
        static AFTER_OK: AtomicUsize = AtomicUsize::new(0);
        static AFTER_CANCELED: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "C" fn blocking_work(_r: *mut c_void) {
            while !RELEASE.load(AOrd::Acquire) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            WORK_RAN.fetch_add(1, AOrd::SeqCst);
        }
        unsafe extern "C" fn fast_work(_r: *mut c_void) {
            WORK_RAN.fetch_add(1, AOrd::SeqCst);
        }
        unsafe extern "C" fn on_after(_r: *mut c_void, status: i32) {
            if status == 0 {
                AFTER_OK.fetch_add(1, AOrd::SeqCst);
            } else {
                AFTER_CANCELED.fetch_add(1, AOrd::SeqCst);
            }
        }

        RELEASE.store(false, AOrd::Release);
        WORK_RAN.store(0, AOrd::SeqCst);
        AFTER_OK.store(0, AOrd::SeqCst);
        AFTER_CANCELED.store(0, AOrd::SeqCst);

        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut blockers: Vec<Box<MaybeUninit<NativeWorkReq>>> = (0..8)
            .map(|_| Box::new(MaybeUninit::<NativeWorkReq>::zeroed()))
            .collect();
        let mut targets: Vec<Box<MaybeUninit<NativeWorkReq>>> = (0..16)
            .map(|_| Box::new(MaybeUninit::<NativeWorkReq>::zeroed()))
            .collect();

        // SAFETY: All `NativeWorkReq` boxes stay alive until `uv_run(UV_RUN_DEFAULT)` finishes.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);

            for b in &mut blockers {
                assert_eq!(
                    uv_queue_work(lp_ptr, b.as_mut_ptr().cast(), blocking_work, Some(on_after)),
                    0
                );
            }
            for t in &mut targets {
                assert_eq!(
                    uv_queue_work(lp_ptr, t.as_mut_ptr().cast(), fast_work, Some(on_after)),
                    0
                );
            }

            let mut canceled_calls = 0usize;
            for t in &mut targets {
                if uv_cancel(t.as_mut_ptr().cast()) == 0 {
                    canceled_calls += 1;
                }
            }
            RELEASE.store(true, AOrd::Release);

            assert_eq!(uv_run(lp_ptr, UV_RUN_DEFAULT), 0);
            assert_eq!(uv_loop_close(lp_ptr), 0);

            let ok = AFTER_OK.load(AOrd::SeqCst);
            let canceled = AFTER_CANCELED.load(AOrd::SeqCst);
            assert_eq!(ok + canceled, blockers.len() + targets.len());
            assert_eq!(canceled, canceled_calls);
            assert_eq!(WORK_RAN.load(AOrd::SeqCst), ok);
            assert!(canceled_calls > 0, "expected queued targets to be canceled");
        }
    }

    #[test]
    fn repeated_timer_start_stop_compacts_heap() {
        unsafe extern "C" fn noop(_h: *mut c_void) {}

        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut timer = MaybeUninit::<NativeTimer>::zeroed();

        // SAFETY: Stack handles live past `uv_loop_close`.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);
            assert_eq!(uv_timer_init(lp_ptr, timer.as_mut_ptr().cast()), 0);
            for _ in 0..2_000 {
                assert_eq!(
                    uv_timer_start(timer.as_mut_ptr().cast(), noop, 60_000, 0),
                    0
                );
                assert_eq!(uv_timer_stop(timer.as_mut_ptr().cast()), 0);
            }
            assert!(
                (*lp_ptr.cast::<NativeLoop>()).timer_heap_len() <= 128,
                "expected compacted timer heap, got {}",
                (*lp_ptr.cast::<NativeLoop>()).timer_heap_len()
            );
            uv_close(timer.as_mut_ptr().cast(), None);
            assert_eq!(uv_run(lp_ptr, UV_RUN_NOWAIT), 0);
            assert_eq!(uv_loop_close(lp_ptr), 0);
        }
    }

    #[test]
    fn zero_timeout_timer_restart_fires_on_next_iteration() {
        static HITS: AtomicUsize = AtomicUsize::new(0);
        static CHECK_HITS: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "C" fn on_zero_timer(h: *mut c_void) {
            let n = HITS.fetch_add(1, AOrd::SeqCst) + 1;
            // SAFETY: `h` is a live `NativeTimer`.
            unsafe {
                if n == 1 {
                    // Restart with timeout=0 inside callback: must fire on the NEXT iteration.
                    assert_eq!(uv_timer_start(h, on_zero_timer, 0, 0), 0);
                } else {
                    uv_close(h, None);
                }
            }
        }
        unsafe extern "C" fn on_check(_h: *mut c_void) {
            CHECK_HITS.fetch_add(1, AOrd::SeqCst);
        }

        HITS.store(0, AOrd::SeqCst);
        CHECK_HITS.store(0, AOrd::SeqCst);

        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut timer = MaybeUninit::<NativeTimer>::zeroed();
        let mut chk = MaybeUninit::<NativeCheck>::zeroed();

        // SAFETY: Stack handles live past `uv_loop_close`.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);
            assert_eq!(uv_timer_init(lp_ptr, timer.as_mut_ptr().cast()), 0);
            assert_eq!(uv_check_init(lp_ptr, chk.as_mut_ptr().cast()), 0);
            assert_eq!(uv_check_start(chk.as_mut_ptr().cast(), on_check), 0);
            assert_eq!(
                uv_timer_start(timer.as_mut_ptr().cast(), on_zero_timer, 0, 0),
                0
            );

            // Iteration 1 (`UV_RUN_NOWAIT`): fires once and runs `check`, deferring the restart.
            assert_eq!(uv_run(lp_ptr, UV_RUN_NOWAIT), 1);
            assert_eq!(HITS.load(AOrd::SeqCst), 1);
            assert_eq!(CHECK_HITS.load(AOrd::SeqCst), 1);

            // Iteration 2: fires the restarted timer and closes it.
            uv_close(chk.as_mut_ptr().cast(), None);
            assert_eq!(uv_run(lp_ptr, UV_RUN_NOWAIT), 0);
            assert_eq!(HITS.load(AOrd::SeqCst), 2);
            assert_eq!(uv_loop_close(lp_ptr), 0);
        }
    }

    #[test]
    fn poller_separates_eof_from_error() {
        let mut fds = [0 as c_int; 2];
        // SAFETY: Pipe descriptors are closed before test exit.
        unsafe {
            assert_eq!(libc_ext::pipe(fds.as_mut_ptr()), 0);
            set_nonblock_cloexec(fds[0]);
            let _ = libc_ext::close(fds[1]);
        }
        let poller = Poller::new().unwrap();
        poller.set_interest(fds[0], 77, true, false).unwrap();
        let mut ready = Vec::new();
        let n = poller.poll(50, &mut ready).unwrap();
        poller.remove(fds[0]);
        // SAFETY: `fds[0]` is owned by this test.
        unsafe {
            let _ = libc_ext::close(fds[0]);
        }
        assert!(n >= 1, "expected EOF event on closed pipe write-end");
        let ev = ready
            .iter()
            .find(|e| e.token == 77)
            .expect("missing token 77");
        assert!(ev.eof, "expected eof=true on closed pipe write-end: {ev:?}");
        assert!(!ev.error, "expected error=false on clean EOF: {ev:?}");
    }

    #[test]
    fn run_timers_deferred_timer_closed_by_sibling_is_not_reinserted() {
        static FREED: AtomicUsize = AtomicUsize::new(0);
        static SURVIVOR_HITS: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "C" fn on_deferred_noop(_h: *mut c_void) {}
        unsafe extern "C-unwind" fn free_deferred(h: *mut c_void) {
            FREED.fetch_add(1, AOrd::SeqCst);
            // SAFETY: `h` was allocated via `Box::into_raw`.
            unsafe { drop(Box::from_raw(h.cast::<NativeTimer>())) };
        }
        unsafe extern "C" fn on_starter(h: *mut c_void) {
            // SAFETY: `data` points to the heap-allocated `NativeTimer` B.
            unsafe {
                let target = uv_handle_get_data(h);
                assert_eq!(uv_timer_start(target, on_deferred_noop, 0, 0), 0);
                uv_close(h, None);
            }
        }
        unsafe extern "C" fn on_closer(h: *mut c_void) {
            // SAFETY: `data` points to the same heap-allocated `NativeTimer` B.
            unsafe {
                let target = uv_handle_get_data(h);
                uv_close(target, Some(free_deferred));
                uv_close(h, None);
            }
        }
        unsafe extern "C" fn on_survivor(h: *mut c_void) {
            SURVIVOR_HITS.fetch_add(1, AOrd::SeqCst);
            // SAFETY: `h` is a live `NativeTimer`.
            unsafe { uv_close(h, None) };
        }

        FREED.store(0, AOrd::SeqCst);
        SURVIVOR_HITS.store(0, AOrd::SeqCst);

        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut starter = MaybeUninit::<NativeTimer>::zeroed();
        let mut closer = MaybeUninit::<NativeTimer>::zeroed();
        let mut survivor = MaybeUninit::<NativeTimer>::zeroed();

        // SAFETY: All stack handles live past `uv_loop_close`; heap handle freed in `free_deferred`.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);
            let target =
                Box::into_raw(Box::new(MaybeUninit::<NativeTimer>::zeroed())).cast::<c_void>();
            assert_eq!(uv_timer_init(lp_ptr, target), 0);
            assert_eq!(uv_timer_init(lp_ptr, starter.as_mut_ptr().cast()), 0);
            assert_eq!(uv_timer_init(lp_ptr, closer.as_mut_ptr().cast()), 0);
            uv_handle_set_data(starter.as_mut_ptr().cast(), target);
            uv_handle_set_data(closer.as_mut_ptr().cast(), target);

            assert_eq!(
                uv_timer_start(starter.as_mut_ptr().cast(), on_starter, 0, 0),
                0
            );
            assert_eq!(
                uv_timer_start(closer.as_mut_ptr().cast(), on_closer, 0, 0),
                0
            );

            assert_eq!(uv_run(lp_ptr, UV_RUN_NOWAIT), 0);
            assert_eq!(FREED.load(AOrd::SeqCst), 1);
            assert_eq!((*lp_ptr.cast::<NativeLoop>()).timer_heap_len(), 0);

            assert_eq!(uv_timer_init(lp_ptr, survivor.as_mut_ptr().cast()), 0);
            assert_eq!(
                uv_timer_start(survivor.as_mut_ptr().cast(), on_survivor, 0, 0),
                0
            );
            assert_eq!(uv_run(lp_ptr, UV_RUN_DEFAULT), 0);
            assert_eq!(SURVIVOR_HITS.load(AOrd::SeqCst), 1);
            assert_eq!(uv_loop_close(lp_ptr), 0);
        }
    }

    #[test]
    fn post_completion_race_with_loop_close_stress() {
        static DONE: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn work(_r: *mut c_void) {}
        unsafe extern "C" fn after(_r: *mut c_void, status: i32) {
            assert_eq!(status, 0);
            DONE.fetch_add(1, AOrd::SeqCst);
        }

        DONE.store(0, AOrd::SeqCst);
        for _ in 0..48 {
            let mut lp = MaybeUninit::<NativeLoop>::zeroed();
            let mut reqs: Vec<Box<MaybeUninit<NativeWorkReq>>> = (0..4)
                .map(|_| Box::new(MaybeUninit::<NativeWorkReq>::uninit()))
                .collect();
            // SAFETY: Each loop closes only after `uv_run(UV_RUN_DEFAULT)` drains all reqs.
            unsafe {
                let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
                assert_eq!(uv_loop_init(lp_ptr), 0);
                for r in &mut reqs {
                    assert_eq!(
                        uv_queue_work(lp_ptr, r.as_mut_ptr().cast(), work, Some(after)),
                        0
                    );
                }
                assert_eq!(uv_run(lp_ptr, UV_RUN_DEFAULT), 0);
                assert_eq!(uv_loop_close(lp_ptr), 0);
            }
        }
        assert_eq!(DONE.load(AOrd::SeqCst), 48 * 4);
    }

    #[test]
    fn concurrent_async_send_and_close_stress() {
        use core::sync::atomic::AtomicBool;
        static HITS: AtomicUsize = AtomicUsize::new(0);
        static STOP_SENDERS: AtomicBool = AtomicBool::new(false);

        unsafe extern "C" fn on_async(h: *mut c_void) {
            if HITS.fetch_add(1, AOrd::SeqCst) >= 8 {
                // SAFETY: `h` is a live `NativeAsync`.
                unsafe { uv_close(h, Some(on_close)) };
            }
        }
        unsafe extern "C-unwind" fn on_close(_h: *mut c_void) {
            STOP_SENDERS.store(true, AOrd::Release);
        }

        HITS.store(0, AOrd::SeqCst);
        STOP_SENDERS.store(false, AOrd::Release);

        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let async_box = Box::new(MaybeUninit::<NativeAsync>::zeroed());
        let async_ptr = Box::into_raw(async_box);

        // SAFETY: `async_ptr` stays live until all sender threads join after `uv_loop_close`.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);
            assert_eq!(uv_async_init(lp_ptr, async_ptr.cast(), on_async), 0);

            let addr = async_ptr.addr();
            let senders: Vec<_> = (0..4)
                .map(|_| {
                    std::thread::spawn(move || {
                        while !STOP_SENDERS.load(AOrd::Acquire) {
                            let _ = uv_async_send(addr as *mut c_void);
                            std::thread::yield_now();
                        }
                    })
                })
                .collect();

            assert_eq!(uv_run(lp_ptr, UV_RUN_DEFAULT), 0);
            assert_eq!(uv_loop_close(lp_ptr), 0);

            STOP_SENDERS.store(true, AOrd::Release);
            for t in senders {
                t.join().unwrap();
            }
            drop(Box::from_raw(async_ptr));
        }
        assert!(HITS.load(AOrd::SeqCst) >= 8);
    }

    #[test]
    fn close_removes_fd_watcher_from_poller_without_busy_spin() {
        unsafe extern "C" fn noop_timer(_h: *mut c_void) {}
        unsafe fn noop_fd(_ctx: *mut c_void, _ev: ReadyEvent) {}

        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut h = MaybeUninit::<NativeTimer>::zeroed();
        let mut fds = [0 as c_int; 2];

        // SAFETY: Pipe fds and stack handles cleaned up before return.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);
            assert_eq!(uv_timer_init(lp_ptr, h.as_mut_ptr().cast()), 0);
            assert_eq!(
                uv_timer_start(h.as_mut_ptr().cast(), noop_timer, 60_000, 0),
                0
            );

            assert_eq!(libc_ext::pipe(fds.as_mut_ptr()), 0);
            set_nonblock_cloexec(fds[0]);
            set_nonblock_cloexec(fds[1]);
            let b: u8 = 7;
            assert_eq!(libc_ext::write(fds[1], (&raw const b).cast(), 1), 1);

            let token = 0x9999usize;
            (*lp_ptr.cast::<NativeLoop>())
                .watch_fd(
                    fds[0],
                    token,
                    true,
                    false,
                    FdWatcher {
                        fd: fds[0],
                        handle: h.as_mut_ptr().cast(),
                        cb: noop_fd,
                    },
                )
                .unwrap();

            uv_close(h.as_mut_ptr().cast(), None);
            assert_eq!(uv_run(lp_ptr, UV_RUN_NOWAIT), 0);

            let mut ready = Vec::new();
            let n = (*lp_ptr.cast::<NativeLoop>())
                .inner()
                .poller
                .poll(0, &mut ready)
                .unwrap();
            assert_eq!(
                n, 0,
                "expected 0 poller events after handle close (no busy-spin), got {ready:?}"
            );

            let _ = libc_ext::close(fds[0]);
            let _ = libc_ext::close(fds[1]);
            assert_eq!(uv_loop_close(lp_ptr), 0);
        }
    }

    #[test]
    fn uv_queue_work_on_uninit_req_and_preset_data() {
        static SAW_DATA: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn work(_r: *mut c_void) {}
        unsafe extern "C" fn after_preset(r: *mut c_void, status: i32) {
            assert_eq!(status, 0);
            // SAFETY: Caller set `data` before `uv_queue_work`.
            let d = unsafe { uv_req_get_data(r) };
            SAW_DATA.store(d.addr(), AOrd::SeqCst);
        }
        unsafe extern "C" fn after_uninit(_r: *mut c_void, status: i32) {
            assert_eq!(status, 0);
        }

        SAW_DATA.store(0, AOrd::SeqCst);
        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut uninit_req = MaybeUninit::<NativeWorkReq>::uninit();
        let mut preset_req = MaybeUninit::<NativeWorkReq>::uninit();

        // SAFETY: `uninit_req` has uninitialized `data` (never read); `preset_req` has `data` set first.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);
            uv_req_set_data(preset_req.as_mut_ptr().cast(), 0xCAFEusize as *mut c_void);
            assert_eq!(
                uv_queue_work(
                    lp_ptr,
                    uninit_req.as_mut_ptr().cast(),
                    work,
                    Some(after_uninit)
                ),
                0
            );
            assert_eq!(
                uv_queue_work(
                    lp_ptr,
                    preset_req.as_mut_ptr().cast(),
                    work,
                    Some(after_preset)
                ),
                0
            );
            assert_eq!(uv_run(lp_ptr, UV_RUN_DEFAULT), 0);
            assert_eq!(uv_loop_close(lp_ptr), 0);
        }
        assert_eq!(SAW_DATA.load(AOrd::SeqCst), 0xCAFE);
    }

    #[test]
    fn timer_again_propagates_error_on_closing_handle() {
        unsafe extern "C" fn noop(_h: *mut c_void) {}

        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut timer = MaybeUninit::<NativeTimer>::zeroed();

        // SAFETY: Stack handles live past `uv_loop_close`.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);
            assert_eq!(uv_timer_init(lp_ptr, timer.as_mut_ptr().cast()), 0);
            assert_eq!(uv_timer_start(timer.as_mut_ptr().cast(), noop, 100, 100), 0);
            uv_close(timer.as_mut_ptr().cast(), None);
            assert_eq!(uv_timer_again(timer.as_mut_ptr().cast()), -EINVAL);
            assert_eq!(uv_run(lp_ptr, UV_RUN_NOWAIT), 0);
            assert_eq!(uv_loop_close(lp_ptr), 0);
        }
    }

    #[test]
    fn completions_run_after_poll_even_without_wakeup_event() {
        static AFTER_HITS: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn on_after(_r: *mut c_void, status: i32) {
            assert_eq!(status, 0);
            AFTER_HITS.fetch_add(1, AOrd::SeqCst);
        }
        unsafe extern "C" fn on_prepare(h: *mut c_void) {
            // SAFETY: `data` stores `*mut NativeLoop`. Push a completion directly without waking
            // the pipe to simulate a completion arriving while `poll` returned without `TOKEN_WAKEUP`.
            unsafe {
                let lp = uv_handle_get_data(h).cast::<NativeLoop>();
                (*lp).inc_active_reqs();
                let sync = (*lp).shared_sync();
                sync.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .completions
                    .push(Completion {
                        req: 0,
                        status: 0,
                        after_cb: Some(on_after),
                    });
                uv_close(h, None);
            }
        }

        AFTER_HITS.store(0, AOrd::SeqCst);
        let mut lp = MaybeUninit::<NativeLoop>::zeroed();
        let mut prep = MaybeUninit::<NativePrepare>::zeroed();

        // SAFETY: Stack handles live past `uv_loop_close`.
        unsafe {
            let lp_ptr = lp.as_mut_ptr().cast::<c_void>();
            assert_eq!(uv_loop_init(lp_ptr), 0);
            assert_eq!(uv_prepare_init(lp_ptr, prep.as_mut_ptr().cast()), 0);
            uv_handle_set_data(prep.as_mut_ptr().cast(), lp_ptr);
            assert_eq!(uv_prepare_start(prep.as_mut_ptr().cast(), on_prepare), 0);

            assert_eq!(uv_run(lp_ptr, UV_RUN_NOWAIT), 0);
            assert_eq!(AFTER_HITS.load(AOrd::SeqCst), 1);
            assert_eq!(uv_loop_close(lp_ptr), 0);
        }
    }
}
