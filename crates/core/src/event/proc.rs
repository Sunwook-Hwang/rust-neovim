//! Process lifetime, wait/kill policy and exit event sequencing.
use super::{
    libuv_proc_host,
    loop_state::{self, LiveEventLoop, read, write},
    multiqueue as q, proc_host, rstream_host, runtime as event_runtime, stream, stream_host,
};
use crate::runtime_rs::uv::legacy;
use crate::{allocation::reovim_xrealloc, os_shell::reovim_shell_free_argv};
use core::{
    cell::{Cell, UnsafeCell},
    ffi::c_void,
    mem::{self, MaybeUninit, offset_of},
    ptr, slice,
};
use reovim_base::typed_refs::TypedRef;

/// Marker tag for Neovim `Proc` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcTag;

/// Zero-overhead typed non-null handle to a live `Proc`.
pub type ProcRef = TypedRef<ProcTag>;

/// Marker tag for Neovim `Loop` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoopTag;

/// Zero-overhead typed non-null handle to a live `Loop`.
pub type LoopRef = TypedRef<LoopTag>;

/// Native process backend variant (`proc_host::KIND`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProcKind {
    Uv,
    Pty,
}

impl ProcKind {
    #[inline]
    const fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            proc_host::UV_KIND => Some(Self::Uv),
            proc_host::PTY_KIND => Some(Self::Pty),
            _ => None,
        }
    }
}

pub(crate) type Internal = unsafe extern "C" fn(*mut c_void);
type Exit = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);

#[repr(C)]
pub(crate) struct NativeProc {
    pub(crate) kind: Cell<i32>,
    _pad0: i32,
    pub(crate) loop_: Cell<*mut c_void>,
    pub(crate) data: Cell<*mut c_void>,
    pub(crate) pid: Cell<i32>,
    pub(crate) status: Cell<i32>,
    pub(crate) refcount: Cell<i32>,
    pub(crate) exit_signal: Cell<u8>,
    _pad1: [u8; 3],
    pub(crate) stopped_time: Cell<u64>,
    pub(crate) cwd: Cell<*mut c_void>,
    pub(crate) argv: Cell<*mut c_void>,
    pub(crate) exepath: Cell<*mut c_void>,
    pub(crate) env: Cell<*mut c_void>,
    input: UnsafeCell<[MaybeUninit<u8>; 400]>,
    out: UnsafeCell<[MaybeUninit<u8>; 464]>,
    err: UnsafeCell<[MaybeUninit<u8>; 464]>,
    pub(crate) cb: Cell<Option<Exit>>,
    _pad2: [MaybeUninit<u8>; 8],
    pub(crate) internal_exit_cb: Cell<Option<Internal>>,
    pub(crate) internal_close_cb: Cell<Option<Internal>>,
    pub(crate) closed: Cell<bool>,
    pub(crate) detach: Cell<bool>,
    pub(crate) overlapped: Cell<bool>,
    pub(crate) fwd_err: Cell<bool>,
    pub(crate) noinherit: Cell<bool>,
    _pad3: [u8; 3],
    pub(crate) events: Cell<*mut q::Queue>,
}

const _: () = {
    assert!(mem::size_of::<NativeProc>() == 1456 && mem::align_of::<NativeProc>() == 8);
    assert!(offset_of!(NativeProc, kind) == proc_host::KIND);
    assert!(offset_of!(NativeProc, loop_) == proc_host::LOOP);
    assert!(offset_of!(NativeProc, data) == proc_host::DATA);
    assert!(offset_of!(NativeProc, pid) == proc_host::PID);
    assert!(offset_of!(NativeProc, status) == proc_host::STATUS);
    assert!(offset_of!(NativeProc, refcount) == proc_host::REFCOUNT);
    assert!(offset_of!(NativeProc, exit_signal) == proc_host::EXIT_SIGNAL);
    assert!(offset_of!(NativeProc, stopped_time) == proc_host::STOPPED_TIME);
    assert!(offset_of!(NativeProc, cwd) == libuv_proc_host::PROC_CWD);
    assert!(offset_of!(NativeProc, argv) == proc_host::ARGV);
    assert!(offset_of!(NativeProc, exepath) == libuv_proc_host::PROC_EXEPATH);
    assert!(offset_of!(NativeProc, env) == libuv_proc_host::PROC_ENV);
    assert!(offset_of!(NativeProc, input) == proc_host::INPUT);
    assert!(offset_of!(NativeProc, out) == proc_host::OUT);
    assert!(offset_of!(NativeProc, err) == proc_host::ERR);
    assert!(offset_of!(NativeProc, cb) == proc_host::CB);
    assert!(offset_of!(NativeProc, internal_exit_cb) == proc_host::INTERNAL_EXIT_CB);
    assert!(offset_of!(NativeProc, internal_close_cb) == proc_host::INTERNAL_CLOSE_CB);
    assert!(offset_of!(NativeProc, closed) == proc_host::CLOSED);
    assert!(offset_of!(NativeProc, detach) == proc_host::DETACH);
    assert!(offset_of!(NativeProc, fwd_err) == proc_host::FWD_ERR);
    assert!(offset_of!(NativeProc, events) == proc_host::EVENTS);
};

mod sealed {
    use super::NativeProc;
    use core::{ffi::c_void, ptr::NonNull};

    /// Borrowed typed handle over a live native `Proc`.
    #[derive(Clone, Copy)]
    pub(crate) struct LiveProc<'a> {
        inner: &'a NativeProc,
    }

    impl<'a> LiveProc<'a> {
        /// # Safety
        /// If non-null, `ptr` must point to a live `NativeProc` for `'a`.
        #[inline(always)]
        pub(crate) unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
            NonNull::new(ptr.cast::<NativeProc>()).map(|p| Self {
                // SAFETY: Caller guarantees `ptr` points to a live `NativeProc` for `'a`.
                inner: unsafe { &*p.as_ptr() },
            })
        }

        #[inline(always)]
        pub(crate) const fn raw(self) -> &'a NativeProc {
            self.inner
        }
    }
}
pub(crate) use sealed::LiveProc;

impl<'a> LiveProc<'a> {
    #[inline(always)]
    pub(crate) fn as_ptr(self) -> *mut c_void {
        ptr::from_ref(self.raw()).cast_mut().cast()
    }

    #[inline(always)]
    fn field_ptr(self, offset: usize) -> *mut c_void {
        self.as_ptr().cast::<u8>().wrapping_add(offset).cast()
    }

    #[inline(always)]
    pub(crate) fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveProc<'a>` guarantees `self` is a live `Proc`.
        unsafe { read(self.as_ptr(), offset) }
    }

    #[inline(always)]
    pub(crate) fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveProc<'a>` guarantees `self` is a live writable `Proc`.
        unsafe { write(self.as_ptr(), offset, value) }
    }

    #[inline(always)]
    fn kind(self) -> Option<ProcKind> {
        ProcKind::from_raw(self.raw().kind.get())
    }

    #[inline(always)]
    fn inc_ref(self) {
        let r = &self.raw().refcount;
        r.set(r.get().wrapping_add(1));
    }

    #[inline(always)]
    fn dec_ref(self) -> i32 {
        let r = &self.raw().refcount;
        let next = r.get().wrapping_sub(1);
        r.set(next);
        next
    }

    #[inline(always)]
    pub(crate) fn stream(self, offset: usize) -> Option<stream::LiveStream<'a>> {
        // SAFETY: `LiveProc<'a>` guarantees embedded stdio `Stream` storage at `offset`.
        unsafe { stream::LiveStream::from_raw(self.field_ptr(offset)) }
    }

    #[inline(always)]
    fn loop_handle(self) -> Option<LiveEventLoop<'a>> {
        // SAFETY: `LiveProc<'a>` guarantees its `loop` pointer is a live `Loop`.
        unsafe { LiveEventLoop::from_raw(self.raw().loop_.get()) }
    }
}

fn advance_wait_remaining(remaining: i64, before_ns: u64, now_ns: u64) -> Option<i64> {
    if remaining == 0 {
        return None;
    }
    if remaining < 0 {
        return Some(remaining);
    }
    let elapsed_ms = (now_ns.wrapping_sub(before_ns) / 1_000_000) as i64;
    let next = remaining.wrapping_sub(elapsed_ms);
    (next > 0).then_some(next)
}

/// Removes the first occurrence of `target` from `items`, shifting tail left.
/// Returns the new slice length when found, or `None` if absent.
fn remove_child_slot<T: Copy + PartialEq>(items: &mut [T], target: T) -> Option<usize> {
    let idx = items.iter().position(|item| *item == target)?;
    let last = items.len() - 1;
    if idx < last {
        items.copy_within(idx + 1.., idx);
    }
    Some(last)
}

fn should_ignore_closed_during_teardown(
    tearing_down: bool,
    closed: bool,
    detach: bool,
    is_pty: bool,
) -> bool {
    tearing_down && closed && (detach || is_pty)
}

fn should_skip_stop(status: i32, stopped_time: u64) -> bool {
    status >= 0 || stopped_time != 0
}

fn hrtime_if_positive(remaining: i64) -> u64 {
    if remaining > 0 {
        reovim_base::uv_native::os::uv_hrtime()
    } else {
        0
    }
}

fn process(loop_: LiveEventLoop<'_>, queue: *mut q::Queue, ms: i64) {
    if !queue.is_null() {
        // SAFETY: `queue` is non-null and owned by the event loop thread.
        let drained = unsafe {
            if !q::reovim_multiqueue_empty(queue) {
                q::reovim_multiqueue_process_events(queue);
                true
            } else {
                false
            }
        };
        if drained {
            return;
        }
    }
    loop_state::poll_live(loop_, ms);
}
fn until(loop_: LiveEventLoop<'_>, queue: *mut q::Queue, ms: i64, mut done: impl FnMut() -> bool) {
    let mut remaining = ms;
    let mut before = hrtime_if_positive(remaining);
    while !done() {
        process(loop_, queue, remaining);
        let now = hrtime_if_positive(remaining);
        let Some(next) = advance_wait_remaining(remaining, before, now) else {
            break;
        };
        remaining = next;
        before = now;
    }
}
use super::watchers::dispatch;
fn close_streams_live(lp: LiveProc<'_>) {
    for offset in [proc_host::INPUT, proc_host::OUT, proc_host::ERR] {
        if let Some(st) = lp.stream(offset) {
            stream::may_close_live(st);
        }
    }
}
fn free_live(lp: LiveProc<'_>) {
    let argv = lp.read_field::<*mut c_void>(proc_host::ARGV);
    if !argv.is_null() {
        // SAFETY: `lp` owns its heap-allocated `argv` array.
        unsafe { reovim_shell_free_argv(argv.cast()) };
        lp.write_field(proc_host::ARGV, ptr::null_mut::<c_void>());
    }
}
unsafe extern "C" fn close_event_native(argv: *mut *mut c_void) {
    if argv.is_null() {
        return;
    }
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the live `Proc`.
    let Some(lp) = (unsafe { LiveProc::from_raw(*argv) }) else {
        return;
    };
    if let Some(cb) = lp.read_field::<Option<Exit>>(proc_host::CB) {
        // SAFETY: `cb` and `DATA` were registered on `lp` before exit dispatch.
        unsafe {
            cb(
                lp.as_ptr(),
                lp.read_field(proc_host::STATUS),
                lp.read_field(proc_host::DATA),
            );
        }
    } else {
        free_live(lp);
    }
}
/// # Safety
/// Caller passes a live `Proc` registered in its `Loop::children` on the event loop thread.
pub unsafe extern "C" fn reovim_event_proc_decref(p: *mut c_void) {
    // SAFETY: Caller guarantees `p` is a live `Proc` registered in its `Loop::children`.
    unsafe {
        let Some(lp) = LiveProc::from_raw(p) else {
            return;
        };
        let count = lp.dec_ref();
        if count != 0 {
            return;
        }
        let Some(ev_loop) = lp.loop_handle() else {
            return;
        };
        let size = ev_loop.read_field::<usize>(event_runtime::CHILDREN_SIZE);
        let items = ev_loop.read_field::<*mut *mut c_void>(event_runtime::CHILDREN_ITEMS);
        if !items.is_null() && size > 0 {
            let children = slice::from_raw_parts_mut(items, size);
            let new_size =
                remove_child_slot(children, lp.as_ptr()).expect("proc missing from loop children");
            ev_loop.write_field(event_runtime::CHILDREN_SIZE, new_size);
        }
        dispatch(
            lp.read_field(proc_host::EVENTS),
            close_event_native,
            lp.as_ptr(),
        );
    }
}
fn close_live(lp: LiveProc<'_>) {
    let kind = lp.kind();
    let closed = lp.read_field::<bool>(proc_host::CLOSED);
    let detach = lp.read_field::<bool>(proc_host::DETACH);
    if should_ignore_closed_during_teardown(
        proc_host::proc_hf::tearing_down().load(core::sync::atomic::Ordering::Relaxed),
        closed,
        detach,
        kind == Some(ProcKind::Pty),
    ) {
        return;
    }
    assert!(!closed);
    lp.write_field(proc_host::CLOSED, true);
    // SAFETY: `lp` is a live `Proc` on the event loop thread.
    unsafe {
        if detach && kind == Some(ProcKind::Uv) {
            legacy::unref_handle(legacy::process_slot(lp.as_ptr()));
        }
        match kind {
            Some(ProcKind::Uv) => super::libuv_proc::close(lp.as_ptr()),
            Some(ProcKind::Pty) => super::libuv_proc::retired::pty_proc_close(lp.as_ptr()),
            None => {}
        }
    }
}
fn stop_live(lp: LiveProc<'_>) {
    if should_skip_stop(
        lp.read_field::<i32>(proc_host::STATUS),
        lp.read_field::<u64>(proc_host::STOPPED_TIME),
    ) {
        return;
    }
    let kind = lp.kind();
    lp.write_field(
        proc_host::STOPPED_TIME,
        reovim_base::uv_native::os::uv_hrtime(),
    );
    match kind {
        Some(ProcKind::Uv) => {
            lp.write_field(proc_host::EXIT_SIGNAL, proc_host::TERM_SIGNAL as u8);
            let _ = crate::os_proc::os_proc_tree_kill(
                lp.read_field(proc_host::PID),
                proc_host::TERM_SIGNAL,
            );
        }
        Some(ProcKind::Pty) => {
            lp.write_field(proc_host::EXIT_SIGNAL, proc_host::HUP_SIGNAL as u8);
            close_streams_live(lp);
            // SAFETY: `lp` is a live PTY `Proc` on the event loop thread.
            unsafe {
                super::libuv_proc::retired::pty_proc_close_master(lp.as_ptr());
            }
        }
        None => {}
    }
    if let Some(ev_loop) = lp.loop_handle() {
        // SAFETY: `ev_loop` owns an initialized `CHILDREN_KILL_TIMER` on the event loop thread.
        unsafe {
            legacy::start_timer(
                ev_loop.field_ptr(event_runtime::CHILDREN_KILL_TIMER),
                legacy::process_kill_timer,
                2000,
                0,
            );
        }
    }
}
/// # Safety
/// Invoked by libuv kill timer on the event loop thread with a live `Loop` owner.
pub unsafe extern "C" fn reovim_event_proc_children_kill_cb(handle: *mut c_void) {
    // SAFETY: Invoked by libuv kill timer on the event loop thread with live `Loop` owner.
    unsafe {
        let Some(ev_loop) = LiveEventLoop::from_raw(legacy::handle_loop_owner(handle)) else {
            return;
        };
        let size = ev_loop.read_field::<usize>(event_runtime::CHILDREN_SIZE);
        let items = ev_loop.read_field::<*mut *mut c_void>(event_runtime::CHILDREN_ITEMS);
        let children = if items.is_null() || size == 0 {
            &[]
        } else {
            slice::from_raw_parts(items, size)
        };
        for &p_raw in children {
            let Some(lp) = LiveProc::from_raw(p_raw) else {
                continue;
            };
            let time = lp.read_field::<u64>(proc_host::STOPPED_TIME);
            if lp.read_field::<i32>(proc_host::STATUS) >= 0 || time == 0 {
                continue;
            }
            if lp.kind() != Some(ProcKind::Pty) || time == u64::MAX {
                lp.write_field(proc_host::EXIT_SIGNAL, proc_host::KILL_SIGNAL as u8);
                let _ = crate::os_proc::os_proc_tree_kill(
                    lp.read_field(proc_host::PID),
                    proc_host::KILL_SIGNAL,
                );
            } else {
                lp.write_field(proc_host::EXIT_SIGNAL, proc_host::TERM_SIGNAL as u8);
                let _ = crate::os_proc::os_proc_tree_kill(
                    lp.read_field(proc_host::PID),
                    proc_host::TERM_SIGNAL,
                );
                lp.write_field(proc_host::STOPPED_TIME, u64::MAX);
                legacy::start_timer(
                    ev_loop.field_ptr(event_runtime::CHILDREN_KILL_TIMER),
                    legacy::process_kill_timer,
                    2000,
                    0,
                );
            }
        }
    }
}
pub(crate) use self::reovim_event_proc_children_kill_cb as handle_process_kill_timer;
fn spawn_live(lp: LiveProc<'_>, input: bool, out: bool, err: bool) -> i32 {
    assert!(!(err && lp.read_field::<bool>(proc_host::FWD_ERR)));
    let Some(ev_loop) = lp.loop_handle() else {
        return -1;
    };
    let kind = lp.kind().expect("unknown proc kind");
    let streams = [
        (proc_host::INPUT, input),
        (proc_host::OUT, out),
        (proc_host::ERR, err),
    ];
    // SAFETY: `lp` is a live initialized `Proc` on the event loop thread.
    let status = unsafe {
        for (offset, enabled) in streams {
            if let Some(st) = lp.stream(offset) {
                if enabled {
                    legacy::init_pipe(legacy::raw_loop(ev_loop.as_ptr()), st.uv_ptr(), 0);
                } else {
                    st.write_field(stream_host::CLOSED, true);
                }
            }
        }
        let status = match kind {
            ProcKind::Uv => super::libuv_proc::spawn(lp.as_ptr()),
            ProcKind::Pty => super::libuv_proc::retired::pty_proc_spawn(lp.as_ptr()),
        };
        if status != 0 {
            for (offset, enabled) in streams {
                if enabled && let Some(st) = lp.stream(offset) {
                    legacy::close_handle(st.uv_ptr(), None);
                }
            }
            if kind == ProcKind::Uv {
                legacy::close_handle(legacy::process_slot(lp.as_ptr()), None);
            } else {
                close_live(lp);
            }
        }
        status
    };
    if status != 0 {
        free_live(lp);
        lp.write_field(proc_host::STATUS, -1i32);
        return status;
    }
    for (offset, enabled) in streams {
        if enabled && let Some(st) = lp.stream(offset) {
            stream::init_live(ptr::null_mut(), st, -1, st.uv_ptr());
            st.write_field(stream_host::INTERNAL_DATA, lp.as_ptr());
            st.write_field(
                stream_host::INTERNAL_CLOSE_CB,
                Some(stream_close_native as unsafe extern "C" fn(*mut c_void, *mut c_void)),
            );
            lp.inc_ref();
        }
    }
    lp.write_field(
        proc_host::INTERNAL_EXIT_CB,
        Some(on_exit_native as Internal),
    );
    lp.write_field(
        proc_host::INTERNAL_CLOSE_CB,
        Some(reovim_event_proc_decref as Internal),
    );
    lp.inc_ref();
    let size = ev_loop.read_field::<usize>(event_runtime::CHILDREN_SIZE);
    let mut capacity = ev_loop.read_field::<usize>(event_runtime::CHILDREN_CAPACITY);
    let mut items = ev_loop.read_field::<*mut *mut c_void>(event_runtime::CHILDREN_ITEMS);
    // SAFETY: `ev_loop` owns `CHILDREN_ITEMS`; growing it ensures `capacity > size` valid slots.
    unsafe {
        if size == capacity {
            capacity = if capacity == 0 {
                2
            } else {
                capacity.wrapping_mul(2)
            };
            items = reovim_xrealloc(
                items.cast(),
                capacity.wrapping_mul(mem::size_of::<*mut c_void>()),
            )
            .cast();
            ev_loop.write_field(event_runtime::CHILDREN_ITEMS, items);
            ev_loop.write_field(event_runtime::CHILDREN_CAPACITY, capacity);
        }
        let children = slice::from_raw_parts_mut(items, capacity);
        children[size] = lp.as_ptr();
    }
    ev_loop.write_field(event_runtime::CHILDREN_SIZE, size + 1);
    0
}
fn teardown_live(ev_loop: LiveEventLoop<'_>) {
    proc_host::proc_hf::tearing_down().store(true, core::sync::atomic::Ordering::Relaxed);
    // SAFETY: Called once during main-thread shutdown with live `ev_loop`.
    unsafe {
        let size = ev_loop.read_field::<usize>(event_runtime::CHILDREN_SIZE);
        let items = ev_loop.read_field::<*mut *mut c_void>(event_runtime::CHILDREN_ITEMS);
        let children = if items.is_null() || size == 0 {
            &[]
        } else {
            slice::from_raw_parts(items, size)
        };
        for &p_raw in children {
            let Some(lp) = LiveProc::from_raw(p_raw) else {
                continue;
            };
            if lp.read_field::<bool>(proc_host::DETACH) || lp.kind() == Some(ProcKind::Pty) {
                dispatch(
                    ev_loop.queue(event_runtime::LOOP_EVENTS),
                    close_handles_native,
                    lp.as_ptr(),
                );
            } else {
                stop_live(lp);
            }
        }
        let events = ev_loop.queue(event_runtime::LOOP_EVENTS);
        until(ev_loop, events, -1, || {
            ev_loop.read_field::<usize>(event_runtime::CHILDREN_SIZE) == 0
                && q::reovim_multiqueue_empty(events)
        });
        super::libuv_proc::retired::pty_proc_teardown(ev_loop.as_ptr());
    }
}
fn wait_live(lp: LiveProc<'_>, ms: i32, mut events: *mut q::Queue) -> i32 {
    let Some(ev_loop) = lp.loop_handle() else {
        return -1;
    };
    if lp.read_field::<i32>(proc_host::REFCOUNT) == 0 {
        let status = lp.read_field(proc_host::STATUS);
        process(ev_loop, lp.read_field(proc_host::EVENTS), 0);
        return status;
    }
    if events.is_null() {
        events = lp.read_field(proc_host::EVENTS);
    }
    lp.inc_ref();
    // SAFETY: `lp` is a live `Proc` on the event loop thread; `got_int` is main-thread state.
    unsafe {
        until(ev_loop, events, ms as i64, || {
            reovim_base::editor_globals::got_int() || lp.read_field::<i32>(proc_host::REFCOUNT) == 1
        });
        if reovim_base::editor_globals::got_int() {
            reovim_base::editor_globals::set_got_int(false);
            stop_live(lp);
            if ms == -1 {
                until(ev_loop, events, -1, || {
                    lp.read_field::<i32>(proc_host::REFCOUNT) == 1
                });
            } else {
                process(ev_loop, events, 0);
            }
            lp.write_field(proc_host::STATUS, -2i32);
        }
        if lp.read_field::<i32>(proc_host::REFCOUNT) == 1 {
            reovim_event_proc_decref(lp.as_ptr());
            let events = lp.read_field::<*mut q::Queue>(proc_host::EVENTS);
            if !events.is_null() {
                q::reovim_multiqueue_process_events(events);
            }
        } else {
            lp.dec_ref();
        }
    }
    lp.read_field(proc_host::STATUS)
}
fn flush_live(lp: LiveProc<'_>, st: stream::LiveStream<'_>) {
    if st.read_field::<bool>(stream_host::CLOSED) {
        return;
    }
    let is_pty = lp.kind() == Some(ProcKind::Pty);
    let mut maximum = usize::MAX;
    // SAFETY: `lp` is a live `Proc` and `st` is its open stdout/stderr `Stream`.
    unsafe {
        if proc_host::WINDOWS
            || !is_pty
            || proc_host::proc_hf::tearing_down().load(core::sync::atomic::Ordering::Relaxed)
        {
            let mut size = 0i32;
            if legacy::receive_buffer_size(st.uv_ptr(), &mut size) != 0 {
                size = rstream_host::BLOCK_SIZE as i32;
            }
            maximum = st
                .read_field::<usize>(rstream_host::NUM_BYTES)
                .wrapping_add(size as usize);
        }
        while !st.read_field::<bool>(stream_host::CLOSED)
            && st.read_field::<usize>(rstream_host::NUM_BYTES) < maximum
        {
            let before = st.read_field::<usize>(rstream_host::NUM_BYTES);
            if is_pty && !st.read_field::<bool>(rstream_host::DID_EOF) {
                super::libuv_proc::retired::pty_proc_flush_master(lp.as_ptr());
            }
            if let Some(ev_loop) = lp.loop_handle() {
                loop_state::poll_live(ev_loop, 0);
            }
            let events = st.read_field::<*mut q::Queue>(stream_host::EVENTS);
            if !events.is_null() {
                q::reovim_multiqueue_process_events(events);
            }
            if before == st.read_field::<usize>(rstream_host::NUM_BYTES) {
                type Read =
                    unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut c_void, bool) -> usize;
                if let Some(cb) = st.read_field::<Option<Read>>(rstream_host::READ_CB)
                    && !st.read_field::<bool>(rstream_host::DID_EOF)
                {
                    cb(
                        st.as_ptr(),
                        st.read_field(rstream_host::BUFFER),
                        0,
                        st.read_field(stream_host::CB_DATA),
                        true,
                    );
                }
                break;
            }
        }
    }
}
unsafe extern "C" fn close_handles_native(argv: *mut *mut c_void) {
    if argv.is_null() {
        return;
    }
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the live `Proc`.
    let Some(lp) = (unsafe { LiveProc::from_raw(*argv) }) else {
        return;
    };
    proc_host::proc_hf::exit_delay().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    if let Some(out) = lp.stream(proc_host::OUT) {
        flush_live(lp, out);
    }
    if let Some(err) = lp.stream(proc_host::ERR) {
        flush_live(lp, err);
    }
    close_streams_live(lp);
    close_live(lp);
    proc_host::proc_hf::exit_delay().fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
}
unsafe extern "C" fn exit_native(argv: *mut *mut c_void) {
    if argv.is_null() {
        return;
    }
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` encoding the exit status.
    unsafe {
        let status = *argv as isize as i32;
        let Some(main_loop) = LiveEventLoop::from_raw(proc_host::proc_hf::main_loop()) else {
            return;
        };
        let timer = main_loop.field_ptr(event_runtime::EXIT_DELAY_TIMER);
        if proc_host::proc_hf::exit_delay().load(core::sync::atomic::Ordering::Relaxed) != 0 {
            legacy::set_handle_data(timer, *argv);
            legacy::start_timer(timer, legacy::process_exit_delay, 0, 0);
            return;
        }
        if !reovim_base::editor_globals::exiting() {
            if reovim_base::editor_globals::ui_client_channel_id() != 0 {
                reovim_base::editor_globals::set_ui_client_exit_status(status);
                crate::startup::main_retired::os_exit(status);
            } else {
                assert!(status == 0);
                crate::startup::main_retired::preserve_exit(ptr::null());
            }
        }
    }
}
pub(crate) unsafe fn handle_process_exit_delay(_handle: *mut c_void) {
    // SAFETY: Invoked by libuv exit-delay timer on the main event loop.
    unsafe {
        let Some(main_loop) = LiveEventLoop::from_raw(proc_host::proc_hf::main_loop()) else {
            return;
        };
        let timer = main_loop.field_ptr(event_runtime::EXIT_DELAY_TIMER);
        legacy::stop_timer(timer);
        dispatch(
            main_loop.queue(event_runtime::LOOP_FAST_EVENTS),
            exit_native,
            legacy::handle_data(timer),
        );
    }
}
fn exit_on_closed_live(status: i32) {
    // SAFETY: Called on the main event loop when a channel closes and requests editor exit.
    unsafe {
        let Some(main_loop) = LiveEventLoop::from_raw(proc_host::proc_hf::main_loop()) else {
            return;
        };
        dispatch(
            main_loop.queue(event_runtime::LOOP_FAST_EVENTS),
            exit_native,
            status as isize as *mut c_void,
        );
    }
}
pub fn exit_on_closed_native(status: i32) {
    exit_on_closed_live(status);
}
unsafe extern "C" fn on_exit_native(p: *mut c_void) {
    // SAFETY: Invoked on process exit with live `Proc` `p`.
    unsafe {
        let Some(lp) = LiveProc::from_raw(p) else {
            return;
        };
        let queue = lp.read_field::<*mut q::Queue>(proc_host::EVENTS);
        let target_queue = if queue.is_null() {
            lp.loop_handle()
                .map_or(ptr::null_mut(), |l| l.queue(event_runtime::LOOP_EVENTS))
        } else {
            queue
        };
        dispatch(target_queue, close_handles_native, lp.as_ptr());
    }
}
unsafe extern "C" fn stream_close_native(_s: *mut c_void, data: *mut c_void) {
    // SAFETY: Invoked when a process stdio stream finishes closing with `data = Proc*`.
    unsafe {
        reovim_event_proc_decref(data);
    }
}
macro_rules! export {
    (proc_ret $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $default:expr) => {
        export!(@proc $c_name, $entry, ($($arg: $ty),*) -> $ret, $kernel, $default);
        pub use $entry as $helper;
    };
    (proc_void $c_name:literal, $entry:ident, $helper:ident, $kernel:ident) => {
        export!(proc_void $c_name, $entry, $kernel);
        pub use $entry as $helper;
    };
    (proc_void $c_name:literal, $entry:ident, $kernel:ident) => {
        export!(@proc $c_name, $entry, () -> (), $kernel, ());
    };
    (@proc $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $kernel:ident, $default:expr) => {
        export!(@emit $c_name, $entry, (p: *mut c_void $(, $arg: $ty)*) -> $ret, {
            // SAFETY: Caller passes a live `Proc` on the event loop thread.
            match unsafe { LiveProc::from_raw(p) } {
                Some(lp) => $kernel(lp $(, $arg)*),
                None => $default,
            }
        });
    };
    (loop_void $c_name:literal, $entry:ident, $helper:ident, $kernel:ident) => {
        export!(@emit $c_name, $entry, (loop_: *mut c_void) -> (), {
            // SAFETY: Caller passes a live `Loop` during main-thread shutdown.
            if let Some(ev_loop) = unsafe { LiveEventLoop::from_raw(loop_) } {
                $kernel(ev_loop);
            }
        });
        pub use $entry as $helper;
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        #[unsafe(export_name = $c_name)]
        pub extern "C" fn $entry($($arg: $ty),*) -> $ret {
            $kernel($($arg),*)
        }
    };
    (@emit $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Retains Neovim's C process entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret $body
    };
}
export!(proc_ret "proc_spawn", entry_proc_spawn, reovim_event_proc_proc_spawn, spawn_live, (input: bool, out: bool, err: bool) -> i32, -1);
export!(loop_void "proc_teardown", entry_proc_teardown, reovim_event_proc_proc_teardown, teardown_live);
export!(proc_void "proc_close_streams", entry_proc_close_streams, close_streams_live);
export!(proc_ret "proc_wait", entry_proc_wait, reovim_event_proc_proc_wait, wait_live, (ms: i32, events: *mut q::Queue) -> i32, -1);
export!(proc_void "proc_stop", entry_proc_stop, reovim_event_proc_proc_stop, stop_live);
export!(proc_void "proc_free", entry_proc_free, reovim_event_proc_proc_free, free_live);
export!(entry "exit_on_closed_chan", entry_exit_on_closed_chan, exit_on_closed_live, (status: i32) -> ());

#[cfg(test)]
mod tests {
    use super::{
        ProcKind, advance_wait_remaining, proc_host, remove_child_slot,
        should_ignore_closed_during_teardown, should_skip_stop,
    };

    #[test]
    fn proc_kind_decodes_known_and_unknown_variants() {
        assert_eq!(ProcKind::from_raw(proc_host::UV_KIND), Some(ProcKind::Uv));
        assert_eq!(ProcKind::from_raw(proc_host::PTY_KIND), Some(ProcKind::Pty));
        assert_eq!(ProcKind::from_raw(-1), None);
        assert_eq!(ProcKind::from_raw(2), None);
    }

    #[test]
    fn wait_countdown_and_stop_teardown_predicates_match_contract() {
        assert_eq!(advance_wait_remaining(0, 0, 0), None);
        assert_eq!(advance_wait_remaining(-1, 0, 5_000_000), Some(-1));
        assert_eq!(advance_wait_remaining(50, 1_000_000, 11_000_000), Some(40));
        assert_eq!(advance_wait_remaining(10, 1_000_000, 11_000_000), None);

        assert!(should_ignore_closed_during_teardown(
            true, true, true, false
        ));
        assert!(should_ignore_closed_during_teardown(
            true, true, false, true
        ));
        assert!(!should_ignore_closed_during_teardown(
            false, true, true, true
        ));
        assert!(!should_ignore_closed_during_teardown(
            true, false, true, true
        ));
        assert!(!should_ignore_closed_during_teardown(
            true, true, false, false
        ));

        assert!(should_skip_stop(0, 0));
        assert!(should_skip_stop(-1, 123));
        assert!(!should_skip_stop(-1, 0));
    }

    #[test]
    fn remove_child_slot_compacts_tail_and_handles_missing_target() {
        let mut items = [10usize, 20, 30, 40];
        assert_eq!(remove_child_slot(&mut items, 20), Some(3));
        assert_eq!(&items[..3], &[10, 30, 40]);

        let mut single = [7usize];
        assert_eq!(remove_child_slot(&mut single, 7), Some(0));

        let mut miss = [1usize, 2];
        assert_eq!(remove_child_slot(&mut miss, 9), None);
    }
}
