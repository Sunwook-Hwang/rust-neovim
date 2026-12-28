//! Centralized `libuv` external C bindings and typed handle/loop/request wrappers.

use crate::runtime_rs::uv::backend::libuv::handles::stream::SocketStorage;
use crate::runtime_rs::uv::luv_stream::Buffer;
use core::{ffi::c_void, marker::PhantomData, ptr::NonNull};
use reovim_base::cstr_arg::CStrArg;

pub type FsCallback = Option<unsafe extern "C" fn(*mut c_void)>;

/// Marker types for libuv handle kinds checked at compile time.
pub enum Handle {}
pub enum Async {}
pub enum Idle {}
pub enum Pipe {}
pub enum Process {}
pub enum Stream {}
pub enum Tcp {}
pub enum Timer {}
pub enum Tty {}
pub enum Signal {}

/// Marker trait for handle kinds that inherit from `uv_stream_t`.
pub trait IsStream {}
impl IsStream for Pipe {}
impl IsStream for Tcp {}
impl IsStream for Tty {}
impl IsStream for Stream {}

/// An initialized libuv handle of kind `K` that is not freed before `'h` ends.
#[repr(transparent)]
pub struct Native<'h, K = Handle>(NonNull<c_void>, PhantomData<&'h c_void>, PhantomData<K>);

impl<K> Clone for Native<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<K> Copy for Native<'_, K> {}

impl<'h, K> Native<'h, K> {
    /// # Safety
    /// `raw` was initialized by libuv as a handle of kind `K` and is not freed before `'h` ends.
    #[inline]
    pub const unsafe fn from_raw(raw: NonNull<c_void>) -> Self {
        Self(raw, PhantomData, PhantomData)
    }

    #[inline]
    pub const fn any(self) -> Native<'h, Handle> {
        Native(self.0, PhantomData, PhantomData)
    }

    #[inline]
    pub const fn as_ptr(self) -> *mut c_void {
        self.0.as_ptr()
    }

    /// Returns this handle as [`Open`] unless `uv_close` has already been called on it.
    #[inline]
    pub fn open(self) -> Option<Open<'h, K>> {
        (uv_is_closing_typed(self.any()) == 0).then_some(Open(self))
    }
}

impl<'h, K: IsStream> Native<'h, K> {
    #[inline]
    pub const fn as_stream(self) -> Native<'h, Stream> {
        Native(self.0, PhantomData, PhantomData)
    }
}

/// An initialized libuv handle of kind `K` that is not closing (`uv_is_closing == 0`).
#[repr(transparent)]
pub struct Open<'h, K = Handle>(Native<'h, K>);

impl<K> Clone for Open<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<K> Copy for Open<'_, K> {}

impl<'h, K> Open<'h, K> {
    /// # Safety
    /// `raw` is an initialized, non-closing handle of kind `K` live for `'h`.
    #[inline]
    pub const unsafe fn from_raw(raw: NonNull<c_void>) -> Self {
        Self(Native(raw, PhantomData, PhantomData))
    }

    #[inline]
    pub const fn any(self) -> Open<'h, Handle> {
        Open(self.0.any())
    }

    #[inline]
    pub const fn as_native(self) -> Native<'h, K> {
        self.0
    }
}

impl<'h, K: IsStream> Open<'h, K> {
    #[inline]
    pub const fn as_stream(self) -> Open<'h, Stream> {
        Open(self.0.as_stream())
    }
}

/// Zeroed, aligned storage of at least `uv_handle_size(K)` bytes that libuv has not initialized.
#[repr(transparent)]
pub struct Fresh<'h, K>(NonNull<c_void>, PhantomData<&'h mut c_void>, PhantomData<K>);

impl<'h, K> Fresh<'h, K> {
    /// # Safety
    /// `raw` points to zeroed, properly aligned storage of at least `uv_handle_size(K)` bytes
    /// that stays pinned until closed and reclaimed after libuv's close callback.
    #[inline]
    pub const unsafe fn from_raw(raw: NonNull<c_void>) -> Self {
        Self(raw, PhantomData, PhantomData)
    }

    #[inline]
    pub const fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

/// An initialized `uv_loop_t` that is not closed before `'l` ends.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Loop<'l>(NonNull<c_void>, PhantomData<&'l c_void>);

impl<'l> Loop<'l> {
    /// # Safety
    /// `raw` is an initialized `uv_loop_t` that stays open for `'l`.
    #[inline]
    pub const unsafe fn from_raw(raw: NonNull<c_void>) -> Self {
        Self(raw, PhantomData)
    }

    #[inline]
    pub const fn as_ptr(self) -> *mut c_void {
        self.0.as_ptr()
    }
}

/// Zeroed, aligned storage of at least `uv_loop_size()` bytes before `uv_loop_init`.
#[repr(transparent)]
pub struct FreshLoop<'l>(NonNull<c_void>, PhantomData<&'l mut c_void>);

impl<'l> FreshLoop<'l> {
    /// # Safety
    /// `raw` points to zeroed, aligned storage of at least `uv_loop_size()` bytes that stays
    /// pinned until `uv_loop_close` succeeds.
    #[inline]
    pub const unsafe fn from_raw(raw: NonNull<c_void>) -> Self {
        Self(raw, PhantomData)
    }
}

/// Marker types for libuv request kinds checked at compile time.
pub enum ConnectReq {}
pub enum WriteReq {}
pub enum GetAddrInfoReq {}

/// Borrowed view of a libuv request header (for `uv_req_set_data` / `uv_req_get_data`).
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Req<'r>(NonNull<c_void>, PhantomData<&'r c_void>);

impl<'r> Req<'r> {
    /// # Safety
    /// `raw` points to a live libuv request header for `'r`.
    #[inline]
    pub const unsafe fn from_raw(raw: NonNull<c_void>) -> Self {
        Self(raw, PhantomData)
    }
}

/// Freshly allocated libuv request storage of kind `K` ready for one submission.
#[repr(transparent)]
pub struct ReadyReq<'r, K>(NonNull<c_void>, PhantomData<&'r mut c_void>, PhantomData<K>);

impl<'r, K> ReadyReq<'r, K> {
    /// # Safety
    /// `raw` points to storage of at least `uv_req_size(K)` bytes that stays pinned until the
    /// request's completion callback runs or submission fails synchronously.
    #[inline]
    pub const unsafe fn from_raw(raw: NonNull<c_void>) -> Self {
        Self(raw, PhantomData, PhantomData)
    }
}

/// Null pointer token for synchronous `uv_fs_*` calls (`loop_ = NULL`, `cb = NULL`).
/// Private field prevents safe code from passing a non-null loop or callback.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct SyncNull(*const c_void);

pub const SYNC_NULL: SyncNull = SyncNull(core::ptr::null());

/// Buffer-count token guaranteed to equal `1`, paired with `&ReadSlice` / `&mut WriteSlice`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct OneBuf(u32);

pub const ONE_BUF: OneBuf = OneBuf(1);

/// Borrowed read-only `uv_buf_t` for synchronous libuv write operations (`uv_try_write`, `uv_fs_write`).
#[repr(C)]
pub struct ReadSlice<'a> {
    #[cfg(windows)]
    len: u32,
    base: *const u8,
    #[cfg(unix)]
    len: usize,
    _borrow: PhantomData<&'a [u8]>,
}

impl<'a> ReadSlice<'a> {
    #[inline]
    pub fn try_new(bytes: &'a [u8]) -> Option<Self> {
        #[cfg(windows)]
        let len = u32::try_from(bytes.len()).ok()?;
        #[cfg(unix)]
        let len = bytes.len();
        Some(Self {
            #[cfg(windows)]
            len,
            base: bytes.as_ptr(),
            #[cfg(unix)]
            len,
            _borrow: PhantomData,
        })
    }

    #[inline]
    pub fn new_clamped(bytes: &'a [u8]) -> Self {
        #[cfg(windows)]
        let len = bytes.len().min(u32::MAX as usize) as u32;
        #[cfg(unix)]
        let len = bytes.len();
        Self {
            #[cfg(windows)]
            len,
            base: bytes.as_ptr(),
            #[cfg(unix)]
            len,
            _borrow: PhantomData,
        }
    }
}

/// Borrowed writable `uv_buf_t` for synchronous libuv read operations (`uv_fs_read`).
#[repr(C)]
pub struct WriteSlice<'a> {
    #[cfg(windows)]
    len: u32,
    base: *mut u8,
    #[cfg(unix)]
    len: usize,
    _borrow: PhantomData<&'a mut [u8]>,
}

impl<'a> WriteSlice<'a> {
    #[inline]
    pub fn new_clamped(bytes: &'a mut [u8]) -> Self {
        #[cfg(windows)]
        let len = bytes.len().min(u32::MAX as usize) as u32;
        #[cfg(unix)]
        let len = bytes.len();
        Self {
            #[cfg(windows)]
            len,
            base: bytes.as_mut_ptr(),
            #[cfg(unix)]
            len,
            _borrow: PhantomData,
        }
    }
}

/// Zero-initialized, aligned `uv_fs_t` storage for synchronous filesystem calls.
/// Private field ensures `uv_fs_req_cleanup` and `uv_fs_get_statbuf` only ever see valid storage.
#[repr(C, align(16))]
pub struct FsReqBuf([u8; 1024]);

impl FsReqBuf {
    #[inline]
    pub fn zeroed() -> Self {
        const UV_FS: i32 = 6;
        debug_assert!(uv_req_size(UV_FS) <= core::mem::size_of::<Self>());
        Self([0; 1024])
    }
}

/// Length parameter for `uv_tcp_getsockname` initialized to `size_of::<SocketStorage>()`.
/// Private field prevents safe code from passing a buffer length larger than `SocketStorage`.
#[repr(transparent)]
pub(crate) struct SockLen(core::ffi::c_int);

impl SockLen {
    #[inline]
    pub(crate) const fn for_storage() -> Self {
        Self(core::mem::size_of::<SocketStorage>() as core::ffi::c_int)
    }

    #[inline]
    pub(crate) fn len(self) -> Option<usize> {
        usize::try_from(self.0)
            .ok()
            .filter(|&n| n <= core::mem::size_of::<SocketStorage>())
    }
}

/// Zero-initialized, aligned `uv_getaddrinfo_t` storage for synchronous `uv_getaddrinfo`.
/// Private fields prevent safe code from forging `addrinfo` pointers.
#[repr(C, align(16))]
pub struct GetAddrInfoReqBuf {
    _prefix: [u8; 144],
    addrinfo: *mut c_void,
    _tail: [u8; 104],
}

const _: () = assert!(core::mem::offset_of!(GetAddrInfoReqBuf, addrinfo) == 144);

impl GetAddrInfoReqBuf {
    #[inline]
    pub fn zeroed() -> Self {
        const UV_GETADDRINFO: i32 = 8;
        debug_assert!(uv_req_size(UV_GETADDRINFO) <= core::mem::size_of::<Self>());
        Self {
            _prefix: [0; 144],
            addrinfo: core::ptr::null_mut(),
            _tail: [0; 104],
        }
    }

    #[inline]
    pub(crate) fn into_addrinfo(self) -> *mut c_void {
        self.addrinfo
    }
}

/// Safe `struct addrinfo` hints block whose pointer fields are permanently null.
#[repr(C)]
pub struct AddrHintsNative {
    flags: i32,
    family: i32,
    socket_type: i32,
    protocol: i32,
    #[cfg(windows)]
    length: usize,
    #[cfg(not(windows))]
    length: u32,
    #[cfg(not(target_os = "linux"))]
    canonname: *const core::ffi::c_char,
    address: *const c_void,
    #[cfg(target_os = "linux")]
    canonname: *const core::ffi::c_char,
    next: *const Self,
}

impl AddrHintsNative {
    #[inline]
    pub const fn new(flags: i32, family: i32, socket_type: i32, protocol: i32) -> Self {
        Self {
            flags,
            family,
            socket_type,
            protocol,
            length: 0,
            canonname: core::ptr::null(),
            address: core::ptr::null(),
            next: core::ptr::null(),
        }
    }
}

/// Completed libuv request handed to its completion callback once; intentionally not `Copy`.
#[repr(transparent)]
pub struct DoneReq<'r>(NonNull<c_void>, PhantomData<&'r mut c_void>);

impl<'r> DoneReq<'r> {
    /// # Safety
    /// `raw` is a request whose submission failed synchronously or completed in its callback and
    /// has not been reclaimed yet.
    #[inline]
    pub const unsafe fn from_raw(raw: NonNull<c_void>) -> Self {
        Self(raw, PhantomData)
    }

    #[inline]
    pub const fn as_req(&self) -> Req<'_> {
        Req(self.0, PhantomData)
    }
}

pub type OnClose = extern "C" fn(Native<'_>);
pub type OnEvent<K> = extern "C" fn(Native<'_, K>);
pub type OnStatus<K> = extern "C" fn(Native<'_, K>, i32);
pub type OnDone = extern "C" fn(DoneReq<'_>, i32);
pub type OnAlloc<K> = extern "C" fn(Native<'_, K>, usize, &mut Buffer);
pub type OnRead = extern "C" fn(Native<'_, Stream>, isize, &Buffer);
pub type OnWalk = extern "C" fn(Native<'_>, *mut c_void);

#[allow(clashing_extern_declarations, dead_code)]
#[cfg_attr(test, link(name = "uv"))]
unsafe extern "C" {
    pub fn uv_fs_closedir(
        loop_: *mut c_void,
        req: *mut c_void,
        dir: *mut c_void,
        callback: FsCallback,
    ) -> i32;
    pub fn uv_req_get_type(req: *const c_void) -> i32;
    pub safe fn uv_try_write(
        stream: Native<'_, Stream>,
        buffer: &ReadSlice<'_>,
        count: OneBuf,
    ) -> i32;
    pub safe fn uv_tty_set_vterm_state(state: i32);
    pub safe fn uv_tty_get_vterm_state(state: &mut i32) -> i32;
    pub safe fn uv_fs_access(
        loop_: SyncNull,
        req: &mut FsReqBuf,
        path: CStrArg<'_>,
        mode: i32,
        callback: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_copyfile(
        loop_: SyncNull,
        req: &mut FsReqBuf,
        from: CStrArg<'_>,
        to: CStrArg<'_>,
        flags: i32,
        callback: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_fchown(
        loop_: SyncNull,
        req: &mut FsReqBuf,
        fd: i32,
        uid: crate::filesystem::operations::Owner,
        gid: crate::filesystem::operations::Owner,
        callback: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_fstat(
        loop_: SyncNull,
        req: &mut FsReqBuf,
        fd: i32,
        callback: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_fsync(
        loop_: SyncNull,
        req: &mut FsReqBuf,
        fd: i32,
        callback: SyncNull,
    ) -> i32;
    pub fn uv_fs_get_ptr(req: *const c_void) -> *mut c_void;
    pub safe fn uv_fs_get_statbuf(req: &FsReqBuf) -> &crate::filesystem::Stat;
    pub safe fn uv_fs_lstat(
        loop_: SyncNull,
        req: &mut FsReqBuf,
        path: CStrArg<'_>,
        callback: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_req_cleanup(req: &mut FsReqBuf);
    pub safe fn uv_fs_stat(
        loop_: SyncNull,
        req: &mut FsReqBuf,
        path: CStrArg<'_>,
        callback: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_utime(
        loop_: SyncNull,
        req: &mut FsReqBuf,
        path: CStrArg<'_>,
        atime: f64,
        mtime: f64,
        callback: SyncNull,
    ) -> i32;
    pub fn uv_fileno(handle: *const c_void, fd: *mut c_void) -> i32;
    pub fn uv_pipe_init(loop_: *mut c_void, pipe: *mut c_void, ipc: i32) -> i32;
    pub fn uv_pipe_open(pipe: *mut c_void, fd: i32) -> i32;
    pub fn uv_random(
        loop_: *mut c_void,
        req: *mut c_void,
        buf: *mut c_void,
        buflen: usize,
        flags: u32,
        cb: *mut c_void,
    ) -> i32;
    pub safe fn uv_req_size(kind: i32) -> usize;
    pub fn uv_run(loop_: *mut c_void, mode: i32) -> i32;
    pub fn uv_tty_get_winsize(handle: *mut c_void, width: *mut i32, height: *mut i32) -> i32;
    pub fn uv_tty_init(loop_: *mut c_void, tty: *mut c_void, fd: i32, readable: i32) -> i32;
    pub safe fn uv_tty_reset_mode() -> i32;
    pub fn uv_tty_set_mode(tty: *mut c_void, mode: i32) -> i32;
    pub fn uv_write(
        req: *mut c_void,
        handle: *mut c_void,
        bufs: *const c_void,
        nbufs: u32,
        cb: *const c_void,
    ) -> i32;
    pub fn uv_cpu_info(info: *mut *mut c_void, count: *mut i32) -> i32;
    pub fn uv_free_cpu_info(info: *mut c_void, count: i32);
    pub safe fn uv_accept(server: Native<'_, Stream>, client: Open<'_, Stream>) -> i32;
    pub fn uv_async_init(
        loop_: *mut c_void,
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void),
    ) -> i32;
    pub fn uv_async_send(handle: *mut c_void) -> i32;
    pub fn uv_close(handle: *mut c_void, cb: Option<unsafe extern "C" fn(*mut c_void)>);
    #[link_name = "uv_async_init"]
    pub safe fn uv_async_init_typed(
        loop_: Loop<'_>,
        handle: Fresh<'_, Async>,
        cb: OnEvent<Async>,
    ) -> i32;
    #[link_name = "uv_async_send"]
    pub safe fn uv_async_send_typed(handle: Native<'_, Async>) -> i32;
    #[link_name = "uv_close"]
    pub fn uv_close_typed(handle: Open<'_>, cb: Option<OnClose>);
    #[link_name = "uv_is_closing"]
    pub safe fn uv_is_closing_typed(handle: Native<'_>) -> i32;
    #[link_name = "uv_loop_init"]
    pub safe fn uv_loop_init_typed(loop_: FreshLoop<'_>) -> i32;
    #[link_name = "uv_loop_close"]
    pub fn uv_loop_close_typed(loop_: Loop<'_>) -> i32;
    #[link_name = "uv_run"]
    pub safe fn uv_run_typed(loop_: Loop<'_>, mode: i32) -> i32;
    #[link_name = "uv_pipe_init"]
    pub safe fn uv_pipe_init_typed(loop_: Loop<'_>, pipe: Fresh<'_, Pipe>, ipc: i32) -> i32;
    #[link_name = "uv_pipe_open"]
    pub safe fn uv_pipe_open_typed(pipe: Open<'_, Pipe>, fd: i32) -> i32;
    #[link_name = "uv_tty_init"]
    pub safe fn uv_tty_init_typed(
        loop_: Loop<'_>,
        tty: Fresh<'_, Tty>,
        fd: i32,
        readable: i32,
    ) -> i32;
    #[link_name = "uv_tty_set_mode"]
    pub safe fn uv_tty_set_mode_typed(tty: Native<'_, Tty>, mode: i32) -> i32;
    #[link_name = "uv_tty_get_winsize"]
    pub safe fn uv_tty_get_winsize_typed(
        tty: Native<'_, Tty>,
        width: &mut i32,
        height: &mut i32,
    ) -> i32;
    #[link_name = "uv_write"]
    pub fn uv_write_typed(
        req: ReadyReq<'_, WriteReq>,
        handle: Native<'_, Stream>,
        bufs: *const Buffer,
        nbufs: u32,
        cb: Option<OnDone>,
    ) -> i32;
    #[link_name = "uv_write"]
    pub fn uv_write_sync(
        req: *mut c_void,
        handle: Native<'_, Stream>,
        bufs: *const Buffer,
        nbufs: u32,
        cb: Option<OnDone>,
    ) -> i32;
    #[link_name = "uv_handle_set_data"]
    pub safe fn uv_handle_set_data_typed(handle: Native<'_>, data: *mut c_void);
    #[link_name = "uv_req_set_data"]
    pub fn uv_req_set_data_typed(req: Req<'_>, data: *mut c_void);
    #[link_name = "uv_req_get_data"]
    pub safe fn uv_req_get_data_typed(req: Req<'_>) -> *mut c_void;
    pub fn uv_freeaddrinfo(ai: *mut c_void);
    #[link_name = "uv_fs_read"]
    pub safe fn uv_fs_read_sync(
        loop_: SyncNull,
        req: &mut FsReqBuf,
        file: i32,
        buf: &mut WriteSlice<'_>,
        nbufs: OneBuf,
        offset: i64,
        cb: SyncNull,
    ) -> i32;
    #[link_name = "uv_fs_write"]
    pub safe fn uv_fs_write_sync(
        loop_: SyncNull,
        req: &mut FsReqBuf,
        file: i32,
        buf: &ReadSlice<'_>,
        nbufs: OneBuf,
        offset: i64,
        cb: SyncNull,
    ) -> i32;
    pub fn uv_getaddrinfo(
        loop_: *mut c_void,
        req: *mut c_void,
        cb: *const c_void,
        node: *const u8,
        service: *const u8,
        hints: *const c_void,
    ) -> i32;
    #[link_name = "uv_getaddrinfo"]
    pub safe fn uv_getaddrinfo_sync(
        loop_: Loop<'_>,
        req: &mut GetAddrInfoReqBuf,
        cb: SyncNull,
        node: CStrArg<'_>,
        service: Option<CStrArg<'_>>,
        hints: &AddrHintsNative,
    ) -> i32;
    #[link_name = "uv_getaddrinfo"]
    pub safe fn uv_getaddrinfo_async(
        loop_: Loop<'_>,
        req: ReadyReq<'_, GetAddrInfoReq>,
        cb: extern "C" fn(DoneReq<'_>, i32, *mut c_void),
        node: Option<CStrArg<'_>>,
        service: Option<CStrArg<'_>>,
        hints: &AddrHintsNative,
    ) -> i32;
    pub safe fn uv_handle_size(kind: i32) -> usize;
    pub safe fn uv_idle_init(loop_: Loop<'_>, handle: Fresh<'_, Idle>) -> i32;
    pub safe fn uv_idle_start(idle: Open<'_, Idle>, cb: OnEvent<Idle>) -> i32;
    pub safe fn uv_idle_stop(idle: Native<'_, Idle>) -> i32;
    pub fn uv_is_closing(handle: *const c_void) -> i32;
    pub safe fn uv_listen(stream: Native<'_, Stream>, backlog: i32, cb: OnStatus<Stream>) -> i32;
    pub fn uv_loop_close(loop_: *mut c_void) -> i32;
    pub fn uv_loop_init(loop_: *mut c_void) -> i32;
    pub safe fn uv_loop_size() -> usize;
    pub fn uv_pipe_bind2(
        handle: Native<'_, Pipe>,
        name: *const u8,
        namelen: usize,
        flags: u32,
    ) -> i32;
    pub safe fn uv_pipe_connect(
        req: ReadyReq<'_, ConnectReq>,
        handle: Open<'_, Pipe>,
        name: CStrArg<'_>,
        cb: OnDone,
    );
    pub safe fn uv_read_start(
        stream: Native<'_, Stream>,
        alloc_cb: OnAlloc<Stream>,
        read_cb: OnRead,
    ) -> i32;
    pub safe fn uv_read_stop(stream: Native<'_, Stream>) -> i32;
    pub safe fn uv_recv_buffer_size(handle: Native<'_>, value: &mut i32) -> i32;
    pub safe fn uv_signal_init(loop_: Loop<'_>, handle: Fresh<'_, Signal>) -> i32;
    pub safe fn uv_signal_start(handle: Open<'_, Signal>, cb: OnStatus<Signal>, signum: i32)
    -> i32;
    pub safe fn uv_signal_stop(handle: Open<'_, Signal>) -> i32;
    pub safe fn uv_process_get_pid(handle: Native<'_, Process>) -> i32;
    pub fn uv_spawn(loop_: *mut c_void, handle: *mut c_void, options: *const c_void) -> i32;
    pub safe fn uv_stop(loop_: Loop<'_>);
    pub safe fn uv_stream_get_write_queue_size(handle: Native<'_, Stream>) -> usize;
    #[link_name = "uv_stream_set_blocking"]
    pub safe fn uv_stream_set_blocking_typed(handle: Native<'_, Stream>, blocking: i32) -> i32;
    pub(crate) safe fn uv_tcp_bind(
        handle: Native<'_, Tcp>,
        addr: &SocketStorage,
        flags: u32,
    ) -> i32;
    pub(crate) safe fn uv_tcp_connect(
        req: ReadyReq<'_, ConnectReq>,
        handle: Open<'_, Tcp>,
        addr: &SocketStorage,
        cb: OnDone,
    ) -> i32;
    pub(crate) safe fn uv_tcp_getsockname(
        handle: Native<'_, Tcp>,
        name: &mut SocketStorage,
        namelen: &mut SockLen,
    ) -> i32;
    pub safe fn uv_tcp_init(loop_: Loop<'_>, handle: Fresh<'_, Tcp>) -> i32;
    pub safe fn uv_tcp_nodelay(handle: Native<'_, Tcp>, enable: i32) -> i32;
    pub safe fn uv_timer_init(loop_: Loop<'_>, handle: Fresh<'_, Timer>) -> i32;
    pub safe fn uv_timer_start(
        handle: Native<'_, Timer>,
        cb: OnEvent<Timer>,
        timeout: u64,
        repeat: u64,
    ) -> i32;
    pub safe fn uv_timer_stop(handle: Native<'_, Timer>) -> i32;
    pub safe fn uv_unref(handle: Native<'_>);
    pub safe fn uv_walk(loop_: Loop<'_>, cb: OnWalk, arg: *mut c_void);
    pub safe fn uv_fs_open(
        l: SyncNull,
        req: &mut FsReqBuf,
        path: CStrArg<'_>,
        flags: i32,
        mode: i32,
        cb: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_close(l: SyncNull, req: &mut FsReqBuf, fd: i32, cb: SyncNull) -> i32;

    // Clock and diagnostics helpers used by `logging` and `matches`.
    pub fn uv_print_all_handles(loop_: *mut c_void, stream: *mut c_void);
    pub safe fn uv_now(loop_state: Loop<'_>) -> u64;
    pub safe fn uv_timer_get_due_in(timer: Native<'_, Timer>) -> u64;
    pub safe fn uv_handle_get_data(handle: Native<'_>) -> *mut c_void;
    #[cfg(windows)]
    pub fn uv_thread_create(
        thread: *mut *mut c_void,
        run: unsafe extern "C" fn(*mut c_void),
        arg: *mut c_void,
    ) -> i32;
    #[cfg(windows)]
    pub fn uv_thread_detach(thread: *mut *mut c_void) -> i32;

    pub fn uv_interface_addresses(addresses: *mut *mut c_void, count: *mut i32) -> i32;
    pub fn uv_free_interface_addresses(addresses: *mut c_void, count: i32);

    pub fn uv_fs_get_type(req: *const c_void) -> i32;
    pub safe fn uv_fs_get_result(req: &FsReqBuf) -> isize;
    pub fn uv_queue_work(
        loop_: *mut c_void,
        request: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
        after: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub fn uv_handle_set_data(handle: *mut c_void, data: *mut c_void);
    pub fn uv_handle_get_type(handle: *const c_void) -> i32;
    pub fn uv_req_set_data(req: *mut c_void, data: *mut c_void);
    pub fn uv_req_get_data(req: *const c_void) -> *mut c_void;

    // f1 luv->Rust: timer/idle/check/prepare/tcp/udp/dns/poll/loop/metrics/sem/misc
    pub safe fn uv_update_time(loop_: Loop<'_>);
    pub safe fn uv_backend_fd(loop_: Loop<'_>) -> i32;
    pub safe fn uv_backend_timeout(loop_: Loop<'_>) -> i32;
    pub fn uv_print_active_handles(loop_: *mut c_void, stream: *mut c_void);
    pub fn uv_loop_configure(loop_: *mut c_void, option: i32, ...) -> i32;
    pub fn uv_metrics_info(loop_: *mut c_void, metrics: *mut c_void) -> i32;
}

pub use crate::runtime_rs::uv::native::{dl::*, error::*, ip::*, os::*};
