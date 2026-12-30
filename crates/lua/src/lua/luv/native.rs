//! The libuv calls of the Lua binding, with typed handles.
//!
//! A [`Native`] stands for a handle that libuv initialized and whose storage lives for `'h`, of
//! the libuv type that `K` names. That is all that the functions declared `safe` below ask for.
//! A call that has another condition (a pointer with a length, a request that must stay alive,
//! a handle that must not be closing) stays unsafe.

use super::HandleKind;
use super::posix as libc;
use super::request::{ClosingDirectory, Dirent, Fs, FsMut, Hook, OwnedAddrInfo, Ready, Submitted};
pub(super) use super::request::{Done, Req};
use crate::filesystem::{Stat, operations::Owner};
use crate::runtime_rs::uv::luv_stream::Buffer;
use core::{
    cell::Cell,
    ffi::{CStr, c_char, c_void},
    marker::PhantomData,
    ptr::{self, NonNull},
    sync::atomic::{AtomicBool, Ordering},
};

/// The libuv type of a handle, known at compile time.
pub(super) trait Kind {
    const KIND: HandleKind;
}

macro_rules! kinds {
    ($($name:ident)*) => {$(
        pub(super) enum $name {}
        impl Kind for $name {
            const KIND: HandleKind = HandleKind::$name;
        }
    )*};
}
// `Handle` is any handle, `Stream` is a pipe, a TCP socket or a terminal.
kinds!(Async Check FsEvent FsPoll Handle Idle Pipe Poll Prepare Process Stream Tcp Timer Tty Udp Signal);

/// An initialized libuv handle of type `K` that is not freed before `'h` ends.
#[repr(transparent)]
pub(super) struct Native<'h, K = Handle>(NonNull<c_void>, PhantomData<&'h c_void>, PhantomData<K>);

impl<K> Clone for Native<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<K> Copy for Native<'_, K> {}

impl<'h, K> Native<'h, K> {
    pub(super) fn any(self) -> Native<'h> {
        Native(self.0, PhantomData, PhantomData)
    }

    pub(super) fn as_ptr(self) -> *mut c_void {
        self.0.as_ptr()
    }

    /// This handle, unless close() was called on it.
    pub(super) fn open(self) -> Option<Open<'h, K>> {
        (uv_is_closing(self.any()) == 0).then_some(Open(self))
    }

    /// The status of `op`, which would give a descriptor to the handle or put it in a list of the
    /// loop. libuv answers 0 for that on a closing handle too, and then frees a handle that the
    /// loop still uses: so the answer is 0 and nothing happens.
    pub(super) fn if_open(self, op: impl FnOnce(Open<'h, K>) -> i32) -> i32 {
        self.open().map_or(0, op)
    }
}

/// Ties a [`Fresh`] handle and the [`Initialized`] status returned by `uv_*_init` together.
type Brand<'h> = PhantomData<Cell<&'h ()>>;

/// The status returned by a libuv `uv_*_init` / `uv_spawn` call on a [`Fresh`] handle.
#[repr(transparent)]
pub(super) struct Initialized<'h>(i32, Brand<'h>);

/// A handle that libuv has finished closing. Only libuv's close callback produces one.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct Closed<'h>(NonNull<c_void>, PhantomData<&'h c_void>);

impl<'h> Closed<'h> {
    pub(super) fn as_ptr(self) -> *mut c_void {
        self.0.as_ptr()
    }

    /// Borrow the handle address as a [`Native`] while inside the close callback.
    pub(super) fn native(self) -> Native<'h> {
        Native(self.0, PhantomData, PhantomData)
    }
}

/// Owning storage for an initialized libuv handle.
///
/// Frees its backing allocation on drop only after libuv passes it to the close callback
/// ([`HandleStorage::mark_closed`]); otherwise leaks the allocation so libuv never sees
/// freed memory.
pub(super) struct HandleStorage {
    raw: NonNull<c_void>,
    storage: Option<super::OwnedUvStorage>,
    closed: AtomicBool,
    kind: HandleKind,
}

// SAFETY: `HandleStorage` owns its heap allocation; cross-thread access only occurs via
// libuv's thread-safe `uv_async_send` and the atomic `closed` flag.
unsafe impl Send for HandleStorage {}
unsafe impl Sync for HandleStorage {}

impl Drop for HandleStorage {
    fn drop(&mut self) {
        if !self.closed.load(Ordering::Acquire) {
            core::mem::forget(self.storage.take());
        }
    }
}

impl HandleStorage {
    /// Allocates and initializes a `K` handle through a libuv `uv_*_init` call.
    pub(super) fn init<K: Kind>(
        op: impl for<'h> FnOnce(Fresh<'h, K>) -> Initialized<'h>,
    ) -> Result<Self, i32> {
        let size = crate::ffi::libuv::uv_handle_size(K::KIND as i32);
        let mut storage = super::OwnedUvStorage::new_zeroed(size);
        let raw = storage.as_non_null();
        let Initialized(status, _) = op(Fresh(raw, PhantomData, PhantomData));
        if status < 0 {
            return Err(status);
        }
        Ok(Self {
            raw,
            storage: Some(storage),
            closed: AtomicBool::new(false),
            kind: K::KIND,
        })
    }

    /// Allocates a `Process` handle and runs `uv_spawn`; libuv registers the handle on the
    /// loop even when `uv_spawn` fails, so the caller always receives the storage to close.
    pub(super) fn init_process(
        op: impl for<'h> FnOnce(Fresh<'h, Process>) -> Initialized<'h>,
    ) -> (Self, i32) {
        let size = crate::ffi::libuv::uv_handle_size(Process::KIND as i32);
        let mut storage = super::OwnedUvStorage::new_zeroed(size);
        storage.write_i32_at(
            crate::runtime_rs::uv::luv_process::HANDLE_TYPE_OFFSET,
            crate::runtime_rs::uv::luv_process::UV_PROCESS_KIND,
        );
        let raw = storage.as_non_null();
        let Initialized(status, _) = op(Fresh(raw, PhantomData, PhantomData));
        (
            Self {
                raw,
                storage: Some(storage),
                closed: AtomicBool::new(false),
                kind: Process::KIND,
            },
            status,
        )
    }

    pub(super) fn as_ptr(&self) -> *mut c_void {
        self.raw.as_ptr()
    }

    /// Borrows this storage as a typed `Native<'_, K>` after verifying the handle kind matches.
    pub(super) fn as_native<K: Kind>(&self) -> Native<'_, K> {
        assert!(
            K::KIND == HandleKind::Handle
                || self.kind == K::KIND
                || (K::KIND == HandleKind::Stream
                    && matches!(
                        self.kind,
                        HandleKind::Pipe | HandleKind::Tcp | HandleKind::Tty
                    )),
            "handle kind mismatch: expected {:?}, got {:?}",
            K::KIND,
            self.kind,
        );
        Native(self.raw, PhantomData, PhantomData)
    }

    /// Marks this handle closed using the witness libuv passed to its close callback.
    pub(super) fn mark_closed(&self, closed: Closed<'_>) {
        if closed.as_ptr() == self.raw.as_ptr() {
            self.closed.store(true, Ordering::Release);
        }
    }
}

/// Layout of libuv's `uv_metrics_t` (3 `u64` counters + 13 reserved pointers).
#[repr(C)]
pub(super) struct UvMetrics {
    pub(super) loop_count: u64,
    pub(super) events: u64,
    pub(super) events_waiting: u64,
    pub(super) reserved: [*mut c_void; 13],
}

impl Default for UvMetrics {
    fn default() -> Self {
        Self {
            loop_count: 0,
            events: 0,
            events_waiting: 0,
            reserved: [ptr::null_mut(); 13],
        }
    }
}

/// A handle that is not closing. Pass it to libuv at once: only [`Native::open`] makes one, and
/// no Lua code runs between that and the call.
#[repr(transparent)]
pub(super) struct Open<'h, K = Handle>(Native<'h, K>);

pub(super) fn udp_connect(udp: Open<'_, Udp>, address: Option<&libc::sockaddr_storage>) -> i32 {
    uv_udp_connect(udp.0, address)
}

/// Whether the closing `udp` had a peer. It has no descriptor any more, so libuv cannot end the
/// connection, and only tells whether there is one.
pub(super) fn closing_udp_is_connected(udp: Native<'_, Udp>) -> bool {
    uv_is_closing(udp.any()) != 0 && uv_udp_connect(udp, None) != -libc::ENOTCONN
}

/// Zeroed storage of the size of a `K` handle, that no libuv call has seen.
#[repr(transparent)]
pub(super) struct Fresh<'h, K>(NonNull<c_void>, Brand<'h>, PhantomData<K>);

/// A loop that libuv initialized and that is not closed.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(in crate::lua) struct Loop(NonNull<c_void>);

impl Loop {
    /// Borrows the raw `uv_loop_t` pointer of an owned Lua-private `OwnedLoop`.
    pub(super) fn from_owned(owned: &crate::ffi::libuv::OwnedLoop) -> Self {
        let raw = owned.as_loop().as_ptr();
        Self(NonNull::new(raw).expect("OwnedLoop is live"))
    }

    /// The loop of the editor, which is a static and was started before Lua.
    pub(in crate::lua) fn main() -> Self {
        let raw = crate::startup::globals_retired::main_loop.get().cast();
        Self(NonNull::new(raw).expect("the main loop is a static"))
    }

    pub(super) fn as_ptr(self) -> *mut c_void {
        self.0.as_ptr()
    }
}

/// NUL-terminated text that libuv reads or lends during one call.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct Text<'t>(NonNull<c_char>, PhantomData<&'t CStr>);

impl<'t> From<&'t CStr> for Text<'t> {
    fn from(text: &'t CStr) -> Self {
        Self(NonNull::from(text).cast(), PhantomData)
    }
}

impl<'t> Text<'t> {
    pub(super) fn to_bytes(self) -> &'t [u8] {
        // SAFETY: made from a CStr, or by libuv from NUL-terminated text that lives for the call.
        unsafe { CStr::from_ptr(self.0.as_ptr()) }.to_bytes()
    }
}

/// A socket address that libuv lends to a receive callback.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct Address<'a>(NonNull<libc::sockaddr>, PhantomData<&'a libc::sockaddr>);

impl Address<'_> {
    pub(super) fn to_storage(self) -> libc::sockaddr_storage {
        // SAFETY: libuv made this value from an address that is valid during the callback.
        let family = unsafe { self.0.as_ref() }.sa_family;
        let mut copy = libc::sockaddr_storage::default();
        let len = super::udp::sockaddr_copy_len(i32::from(family));
        let to = ptr::from_mut(&mut copy).cast::<u8>();
        // SAFETY: `len` is the size of an address of this family, at most that of `copy`.
        unsafe { ptr::copy_nonoverlapping(self.0.as_ptr().cast(), to, len) };
        copy
    }
}

/// Fixed-capacity output buffer for libuv path query APIs (`uv_*_getpath`, `uv_pipe_get*name`).
pub(super) const PATH_CAPACITY: usize = crate::runtime_rs::uv::luv_watch::PATH_CAPACITY;

#[repr(transparent)]
pub(super) struct PathBuf([u8; PATH_CAPACITY]);

impl PathBuf {
    pub(super) fn new() -> Self {
        Self([0u8; PATH_CAPACITY])
    }

    pub(super) fn as_bytes(&self, len: usize) -> &[u8] {
        &self.0[..len.min(PATH_CAPACITY)]
    }
}

/// Length slot initialized to `PATH_CAPACITY` (never larger than `PathBuf`).
#[repr(transparent)]
pub(super) struct PathLen(usize);

impl PathLen {
    fn capacity() -> Self {
        Self(PATH_CAPACITY)
    }

    fn get(self) -> usize {
        self.0.min(PATH_CAPACITY)
    }
}

/// Length slot initialized to `size_of::<libc::sockaddr_storage>()` (never larger).
#[repr(transparent)]
pub(super) struct SockAddrLen(i32);

impl SockAddrLen {
    fn storage() -> Self {
        Self(core::mem::size_of::<libc::sockaddr_storage>() as i32)
    }
}

pub(super) type OnClose = extern "C-unwind" fn(Closed<'_>);
pub(super) type OnEvent<K> = extern "C-unwind" fn(Native<'_, K>);
pub(super) type OnStatus<K> = extern "C-unwind" fn(Native<'_, K>, i32);
pub(super) type OnPoll = extern "C-unwind" fn(Native<'_, Poll>, i32, i32);
pub(super) type OnFsEvent = extern "C-unwind" fn(Native<'_, FsEvent>, Option<Text<'_>>, i32, i32);
pub(super) type OnFsPoll =
    extern "C-unwind" fn(Native<'_, FsPoll>, i32, Option<&Stat>, Option<&Stat>);
pub(super) type OnDone = extern "C-unwind" fn(Done<'_>, i32);
pub(super) type OnWork = extern "C-unwind" fn(Req<'_>);
pub(super) type OnAfterWork = extern "C-unwind" fn(Done<'_>, i32);
pub(super) type OnExit = extern "C-unwind" fn(Native<'_, Process>, i64, i32);
pub(super) type OnAddresses = extern "C-unwind" fn(Done<'_>, i32, Option<OwnedAddrInfo>);
pub(super) type OnAlloc<K> = extern "C-unwind" fn(Native<'_, K>, usize, &mut Buffer);
pub(super) type OnWalk = extern "C-unwind" fn(Native<'_>, super::LuvStack);
pub(super) type OnName = extern "C-unwind" fn(Done<'_>, i32, Option<Text<'_>>, Option<Text<'_>>);
pub(super) type OnRandom = extern "C-unwind" fn(Done<'_>, i32, *mut c_void, usize);
pub(super) type OnFs = extern "C-unwind" fn(Done<'_>);
pub(super) type OnRead = extern "C-unwind" fn(Native<'_, Stream>, isize, &Buffer);
pub(super) type OnDatagram =
    extern "C-unwind" fn(Native<'_, Udp>, isize, Option<&Buffer>, Option<Address<'_>>, u32);

unsafe extern "C-unwind" {
    // Every handle.
    pub(super) safe fn uv_handle_get_data(handle: Native<'_>) -> *mut c_void;
    pub(super) safe fn uv_handle_set_data(handle: Native<'_>, data: *mut c_void);
    pub(super) safe fn uv_handle_get_type(handle: Native<'_>) -> i32;
    pub(super) safe fn uv_is_active(handle: Native<'_>) -> i32;
    pub(super) safe fn uv_is_closing(handle: Native<'_>) -> i32;
    pub(super) safe fn uv_has_ref(handle: Native<'_>) -> i32;
    pub(super) safe fn uv_ref(handle: Native<'_>);
    pub(super) safe fn uv_unref(handle: Native<'_>);
    pub(super) safe fn uv_send_buffer_size(handle: Native<'_>, size: &mut i32) -> i32;
    pub(super) safe fn uv_recv_buffer_size(handle: Native<'_>, size: &mut i32) -> i32;
    #[cfg(not(windows))]
    pub(super) safe fn uv_fileno(handle: Native<'_>, fd: &mut i32) -> i32;
    #[cfg(windows)]
    pub(super) safe fn uv_fileno(handle: Native<'_>, fd: &mut isize) -> i32;
    pub(super) safe fn uv_close(handle: Open<'_>, on_close: OnClose);

    pub(super) safe fn uv_timer_init<'h>(l: Loop, timer: Fresh<'h, Timer>) -> Initialized<'h>;
    pub(super) safe fn uv_timer_start(
        timer: Native<'_, Timer>,
        callback: OnEvent<Timer>,
        timeout: u64,
        repeat: u64,
    ) -> i32;
    pub(super) safe fn uv_timer_stop(timer: Native<'_, Timer>) -> i32;
    pub(super) safe fn uv_timer_again(timer: Native<'_, Timer>) -> i32;
    pub(super) safe fn uv_timer_set_repeat(timer: Native<'_, Timer>, repeat: u64);
    pub(super) safe fn uv_timer_get_repeat(timer: Native<'_, Timer>) -> u64;
    pub(super) safe fn uv_timer_get_due_in(timer: Native<'_, Timer>) -> u64;

    pub(super) safe fn uv_idle_init<'h>(l: Loop, idle: Fresh<'h, Idle>) -> Initialized<'h>;
    pub(super) safe fn uv_idle_start(idle: Open<'_, Idle>, callback: OnEvent<Idle>) -> i32;
    pub(super) safe fn uv_idle_stop(idle: Native<'_, Idle>) -> i32;
    pub(super) safe fn uv_check_init<'h>(l: Loop, check: Fresh<'h, Check>) -> Initialized<'h>;
    pub(super) safe fn uv_check_start(check: Open<'_, Check>, callback: OnEvent<Check>) -> i32;
    pub(super) safe fn uv_check_stop(check: Native<'_, Check>) -> i32;
    pub(super) safe fn uv_prepare_init<'h>(l: Loop, prepare: Fresh<'h, Prepare>)
    -> Initialized<'h>;
    pub(super) safe fn uv_prepare_start(
        prepare: Open<'_, Prepare>,
        callback: OnEvent<Prepare>,
    ) -> i32;
    pub(super) safe fn uv_prepare_stop(prepare: Native<'_, Prepare>) -> i32;

    pub(super) safe fn uv_async_init<'h>(
        l: Loop,
        handle: Fresh<'h, Async>,
        callback: OnEvent<Async>,
    ) -> Initialized<'h>;
    pub(super) safe fn uv_async_send(handle: Native<'_, Async>) -> i32;

    pub(super) safe fn uv_signal_init<'h>(l: Loop, signal: Fresh<'h, Signal>) -> Initialized<'h>;
    pub(super) safe fn uv_signal_start(
        signal: Open<'_, Signal>,
        callback: OnStatus<Signal>,
        signum: i32,
    ) -> i32;
    pub(super) safe fn uv_signal_start_oneshot(
        signal: Open<'_, Signal>,
        callback: OnStatus<Signal>,
        signum: i32,
    ) -> i32;
    pub(super) safe fn uv_signal_stop(signal: Open<'_, Signal>) -> i32;

    pub(super) safe fn uv_poll_init<'h>(l: Loop, poll: Fresh<'h, Poll>, fd: i32)
    -> Initialized<'h>;
    pub(super) safe fn uv_poll_init_socket<'h>(
        l: Loop,
        poll: Fresh<'h, Poll>,
        socket: i32,
    ) -> Initialized<'h>;
    pub(super) safe fn uv_poll_start(poll: Open<'_, Poll>, events: i32, callback: OnPoll) -> i32;
    pub(super) safe fn uv_poll_stop(poll: Open<'_, Poll>) -> i32;

    pub(super) safe fn uv_fs_event_init<'h>(
        l: Loop,
        watcher: Fresh<'h, FsEvent>,
    ) -> Initialized<'h>;
    pub(super) safe fn uv_fs_event_start(
        watcher: Open<'_, FsEvent>,
        callback: OnFsEvent,
        path: Text<'_>,
        flags: u32,
    ) -> i32;
    pub(super) safe fn uv_fs_event_stop(watcher: Native<'_, FsEvent>) -> i32;
    pub(super) safe fn uv_fs_event_getpath(
        h: Native<'_, FsEvent>,
        out: &mut PathBuf,
        len: &mut PathLen,
    ) -> i32;
    pub(super) safe fn uv_fs_poll_init<'h>(l: Loop, watcher: Fresh<'h, FsPoll>) -> Initialized<'h>;
    pub(super) safe fn uv_fs_poll_start(
        watcher: Open<'_, FsPoll>,
        callback: OnFsPoll,
        path: Text<'_>,
        interval: u32,
    ) -> i32;
    pub(super) safe fn uv_fs_poll_stop(watcher: Native<'_, FsPoll>) -> i32;
    pub(super) safe fn uv_fs_poll_getpath(
        h: Native<'_, FsPoll>,
        out: &mut PathBuf,
        len: &mut PathLen,
    ) -> i32;

    pub(super) safe fn uv_listen(
        stream: Native<'_, Stream>,
        backlog: i32,
        callback: OnStatus<Stream>,
    ) -> i32;
    pub(super) safe fn uv_read_start(
        stream: Native<'_, Stream>,
        allocate: OnAlloc<Stream>,
        callback: OnRead,
    ) -> i32;
    pub(super) safe fn uv_read_stop(stream: Native<'_, Stream>) -> i32;
    pub(super) safe fn uv_accept(server: Native<'_, Stream>, client: Open<'_, Stream>) -> i32;
    pub(super) safe fn uv_is_readable(stream: Native<'_, Stream>) -> i32;
    pub(super) safe fn uv_is_writable(stream: Native<'_, Stream>) -> i32;
    pub(super) safe fn uv_stream_set_blocking(stream: Native<'_, Stream>, blocking: i32) -> i32;
    pub(super) safe fn uv_stream_get_write_queue_size(stream: Native<'_, Stream>) -> usize;
    pub(super) safe fn uv_shutdown<'r>(
        r: Ready<'r>,
        stream: Native<'_, Stream>,
        callback: OnDone,
    ) -> Submitted<'r>;
    pub(super) fn uv_write<'r>(
        r: Ready<'r>,
        stream: Native<'_, Stream>,
        buffers: *const Buffer,
        count: u32,
        callback: OnDone,
    ) -> Submitted<'r>;
    pub(super) fn uv_write2<'r>(
        r: Ready<'r>,
        stream: Native<'_, Stream>,
        buffers: *const Buffer,
        count: u32,
        send: Native<'_, Stream>,
        callback: OnDone,
    ) -> Submitted<'r>;
    pub(super) fn uv_try_write(
        stream: Native<'_, Stream>,
        buffers: *const Buffer,
        count: u32,
    ) -> i32;
    pub(super) fn uv_try_write2(
        stream: Native<'_, Stream>,
        buffers: *const Buffer,
        count: u32,
        send: Native<'_, Stream>,
    ) -> i32;

    pub(super) safe fn uv_pipe_init<'h>(
        l: Loop,
        pipe: Fresh<'h, Pipe>,
        ipc: i32,
    ) -> Initialized<'h>;
    pub(super) safe fn uv_pipe_open(pipe: Open<'_, Pipe>, fd: i32) -> i32;
    pub(super) safe fn uv_pipe_bind(pipe: Native<'_, Pipe>, name: Text<'_>) -> i32;
    pub(super) fn uv_pipe_bind2(
        pipe: Native<'_, Pipe>,
        name: *const u8,
        len: usize,
        flags: u32,
    ) -> i32;
    pub(super) safe fn uv_pipe_connect<'r>(
        r: Ready<'r>,
        pipe: Open<'_, Pipe>,
        name: Text<'_>,
        callback: OnDone,
    );
    pub(super) fn uv_pipe_connect2<'r>(
        r: Ready<'r>,
        pipe: Open<'_, Pipe>,
        name: *const u8,
        len: usize,
        flags: u32,
        callback: OnDone,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_pipe_getsockname(
        h: Native<'_, Pipe>,
        out: &mut PathBuf,
        len: &mut PathLen,
    ) -> i32;
    pub(super) safe fn uv_pipe_getpeername(
        h: Native<'_, Pipe>,
        out: &mut PathBuf,
        len: &mut PathLen,
    ) -> i32;
    pub(super) safe fn uv_pipe_pending_instances(pipe: Native<'_, Pipe>, count: i32);
    pub(super) safe fn uv_pipe_pending_count(pipe: Native<'_, Pipe>) -> i32;
    pub(super) safe fn uv_pipe_pending_type(pipe: Native<'_, Pipe>) -> i32;
    pub(super) safe fn uv_pipe_chmod(pipe: Native<'_, Pipe>, flags: i32) -> i32;

    pub(super) safe fn uv_tty_init<'h>(
        l: Loop,
        tty: Fresh<'h, Tty>,
        fd: i32,
        readable: i32,
    ) -> Initialized<'h>;
    pub(super) safe fn uv_tty_set_mode(tty: Native<'_, Tty>, mode: i32) -> i32;
    pub(super) safe fn uv_tty_get_winsize(
        tty: Native<'_, Tty>,
        width: &mut i32,
        height: &mut i32,
    ) -> i32;

    pub(super) safe fn uv_tcp_init<'h>(l: Loop, tcp: Fresh<'h, Tcp>) -> Initialized<'h>;
    pub(super) safe fn uv_tcp_init_ex<'h>(
        l: Loop,
        tcp: Fresh<'h, Tcp>,
        flags: u32,
    ) -> Initialized<'h>;
    pub(super) safe fn uv_tcp_open(tcp: Open<'_, Tcp>, socket: i32) -> i32;
    pub(super) safe fn uv_tcp_nodelay(tcp: Native<'_, Tcp>, enable: i32) -> i32;
    pub(super) safe fn uv_tcp_keepalive(tcp: Native<'_, Tcp>, enable: i32, delay: u32) -> i32;
    pub(super) safe fn uv_tcp_simultaneous_accepts(tcp: Native<'_, Tcp>, enable: i32) -> i32;
    pub(super) safe fn uv_tcp_bind(
        tcp: Native<'_, Tcp>,
        address: &libc::sockaddr_storage,
        flags: u32,
    ) -> i32;
    pub(super) safe fn uv_tcp_connect<'r>(
        r: Ready<'r>,
        tcp: Open<'_, Tcp>,
        address: &libc::sockaddr_storage,
        callback: OnDone,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_tcp_close_reset(tcp: Open<'_, Tcp>, on_close: OnClose) -> i32;
    pub(super) safe fn uv_tcp_getsockname(
        h: Native<'_, Tcp>,
        out: &mut libc::sockaddr_storage,
        len: &mut SockAddrLen,
    ) -> i32;
    pub(super) safe fn uv_tcp_getpeername(
        h: Native<'_, Tcp>,
        out: &mut libc::sockaddr_storage,
        len: &mut SockAddrLen,
    ) -> i32;

    pub(super) safe fn uv_udp_init_ex<'h>(
        l: Loop,
        udp: Fresh<'h, Udp>,
        flags: u32,
    ) -> Initialized<'h>;
    pub(super) safe fn uv_udp_open_ex(udp: Open<'_, Udp>, socket: i32, flags: u32) -> i32;
    pub(super) safe fn uv_udp_using_recvmmsg(udp: Native<'_, Udp>) -> i32;
    pub(super) safe fn uv_udp_bind(
        udp: Open<'_, Udp>,
        address: &libc::sockaddr_storage,
        flags: u32,
    ) -> i32;
    safe fn uv_udp_connect(udp: Native<'_, Udp>, address: Option<&libc::sockaddr_storage>) -> i32;
    pub(super) safe fn uv_udp_getsockname(
        h: Native<'_, Udp>,
        out: &mut libc::sockaddr_storage,
        len: &mut SockAddrLen,
    ) -> i32;
    pub(super) safe fn uv_udp_getpeername(
        h: Native<'_, Udp>,
        out: &mut libc::sockaddr_storage,
        len: &mut SockAddrLen,
    ) -> i32;
    pub(super) safe fn uv_udp_set_membership(
        udp: Open<'_, Udp>,
        multicast: Text<'_>,
        interface: Option<Text<'_>>,
        membership: i32,
    ) -> i32;
    pub(super) safe fn uv_udp_set_source_membership(
        udp: Open<'_, Udp>,
        multicast: Text<'_>,
        interface: Option<Text<'_>>,
        source: Text<'_>,
        membership: i32,
    ) -> i32;
    pub(super) safe fn uv_udp_set_multicast_loop(udp: Native<'_, Udp>, on: i32) -> i32;
    pub(super) safe fn uv_udp_set_multicast_ttl(udp: Native<'_, Udp>, ttl: i32) -> i32;
    pub(super) safe fn uv_udp_set_multicast_interface(
        udp: Native<'_, Udp>,
        interface: Text<'_>,
    ) -> i32;
    pub(super) safe fn uv_udp_set_broadcast(udp: Native<'_, Udp>, on: i32) -> i32;
    pub(super) safe fn uv_udp_set_ttl(udp: Native<'_, Udp>, ttl: i32) -> i32;
    pub(super) safe fn uv_udp_recv_start(
        udp: Open<'_, Udp>,
        allocate: OnAlloc<Udp>,
        callback: OnDatagram,
    ) -> i32;
    pub(super) safe fn uv_udp_recv_stop(udp: Native<'_, Udp>) -> i32;
    pub(super) safe fn uv_udp_get_send_queue_size(udp: Native<'_, Udp>) -> usize;
    pub(super) safe fn uv_udp_get_send_queue_count(udp: Native<'_, Udp>) -> usize;

    /// What the buffers show stays until `callback` ran. It is the same for the writes above.
    pub(super) fn uv_udp_send<'r>(
        r: Ready<'r>,
        udp: Open<'_, Udp>,
        buffers: *const Buffer,
        count: u32,
        address: Option<&libc::sockaddr_storage>,
        callback: OnDone,
    ) -> Submitted<'r>;
    pub(super) fn uv_udp_try_send(
        udp: Open<'_, Udp>,
        buffers: *const Buffer,
        count: u32,
        address: Option<&libc::sockaddr_storage>,
    ) -> i32;
    pub(super) fn uv_udp_try_send2(
        udp: Native<'_, Udp>,
        count: u32,
        buffers: *mut *const Buffer,
        buffer_counts: *mut u32,
        addresses: *mut Option<&libc::sockaddr_storage>,
        flags: u32,
    ) -> i32;

    pub(super) safe fn uv_process_get_pid(process: Native<'_, Process>) -> i32;
    pub(super) safe fn uv_process_kill(process: Native<'_, Process>, signum: i32) -> i32;

    // The loop.
    pub(super) safe fn uv_walk(l: Loop, callback: OnWalk, state: super::LuvStack);
    pub(super) safe fn uv_run(l: Loop, mode: i32) -> i32;
    pub(super) safe fn uv_stop(l: Loop);
    pub(super) safe fn uv_loop_alive(l: Loop) -> i32;
    pub(super) safe fn uv_now(l: Loop) -> u64;
    pub(super) safe fn uv_update_time(l: Loop);
    pub(super) safe fn uv_backend_fd(l: Loop) -> i32;
    pub(super) safe fn uv_backend_timeout(l: Loop) -> i32;
    pub(super) safe fn uv_metrics_idle_time(l: Loop) -> u64;
    /// A status of zero ends the loop: no copy of the value is used after it.
    pub(super) fn uv_loop_close(l: Loop) -> i32;

    // Files. Without a callback a call is done when it returns.
    pub(super) safe fn uv_fs_get_type(r: Fs<'_>) -> i32;
    pub(super) safe fn uv_fs_get_result(r: Fs<'_>) -> isize;
    pub(super) safe fn uv_fs_get_statbuf<'r>(r: Fs<'r>) -> &'r Stat;
    pub(super) safe fn uv_fs_get_path<'r>(r: Fs<'r>) -> Option<Text<'r>>;
    pub(super) safe fn uv_fs_get_ptr(r: Fs<'_>) -> Option<NonNull<c_void>>;
    pub(super) safe fn uv_fs_req_cleanup(r: FsMut<'_>);
    pub(super) safe fn uv_fs_scandir_next<'r>(r: FsMut<'r>, entry: &mut Dirent<'r>) -> i32;
    pub(super) safe fn uv_fs_access<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        mode: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_chmod<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        mode: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_chown<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        uid: Owner,
        gid: Owner,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_close<'r>(
        l: Loop,
        r: Ready<'r>,
        fd: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_closedir<'r>(
        l: Loop,
        r: Ready<'r>,
        dir: Option<ClosingDirectory>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_copyfile<'r>(
        l: Loop,
        r: Ready<'r>,
        from: Text<'_>,
        to: Text<'_>,
        flags: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_fchmod<'r>(
        l: Loop,
        r: Ready<'r>,
        fd: i32,
        mode: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_fchown<'r>(
        l: Loop,
        r: Ready<'r>,
        fd: i32,
        uid: Owner,
        gid: Owner,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_fdatasync<'r>(
        l: Loop,
        r: Ready<'r>,
        fd: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_fstat<'r>(
        l: Loop,
        r: Ready<'r>,
        fd: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_fsync<'r>(
        l: Loop,
        r: Ready<'r>,
        fd: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_ftruncate<'r>(
        l: Loop,
        r: Ready<'r>,
        fd: i32,
        offset: i64,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_futime<'r>(
        l: Loop,
        r: Ready<'r>,
        fd: i32,
        atime: f64,
        mtime: f64,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_lchown<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        uid: Owner,
        gid: Owner,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_link<'r>(
        l: Loop,
        r: Ready<'r>,
        from: Text<'_>,
        to: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_lstat<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_lutime<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        atime: f64,
        mtime: f64,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_mkdir<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        mode: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_mkdtemp<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_mkstemp<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_open<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        flags: i32,
        mode: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_opendir<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    // For the next three: what the pointers show stays until the request is not in use.
    pub(super) fn uv_fs_read<'r>(
        l: Loop,
        r: Ready<'r>,
        fd: i32,
        buffers: *const Buffer,
        nbufs: u32,
        offset: i64,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) fn uv_fs_readdir<'r>(
        l: Loop,
        r: Ready<'r>,
        dir: Option<NonNull<c_void>>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_readlink<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_realpath<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_rename<'r>(
        l: Loop,
        r: Ready<'r>,
        from: Text<'_>,
        to: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_rmdir<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_scandir<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        flags: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_sendfile<'r>(
        l: Loop,
        r: Ready<'r>,
        out_fd: i32,
        in_fd: i32,
        offset: i64,
        length: usize,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_stat<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_statfs<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_symlink<'r>(
        l: Loop,
        r: Ready<'r>,
        from: Text<'_>,
        to: Text<'_>,
        flags: i32,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_unlink<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_fs_utime<'r>(
        l: Loop,
        r: Ready<'r>,
        path: Text<'_>,
        atime: f64,
        mtime: f64,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;
    pub(super) fn uv_fs_write<'r>(
        l: Loop,
        r: Ready<'r>,
        fd: i32,
        buffers: *const Buffer,
        nbufs: u32,
        offset: i64,
        hook: Hook<'r, OnFs>,
    ) -> Submitted<'r>;

    // Requests.
    pub(super) safe fn uv_req_get_type(r: Req<'_>) -> i32;
    /// The `len` bytes stay until `callback` ran.
    pub(super) fn uv_random<'r>(
        l: Loop,
        r: Ready<'r>,
        bytes: *mut c_void,
        len: usize,
        flags: u32,
        callback: OnRandom,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_getaddrinfo<'r>(
        l: Loop,
        r: Ready<'r>,
        hook: Hook<'r, OnAddresses>,
        node: Option<Text<'_>>,
        service: Option<Text<'_>>,
        hints: Option<&libc::addrinfo>,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_freeaddrinfo(list: OwnedAddrInfo);
    pub(super) safe fn uv_getnameinfo<'r>(
        l: Loop,
        r: Ready<'r>,
        hook: Hook<'r, OnName>,
        address: &libc::sockaddr_storage,
        flags: i32,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_cancel(r: Req<'_>) -> i32;
    pub(super) safe fn uv_queue_work<'r>(
        l: Loop,
        r: Ready<'r>,
        work_cb: OnWork,
        after_work_cb: OnAfterWork,
    ) -> Submitted<'r>;
    pub(super) safe fn uv_metrics_info(l: Loop, metrics: &mut UvMetrics) -> i32;
    /// All pointers inside `options` (`file`, `args`, `env`, `cwd`, `stdio`) must stay valid.
    pub(super) fn uv_spawn<'h>(
        l: Loop,
        process: Fresh<'h, Process>,
        options: &crate::runtime_rs::uv::luv_process::Options<OnExit>,
    ) -> Initialized<'h>;
}

/// `uv_fs_event_getpath` and the calls of the same form.
pub(super) type PathOf<K> = extern "C-unwind" fn(Native<'_, K>, &mut PathBuf, &mut PathLen) -> i32;

/// The path that `op` gives for `handle`, written to the start of `out`.
pub(super) fn path_of<'o, K>(
    handle: Native<'_, K>,
    op: PathOf<K>,
    out: &'o mut PathBuf,
) -> Result<&'o [u8], i32> {
    let mut len = PathLen::capacity();
    let status = op(handle, out, &mut len);
    if status < 0 {
        Err(status)
    } else {
        Ok(out.as_bytes(len.get()))
    }
}

/// `uv_tcp_getsockname` and the calls of the same form.
pub(super) type AddressOf<K> =
    extern "C-unwind" fn(Native<'_, K>, &mut libc::sockaddr_storage, &mut SockAddrLen) -> i32;

/// The socket address that `op` gives for `handle`.
pub(super) fn address_of<K>(
    handle: Native<'_, K>,
    op: AddressOf<K>,
) -> Result<libc::sockaddr_storage, i32> {
    let mut address = libc::sockaddr_storage::default();
    let mut len = SockAddrLen::storage();
    let status = op(handle, &mut address, &mut len);
    if status < 0 { Err(status) } else { Ok(address) }
}
