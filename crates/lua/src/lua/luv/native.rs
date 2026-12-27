//! The libuv calls of the Lua binding, with typed handles.
//!
//! A [`Native`] stands for a handle that libuv initialized and whose storage lives for `'h`, of
//! the libuv type that `K` names. That is all that the functions declared `safe` below ask for.
//! A call that has another condition (a pointer with a length, a request that must stay alive,
//! a handle that must not be closing) stays unsafe.

use super::HandleKind;
use super::posix as libc;
use crate::filesystem::{Stat, operations::Owner};
use crate::runtime_rs::uv::luv_stream::Buffer;
use core::{
    ffi::{CStr, c_char, c_void},
    marker::PhantomData,
    ptr::{self, NonNull},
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
    /// # Safety
    /// `raw` was initialized by libuv as a handle of type `K` and is not freed before `'h` ends.
    pub(super) unsafe fn from_raw(raw: NonNull<c_void>) -> Self {
        Self(raw, PhantomData, PhantomData)
    }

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
pub(super) struct Fresh<'h, K>(NonNull<c_void>, PhantomData<&'h mut c_void>, PhantomData<K>);

impl<'h, K: Kind> Fresh<'h, K> {
    pub(super) fn new(storage: &'h mut super::OwnedUvStorage) -> Self {
        debug_assert!(storage.byte_len() >= crate::ffi::libuv::uv_handle_size(K::KIND as i32));
        Self(storage.as_non_null(), PhantomData, PhantomData)
    }
}

/// A loop that libuv initialized and that is not closed.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(in crate::lua) struct Loop(NonNull<c_void>);

impl Loop {
    /// # Safety
    /// `raw` is an initialized loop. It is closed only by the module that got this value.
    pub(in crate::lua) unsafe fn from_raw(raw: NonNull<c_void>) -> Self {
        Self(raw)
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

/// A request that lives for `'r`, rooted in the registry of its VM.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct Req<'r>(NonNull<c_void>, PhantomData<&'r c_void>);

impl Req<'_> {
    /// # Safety
    /// `raw` is the zeroed or initialized storage of a libuv request that lives for the lifetime.
    pub(super) unsafe fn from_raw(raw: NonNull<c_void>) -> Self {
        Self(raw, PhantomData)
    }

    pub(super) fn as_ptr(self) -> *mut c_void {
        self.0.as_ptr()
    }
}

pub(super) type OnClose = extern "C-unwind" fn(Native<'_>);
pub(super) type OnEvent<K> = extern "C-unwind" fn(Native<'_, K>);
pub(super) type OnStatus<K> = extern "C-unwind" fn(Native<'_, K>, i32);
pub(super) type OnPoll = extern "C-unwind" fn(Native<'_, Poll>, i32, i32);
pub(super) type OnFsEvent = extern "C-unwind" fn(Native<'_, FsEvent>, Option<Text<'_>>, i32, i32);
pub(super) type OnFsPoll =
    extern "C-unwind" fn(Native<'_, FsPoll>, i32, Option<&Stat>, Option<&Stat>);
pub(super) type OnDone = extern "C-unwind" fn(Req<'_>, i32);
pub(super) type OnAlloc<K> = extern "C-unwind" fn(Native<'_, K>, usize, &mut Buffer);
pub(super) type OnWalk = extern "C-unwind" fn(Native<'_>, super::LuvStack);
pub(super) type OnName = extern "C-unwind" fn(Req<'_>, i32, Option<Text<'_>>, Option<Text<'_>>);
pub(super) type OnRandom = extern "C-unwind" fn(Req<'_>, i32, *mut c_void, usize);
pub(super) type OnFs = Option<unsafe extern "C-unwind" fn(*mut c_void)>;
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
    /// The handle must not be closing.
    pub(super) fn uv_close(handle: Open<'_>, on_close: OnClose);

    pub(super) safe fn uv_timer_init(l: Loop, timer: Fresh<'_, Timer>) -> i32;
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

    pub(super) safe fn uv_idle_init(l: Loop, idle: Fresh<'_, Idle>) -> i32;
    pub(super) safe fn uv_idle_start(idle: Open<'_, Idle>, callback: OnEvent<Idle>) -> i32;
    pub(super) safe fn uv_idle_stop(idle: Native<'_, Idle>) -> i32;
    pub(super) safe fn uv_check_init(l: Loop, check: Fresh<'_, Check>) -> i32;
    pub(super) safe fn uv_check_start(check: Open<'_, Check>, callback: OnEvent<Check>) -> i32;
    pub(super) safe fn uv_check_stop(check: Native<'_, Check>) -> i32;
    pub(super) safe fn uv_prepare_init(l: Loop, prepare: Fresh<'_, Prepare>) -> i32;
    pub(super) safe fn uv_prepare_start(
        prepare: Open<'_, Prepare>,
        callback: OnEvent<Prepare>,
    ) -> i32;
    pub(super) safe fn uv_prepare_stop(prepare: Native<'_, Prepare>) -> i32;

    pub(super) safe fn uv_async_init(
        l: Loop,
        handle: Fresh<'_, Async>,
        callback: OnEvent<Async>,
    ) -> i32;
    pub(super) safe fn uv_async_send(handle: Native<'_, Async>) -> i32;

    pub(super) safe fn uv_signal_init(l: Loop, signal: Fresh<'_, Signal>) -> i32;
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

    pub(super) safe fn uv_poll_init(l: Loop, poll: Fresh<'_, Poll>, fd: i32) -> i32;
    pub(super) safe fn uv_poll_init_socket(l: Loop, poll: Fresh<'_, Poll>, socket: i32) -> i32;
    pub(super) safe fn uv_poll_start(poll: Open<'_, Poll>, events: i32, callback: OnPoll) -> i32;
    pub(super) safe fn uv_poll_stop(poll: Open<'_, Poll>) -> i32;

    pub(super) safe fn uv_fs_event_init(l: Loop, watcher: Fresh<'_, FsEvent>) -> i32;
    pub(super) safe fn uv_fs_event_start(
        watcher: Open<'_, FsEvent>,
        callback: OnFsEvent,
        path: Text<'_>,
        flags: u32,
    ) -> i32;
    pub(super) safe fn uv_fs_event_stop(watcher: Native<'_, FsEvent>) -> i32;
    pub(super) fn uv_fs_event_getpath(h: Native<'_, FsEvent>, out: *mut u8, len: &mut usize)
    -> i32;
    pub(super) safe fn uv_fs_poll_init(l: Loop, watcher: Fresh<'_, FsPoll>) -> i32;
    pub(super) safe fn uv_fs_poll_start(
        watcher: Open<'_, FsPoll>,
        callback: OnFsPoll,
        path: Text<'_>,
        interval: u32,
    ) -> i32;
    pub(super) safe fn uv_fs_poll_stop(watcher: Native<'_, FsPoll>) -> i32;
    pub(super) fn uv_fs_poll_getpath(h: Native<'_, FsPoll>, out: *mut u8, len: &mut usize) -> i32;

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
    /// For the four calls with a request: it is not in use, and rooted until `callback` ran.
    pub(super) fn uv_shutdown(r: Req<'_>, stream: Native<'_, Stream>, callback: OnDone) -> i32;
    pub(super) fn uv_write(
        r: Req<'_>,
        stream: Native<'_, Stream>,
        buffers: *const Buffer,
        count: u32,
        callback: OnDone,
    ) -> i32;
    pub(super) fn uv_write2(
        r: Req<'_>,
        stream: Native<'_, Stream>,
        buffers: *const Buffer,
        count: u32,
        send: Native<'_, Stream>,
        callback: OnDone,
    ) -> i32;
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

    pub(super) safe fn uv_pipe_init(l: Loop, pipe: Fresh<'_, Pipe>, ipc: i32) -> i32;
    pub(super) safe fn uv_pipe_open(pipe: Open<'_, Pipe>, fd: i32) -> i32;
    pub(super) safe fn uv_pipe_bind(pipe: Native<'_, Pipe>, name: Text<'_>) -> i32;
    pub(super) fn uv_pipe_bind2(
        pipe: Native<'_, Pipe>,
        name: *const u8,
        len: usize,
        flags: u32,
    ) -> i32;
    pub(super) fn uv_pipe_connect(
        r: Req<'_>,
        pipe: Open<'_, Pipe>,
        name: Text<'_>,
        callback: OnDone,
    );
    pub(super) fn uv_pipe_connect2(
        r: Req<'_>,
        pipe: Open<'_, Pipe>,
        name: *const u8,
        len: usize,
        flags: u32,
        callback: OnDone,
    ) -> i32;
    pub(super) fn uv_pipe_getsockname(h: Native<'_, Pipe>, out: *mut u8, len: &mut usize) -> i32;
    pub(super) fn uv_pipe_getpeername(h: Native<'_, Pipe>, out: *mut u8, len: &mut usize) -> i32;
    pub(super) safe fn uv_pipe_pending_instances(pipe: Native<'_, Pipe>, count: i32);
    pub(super) safe fn uv_pipe_pending_count(pipe: Native<'_, Pipe>) -> i32;
    pub(super) safe fn uv_pipe_pending_type(pipe: Native<'_, Pipe>) -> i32;
    pub(super) safe fn uv_pipe_chmod(pipe: Native<'_, Pipe>, flags: i32) -> i32;

    pub(super) safe fn uv_tty_init(l: Loop, tty: Fresh<'_, Tty>, fd: i32, readable: i32) -> i32;
    pub(super) safe fn uv_tty_set_mode(tty: Native<'_, Tty>, mode: i32) -> i32;
    pub(super) safe fn uv_tty_get_winsize(
        tty: Native<'_, Tty>,
        width: &mut i32,
        height: &mut i32,
    ) -> i32;

    pub(super) safe fn uv_tcp_init(l: Loop, tcp: Fresh<'_, Tcp>) -> i32;
    pub(super) safe fn uv_tcp_init_ex(l: Loop, tcp: Fresh<'_, Tcp>, flags: u32) -> i32;
    pub(super) safe fn uv_tcp_open(tcp: Open<'_, Tcp>, socket: i32) -> i32;
    pub(super) safe fn uv_tcp_nodelay(tcp: Native<'_, Tcp>, enable: i32) -> i32;
    pub(super) safe fn uv_tcp_keepalive(tcp: Native<'_, Tcp>, enable: i32, delay: u32) -> i32;
    pub(super) safe fn uv_tcp_simultaneous_accepts(tcp: Native<'_, Tcp>, enable: i32) -> i32;
    pub(super) safe fn uv_tcp_bind(
        tcp: Native<'_, Tcp>,
        address: &libc::sockaddr_storage,
        flags: u32,
    ) -> i32;
    pub(super) fn uv_tcp_connect(
        r: Req<'_>,
        tcp: Open<'_, Tcp>,
        address: &libc::sockaddr_storage,
        callback: OnDone,
    ) -> i32;
    /// The handle must not be closing.
    pub(super) fn uv_tcp_close_reset(tcp: Open<'_, Tcp>, on_close: OnClose) -> i32;
    pub(super) fn uv_tcp_getsockname(
        h: Native<'_, Tcp>,
        out: &mut libc::sockaddr_storage,
        len: &mut i32,
    ) -> i32;
    pub(super) fn uv_tcp_getpeername(
        h: Native<'_, Tcp>,
        out: &mut libc::sockaddr_storage,
        len: &mut i32,
    ) -> i32;

    pub(super) safe fn uv_udp_init_ex(l: Loop, udp: Fresh<'_, Udp>, flags: u32) -> i32;
    pub(super) safe fn uv_udp_open_ex(udp: Open<'_, Udp>, socket: i32, flags: u32) -> i32;
    pub(super) safe fn uv_udp_using_recvmmsg(udp: Native<'_, Udp>) -> i32;
    pub(super) safe fn uv_udp_bind(
        udp: Open<'_, Udp>,
        address: &libc::sockaddr_storage,
        flags: u32,
    ) -> i32;
    safe fn uv_udp_connect(udp: Native<'_, Udp>, address: Option<&libc::sockaddr_storage>) -> i32;
    pub(super) fn uv_udp_getsockname(
        h: Native<'_, Udp>,
        out: &mut libc::sockaddr_storage,
        len: &mut i32,
    ) -> i32;
    pub(super) fn uv_udp_getpeername(
        h: Native<'_, Udp>,
        out: &mut libc::sockaddr_storage,
        len: &mut i32,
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

    /// The request is not in use, and rooted until `callback` ran.
    pub(super) fn uv_udp_send(
        r: Req<'_>,
        udp: Open<'_, Udp>,
        buffers: *const Buffer,
        count: u32,
        address: Option<&libc::sockaddr_storage>,
        callback: OnDone,
    ) -> i32;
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

    // Files. For all of them: the request is not in use, it is rooted until the callback ran, and
    // each pointer is what the libuv function of this name asks for.
    pub(super) fn uv_fs_access(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_chmod(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_chown(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        uid: Owner,
        gid: Owner,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_close(loop_: *mut c_void, req: *mut c_void, fd: i32, cb: OnFs) -> i32;
    pub(super) fn uv_fs_closedir(
        loop_: *mut c_void,
        req: *mut c_void,
        dir: *mut c_void,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_copyfile(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        flags: i32,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_fchmod(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        mode: i32,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_fchown(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        uid: Owner,
        gid: Owner,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_fdatasync(loop_: *mut c_void, req: *mut c_void, fd: i32, cb: OnFs) -> i32;
    pub(super) fn uv_fs_fstat(loop_: *mut c_void, req: *mut c_void, fd: i32, cb: OnFs) -> i32;
    pub(super) fn uv_fs_fsync(loop_: *mut c_void, req: *mut c_void, fd: i32, cb: OnFs) -> i32;
    pub(super) fn uv_fs_ftruncate(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        offset: i64,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_futime(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        atime: f64,
        mtime: f64,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_lchown(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        uid: Owner,
        gid: Owner,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_link(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_lstat(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_lutime(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        atime: f64,
        mtime: f64,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_mkdir(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_mkdtemp(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_mkstemp(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_open(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        flags: i32,
        mode: i32,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_opendir(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_read(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        buffers: *const c_void,
        nbufs: u32,
        offset: i64,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_readdir(
        loop_: *mut c_void,
        req: *mut c_void,
        dir: *mut c_void,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_readlink(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_realpath(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_rename(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_rmdir(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_scandir(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        flags: i32,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_sendfile(
        loop_: *mut c_void,
        req: *mut c_void,
        out_fd: i32,
        in_fd: i32,
        offset: i64,
        length: usize,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_stat(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_statfs(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_symlink(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        flags: i32,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_unlink(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_utime(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        atime: f64,
        mtime: f64,
        cb: OnFs,
    ) -> i32;
    pub(super) fn uv_fs_write(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        buffers: *const c_void,
        nbufs: u32,
        offset: i64,
        cb: OnFs,
    ) -> i32;

    // Requests.
    pub(super) safe fn uv_req_get_data(r: Req<'_>) -> *mut c_void;
    pub(super) safe fn uv_req_set_data(r: Req<'_>, data: *mut c_void);
    pub(super) safe fn uv_req_get_type(r: Req<'_>) -> i32;
    /// The request is not in use. It and the `len` bytes are rooted until `callback` ran.
    pub(super) fn uv_random(
        l: Loop,
        r: Req<'_>,
        bytes: *mut c_void,
        len: usize,
        flags: u32,
        callback: OnRandom,
    ) -> i32;
    /// The request is not in use, and rooted until `callback` ran.
    pub(super) fn uv_getnameinfo(
        l: Loop,
        r: Req<'_>,
        callback: Option<OnName>,
        address: &libc::sockaddr_storage,
        flags: i32,
    ) -> i32;
    pub(super) safe fn uv_cancel(r: Req<'_>) -> i32;
}

/// `uv_fs_event_getpath` and the calls of the same form.
pub(super) type PathOf<K> = unsafe extern "C-unwind" fn(Native<'_, K>, *mut u8, &mut usize) -> i32;

/// The path that `op` gives for `handle`, written to the start of `out`.
pub(super) fn path_of<'o, K>(
    handle: Native<'_, K>,
    op: PathOf<K>,
    out: &'o mut [u8],
) -> Result<&'o [u8], i32> {
    let mut len = out.len();
    // SAFETY: `op` is one of the path calls above: it writes at most `len` bytes to `out`.
    let status = unsafe { op(handle, out.as_mut_ptr(), &mut len) };
    if status < 0 {
        Err(status)
    } else {
        Ok(&out[..len])
    }
}

/// `uv_tcp_getsockname` and the calls of the same form.
pub(super) type AddressOf<K> =
    unsafe extern "C-unwind" fn(Native<'_, K>, &mut libc::sockaddr_storage, &mut i32) -> i32;

/// The socket address that `op` gives for `handle`.
pub(super) fn address_of<K>(
    handle: Native<'_, K>,
    op: AddressOf<K>,
) -> Result<libc::sockaddr_storage, i32> {
    let mut address = libc::sockaddr_storage::default();
    let mut len = size_of_val(&address) as i32;
    // SAFETY: `op` is one of the address calls above: it writes at most `len` bytes to `address`.
    let status = unsafe { op(handle, &mut address, &mut len) };
    if status < 0 { Err(status) } else { Ok(address) }
}
