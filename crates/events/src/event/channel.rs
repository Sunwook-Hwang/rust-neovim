//! Channel lifecycle, byte/callback ownership and process/terminal connections.
//! Native libuv/OS/Terminal layouts are metadata; callbacks can reenter at every dispatch.
#[path = "channel_retired.rs"]
pub mod retired;
use super::{
    libuv_proc,
    loop_state::{read, write},
    multiqueue as q, proc, proc_host, rpc_channel as rpc, rstream, server, socket, stream,
    stream_host, wstream,
};
use crate::script::api_object::{
    ApiArray as Array, ApiData, ApiDict, ApiObject as Object, ApiPair, ApiString as String,
    boolean, dictionary, empty_string, integer, string as obj_string,
};
use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_object_to_vim_native as reovim_api_object_to_vim_native;
use crate::{
    allocation::{
        Arena, reovim_arena_alloc, reovim_arena_finish, reovim_arena_mem_free, reovim_arena_strdup,
        reovim_xfree, reovim_xmemdup, reovim_xstrdup,
    },
    autocmd::dispatch::direct::has_event,
    garray,
    os_shell::reovim_shell_free_argv,
    upcalls_l6_grid::{
        reovim_upcall_l6g_terminal_receive as reovim_terminal_receive,
        reovim_upcall_l6g_terminal_set_state as reovim_terminal_set_state,
    },
    value::{
        self, Callback, Dict, List, Payload, TypedPayload, Value,
        abi_types::CallbackReader as Reader,
    },
};
use core::{
    cell::UnsafeCell,
    ffi::{CStr, c_void},
    marker::PhantomData,
    mem,
    ptr::{self, NonNull},
};
use reovim_base::typed_refs::{LiveBufferMut, buf as buf_fields};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

thread_local! {
    static CHANNELS: RefCell<BTreeMap<u64, Rc<UnsafeCell<ChannelRepr>>>> =
        const { RefCell::new(BTreeMap::new()) };
}
type Channel = *mut c_void;
const CHANNEL_SIZE: usize = 2008;
const REFS: usize = 8;
const EVENTS_OFFSET: usize = 16;
const KIND: usize = 24;
pub const PROCESS: usize = 32;
pub const SOCKET_OFFSET: usize = 32;
pub const STDIO_IN: usize = 32;
pub const STDIO_OUT: usize = 496;
const ERR_CLOSED: usize = 32;
const IS_RPC: usize = 1752;
const DATA_READER: usize = 1856;
const ERR_READER: usize = 1920;
const EXIT_CALLBACK: usize = 1984;
const EXIT_STATUS: usize = 2000;
const BUSY: usize = 2004;
const SCHEDULED: usize = 2005;
const PROCESS_EXEPATH: usize = 64;
const PROCESS_STATE_CB: usize = 1416;
const PROCESS_CWD: usize = 48;
const PROCESS_ENV: usize = 72;
const PROCESS_OVERLAPPED: usize = 1442;
const PROCESS_NOINHERIT: usize = 1444;
const PTY_WIDTH: usize = 1488;
const PTY_HEIGHT: usize = 1490;
const WATCHER_ADDRESS: usize = 0;
const LIST_LEN: isize = -3;
const CHAN_OPEN: i32 = 24;
const CHAN_INFO: i32 = 23;
pub const ID: usize = 0;
pub const INTERNAL_CB: usize = 32;
pub const INTERNAL_CLOSED: usize = 36;
pub const DETACH: usize = 1753;
pub const RPC_OFFSET: usize = 1760;
pub const TERM: usize = 1848;
pub const NO_REF: i32 = -2;
pub(crate) const WINDOWS: bool = cfg!(windows);

#[repr(C, align(8))]
struct PayloadBytes([u8; 1720]);

#[repr(C)]
pub(super) struct ChannelRepr {
    pub(super) id: u64,
    refs: usize,
    pub(super) events: *mut q::Queue,
    pub(super) kind: i32,
    _pad_kind: i32,
    payload: PayloadBytes,
    pub(super) is_rpc: bool,
    pub(super) detach: bool,
    _pad_rpc: [u8; 6],
    pub(super) rpc: rpc::State,
    term: *mut c_void,
    data_reader: Reader,
    err_reader: Reader,
    exit_callback: Callback,
    exit_status: i32,
    busy: bool,
    scheduled: bool,
    _pad_tail: [u8; 2],
}

const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<PayloadBytes>() == 1720);
    assert!(align_of::<PayloadBytes>() == 8);
    assert!(size_of::<ChannelRepr>() == CHANNEL_SIZE);
    assert!(offset_of!(ChannelRepr, id) == ID);
    assert!(offset_of!(ChannelRepr, refs) == REFS);
    assert!(offset_of!(ChannelRepr, events) == EVENTS_OFFSET);
    assert!(offset_of!(ChannelRepr, kind) == KIND);
    assert!(offset_of!(ChannelRepr, payload) == PROCESS);
    assert!(offset_of!(ChannelRepr, is_rpc) == IS_RPC);
    assert!(offset_of!(ChannelRepr, detach) == DETACH);
    assert!(offset_of!(ChannelRepr, rpc) == RPC_OFFSET);
    assert!(offset_of!(ChannelRepr, term) == TERM);
    assert!(offset_of!(ChannelRepr, data_reader) == DATA_READER);
    assert!(offset_of!(ChannelRepr, err_reader) == ERR_READER);
    assert!(offset_of!(ChannelRepr, exit_callback) == EXIT_CALLBACK);
    assert!(offset_of!(ChannelRepr, exit_status) == EXIT_STATUS);
    assert!(offset_of!(ChannelRepr, busy) == BUSY);
    assert!(offset_of!(ChannelRepr, scheduled) == SCHEDULED);
    assert!(PROCESS == ERR_CLOSED);
    assert!(PROCESS == INTERNAL_CB);
    assert!(PROCESS + 4 == INTERNAL_CLOSED);
    assert!(PROCESS + 1456 == PTY_WIDTH);
    assert!(PROCESS + 1458 == PTY_HEIGHT);
};

#[derive(Clone, Copy)]
enum ReaderSlot {
    Data,
    Err,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StreamKind {
    Job = 0,
    Socket = 1,
    Stdio = 2,
    Stderr = 3,
    Internal = 4,
}

impl StreamKind {
    #[inline]
    pub(crate) fn from_raw(kind: i32) -> Option<Self> {
        match kind {
            0 => Some(Self::Job),
            1 => Some(Self::Socket),
            2 => Some(Self::Stdio),
            3 => Some(Self::Stderr),
            4 => Some(Self::Internal),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub(super) enum ClosePart {
    Stdin = 0,
    Stdout = 1,
    Stderr = 2,
    Rpc = 3,
    All = 4,
    Other = -1,
}

impl ClosePart {
    #[inline]
    fn from_raw(part: i32) -> Self {
        match part {
            0 => Self::Stdin,
            1 => Self::Stdout,
            2 => Self::Stderr,
            3 => Self::Rpc,
            4 => Self::All,
            _ => Self::Other,
        }
    }

    #[inline]
    fn is_main(self) -> bool {
        matches!(self, Self::Rpc | Self::All)
    }
}

impl PayloadBytes {
    #[inline]
    fn err_closed(&self) -> bool {
        self.0[ERR_CLOSED - PROCESS] != 0
    }

    #[inline]
    fn set_err_closed(&mut self, closed: bool) {
        self.0[ERR_CLOSED - PROCESS] = u8::from(closed);
    }

    #[inline]
    fn internal_cb(&self) -> i32 {
        let off = INTERNAL_CB - PROCESS;
        i32::from_ne_bytes(self.0[off..off + 4].try_into().unwrap())
    }

    #[inline]
    fn set_internal_cb(&mut self, cb: i32) {
        let off = INTERNAL_CB - PROCESS;
        self.0[off..off + 4].copy_from_slice(&cb.to_ne_bytes());
    }

    #[inline]
    fn internal_closed(&self) -> bool {
        self.0[INTERNAL_CLOSED - PROCESS] != 0
    }

    #[inline]
    fn set_internal_closed(&mut self, closed: bool) {
        self.0[INTERNAL_CLOSED - PROCESS] = u8::from(closed);
    }

    #[inline]
    fn pty_width(&self) -> u16 {
        let off = PTY_WIDTH - PROCESS;
        u16::from_ne_bytes(self.0[off..off + 2].try_into().unwrap())
    }

    #[inline]
    fn set_pty_width(&mut self, width: u16) {
        let off = PTY_WIDTH - PROCESS;
        self.0[off..off + 2].copy_from_slice(&width.to_ne_bytes());
    }

    #[inline]
    fn pty_height(&self) -> u16 {
        let off = PTY_HEIGHT - PROCESS;
        u16::from_ne_bytes(self.0[off..off + 2].try_into().unwrap())
    }

    #[inline]
    fn set_pty_height(&mut self, height: u16) {
        let off = PTY_HEIGHT - PROCESS;
        self.0[off..off + 2].copy_from_slice(&height.to_ne_bytes());
    }
}

fn empty_reader() -> Reader {
    Reader {
        callback: Callback::None,
        dict: ptr::null_mut(),
        buffer: garray::GArray {
            len: 0,
            maxlen: 0,
            itemsize: 0,
            growsize: 0,
            data: ptr::null_mut(),
        },
        eof: false,
        buffered: false,
        forward_error: false,
        kind: ptr::null(),
    }
}

impl ChannelRepr {
    fn new(id: u64, kind: i32, events: *mut q::Queue) -> Self {
        Self {
            id,
            refs: 1,
            events,
            kind,
            _pad_kind: 0,
            payload: PayloadBytes([0; 1720]),
            is_rpc: false,
            detach: false,
            _pad_rpc: [0; 6],
            rpc: rpc::State::empty(),
            term: ptr::null_mut(),
            data_reader: empty_reader(),
            err_reader: empty_reader(),
            exit_callback: Callback::None,
            exit_status: -1,
            busy: false,
            scheduled: false,
            _pad_tail: [0; 2],
        }
    }

    #[inline]
    fn raw_ptr(&mut self) -> *mut c_void {
        (&raw mut *self).cast()
    }

    #[inline]
    pub(super) fn is_rpc_open(&self) -> bool {
        self.is_rpc && !self.rpc.closed.get()
    }

    #[inline]
    fn err_closed(&self) -> bool {
        self.payload.err_closed()
    }

    #[inline]
    fn set_err_closed(&mut self, closed: bool) {
        self.payload.set_err_closed(closed);
    }

    #[inline]
    fn internal_cb(&self) -> i32 {
        self.payload.internal_cb()
    }

    #[inline]
    fn set_internal_cb(&mut self, cb: i32) {
        self.payload.set_internal_cb(cb);
    }

    #[inline]
    fn internal_closed(&self) -> bool {
        self.payload.internal_closed()
    }

    #[inline]
    fn set_internal_closed(&mut self, closed: bool) {
        self.payload.set_internal_closed(closed);
    }

    #[inline]
    fn pty_width(&self) -> u16 {
        self.payload.pty_width()
    }

    #[inline]
    fn set_pty_width(&mut self, width: u16) {
        self.payload.set_pty_width(width);
    }

    #[inline]
    fn pty_height(&self) -> u16 {
        self.payload.pty_height()
    }

    #[inline]
    fn set_pty_height(&mut self, height: u16) {
        self.payload.set_pty_height(height);
    }

    #[inline]
    fn process_ptr(&mut self) -> *mut c_void {
        self.raw_ptr().wrapping_byte_add(PROCESS)
    }

    #[inline]
    fn socket_ptr(&mut self) -> *mut c_void {
        self.raw_ptr().wrapping_byte_add(SOCKET_OFFSET)
    }

    #[inline]
    fn stdio_in_ptr(&mut self) -> *mut c_void {
        self.raw_ptr().wrapping_byte_add(STDIO_IN)
    }

    #[inline]
    fn stdio_out_ptr(&mut self) -> *mut c_void {
        self.raw_ptr().wrapping_byte_add(STDIO_OUT)
    }

    #[inline]
    fn proc_input_ptr(&mut self) -> *mut c_void {
        self.process_ptr().wrapping_byte_add(proc_host::INPUT)
    }

    #[inline]
    fn proc_out_ptr(&mut self) -> *mut c_void {
        self.process_ptr().wrapping_byte_add(proc_host::OUT)
    }

    #[inline]
    fn proc_err_ptr(&mut self) -> *mut c_void {
        self.process_ptr().wrapping_byte_add(proc_host::ERR)
    }

    #[inline]
    pub(super) fn instream_ptr(&mut self) -> *mut c_void {
        let offset = instream_offset(self.kind).unwrap_or_else(|| std::process::abort());
        self.raw_ptr().wrapping_byte_add(offset)
    }

    #[inline]
    pub(super) fn outstream_ptr(&mut self) -> *mut c_void {
        let offset = outstream_offset(self.kind).unwrap_or_else(|| std::process::abort());
        self.raw_ptr().wrapping_byte_add(offset)
    }

    #[inline]
    fn reader_mut(&mut self, slot: ReaderSlot) -> &mut Reader {
        match slot {
            ReaderSlot::Data => &mut self.data_reader,
            ReaderSlot::Err => &mut self.err_reader,
        }
    }

    #[inline]
    fn mark_err_closed(&mut self) -> bool {
        if self.err_closed() {
            false
        } else {
            self.set_err_closed(true);
            true
        }
    }

    #[inline]
    fn take_internal_cb(&mut self) -> Option<(i32, *mut *mut c_void)> {
        (!self.term.is_null()).then(|| {
            let cb = self.internal_cb();
            self.set_internal_cb(NO_REF);
            self.set_internal_closed(true);
            (cb, &raw mut self.term)
        })
    }
}

mod handle {
    use super::{Channel, ChannelRepr};
    use core::cell::UnsafeCell;
    use std::rc::Rc;

    /// Owned, refcounted handle keeping a registered `ChannelRepr` allocation alive.
    #[derive(Clone)]
    pub(in super::super) struct ChannelHandle(Rc<UnsafeCell<ChannelRepr>>);

    impl ChannelHandle {
        #[inline]
        pub(super) fn from_rc(rc: Rc<UnsafeCell<ChannelRepr>>) -> Self {
            Self(rc)
        }

        #[inline]
        pub(in super::super) fn raw_ptr(&self) -> Channel {
            self.0.get().cast()
        }

        #[inline]
        fn repr(&self) -> &ChannelRepr {
            // SAFETY: `self.0` owns a strong `Rc` keeping the `ChannelRepr` allocation alive;
            // all callers are non-re-entrant single-field accessors on the main thread.
            unsafe { &*self.0.get() }
        }

        #[inline]
        pub(in super::super) fn is_rpc(&self) -> bool {
            self.repr().is_rpc
        }

        #[inline]
        pub(in super::super) fn is_rpc_open(&self) -> bool {
            self.repr().is_rpc_open()
        }
    }
}
pub(super) use handle::ChannelHandle;

/// Borrowed typed handle over a live `ChannelRepr` allocation.
#[derive(Clone, Copy)]
pub(super) struct LiveChannel<'a> {
    ptr: NonNull<ChannelRepr>,
    _life: PhantomData<&'a mut ChannelRepr>,
}

impl<'a> LiveChannel<'a> {
    /// # Safety
    /// If non-null, `ptr` must point to a live `ChannelRepr` for lifetime `'a`.
    #[inline(always)]
    pub(super) unsafe fn from_raw(ptr: Channel) -> Option<Self> {
        NonNull::new(ptr.cast::<ChannelRepr>()).map(|ptr| Self {
            ptr,
            _life: PhantomData,
        })
    }

    #[inline(always)]
    pub(super) fn as_ptr(self) -> Channel {
        self.ptr.as_ptr().cast()
    }

    /// Runs `f` on a short-lived shared borrow of the underlying `ChannelRepr`.
    #[inline(always)]
    pub(super) fn with<R>(self, f: impl FnOnce(&ChannelRepr) -> R) -> R {
        // SAFETY: `LiveChannel<'a>` guarantees `self.ptr` is live during `f`.
        unsafe { f(self.ptr.as_ref()) }
    }

    /// Runs `f` on a short-lived exclusive borrow of the underlying `ChannelRepr`.
    #[inline(always)]
    pub(super) fn with_mut<R>(self, f: impl FnOnce(&mut ChannelRepr) -> R) -> R {
        let mut ptr = self.ptr;
        // SAFETY: `LiveChannel<'a>` guarantees `self.ptr` is live and uniquely borrowed during `f`.
        unsafe { f(ptr.as_mut()) }
    }
}

pub mod channel_hf {
    use super::{super::multiqueue as q, retired};
    use crate::startup::globals_retired;
    use core::ffi::c_void;
    #[inline(always)]
    pub(crate) fn next_id() -> u64 {
        retired::next_chan_id()
    }
    #[inline(always)]
    pub(crate) fn set_next_id(v: u64) {
        retired::set_next_chan_id(v);
    }
    #[inline(always)]
    pub(crate) fn did_stdio() -> bool {
        retired::did_stdio()
    }
    #[inline(always)]
    pub(crate) fn set_did_stdio(v: bool) {
        retired::set_did_stdio(v);
    }
    #[inline(always)]
    pub(crate) fn loop_() -> *mut c_void {
        globals_retired::main_loop.get().cast()
    }
    #[inline(always)]
    pub(crate) fn events() -> *mut *mut q::Queue {
        globals_retired::main_loop
            .get()
            .wrapping_byte_add(retired::LOOP_EVENTS_OFFSET)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn curbuf() -> *mut *mut c_void {
        globals_retired::curbuf.get().cast()
    }
    #[inline(always)]
    pub(crate) fn err_invchan() -> *const u8 {
        reovim_base::errors::E_INVCHAN.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn err_invstream() -> *const u8 {
        reovim_base::errors::E_INVSTREAM.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn err_invstreamrpc() -> *const u8 {
        reovim_base::errors::E_INVSTREAMRPC.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn err_closed_stream() -> *const u8 {
        c"Can't send data to closed stream".as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn err_raw_to_rpc() -> *const u8 {
        c"Can't send raw data to rpc channel".as_ptr().cast()
    }
}
fn arena() -> Arena {
    Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    }
}
fn value() -> Value {
    Value::new(TypedPayload::Unknown)
}
fn string(p: Option<&CStr>) -> Object {
    let s = match p {
        None => empty_string(),
        Some(s) => String {
            data: s.as_ptr().cast_mut().cast(),
            size: s.to_bytes().len(),
        },
    };
    obj_string(s)
}
fn set(r: &Reader) -> bool {
    !r.callback.is_none() || !r.dict.is_null()
}
pub(crate) fn instream_offset(kind: i32) -> Option<usize> {
    match StreamKind::from_raw(kind)? {
        StreamKind::Job => Some(PROCESS + crate::event::proc_host::INPUT),
        StreamKind::Socket => Some(SOCKET_OFFSET),
        StreamKind::Stdio => Some(STDIO_OUT),
        StreamKind::Stderr | StreamKind::Internal => None,
    }
}
pub(crate) fn outstream_offset(kind: i32) -> Option<usize> {
    match StreamKind::from_raw(kind)? {
        StreamKind::Job => Some(PROCESS + crate::event::proc_host::OUT),
        StreamKind::Socket => Some(SOCKET_OFFSET),
        StreamKind::Stdio => Some(STDIO_IN),
        StreamKind::Stderr | StreamKind::Internal => None,
    }
}
pub(crate) fn stream_kind_name(kind: i32) -> &'static CStr {
    match StreamKind::from_raw(kind) {
        Some(StreamKind::Job) => c"job",
        Some(StreamKind::Stdio) => c"stdio",
        Some(StreamKind::Stderr) => c"stderr",
        _ => c"socket",
    }
}
pub(crate) fn channel_mode_name(is_rpc: bool, has_term: bool) -> &'static CStr {
    if is_rpc {
        c"rpc"
    } else if has_term {
        c"terminal"
    } else {
        c"bytes"
    }
}

/// Allocates the channel id for a newly created channel of `kind`.
/// Stdio (kind 2) uses reserved id 1, stderr (kind 3) uses reserved id 2,
/// and all other kinds consume and increment `next_id`.
#[inline]
pub(crate) fn alloc_channel_id(kind: i32, next_id: u64) -> (u64, u64) {
    match StreamKind::from_raw(kind) {
        Some(StreamKind::Stdio) => (1, next_id),
        Some(StreamKind::Stderr) => (2, next_id),
        _ => (next_id, next_id.wrapping_add(1)),
    }
}
pub(super) fn find_handle(id: u64) -> Option<ChannelHandle> {
    CHANNELS.with_borrow(|m| m.get(&id).cloned().map(ChannelHandle::from_rc))
}
pub(crate) fn find(id: u64) -> Channel {
    find_handle(id).map_or(ptr::null_mut(), |h| h.raw_ptr())
}
pub(super) fn find_open_rpc_handle(id: u64) -> Option<ChannelHandle> {
    find_handle(id).filter(ChannelHandle::is_rpc_open)
}
pub(super) fn find_open_rpc(id: u64) -> Channel {
    find_open_rpc_handle(id).map_or(ptr::null_mut(), |h| h.raw_ptr())
}
pub(crate) fn for_each(cb: extern "C" fn(*mut c_void, *mut c_void), ctx: *mut c_void) {
    let snapshot: Vec<Channel> =
        CHANNELS.with_borrow(|m| m.values().map(|ch| ch.get().cast::<c_void>()).collect());
    for ch in snapshot {
        cb(ch, ctx);
    }
}
fn put(id: u64, ch: Rc<UnsafeCell<ChannelRepr>>) {
    CHANNELS.with_borrow_mut(|m| {
        m.insert(id, ch);
    });
}
fn remove(id: u64) {
    CHANNELS.with_borrow_mut(|m| {
        m.remove(&id);
    });
}
pub(super) fn snapshot_rpc() -> Vec<Channel> {
    CHANNELS.with_borrow(|m| {
        m.values()
            .cloned()
            .map(ChannelHandle::from_rc)
            .filter(ChannelHandle::is_rpc)
            .map(|h| h.raw_ptr())
            .collect()
    })
}
#[cfg(test)]
fn snapshot() -> Vec<Channel> {
    CHANNELS.with_borrow(|m| m.values().map(|ch| ch.get().cast::<c_void>()).collect())
}
fn sorted_ids() -> Vec<u64> {
    CHANNELS.with_borrow(|m| m.keys().copied().collect())
}
pub(super) enum QueueTarget {
    Raw(*mut q::Queue),
    MainLoop,
    Fast,
    BeforeBlocking,
}
pub(super) fn enqueue(
    target: QueueTarget,
    callback: unsafe extern "C" fn(*mut *mut c_void),
    ch: Channel,
    arg: *mut c_void,
) {
    let mut ev = q::Event {
        handler: Some(callback),
        argv: [ptr::null_mut(); 10],
    };
    ev.argv[0] = ch;
    ev.argv[1] = arg;
    // SAFETY: `target` resolves to a live `MultiQueue` and `callback` expects `(ch, arg)` in `argv[0..2]`.
    unsafe {
        let events = match target {
            QueueTarget::Raw(q) => q,
            QueueTarget::MainLoop => *channel_hf::events(),
            QueueTarget::Fast => *rpc::retired::fast_events(),
            QueueTarget::BeforeBlocking => *rpc::retired::before_blocking(),
        };
        q::reovim_multiqueue_put_event(events, ev);
    }
}
pub(crate) fn alloc(kind: i32) -> Channel {
    let (id, next) = alloc_channel_id(kind, channel_hf::next_id());
    channel_hf::set_next_id(next);
    assert!(id <= i64::MAX as u64);
    // SAFETY: Main thread; creates a child multiqueue from `main_loop.events`.
    let events = unsafe { q::reovim_multiqueue_new_child(*channel_hf::events()) };
    let rc = Rc::new(UnsafeCell::new(ChannelRepr::new(id, kind, events)));
    put(id, Rc::clone(&rc));
    // Retain one strong ref for the raw `Channel` refcount lifecycle until `destroy`.
    Rc::into_raw(rc).cast_mut().cast()
}
pub(crate) fn incref(ch: Channel) {
    // SAFETY: `ch` is a live `Channel` pointer.
    let ch_ref = unsafe { &mut *ch.cast::<ChannelRepr>() };
    ch_ref.refs = ch_ref.refs.wrapping_add(1);
}
pub(crate) fn decref(ch: Channel) {
    // SAFETY: `ch` is a live `Channel` pointer; when refs hit 0, deferred free is queued.
    unsafe {
        let refs = {
            let ch_ref = &mut *ch.cast::<ChannelRepr>();
            let refs = ch_ref.refs.wrapping_sub(1);
            ch_ref.refs = refs;
            refs
        };
        if refs == 0 {
            enqueue(QueueTarget::MainLoop, free_event, ch, ptr::null_mut());
        }
    }
}
pub(crate) fn reader_free(r: *mut Reader) {
    if r.is_null() {
        return;
    }
    // SAFETY: `r` points to an initialized `CallbackReader`.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut (*r).callback);
        garray::reovim_ga_clear(&raw mut (*r).buffer);
    }
}
fn reader_start(r: &mut Reader, name: &'static CStr) {
    r.buffer = garray::GArray {
        len: 0,
        maxlen: 0,
        itemsize: mem::size_of::<*mut u8>() as i32,
        growsize: 32,
        data: ptr::null_mut(),
    };
    r.kind = name.as_ptr().cast();
}
fn destroy(ch: Channel) {
    // SAFETY: `ch` is a channel being torn down with zero remaining references.
    unsafe {
        let ch_rc = Rc::from_raw(ch.cast::<UnsafeCell<ChannelRepr>>());
        let (is_rpc, kind, process, data_reader, err_reader, exit_cb, events) = {
            let ch_ref = &mut *ch_rc.get();
            (
                ch_ref.is_rpc,
                ch_ref.kind,
                ch_ref.process_ptr(),
                &raw mut ch_ref.data_reader,
                &raw mut ch_ref.err_reader,
                &raw mut ch_ref.exit_callback,
                ch_ref.events,
            )
        };
        if is_rpc {
            rpc::free(ch);
        }
        if StreamKind::from_raw(kind) == Some(StreamKind::Job) {
            proc::reovim_event_proc_proc_free(process);
        }
        reader_free(data_reader);
        reader_free(err_reader);
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut *exit_cb);
        q::reovim_multiqueue_free(events);
        drop(ch_rc);
    }
}
unsafe extern "C" fn free_event(argv: *mut *mut c_void) {
    // SAFETY: Queued by `decref`/`destroy_early` with `argv[0]` pointing to the `Channel`.
    let (ch, id) = unsafe {
        let ch = *argv;
        (ch, (*ch.cast::<ChannelRepr>()).id)
    };
    remove(id);
    destroy(ch);
}
fn destroy_early(live: LiveChannel<'_>) {
    let prev = channel_hf::next_id().wrapping_sub(1);
    channel_hf::set_next_id(prev);
    let id = live.with_mut(|ch_ref| {
        let id = ch_ref.id;
        if id != prev {
            std::process::abort()
        }
        ch_ref.id = 0;
        let refs = ch_ref.refs.wrapping_sub(1);
        ch_ref.refs = refs;
        if refs != 0 {
            std::process::abort()
        }
        id
    });
    remove(id);
    enqueue(
        QueueTarget::MainLoop,
        free_event,
        live.as_ptr(),
        ptr::null_mut(),
    );
}
pub(crate) fn close(id: u64, part: i32, error: *mut *const u8) -> bool {
    let ch = find(id);
    let mut ignored = ptr::null();
    // SAFETY: Main thread; `error` is null or a valid out-pointer for a static error string.
    unsafe {
        let err = error.as_mut().unwrap_or(&mut ignored);
        let Some(live) = LiveChannel::from_raw(ch) else {
            if id < channel_hf::next_id() {
                return true;
            }
            *err = channel_hf::err_invchan();
            return false;
        };
        let close_part = ClosePart::from_raw(part);
        let main = close_part.is_main();
        let (is_rpc, kind, socket, process, stdio_in, stdio_out) = live.with_mut(|ch_ref| {
            (
                ch_ref.is_rpc,
                ch_ref.kind,
                ch_ref.socket_ptr(),
                ch_ref.process_ptr(),
                ch_ref.stdio_in_ptr(),
                ch_ref.stdio_out_ptr(),
            )
        });
        if main {
            if is_rpc {
                rpc::close(live);
            } else if close_part == ClosePart::Rpc {
                *err = channel_hf::err_invstream();
                return false;
            }
        } else if matches!(close_part, ClosePart::Stdin | ClosePart::Stdout) && is_rpc {
            *err = channel_hf::err_invstreamrpc();
            return false;
        }
        let sh = &*super::rstream_host::rstream_hf::stream();
        match StreamKind::from_raw(kind) {
            Some(StreamKind::Socket) => {
                if !main {
                    *err = channel_hf::err_invstream();
                    return false;
                }
                rstream::reovim_event_rstream_rstream_may_close(socket);
            }
            Some(StreamKind::Job) => {
                let (proc_in, proc_out, proc_err) =
                    live.with_mut(|c| (c.proc_input_ptr(), c.proc_out_ptr(), c.proc_err_ptr()));
                if close_part == ClosePart::Stdin || main {
                    stream::may_close(proc_in, sh);
                }
                if close_part == ClosePart::Stdout || main {
                    rstream::reovim_event_rstream_rstream_may_close(proc_out);
                }
                if matches!(close_part, ClosePart::Stderr | ClosePart::All) {
                    rstream::reovim_event_rstream_rstream_may_close(proc_err);
                }
                if read::<i32>(process, proc_host::KIND) == crate::event::proc_host::PTY_KIND
                    && close_part == ClosePart::All
                {
                    retired::pty_proc_close_master(process);
                }
            }
            Some(StreamKind::Stdio) => {
                if close_part == ClosePart::Stdin || main {
                    rstream::reovim_event_rstream_rstream_may_close(stdio_in);
                }
                if close_part == ClosePart::Stdout || main {
                    stream::may_close(stdio_out, sh);
                }
                if close_part == ClosePart::Stderr {
                    *err = channel_hf::err_invstream();
                    return false;
                }
            }
            Some(StreamKind::Stderr) => {
                if !matches!(close_part, ClosePart::Stderr | ClosePart::All) {
                    *err = channel_hf::err_invstream();
                    return false;
                }
                if live.with_mut(ChannelRepr::mark_err_closed) {
                    if !reovim_base::editor_globals::exiting() {
                        retired::stderr_redirect();
                    }
                    decref(ch);
                }
            }
            Some(StreamKind::Internal) => {
                if !main {
                    *err = channel_hf::err_invstream();
                    return false;
                }
                if let Some((cb, term_ptr)) = live.with_mut(ChannelRepr::take_internal_cb) {
                    crate::upcalls::reovim_lua_free_ref(cb);
                    retired::terminal_close(term_ptr, 0);
                    live.with_mut(|c| c.exit_status = 0);
                } else {
                    decref(ch);
                }
            }
            None => {}
        }
        true
    }
}
pub(crate) fn teardown() {
    for id in sorted_ids() {
        close(id, ClosePart::All as i32, ptr::null_mut());
    }
}
pub(crate) fn init() {
    alloc(StreamKind::Stderr as i32);
    rpc::init();
}
pub(crate) fn create_event(ch: Channel, _source: *const u8) {
    info_changed(ch, true);
}
unsafe extern "C" fn close_callback(_s: *mut c_void, ch: Channel) {
    decref(ch);
}
pub(crate) fn send(
    id: u64,
    data: *mut u8,
    len: usize,
    owned: bool,
    error: *mut *const u8,
) -> usize {
    // SAFETY: Main thread; `data` has `len` readable bytes (owned via xmalloc if `owned`), `error` is writable.
    unsafe {
        let ch = find(id);
        let mut written = 0;
        let mut release = true;
        if ch.is_null() {
            *error = channel_hf::err_invchan();
        } else {
            let (kind, is_rpc, term, err_closed, internal_closed, input) = {
                let ch_ref = &mut *ch.cast::<ChannelRepr>();
                (
                    ch_ref.kind,
                    ch_ref.is_rpc,
                    ch_ref.term,
                    ch_ref.err_closed(),
                    ch_ref.internal_closed(),
                    instream_offset(ch_ref.kind).map(|_| ch_ref.instream_ptr()),
                )
            };
            match StreamKind::from_raw(kind) {
                Some(StreamKind::Stderr) => {
                    if err_closed {
                        *error = channel_hf::err_closed_stream();
                    } else {
                        written = retired::os_write(2, data, len, false).max(0) as usize;
                    }
                }
                Some(StreamKind::Internal) => {
                    if is_rpc {
                        *error = channel_hf::err_raw_to_rpc();
                    } else if term.is_null() || internal_closed {
                        *error = channel_hf::err_closed_stream();
                    } else {
                        reovim_terminal_receive(term, data, len);
                        written = len;
                    }
                }
                _ => {
                    let input = input.unwrap_or_else(|| std::process::abort());
                    if read::<bool>(input, super::stream_host::CLOSED) {
                        *error = channel_hf::err_closed_stream();
                    } else if is_rpc {
                        *error = channel_hf::err_raw_to_rpc();
                    } else {
                        let payload = if owned {
                            data.cast()
                        } else {
                            reovim_xmemdup(data.cast(), len)
                        };
                        let buffer = wstream::reovim_event_wstream_wstream_new_buffer(
                            payload,
                            len,
                            1,
                            Some(free_bytes),
                        );
                        written = if wstream::reovim_event_wstream_wstream_write(input, buffer) == 0
                        {
                            len
                        } else {
                            0
                        };
                        release = false;
                    }
                }
            }
        }
        if owned && release {
            reovim_xfree(data.cast());
        }
        written
    }
}
fn buffer_list(bytes: &[u8]) -> *mut List {
    // SAFETY: Allocates a Vim `List` on the main thread and encodes `bytes` into it.
    unsafe {
        let list = value::reovim_tv_list_alloc(LIST_LEN);
        value::reovim_tv_list_append_string(list, c"".as_ptr().cast(), 0);
        if !bytes.is_empty() {
            crate::upcalls_l4_eval::reovim_upcall_l4e_p_encode_list_write(
                list.cast(),
                bytes.as_ptr(),
                bytes.len(),
            );
        }
        list
    }
}
fn output(ch: Channel, bytes: &[u8], eof: bool, slot: ReaderSlot) -> usize {
    // SAFETY: `ch` is a live `Channel` and `slot` selects its initialized data/err `CallbackReader`.
    unsafe {
        let term = (*ch.cast::<ChannelRepr>()).term;
        if !term.is_null() {
            reovim_terminal_receive(term, bytes.as_ptr(), bytes.len());
        }
        let ch_ref = &mut *ch.cast::<ChannelRepr>();
        let r = ch_ref.reader_mut(slot);
        if eof {
            r.eof = true;
        }
        if WINDOWS && r.forward_error && !bytes.is_empty() {
            return retired::os_write(1, bytes.as_ptr(), bytes.len(), false).max(0) as usize;
        }
        if set(r) {
            garray::reovim_ga_concat_len(&raw mut r.buffer, bytes.as_ptr(), bytes.len());
            schedule(ch_ref);
        }
        bytes.len()
    }
}
unsafe extern "C" fn data(
    _stream: *mut c_void,
    bytes: *const u8,
    count: usize,
    ch: Channel,
    eof: bool,
) -> usize {
    // SAFETY: Rstream read callback receives a live `Channel` and `count` readable bytes when `count > 0`.
    let slice = unsafe {
        if count == 0 || bytes.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(bytes, count)
        }
    };
    output(ch, slice, eof, ReaderSlot::Data)
}
unsafe extern "C" fn stderr(
    _stream: *mut c_void,
    bytes: *const u8,
    count: usize,
    ch: Channel,
    eof: bool,
) -> usize {
    // SAFETY: Rstream stderr callback receives a live `Channel` and `count` readable bytes when `count > 0`.
    let slice = unsafe {
        if count == 0 || bytes.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(bytes, count)
        }
    };
    output(ch, slice, eof, ReaderSlot::Err)
}
fn schedule(ch: &mut ChannelRepr) {
    if !ch.scheduled {
        if !ch.busy {
            let events = ch.events;
            let ch_ptr = ch.raw_ptr();
            ch.refs = ch.refs.wrapping_add(1);
            ch.scheduled = true;
            enqueue(QueueTarget::Raw(events), event, ch_ptr, ptr::null_mut());
        } else {
            ch.scheduled = true;
        }
    }
}
unsafe extern "C" fn event(argv: *mut *mut c_void) {
    // SAFETY: Queued by `schedule` with `argv[0]` pointing to a refcounted `Channel`.
    unsafe {
        let ch = *argv;
        let status = {
            let ch_ref = &mut *ch.cast::<ChannelRepr>();
            ch_ref.busy = true;
            ch_ref.scheduled = false;
            ch_ref.exit_status
        };
        reader_callbacks(ch, ReaderSlot::Data);
        reader_callbacks(ch, ReaderSlot::Err);
        if status > -1 {
            callback_call(ch, None);
            (*ch.cast::<ChannelRepr>()).exit_status = -1;
        }
        {
            let ch_ref = &mut *ch.cast::<ChannelRepr>();
            ch_ref.busy = false;
            if ch_ref.scheduled {
                let events = ch_ref.events;
                ch_ref.refs = ch_ref.refs.wrapping_add(1);
                enqueue(QueueTarget::Raw(events), event, ch, ptr::null_mut());
            }
        }
        decref(ch);
    }
}
fn reader_callbacks(ch: Channel, slot: ReaderSlot) {
    // SAFETY: `ch` is a live `Channel` and `slot` selects one of its initialized `CallbackReader`s.
    unsafe {
        let (buffered, eof, dict, kind, has_data) = {
            let r = (*ch.cast::<ChannelRepr>()).reader_mut(slot);
            (r.buffered, r.eof, r.dict, r.kind, r.buffer.len > 0)
        };
        if buffered {
            if eof {
                if !dict.is_null() {
                    if value::reovim_tv_dict_find(dict, kind, -1).is_null() {
                        let bytes = {
                            let r = (*ch.cast::<ChannelRepr>()).reader_mut(slot);
                            if r.buffer.len > 0 {
                                core::slice::from_raw_parts(r.buffer.data, r.buffer.len as usize)
                            } else {
                                &[]
                            }
                        };
                        let list = buffer_list(bytes);
                        value::reovim_tv_dict_add_list(
                            dict,
                            kind,
                            CStr::from_ptr(kind.cast()).count_bytes(),
                            list,
                        );
                    } else {
                        let kind_cstr = crate::autocmd::opt_cstr(kind);
                        retired::channel_error(retired::ChannelError::DuplicateStreamKey {
                            name: kind_cstr,
                            id: (*ch.cast::<ChannelRepr>()).id,
                        });
                    }
                } else {
                    callback_call(ch, Some(slot));
                }
                (*ch.cast::<ChannelRepr>()).reader_mut(slot).eof = false;
            }
        } else {
            if has_data {
                callback_call(ch, Some(slot));
            }
            if eof {
                callback_call(ch, Some(slot));
                (*ch.cast::<ChannelRepr>()).reader_mut(slot).eof = false;
            }
        }
    }
}
unsafe extern "C" fn proc_exit(_p: *mut c_void, status: i32, ch: Channel) {
    // SAFETY: Process exit callback receives a live refcounted `Channel`.
    unsafe {
        let (id, term_ptr) = {
            let ch_ref = &mut *ch.cast::<ChannelRepr>();
            (
                ch_ref.id,
                (!ch_ref.term.is_null()).then_some(&raw mut ch_ref.term),
            )
        };
        if let Some(term) = term_ptr {
            retired::terminal_close(term, status);
        }
        if !reovim_base::editor_globals::exiting()
            && reovim_base::editor_globals::ui_client_channel_id() == id
        {
            retired::ui_client_attach_to_restarted_server();
            if reovim_base::editor_globals::ui_client_channel_id() == id {
                proc::exit_on_closed_native(status);
            }
        }
        let exited = status >= 0;
        if exited {
            let ch_ref = &mut *ch.cast::<ChannelRepr>();
            if !ch_ref.exit_callback.is_none() {
                schedule(ch_ref);
            }
            ch_ref.exit_status = status;
        }
        decref(ch);
    }
}
unsafe extern "C" fn proc_state(_p: *mut c_void, suspended: bool, ch: Channel) {
    // SAFETY: Process state callback receives a live `Channel`.
    unsafe {
        let term = (*ch.cast::<ChannelRepr>()).term;
        if !term.is_null() {
            reovim_terminal_set_state(term, suspended);
        }
    }
}
fn callback_call(ch: Channel, slot: Option<ReaderSlot>) {
    // SAFETY: `ch` is a live `Channel` and `slot` is either `None` (exit callback) or selects a valid `Reader`.
    unsafe {
        let mut argv = [value(); 4];
        argv[0] = Value::new(TypedPayload::Number((*ch.cast::<ChannelRepr>()).id as i64));
        let has_reader = slot.is_some();
        let callback = match slot {
            Some(s) => {
                let reader_ref = (*ch.cast::<ChannelRepr>()).reader_mut(s);
                let bytes = if reader_ref.buffer.len > 0 {
                    core::slice::from_raw_parts(
                        reader_ref.buffer.data,
                        reader_ref.buffer.len as usize,
                    )
                } else {
                    &[]
                };
                let list = buffer_list(bytes);
                (*list).refs += 1;
                argv[1] = Value::new(TypedPayload::List(list));
                garray::reovim_ga_clear(&raw mut reader_ref.buffer);
                argv[2].data = Payload {
                    string: reader_ref.kind.cast_mut(),
                };
                &raw mut reader_ref.callback
            }
            None => {
                let ch_ref = &mut *ch.cast::<ChannelRepr>();
                argv[1] = Value::new(TypedPayload::Number(ch_ref.exit_status as i64));
                argv[2].data = Payload {
                    string: c"exit".as_ptr().cast_mut().cast(),
                };
                &raw mut ch_ref.exit_callback
            }
        };
        argv[2].kind = 2;
        let mut ret = value();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(
            callback,
            3,
            argv.as_mut_ptr(),
            &mut ret,
        );
        crate::value::typval_retired::entry_tv_clear(&mut ret);
        if has_reader {
            value::reovim_tv_list_unref(argv[1].list_ptr());
        }
    }
}
pub(crate) fn terminal_alloc(buf: *mut c_void, ch: Channel) {
    // SAFETY: `buf` is a valid `buf_T*` and `ch` is a live PTY `Channel`.
    unsafe {
        let (id, width, height) = {
            let ch_ref = &*ch.cast::<ChannelRepr>();
            (ch_ref.id, ch_ref.pty_width(), ch_ref.pty_height())
        };
        let opts = crate::value::abi_types::TerminalOptions {
            data: ch,
            width,
            height,
            read_pause_cb: term_pause as *const () as *mut c_void,
            write_cb: term_write as *const () as *mut c_void,
            resize_cb: term_resize as *const () as *mut c_void,
            resume_cb: term_resume as *const () as *mut c_void,
            close_cb: term_close as *const () as *mut c_void,
            force_crlf: false,
        };
        if let Some(mut live_buf) = LiveBufferMut::from_raw(buf) {
            live_buf.write(buf_fields::CHANNEL, id as i64);
        }
        incref(ch);
        let term = crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_alloc(buf, opts);
        (*ch.cast::<ChannelRepr>()).term = term;
    }
}
unsafe extern "C" fn term_pause(pause: bool, ch: Channel) {
    // SAFETY: Terminal callback receives a live PTY `Channel`.
    unsafe {
        let output = (*ch.cast::<ChannelRepr>()).proc_out_ptr();
        if read::<bool>(output, super::stream_host::CLOSED) {
            return;
        }
        if pause {
            rstream::reovim_event_rstream_rstream_stop_inner(output);
        } else {
            rstream::reovim_event_rstream_rstream_start_inner(output);
        }
    }
}
unsafe extern "C" fn term_write(bytes: *const u8, len: usize, ch: Channel) {
    // SAFETY: Terminal callback receives `bytes` valid for `len` bytes and a live PTY `Channel`.
    unsafe {
        let input = (*ch.cast::<ChannelRepr>()).proc_input_ptr();
        if read::<bool>(input, super::stream_host::CLOSED) {
            return;
        }
        let data = reovim_xmemdup(bytes.cast(), len);
        let buf = wstream::reovim_event_wstream_wstream_new_buffer(data, len, 1, Some(free_bytes));
        wstream::reovim_event_wstream_wstream_write(input, buf);
    }
}
unsafe extern "C" fn term_resize(width: u16, height: u16, ch: Channel) {
    // SAFETY: Terminal callback receives a live PTY `Channel`.
    unsafe {
        let process = (*ch.cast::<ChannelRepr>()).process_ptr();
        retired::pty_proc_resize(process, width, height);
    }
}
unsafe extern "C" fn term_resume(ch: Channel) {
    // SAFETY: Terminal callback receives a live PTY `Channel`.
    unsafe {
        let process = (*ch.cast::<ChannelRepr>()).process_ptr();
        retired::pty_proc_resume(process);
    }
}
unsafe extern "C" fn term_delayed(argv: *mut *mut c_void) {
    // SAFETY: Queued by `term_close` with `argv[0]` pointing to a refcounted PTY `Channel`.
    unsafe {
        let ch = *argv;
        let (proc_in, proc_out, events, term_slot) = {
            let ch_ref = &mut *ch.cast::<ChannelRepr>();
            (
                ch_ref.proc_input_ptr(),
                ch_ref.proc_out_ptr(),
                ch_ref.events,
                (!ch_ref.term.is_null()).then_some(&raw mut ch_ref.term),
            )
        };
        if read::<usize>(proc_in, stream_host::PENDING_REQS) != 0
            || read::<usize>(proc_out, stream_host::PENDING_REQS) != 0
        {
            enqueue(QueueTarget::Raw(events), term_delayed, ch, ptr::null_mut());
            return;
        }
        if let Some(term) = term_slot {
            retired::terminal_destroy(term);
        }
        decref(ch);
    }
}
unsafe extern "C" fn term_close(ch: Channel) {
    // SAFETY: Terminal callback receives a live PTY `Channel`.
    unsafe {
        let (process, events) = {
            let ch_ref = &mut *ch.cast::<ChannelRepr>();
            (ch_ref.process_ptr(), ch_ref.events)
        };
        proc::reovim_event_proc_proc_stop(process);
        enqueue(QueueTarget::Raw(events), term_delayed, ch, ptr::null_mut());
    }
}
pub(crate) fn info_changed(ch: Channel, new: bool) {
    let event = if new { CHAN_OPEN } else { CHAN_INFO };
    if has_event(event) {
        incref(ch);
        enqueue(
            QueueTarget::MainLoop,
            info_event,
            ch,
            event as isize as *mut c_void,
        );
    }
}
unsafe extern "C" fn info_event(argv: *mut *mut c_void) {
    // SAFETY: Queued by `info_changed` with `argv[0] = ch` and `argv[1] = event`.
    unsafe {
        let [ch, event_ptr] = *argv.cast::<[*mut c_void; 2]>();
        let event = event_ptr as isize as i32;
        let mut saved = crate::empty_saved_event();
        let v = crate::upcalls_l4_eval::reovim_upcall_l4e_p_get_v_event(&mut saved);
        let mut arena = arena();
        let info = info((*ch.cast::<ChannelRepr>()).id, &mut arena);
        let mut tv = value();
        reovim_api_object_to_vim_native(dictionary(info), &mut tv, ptr::null_mut());
        assert_eq!(tv.kind, 5);
        value::reovim_tv_dict_add_dict(v, c"info".as_ptr().cast(), 4, tv.dict_ptr());
        value::reovim_tv_dict_set_keys_readonly(v);
        crate::autocmd::retired::apply_autocmds(
            event,
            ptr::null_mut(),
            ptr::null_mut(),
            true,
            *channel_hf::curbuf(),
        );
        crate::upcalls_l4_eval::reovim_upcall_l4e_p_restore_v_event(v, &mut saved);
        reovim_arena_mem_free(reovim_arena_finish(&mut arena));
        decref(ch);
    }
}
pub(crate) fn job_running(id: u64) -> bool {
    let ch = find(id);
    if ch.is_null() {
        return false;
    }
    // SAFETY: Main thread; `ch` is a live registered `Channel`.
    unsafe {
        let ch_ref = &mut *ch.cast::<ChannelRepr>();
        if ch_ref.kind != StreamKind::Job as i32 {
            return false;
        }
        let p = ch_ref.process_ptr();
        read::<i32>(p, proc_host::STATUS) < 0 && read::<u64>(p, proc_host::STOPPED_TIME) == 0
    }
}
fn arena_alloc_uninit<'a, T>(
    arena: *mut Arena,
    len: usize,
) -> (*mut T, &'a mut [mem::MaybeUninit<T>]) {
    if len == 0 {
        return (ptr::null_mut(), &mut []);
    }
    // SAFETY: `arena` is null or a valid `Arena`; `reovim_arena_alloc` returns aligned storage for `len` `T`s.
    unsafe {
        let raw = reovim_arena_alloc(arena, len * mem::size_of::<T>(), true).cast::<T>();
        let slice = core::slice::from_raw_parts_mut(raw.cast::<mem::MaybeUninit<T>>(), len);
        (raw, slice)
    }
}
fn add(
    d: &mut ApiDict,
    slots: &mut [mem::MaybeUninit<ApiPair>],
    key: &'static CStr,
    value: Object,
) {
    slots[d.size].write(ApiPair {
        key: String {
            data: key.as_ptr().cast_mut().cast(),
            size: key.count_bytes(),
        },
        value,
    });
    d.size += 1;
}
fn api_array<'a>(arena: *mut Arena, size: usize) -> (Array, &'a mut [mem::MaybeUninit<Object>]) {
    let (items, slots) = arena_alloc_uninit::<Object>(arena, size);
    (
        Array {
            size: 0,
            capacity: size,
            items,
        },
        slots,
    )
}
pub(crate) fn info(id: u64, arena: *mut Arena) -> ApiDict {
    let ch = find(id);
    if ch.is_null() {
        return ApiDict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
    }
    let (items, dict_slots) = arena_alloc_uninit::<ApiPair>(arena, 9);
    let mut d = ApiDict {
        size: 0,
        capacity: 9,
        items,
    };
    // SAFETY: Main thread; `ch` is a live registered `Channel` and `arena` is null or valid.
    unsafe {
        let ch_ref = &mut *ch.cast::<ChannelRepr>();
        add(&mut d, dict_slots, c"id", integer(ch_ref.id as i64));
        let kind = ch_ref.kind;
        match StreamKind::from_raw(kind) {
            Some(StreamKind::Job) => {
                let p = ch_ref.process_ptr();
                if read::<i32>(p, proc_host::KIND) == crate::event::proc_host::PTY_KIND {
                    let name = retired::pty_proc_tty_name(p);
                    let name_cstr = crate::autocmd::opt_cstr(name);
                    let copied = if name_cstr.is_none_or(|s| s.to_bytes().is_empty()) {
                        if arena.is_null() {
                            reovim_xstrdup(c"".as_ptr().cast())
                        } else {
                            c"".as_ptr().cast_mut().cast()
                        }
                    } else {
                        reovim_arena_strdup(arena, name)
                    };
                    let copied_cstr = crate::autocmd::opt_cstr(copied);
                    add(&mut d, dict_slots, c"pty", string(copied_cstr));
                }
                let mut arg_strs = Vec::new();
                let mut cur = read::<*const *const u8>(p, crate::event::proc_host::ARGV);
                while !cur.is_null() && !(*cur).is_null() {
                    arg_strs.push(CStr::from_ptr((*cur).cast()));
                    cur = cur.add(1);
                }
                let (mut a, arg_slots) = api_array(arena, arg_strs.len());
                for (slot, arg) in arg_slots.iter_mut().zip(arg_strs) {
                    slot.write(string(Some(arg)));
                    a.size += 1;
                }
                add(
                    &mut d,
                    dict_slots,
                    c"argv",
                    Object {
                        kind: 5,
                        data: ApiData { array: a },
                    },
                );
            }
            Some(StreamKind::Internal) => {
                add(&mut d, dict_slots, c"internal", boolean(true));
            }
            _ => {}
        }
        let desc = stream_kind_name(kind);
        add(&mut d, dict_slots, c"stream", string(Some(desc)));
        let is_rpc = ch_ref.is_rpc;
        let term = if is_rpc { ptr::null_mut() } else { ch_ref.term };
        if is_rpc {
            add(
                &mut d,
                dict_slots,
                c"client",
                dictionary(ch_ref.rpc.info.get()),
            );
        } else if !term.is_null() {
            // terminal_buf is a pure handle getter; both aliases describe one snapshot.
            let buffer = retired::terminal_buf(term);
            let buf_obj = Object {
                kind: 8,
                data: ApiData {
                    integer: buffer as i64,
                },
            };
            add(&mut d, dict_slots, c"buf", buf_obj);
            add(&mut d, dict_slots, c"buffer", buf_obj);
            add(
                &mut d,
                dict_slots,
                c"exitcode",
                integer(ch_ref.exit_status as i64),
            );
        }
        let mode = channel_mode_name(is_rpc, !term.is_null());
        add(&mut d, dict_slots, c"mode", string(Some(mode)));
        d
    }
}
pub(crate) fn all_info(arena: *mut Arena) -> Array {
    let ordered = sorted_ids();
    let (mut a, slots) = api_array(arena, ordered.len());
    for (slot, id) in slots.iter_mut().zip(ordered) {
        slot.write(dictionary(info(id, arena)));
        a.size += 1;
    }
    a
}
#[inline]
fn job_stream_flags(
    is_pty: bool,
    rpc_mode: bool,
    data_set: bool,
    err_set: bool,
    forward_error: bool,
    detach: bool,
    stdin: i32,
) -> (bool, bool, bool, Option<bool>) {
    let has_in = stdin == 0;
    if is_pty {
        (has_in, true, false, None)
    } else {
        let has_out = rpc_mode || data_set;
        let mut has_err = err_set;
        let mut fwd_err = forward_error;
        if WINDOWS && !has_err && fwd_err && detach {
            has_err = true;
            fwd_err = false;
        }
        (has_in, has_out, has_err, Some(fwd_err))
    }
}
// Process/native platform initialization leaves OS-owned structs with their exact native layout.
#[allow(clippy::too_many_arguments)] // Native job ABI arguments.
pub(crate) fn job_start(
    argv: *mut *mut u8,
    exepath: *const u8,
    out: Reader,
    err: Reader,
    on_exit: Callback,
    pty: bool,
    rpc_mode: bool,
    overlapped: bool,
    detach: bool,
    stdin: i32,
    cwd: *const u8,
    width: u16,
    height: u16,
    env: *mut Dict,
    status: *mut i64,
) -> Channel {
    // SAFETY: Caller obeys the Neovim `channel_job_start` C ABI and transfers ownership of `out`/`err`/`on_exit`.
    unsafe {
        let ch = alloc(StreamKind::Job as i32);
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        let (p, proc_in, proc_out, proc_err, ch_events) = live.with_mut(|ch_ref| {
            ch_ref.data_reader = out;
            ch_ref.err_reader = err;
            ch_ref.exit_callback = on_exit;
            (
                ch_ref.process_ptr(),
                ch_ref.proc_input_ptr(),
                ch_ref.proc_out_ptr(),
                ch_ref.proc_err_ptr(),
                ch_ref.events,
            )
        });
        if pty {
            if detach {
                retired::channel_error(retired::ChannelError::PtyDetach);
                reovim_shell_free_argv(argv);
                if !env.is_null() {
                    value::reovim_tv_dict_free(env);
                }
                destroy_early(live);
                *status = 0;
                return ptr::null_mut();
            }
            crate::upcalls_features::reovim_upcall_feat_pty_proc_init(p, channel_hf::loop_(), ch);
            live.with_mut(|ch_ref| {
                if width > 0 {
                    ch_ref.set_pty_width(width);
                }
                if height > 0 {
                    ch_ref.set_pty_height(height);
                }
            });
        } else {
            libuv_proc::reovim_event_libuv_proc_init(p, channel_hf::loop_(), ch);
        }
        write(p, crate::event::proc_host::ARGV, argv);
        write(p, PROCESS_EXEPATH, exepath);
        write(
            p,
            proc_host::CB,
            Some(proc_exit as unsafe extern "C" fn(*mut c_void, i32, Channel)),
        );
        write(
            p,
            PROCESS_STATE_CB,
            Some(proc_state as unsafe extern "C" fn(*mut c_void, bool, Channel)),
        );
        write(p, crate::event::proc_host::EVENTS, ch_events);
        write(p, proc_host::DETACH, detach);
        write(p, PROCESS_CWD, cwd);
        write(p, PROCESS_ENV, env);
        write(p, PROCESS_OVERLAPPED, overlapped);
        if WINDOWS {
            write(p, PROCESS_NOINHERIT, true);
        }
        let path = read::<*const u8>(p, PROCESS_EXEPATH);
        let path = if path.is_null() { *argv } else { path };
        let cmd = CStr::from_ptr(path.cast()).to_owned();
        let is_pty = read::<i32>(p, proc_host::KIND) == crate::event::proc_host::PTY_KIND;
        let (data_set, err_set, forward_error) = live.with(|ch_ref| {
            (
                set(&ch_ref.data_reader),
                set(&ch_ref.err_reader),
                ch_ref.err_reader.forward_error,
            )
        });
        let (has_in, has_out, has_err, fwd_err) = job_stream_flags(
            is_pty,
            rpc_mode,
            data_set,
            err_set,
            forward_error,
            detach,
            stdin,
        );
        if let Some(fwd) = fwd_err {
            write(p, proc_host::FWD_ERR, fwd);
        }
        let result = proc::reovim_event_proc_proc_spawn(p, has_in, has_out, has_err);
        if result != 0 {
            retired::channel_error(retired::ChannelError::JobSpawn {
                name: Some(cmd.as_c_str()),
                errno: result,
            });
            let env = read::<*mut Dict>(p, PROCESS_ENV);
            if !env.is_null() {
                value::reovim_tv_dict_free(env);
            }
            destroy_early(live);
            *status = read::<i32>(p, proc_host::STATUS) as i64;
            return ptr::null_mut();
        }
        drop(cmd);
        let env = read::<*mut Dict>(p, PROCESS_ENV);
        if !env.is_null() {
            value::reovim_tv_dict_free(env);
        }
        if has_in {
            wstream::reovim_event_wstream_wstream_init(proc_in, 0);
        }
        if has_out {
            rstream::reovim_event_rstream_rstream_init(proc_out);
        }
        if rpc_mode {
            rpc::start(ch);
        } else if has_out {
            live.with_mut(|ch_ref| reader_start(&mut ch_ref.data_reader, c"stdout"));
            rstream::reovim_event_rstream_rstream_start(proc_out, Some(data), ch);
        }
        if has_err {
            live.with_mut(|ch_ref| reader_start(&mut ch_ref.err_reader, c"stderr"));
            rstream::reovim_event_rstream_rstream_init(proc_err);
            rstream::reovim_event_rstream_rstream_start(proc_err, Some(stderr), ch);
        }
        *status = live.with(|ch_ref| ch_ref.id) as i64;
        ch
    }
}
#[allow(clippy::too_many_arguments)] // Native connect ABI plus its uv request scratch.
pub(crate) fn connect(
    tcp: bool,
    address: *const u8,
    rpc_mode: bool,
    out: *const Reader,
    timeout: i32,
    error: *mut *const u8,
    req: *mut c_void,
) -> u64 {
    // SAFETY: Caller obeys the Neovim `channel_connect` C ABI with a valid `uv_connect_t` scratch buffer.
    unsafe {
        let ch;
        if !tcp && rpc_mode && server::reovim_server_owns_pipe_address(address) {
            ch = alloc(StreamKind::Internal as i32);
            (*ch.cast::<ChannelRepr>()).set_internal_cb(NO_REF);
            rpc::start(ch);
        } else {
            ch = alloc(StreamKind::Socket as i32);
            let socket = (*ch.cast::<ChannelRepr>()).socket_ptr();
            if !socket::reovim_event_socket_connect(
                channel_hf::loop_(),
                socket,
                tcp,
                address,
                timeout,
                error,
                req,
            ) {
                decref(ch);
                return 0;
            }
            write(
                socket,
                super::stream_host::INTERNAL_CLOSE_CB,
                Some(close_callback as unsafe extern "C" fn(*mut c_void, Channel)),
            );
            write(socket, super::stream_host::INTERNAL_DATA, ch);
            wstream::reovim_event_wstream_wstream_init(socket, 0);
            rstream::reovim_event_rstream_rstream_init(socket);
            if rpc_mode {
                rpc::start(ch);
            } else {
                let data_reader = &mut (*ch.cast::<ChannelRepr>()).data_reader;
                *data_reader = ptr::read(out);
                reader_start(data_reader, c"data");
                rstream::reovim_event_rstream_rstream_start(socket, Some(data), ch);
            }
        }
        create_event(ch, address);
        (*ch.cast::<ChannelRepr>()).id
    }
}
pub(crate) fn connect_with_stack_req(
    tcp: bool,
    address: *const u8,
    rpc_mode: bool,
    on_output: Reader,
    timeout: i32,
    error: *mut *const u8,
) -> u64 {
    // `sizeof(uv_connect_t) == 96` on macOS arm64 / Linux x86_64.
    let mut request = [0u64; 12];
    connect(
        tcp,
        address,
        rpc_mode,
        &raw const on_output,
        timeout,
        error,
        request.as_mut_ptr().cast(),
    )
}
pub(crate) fn from_connection(watcher: *mut c_void) {
    // SAFETY: `watcher` is a live `SocketWatcher` ready to accept an incoming connection.
    unsafe {
        let ch = alloc(StreamKind::Socket as i32);
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        let socket = live.with_mut(ChannelRepr::socket_ptr);
        let result = socket::reovim_event_socket_socket_watcher_accept(watcher, socket);
        if result != 0 {
            retired::log_accept_error(result);
            destroy_early(live);
            return;
        }
        write(
            socket,
            super::stream_host::INTERNAL_CLOSE_CB,
            Some(close_callback as unsafe extern "C" fn(*mut c_void, Channel)),
        );
        write(socket, super::stream_host::INTERNAL_DATA, ch);
        wstream::reovim_event_wstream_wstream_init(socket, 0);
        rstream::reovim_event_rstream_rstream_init(socket);
        rpc::start(ch);
        create_event(ch, watcher.byte_add(WATCHER_ADDRESS).cast());
    }
}
fn setup_stdio_fds() -> (i32, i32) {
    let mut input = 0;
    let mut output = 1;
    if WINDOWS {
        if reovim_base::editor_globals::embedded_mode() && retired::console_noop(0, 0) != 0 {
            input = retired::fd_duplicate(0);
            retired::console_noop(1, input as isize);
            output = retired::fd_duplicate(1);
            retired::console_noop(1, output as isize);
            let restart = retired::console_noop(2, 0) != 0;
            if restart {
                retired::console_noop(3, 0);
            }
            if retired::console_noop(4, 0) == 0 && (restart || retired::console_noop(5, 0) == 0) {
                retired::console_noop(6, 0);
                let window = retired::console_noop(4, 0);
                retired::console_noop(7, window);
            }
            retired::console_noop(8, 0);
            retired::console_noop(9, 0);
            retired::console_noop(10, 0);
        }
    } else if reovim_base::editor_globals::embedded_mode() {
        input = retired::fd_duplicate(0);
        output = retired::fd_duplicate(1);
        retired::fd_redirect(2, 1);
        retired::fd_redirect(2, 0);
    }
    (input, output)
}
pub(crate) fn from_stdio(rpc_mode: bool, out: Reader, error: *mut *const u8) -> u64 {
    // SAFETY: Main thread; `error` is a valid out-pointer and `out` transfers ownership on success.
    unsafe {
        if !reovim_base::editor_globals::headless_mode()
            && !reovim_base::editor_globals::embedded_mode()
        {
            *error = c"can only be opened in headless mode".as_ptr().cast();
            return 0;
        }
        if channel_hf::did_stdio() {
            *error = c"channel was already open".as_ptr().cast();
            return 0;
        }
        channel_hf::set_did_stdio(true);
        let ch = alloc(StreamKind::Stdio as i32);
        let (input, output) = setup_stdio_fds();
        let (stdio_in, stdio_out) = {
            let ch_ref = &mut *ch.cast::<ChannelRepr>();
            (ch_ref.stdio_in_ptr(), ch_ref.stdio_out_ptr())
        };
        rstream::reovim_event_rstream_rstream_init_fd(channel_hf::loop_(), stdio_in, input);
        wstream::reovim_event_wstream_wstream_init_fd(channel_hf::loop_(), stdio_out, output, 0);
        if rpc_mode {
            rpc::start(ch);
        } else {
            let data_reader = &mut (*ch.cast::<ChannelRepr>()).data_reader;
            *data_reader = out;
            reader_start(data_reader, c"stdin");
            rstream::reovim_event_rstream_rstream_start(stdio_in, Some(data), ch);
        }
        (*ch.cast::<ChannelRepr>()).id
    }
}
pub(super) unsafe extern "C" fn free_bytes(p: *mut c_void) {
    // SAFETY: Wstream buffer callback frees payload allocated by `reovim_xmemdup`/`reovim_xmalloc`.
    unsafe { reovim_xfree(p) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_repr_layout_and_job_stream_flags() {
        use core::mem::{offset_of, size_of};
        assert_eq!(size_of::<ChannelRepr>(), CHANNEL_SIZE);
        assert_eq!(offset_of!(ChannelRepr, id), ID);
        assert_eq!(offset_of!(ChannelRepr, refs), REFS);
        assert_eq!(offset_of!(ChannelRepr, events), EVENTS_OFFSET);
        assert_eq!(offset_of!(ChannelRepr, kind), KIND);
        assert_eq!(offset_of!(ChannelRepr, payload), PROCESS);
        assert_eq!(offset_of!(ChannelRepr, is_rpc), IS_RPC);
        assert_eq!(offset_of!(ChannelRepr, detach), DETACH);
        assert_eq!(offset_of!(ChannelRepr, rpc), RPC_OFFSET);
        assert_eq!(offset_of!(ChannelRepr, term), TERM);
        assert_eq!(offset_of!(ChannelRepr, data_reader), DATA_READER);
        assert_eq!(offset_of!(ChannelRepr, err_reader), ERR_READER);
        assert_eq!(offset_of!(ChannelRepr, exit_callback), EXIT_CALLBACK);
        assert_eq!(offset_of!(ChannelRepr, exit_status), EXIT_STATUS);
        assert_eq!(offset_of!(ChannelRepr, busy), BUSY);
        assert_eq!(offset_of!(ChannelRepr, scheduled), SCHEDULED);

        assert_eq!(
            job_stream_flags(true, false, false, false, false, false, 0),
            (true, true, false, None)
        );
        assert_eq!(
            job_stream_flags(false, true, false, false, true, false, 1),
            (false, true, false, Some(true))
        );
        assert_eq!(
            job_stream_flags(false, false, true, true, false, false, 0),
            (true, true, true, Some(false))
        );
    }

    #[test]
    fn instream_offset_and_main_part() {
        assert_eq!(
            instream_offset(0),
            Some(PROCESS + crate::event::proc_host::INPUT)
        );
        assert_eq!(instream_offset(1), Some(SOCKET_OFFSET));
        assert_eq!(instream_offset(2), Some(STDIO_OUT));
        assert_eq!(instream_offset(3), None);

        assert!(ClosePart::from_raw(3).is_main());
        assert!(ClosePart::from_raw(4).is_main());
        assert!(!ClosePart::from_raw(0).is_main());
        assert!(!ClosePart::from_raw(2).is_main());
    }

    #[test]
    fn stream_kind_and_channel_mode_names() {
        assert_eq!(stream_kind_name(0), c"job");
        assert_eq!(stream_kind_name(2), c"stdio");
        assert_eq!(stream_kind_name(3), c"stderr");
        assert_eq!(stream_kind_name(1), c"socket");
        assert_eq!(stream_kind_name(99), c"socket");

        assert_eq!(channel_mode_name(true, false), c"rpc");
        assert_eq!(channel_mode_name(true, true), c"rpc");
        assert_eq!(channel_mode_name(false, true), c"terminal");
        assert_eq!(channel_mode_name(false, false), c"bytes");
    }

    #[test]
    fn alloc_channel_id_reserved_and_sequential() {
        assert_eq!(alloc_channel_id(2, 3), (1, 3));
        assert_eq!(alloc_channel_id(3, 3), (2, 3));
        assert_eq!(alloc_channel_id(0, 3), (3, 4));
        assert_eq!(alloc_channel_id(1, 10), (10, 11));
    }

    #[test]
    fn safe_channel_registry_lookup_order_and_removal() {
        let a = Rc::new(UnsafeCell::new(ChannelRepr::new(
            9001,
            StreamKind::Socket as i32,
            ptr::null_mut(),
        )));
        let b = Rc::new(UnsafeCell::new(ChannelRepr::new(
            9002,
            StreamKind::Socket as i32,
            ptr::null_mut(),
        )));
        let c = Rc::new(UnsafeCell::new(ChannelRepr::new(
            9003,
            StreamKind::Socket as i32,
            ptr::null_mut(),
        )));
        let pa = a.get().cast::<c_void>();
        let pb = b.get().cast::<c_void>();
        let pc = c.get().cast::<c_void>();
        put(9002, Rc::clone(&b));
        put(9001, Rc::clone(&a));
        put(9003, Rc::clone(&c));
        assert_eq!(find(9001), pa);
        assert_eq!(find(9002), pb);
        assert_eq!(find(9999), ptr::null_mut());
        let ids = sorted_ids();
        assert!(ids.windows(2).all(|w| w[0] < w[1]));
        assert!(ids.contains(&9001) && ids.contains(&9002) && ids.contains(&9003));
        let snap = snapshot();
        assert!(snap.contains(&pa) && snap.contains(&pb) && snap.contains(&pc));
        remove(9002);
        assert_eq!(find(9002), ptr::null_mut());
        assert!(find_handle(9002).is_none());
        let h1 = find_handle(9001).expect("9001 still registered");
        assert_eq!(h1.raw_ptr(), pa);
        assert!(!h1.is_rpc());
        remove(9001);
        assert_eq!(h1.raw_ptr(), pa);
        remove(9003);
    }

    #[test]
    fn empty_saved_event_zero_initializes_table() {
        let se = crate::empty_saved_event();
        assert!(!se.saved);
        assert_eq!(
            (
                se.table.mask,
                se.table.used,
                se.table.filled,
                se.table.changed,
                se.table.locked
            ),
            (0, 0, 0, 0, 0)
        );
        assert!(se.table.array.is_null());
        assert!(
            se.table
                .smallarray
                .iter()
                .all(|it| it.hash == 0 && it.key.is_null())
        );
    }

    #[test]
    fn payload_bytes_and_stream_kind_enums() {
        let mut p = PayloadBytes([0; 1720]);
        assert!(!p.err_closed());
        p.set_err_closed(true);
        assert!(p.err_closed());

        p.set_internal_cb(NO_REF);
        assert_eq!(p.internal_cb(), NO_REF);
        assert!(!p.internal_closed());
        p.set_internal_closed(true);
        assert!(p.internal_closed());

        p.set_pty_width(120);
        p.set_pty_height(40);
        assert_eq!((p.pty_width(), p.pty_height()), (120, 40));

        assert_eq!(StreamKind::from_raw(0), Some(StreamKind::Job));
        assert_eq!(StreamKind::from_raw(4), Some(StreamKind::Internal));
        assert_eq!(StreamKind::from_raw(99), None);
        assert_eq!(ClosePart::Rpc as i32, 3);
        assert_eq!(ClosePart::All as i32, 4);
        assert!(ClosePart::from_raw(3).is_main());
        assert!(ClosePart::from_raw(4).is_main());
        assert!(!ClosePart::from_raw(0).is_main());
    }
}
