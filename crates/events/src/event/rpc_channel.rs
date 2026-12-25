//! RPC channel ownership, request scheduling and transport serialization.
//! Raw field reads are deliberate: dispatch, queue insertion and UI callbacks may reenter.
use super::{channel, loop_state::read, multiqueue as q, packer, proc, rstream, unpacker, wstream};
use crate::autocmd::opt_cstr;
use crate::runtime_rs::uv::error::UvError;
use crate::upcalls_l5_input::reovim_upcall_l5i_os_input_blocking as input_blocking;
use crate::upcalls_l6_api::{
    reovim_upcall_l6a_handle_nvim_get_mode, reovim_upcall_l6a_handle_nvim_paste,
    reovim_upcall_l6a_handle_nvim_ui_try_resize,
    reovim_upcall_l6a_reovim_api_api_clear_error_native as reovim_api_api_clear_error_native,
    reovim_upcall_l6a_reovim_api_api_free_dict_native as reovim_api_api_free_dict_native,
    reovim_upcall_l6a_reovim_api_api_free_object_native as reovim_api_api_free_object_native,
    reovim_upcall_l6a_reovim_api_direct_remote_ui_disconnect,
    reovim_upcall_l6a_reovim_api_direct_remote_ui_flush_pending_data,
    reovim_upcall_l6a_reovim_api_indirect_reovim_rpc_error,
};
use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_cl_attach_to_restarted_server as ui_client_attach_to_restarted_server,
    reovim_upcall_l6u_cl_event_raw_line as ui_client_event_raw_line,
};
use crate::{
    allocation::{
        Arena, Block, reovim_arena_finish, reovim_arena_mem_free, reovim_arena_strdup,
        reovim_xfree, reovim_xmalloc, reovim_xrealloc,
    },
    script::api_object::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String, empty_dict, integer, string as obj_string,
    },
};
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    fmt::{self, Write},
    mem, ptr,
};
type Channel = *mut c_void;
const EMPTY: Object = Object {
    kind: 0,
    data: ApiData { integer: 0 },
};
const API_INTEGER: i32 = 2;
const API_STRING: i32 = 4;
const API_ARRAY: i32 = 5;
const RPC_REQUEST: i32 = 0;
const RPC_NOTIFICATION: i32 = 2;
#[repr(C)]
pub struct Frame {
    pub request: u32,
    pub returned: Cell<bool>,
    pub errored: Cell<bool>,
    pub result: Cell<Object>,
    pub memory: Cell<*mut Block>,
}
impl Frame {
    #[inline]
    const fn pending(request: u32) -> Self {
        Self {
            request,
            returned: Cell::new(false),
            errored: Cell::new(false),
            result: Cell::new(EMPTY),
            memory: Cell::new(ptr::null_mut()),
        }
    }
    #[inline]
    fn complete(&self, errored: bool, result: Object, memory: *mut Block) {
        self.returned.set(true);
        self.errored.set(errored);
        self.result.set(result);
        self.memory.set(memory);
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Frames {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut *mut Frame,
}
impl Frames {
    #[inline]
    pub const fn empty() -> Self {
        Self {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        }
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.size == 0
    }

    #[inline]
    fn pop_one(&mut self) {
        self.size = self.size.saturating_sub(1);
    }
}
#[repr(C)]
pub struct State {
    pub closed: bool,
    pub unpacker: *mut unpacker::Unpacker,
    pub ui: *mut c_void,
    pub next_request: u32,
    pub frames: Frames,
    pub info: Dict,
    pub client: i32,
}
impl State {
    #[inline]
    pub(super) fn empty() -> Self {
        Self {
            closed: false,
            unpacker: ptr::null_mut(),
            ui: ptr::null_mut(),
            next_request: 0,
            frames: Frames::empty(),
            info: empty_dict(),
            client: 0,
        }
    }
}
const _: () = {
    use core::mem::{offset_of, size_of};
    assert!(size_of::<State>() == 88);
    assert!(offset_of!(State, closed) == 0);
    assert!(offset_of!(State, unpacker) == 8);
    assert!(offset_of!(State, ui) == 16);
    assert!(offset_of!(State, next_request) == 24);
    assert!(offset_of!(State, frames) == 32);
    assert!(offset_of!(State, info) == 56);
    assert!(offset_of!(State, client) == 80);
};
#[repr(C)]
pub struct Request {
    pub kind: i32,
    pub channel: Channel,
    pub handler: unpacker::Handler,
    pub args: Array,
    pub request: u32,
    pub arena: Arena,
}
use channel::{ClosePart, LiveChannel, QueueTarget, StreamKind};

#[path = "rpc_channel_retired.rs"]
pub mod retired;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum ClientType {
    Remote = 0,
    Ui = 1,
    Embedder = 2,
    Host = 3,
    Plugin = 4,
    MsgpackRpc = 5,
}

impl ClientType {
    #[inline]
    pub(crate) fn from_bytes(name: &[u8]) -> Option<Self> {
        match name {
            b"remote" => Some(Self::Remote),
            b"msgpack-rpc" => Some(Self::MsgpackRpc),
            b"ui" => Some(Self::Ui),
            b"embedder" => Some(Self::Embedder),
            b"host" => Some(Self::Host),
            b"plugin" => Some(Self::Plugin),
            _ => None,
        }
    }
}

pub(crate) fn client_type_from_bytes(name: &[u8]) -> i32 {
    ClientType::from_bytes(name).map_or(-1, |ct| ct as i32)
}

/// Allocates the next non-zero RPC request id (0 denotes a notification on the wire).
/// Returns `(request_id, next_state)`.
#[inline]
pub(crate) fn next_request_id(current: u32) -> (u32, u32) {
    let request = current.max(1);
    (request, request.wrapping_add(1))
}

/// Computes the next frame-stack capacity when growing an RPC channel's call stack.
#[inline]
pub(crate) fn next_frame_capacity(current: usize) -> usize {
    if current == 0 { 2 } else { current * 2 }
}

/// Returns the 2-byte msgpack-rpc framing prefix for a request (`request != 0`)
/// or notification (`request == 0`).
#[inline]
pub(crate) fn request_header_bytes(request: u32) -> [u8; 2] {
    if request != 0 { [0x94, 0] } else { [0x93, 2] }
}

/// Maps a libuv write error code to the Neovim RPC close log level (`INFO` for `UV_EPIPE`, `ERROR` otherwise).
#[inline]
pub(crate) fn close_error_log_level(uv_err: i32) -> i32 {
    if uv_err == retired::UV_EPIPE { 2 } else { 4 }
}

/// Pure Safe Rust policy deciding whether closing an RPC channel should terminate the editor.
#[inline]
pub(crate) fn should_exit_on_close(
    streamtype: i32,
    detach: bool,
    is_ui_channel: bool,
    ui_reattached: bool,
    ui_error_exit: i32,
) -> bool {
    let kind = StreamKind::from_raw(streamtype);
    if is_ui_channel {
        !(ui_reattached || (kind == Some(StreamKind::Job) && ui_error_exit < 0))
    } else {
        kind == Some(StreamKind::Stdio) && !detach
    }
}

/// Encodes the MessagePack-RPC request/notification prefix (`[0x94, 0, <uint>]` or `[0x93, 2]`)
/// into `out`, returning the number of bytes written (`2..=7`).
#[inline]
pub(crate) fn encode_request_prefix(request: u32, out: &mut [u8; 7]) -> usize {
    let hdr = request_header_bytes(request);
    out[0] = hdr[0];
    out[1] = hdr[1];
    if request == 0 {
        return 2;
    }
    let mut scratch = [0u8; 9];
    let n = packer::encode_uint(request, &mut scratch);
    out[2..2 + n].copy_from_slice(&scratch[..n]);
    2 + n
}

/// Encodes the MessagePack-RPC response prefix (`[0x94, 1, <uint>, (0x92, <int> | 0xc0)]`)
/// into `out`, returning the number of bytes written.
#[inline]
pub(crate) fn encode_response_prefix(
    response: u32,
    err_kind: Option<i64>,
    out: &mut [u8; 17],
) -> usize {
    out[0] = 0x94;
    out[1] = 1;
    let mut scratch = [0u8; 9];
    let n = packer::encode_uint(response, &mut scratch);
    out[2..2 + n].copy_from_slice(&scratch[..n]);
    let mut pos = 2 + n;
    match err_kind {
        Some(kind) => {
            out[pos] = 0x92;
            pos += 1;
            let k_len = packer::encode_integer(kind, &mut scratch);
            out[pos..pos + k_len].copy_from_slice(&scratch[..k_len]);
            pos + k_len
        }
        None => {
            out[pos] = 0xc0;
            pos + 1
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnpackedKind {
    Redraw,
    Response,
    RequestOrNotify,
}

impl UnpackedKind {
    #[inline]
    pub(crate) fn from_raw(kind: i32) -> Self {
        match kind {
            3 => Self::Redraw,
            1 => Self::Response,
            _ => Self::RequestOrNotify,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DispatchRoute {
    BeforeBlocking,
    Immediate,
    ResizeOneshot,
    ChannelEvents,
}

#[inline]
pub(crate) fn classify_dispatch(
    fast: bool,
    is_get_mode: bool,
    input_blocking: bool,
    is_try_resize: bool,
) -> DispatchRoute {
    if fast {
        if is_get_mode && !input_blocking {
            DispatchRoute::BeforeBlocking
        } else {
            DispatchRoute::Immediate
        }
    } else if is_try_resize {
        DispatchRoute::ResizeOneshot
    } else {
        DispatchRoute::ChannelEvents
    }
}

#[derive(Clone, Copy)]
pub(crate) enum RpcErrorValue {
    String(String),
    KindAndString { kind: i64, text: String },
    Other,
}

#[inline]
pub(crate) fn resolve_rpc_error(value: RpcErrorValue) -> (i32, *const u8) {
    match value {
        RpcErrorValue::String(s) => (0, s.data),
        RpcErrorValue::KindAndString { kind, text } if matches!(kind, 0 | 1) => {
            (kind as i32, text.data)
        }
        RpcErrorValue::KindAndString { .. } | RpcErrorValue::Other => {
            (0, c"unknown error".as_ptr().cast())
        }
    }
}

#[inline]
pub(crate) fn match_info_pair_key(pair: &crate::script::api_object::ApiPair, key: &[u8]) -> bool {
    key == cstr_bytes(pair.key.data) && pair.value.kind == API_STRING
}

fn cstr_bytes<'a>(p: *const u8) -> &'a [u8] {
    opt_cstr(p).map_or(&[], CStr::to_bytes)
}
fn string(p: Option<&CStr>) -> String {
    match p {
        None => String {
            data: ptr::null_mut(),
            size: 0,
        },
        Some(s) => String {
            data: s.as_ptr().cast_mut().cast(),
            size: s.to_bytes().len(),
        },
    }
}
fn arena() -> Arena {
    Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    }
}
fn error() -> Error {
    Error {
        kind: -1,
        message: ptr::null_mut(),
    }
}
// Native snprintf truncates at 255 bytes, including in the middle of a UTF-8 sequence.
pub(crate) struct Message {
    pub(crate) bytes: [u8; 256],
    pub(crate) len: usize,
}
impl Message {
    pub(crate) fn new() -> Self {
        Self {
            bytes: [0; 256],
            len: 0,
        }
    }
    pub(crate) fn append(&mut self, bytes: &[u8]) {
        let n = bytes.len().min(255 - self.len);
        self.bytes[self.len..self.len + n].copy_from_slice(&bytes[..n]);
        self.len += n;
    }
    pub(crate) fn as_cstr(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.bytes).expect("Message is always NUL-terminated")
    }
    #[cfg(test)]
    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}
impl Write for Message {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.append(s.as_bytes());
        Ok(())
    }
}
fn find(channel_id: u64) -> Channel {
    channel::find_open_rpc(channel_id)
}
pub(crate) fn init() {
    // SAFETY: Editor startup on main thread; creates child queue from `main_loop.events`.
    unsafe { *retired::before_blocking() = q::reovim_multiqueue_new_child(*retired::events()) }
}
pub(crate) fn start(ch: Channel) {
    channel::incref(ch);
    let unpacker = Box::into_raw(Box::new(unpacker::Unpacker::default()));
    // SAFETY: `ch` is a newly created `Channel` transitioning to RPC mode; `unpacker` is freshly allocated.
    unsafe {
        unpacker::reovim_unpacker_init(unpacker);
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        let (kind, out) = live.with_mut(|ch_ref| {
            ch_ref.is_rpc = true;
            ch_ref.rpc = State {
                closed: false,
                unpacker,
                ui: ch_ref.rpc.ui,
                next_request: 1,
                frames: Frames::empty(),
                info: empty_dict(),
                client: ch_ref.rpc.client,
            };
            let out = if ch_ref.kind != StreamKind::Internal as i32 {
                ch_ref.outstream_ptr()
            } else {
                ptr::null_mut()
            };
            (ch_ref.kind, out)
        });
        if kind != StreamKind::Internal as i32 {
            rstream::reovim_event_rstream_rstream_start(out, Some(receive), ch);
        }
    }
}
pub(crate) fn send_event(channel_id: u64, name: *const u8, args: Array) -> bool {
    let ch = if channel_id != 0 {
        find(channel_id)
    } else {
        ptr::null_mut()
    };
    if channel_id != 0 && ch.is_null() {
        return false;
    }
    let method = opt_cstr(name);
    if ch.is_null() {
        broadcast(method, args);
    } else {
        serialize_request(core::slice::from_ref(&ch), 0, method, args);
    }
    true
}
fn invalid(err: &mut Error, channel_id: u64) {
    let mut msg = Message::new();
    let _ = write!(msg, "Invalid channel: {channel_id}");
    // SAFETY: `err` is a valid `ApiError` reference and `msg.bytes` is NUL-terminated.
    unsafe {
        reovim_upcall_l6a_reovim_api_indirect_reovim_rpc_error(
            (&raw mut *err).cast(),
            0,
            msg.bytes.as_ptr(),
        );
    }
}
pub(crate) fn send_call(
    channel_id: u64,
    name: *const u8,
    args: Array,
    memory: *mut *mut Block,
    err: *mut Error,
) -> Object {
    let ch = find(channel_id);
    // SAFETY: Main thread; caller obeys the Neovim `rpc_send_call` C ABI (`name`/`memory`/`err` valid).
    unsafe {
        let Some(live) = LiveChannel::from_raw(ch) else {
            invalid(&mut *err, channel_id);
            return EMPTY;
        };
        channel::incref(ch);
        let request = live.with_mut(|ch_ref| {
            // Zero denotes a notification on the wire, never a synchronous request.
            let (request, next) = next_request_id(ch_ref.rpc.next_request);
            ch_ref.rpc.next_request = next;
            request
        });
        let method = opt_cstr(name);
        serialize_request(core::slice::from_ref(&ch), request, method, args);
        let mut frame = Frame::pending(request);
        let frame_ptr = &raw mut frame;
        let (mut items, mut size, mut capacity) = live.with(|ch_ref| {
            (
                ch_ref.rpc.frames.items,
                ch_ref.rpc.frames.size,
                ch_ref.rpc.frames.capacity,
            )
        });
        if size == capacity {
            capacity = next_frame_capacity(capacity);
            items = reovim_xrealloc(items.cast(), capacity * mem::size_of::<*mut Frame>()).cast();
        }
        items.add(size).write(frame_ptr);
        size += 1;
        live.with_mut(|ch_ref| {
            ch_ref.rpc.frames = Frames {
                size,
                capacity,
                items,
            };
        });
        loop {
            let (closed, events) = live.with(|ch_ref| (ch_ref.rpc.closed, ch_ref.events));
            if (*frame_ptr).returned.get() || closed {
                break;
            }
            if !events.is_null() && !q::reovim_multiqueue_empty(events) {
                q::reovim_multiqueue_process_events(events);
            } else {
                super::loop_state::reovim_event_loop_loop_poll_events(retired::main_loop_ptr(), -1);
            }
        }
        live.with_mut(|ch_ref| ch_ref.rpc.frames.pop_one());
        if !frame.returned.get() {
            invalid(&mut *err, channel_id);
            channel::decref(ch);
            return EMPTY;
        }
        let errored = frame.errored.get();
        let result = frame.result.get();
        if errored {
            let payload = match result.kind {
                API_STRING => RpcErrorValue::String(result.data.string),
                API_ARRAY => {
                    let a = result.data.array;
                    let items = if a.items.is_null() || a.size == 0 {
                        &[]
                    } else {
                        core::slice::from_raw_parts(a.items, a.size)
                    };
                    if let [first, second] = items
                        && first.kind == API_INTEGER
                        && second.kind == API_STRING
                    {
                        RpcErrorValue::KindAndString {
                            kind: first.data.integer,
                            text: second.data.string,
                        }
                    } else {
                        RpcErrorValue::Other
                    }
                }
                _ => RpcErrorValue::Other,
            };
            let (kind, message) = resolve_rpc_error(payload);
            reovim_upcall_l6a_reovim_api_indirect_reovim_rpc_error(err.cast(), kind, message);
            reovim_arena_mem_free(frame.memory.replace(ptr::null_mut()));
        }
        channel::decref(ch);
        *memory = frame.memory.get();
        if errored { EMPTY } else { result }
    }
}
unsafe extern "C" fn receive(
    _stream: *mut c_void,
    buf: *const u8,
    count: usize,
    ch: Channel,
    eof: bool,
) -> usize {
    // SAFETY: Rstream callback receives a live RPC `Channel` and `count` readable bytes at `buf`.
    let (live, consumed) = unsafe {
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        channel::incref(ch);
        let mut consumed = 0;
        if count > 0 {
            let p = live.with(|c| c.rpc.unpacker);
            (*p).data = buf;
            (*p).size = count;
            parse(live);
            if (*p).state >= 0 {
                consumed = count - (*p).size;
            }
        }
        (live, consumed)
    };
    if eof {
        let ch_id = live.with(|c| c.id);
        let mut msg = Message::new();
        let _ = write!(msg, "ch {ch_id} was closed by the peer");
        close_error(live, Some(msg.as_cstr()), 2);
    }
    channel::decref(ch);
    consumed
}
fn find_frame(frames: &Frames, request: u32) -> *mut Frame {
    if frames.items.is_null() || frames.size == 0 {
        return ptr::null_mut();
    }
    // SAFETY: `frames.items` points to `frames.size` valid `Frame*` entries on the active call stack.
    unsafe {
        core::slice::from_raw_parts(frames.items, frames.size)
            .iter()
            .rev()
            .copied()
            .find(|&f| (*f).request == request)
            .unwrap_or(ptr::null_mut())
    }
}
fn parse(live: LiveChannel<'_>) {
    let p = live.with(|c| c.rpc.unpacker);
    // SAFETY: `live` is a live RPC `Channel` with an initialized unpacker `p`.
    unsafe {
        while unpacker::reovim_unpacker_advance(p) {
            match UnpackedKind::from_raw((*p).kind) {
                UnpackedKind::Redraw => {
                    if reovim_base::editor_globals::ui_client_attached() {
                        if (*p).has_line {
                            ui_client_event_raw_line(&(*p).line);
                            (*p).has_line = false;
                        } else if (*p).result.kind == API_ARRAY
                            && let Some(callback) = (*p).ui.function
                        {
                            callback((*p).result.data.array);
                        }
                    }
                    reovim_arena_mem_free(reovim_arena_finish(ptr::addr_of_mut!((*p).arena)));
                }
                UnpackedKind::Response => {
                    let req_id = (*p).request;
                    let (ch_id, client, frames) =
                        live.with(|ch_ref| (ch_ref.id, ch_ref.rpc.client, ch_ref.rpc.frames));
                    let frame = if client == ClientType::MsgpackRpc as i32 {
                        find_frame(&frames, req_id)
                    } else if !frames.items.is_null() && frames.size > 0 {
                        core::slice::from_raw_parts(frames.items, frames.size)
                            .last()
                            .copied()
                            .unwrap_or(ptr::null_mut())
                    } else {
                        ptr::null_mut()
                    };
                    if frame.is_null() || (*p).request != (*frame).request {
                        let mut msg = Message::new();
                        let _ = write!(
                            msg,
                            "ch {ch_id} (type={}) returned a response with an unknown request id {}. Ensure the client is properly synchronized",
                            client as u32,
                            (*p).request
                        );
                        close_error(live, Some(msg.as_cstr()), 4);
                        return;
                    }
                    let errored = (*p).error.kind != 0;
                    let result = if errored { (*p).error } else { (*p).result };
                    (*frame).complete(errored, result, reovim_arena_finish(&raw mut (*p).arena));
                }
                UnpackedKind::RequestOrNotify => {
                    if (*p).result.kind != API_ARRAY {
                        close_error(live, Some(c"msgpack-rpc request args must be an array"), 4);
                        return;
                    }
                    handle(live, &mut *p, (*p).result.data.array);
                }
            }
        }
        if (*p).state < 0 {
            let msg = opt_cstr((*p).unpack_error.message);
            close_error(live, msg, 2);
            reovim_api_api_clear_error_native(ptr::addr_of_mut!((*p).unpack_error));
        }
    }
}
fn same(a: Option<unpacker::Dispatch>, b: Option<unpacker::Dispatch>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => ptr::fn_addr_eq(a, b),
        _ => false,
    }
}
fn handle(live: LiveChannel<'_>, p: &mut unpacker::Unpacker, args: Array) {
    assert!(matches!(p.kind, RPC_REQUEST | RPC_NOTIFICATION));
    let ch = live.as_ptr();
    // SAFETY: `live` is a live RPC `Channel` and `p` holds a parsed request or notification.
    unsafe {
        if p.handler.function.is_none() {
            let msg = opt_cstr(p.unpack_error.message);
            send_error(ch, p.handler, p.kind, p.request, msg);
            reovim_api_api_clear_error_native(&raw mut p.unpack_error);
            reovim_arena_mem_free(reovim_arena_finish(&raw mut p.arena));
            return;
        }
        let event = Box::into_raw(Box::new(Request {
            kind: p.kind,
            channel: ch,
            handler: p.handler,
            args,
            request: p.request,
            arena: mem::replace(&mut p.arena, arena()),
        }));
        channel::incref(ch);
        let route = classify_dispatch(
            p.handler.fast,
            same(p.handler.function, reovim_upcall_l6a_handle_nvim_get_mode()),
            input_blocking(),
            same(
                p.handler.function,
                reovim_upcall_l6a_handle_nvim_ui_try_resize(),
            ),
        );
        match route {
            DispatchRoute::BeforeBlocking => {
                channel::enqueue(
                    QueueTarget::BeforeBlocking,
                    request_event,
                    event.cast(),
                    ptr::null_mut(),
                );
            }
            DispatchRoute::Immediate => {
                let mut argv = event.cast();
                request_event(&mut argv);
            }
            DispatchRoute::ResizeOneshot => {
                let mut ev = q::Event {
                    handler: Some(request_event),
                    argv: [ptr::null_mut(); 10],
                };
                ev.argv[0] = event.cast();
                let once = q::reovim_event_create_oneshot(ev, 2);
                let events = live.with(|c| c.events);
                q::reovim_multiqueue_put_event(events, once);
                q::reovim_multiqueue_put_event(*retired::resize_events_ptr(), once);
            }
            DispatchRoute::ChannelEvents => {
                let events = live.with(|c| c.events);
                channel::enqueue(
                    QueueTarget::Raw(events),
                    request_event,
                    event.cast(),
                    ptr::null_mut(),
                );
            }
        }
    }
}
unsafe extern "C" fn request_event(argv: *mut *mut c_void) {
    // SAFETY: Queued by `handle` with `argv[0]` owning a `Box<Request>` from `Box::into_raw`.
    unsafe {
        let mut e = Box::from_raw((*argv).cast::<Request>());
        let ch = e.channel;
        let handler = e.handler;
        let mut err = error();
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        let (closed, ch_id) = live.with(|c| (c.rpc.closed, c.id));
        if !closed {
            let mut result = handler.function.expect("validated handler")(
                ch_id,
                e.args,
                &raw mut e.arena,
                &mut err,
            );
            if e.kind == RPC_REQUEST || err.kind != -1 {
                serialize_response(ch, handler, e.kind, e.request, &mut err, &mut result);
            }
            if handler.allocated {
                reovim_api_api_free_object_native(result);
            }
        }
        reovim_arena_mem_free(reovim_arena_finish(&raw mut e.arena));
        channel::decref(ch);
        drop(e);
        reovim_api_api_clear_error_native(&mut err);
    }
}
pub(crate) fn write_raw(channel_id: u64, buffer: *mut wstream::Buffer) -> bool {
    channel_write(find(channel_id), buffer)
}
fn channel_write(ch: Channel, buffer: *mut wstream::Buffer) -> bool {
    // SAFETY: `ch` is null or a live RPC `Channel`, and `buffer` is an owned `WBuffer`.
    unsafe {
        let Some(live) = LiveChannel::from_raw(ch) else {
            wstream::reovim_event_wstream_wstream_release_wbuffer(buffer);
            return false;
        };
        let (closed, kind, events, instream, ch_id) = live.with_mut(|ch_ref| {
            let instream = if ch_ref.kind == StreamKind::Internal as i32 {
                ptr::null_mut()
            } else {
                ch_ref.instream_ptr()
            };
            (
                ch_ref.rpc.closed,
                ch_ref.kind,
                ch_ref.events,
                instream,
                ch_ref.id,
            )
        });
        if closed {
            wstream::reovim_event_wstream_wstream_release_wbuffer(buffer);
            return false;
        }
        let err = if kind == StreamKind::Internal as i32 {
            channel::incref(ch);
            if events.is_null() {
                let mut argv = [ch, buffer.cast()];
                internal_read(argv.as_mut_ptr());
            } else {
                channel::enqueue(QueueTarget::Raw(events), internal_read, ch, buffer.cast());
            }
            0
        } else {
            wstream::reovim_event_wstream_wstream_write_try(instream, buffer)
        };
        if err != 0 {
            let mut msg = Message::new();
            let _ = write!(msg, "ch {ch_id}: stream write failed: ");
            msg.append(UvError(err).text().to_bytes());
            msg.append(b". RPC canceled; closing channel");
            close_error(live, Some(msg.as_cstr()), close_error_log_level(err));
        }
        err == 0
    }
}
unsafe extern "C" fn internal_read(argv: *mut *mut c_void) {
    // SAFETY: Queued by `channel_write` with `argv[0] = ch` (refcounted) and `argv[1] = WBuffer*`.
    unsafe {
        let [ch, raw_buf] = *argv.cast::<[*mut c_void; 2]>();
        let buffer = raw_buf.cast::<wstream::Buffer>();
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        let p = live.with(|c| c.rpc.unpacker);
        (*p).data = (*buffer).data.cast();
        (*p).size = (*buffer).size;
        parse(live);
        if (*p).size > 0 && !live.with(|c| c.rpc.closed) {
            close_error(live, Some(c"internal channel: internal error"), 4);
        }
        channel::decref(ch);
        wstream::reovim_event_wstream_wstream_release_wbuffer(buffer);
    }
}
fn send_error(
    ch: Channel,
    handler: unpacker::Handler,
    kind: i32,
    request: u32,
    message: Option<&CStr>,
) {
    let mut err = error();
    let msg_ptr = message.map_or(ptr::null(), |s| s.as_ptr().cast());
    let mut result = EMPTY;
    // SAFETY: `err` is a local `ApiError` and `msg_ptr` is null or NUL-terminated.
    unsafe {
        reovim_upcall_l6a_reovim_api_indirect_reovim_rpc_error((&raw mut err).cast(), 0, msg_ptr);
        serialize_response(ch, handler, kind, request, &mut err, &mut result);
        reovim_api_api_clear_error_native(&mut err);
    }
}
fn broadcast(name: Option<&CStr>, args: Array) {
    let rpc_channels = channel::snapshot_rpc();
    if !rpc_channels.is_empty() {
        serialize_request(&rpc_channels, 0, name, args);
    }
}
pub(super) fn close(ch: LiveChannel<'_>) {
    let newly_closed = ch.with_mut(|c| {
        if c.rpc.closed {
            false
        } else {
            c.rpc.closed = true;
            true
        }
    });
    if newly_closed {
        channel::enqueue(QueueTarget::Fast, close_event, ch.as_ptr(), ptr::null_mut());
    }
}
unsafe extern "C" fn close_event(argv: *mut *mut c_void) {
    // SAFETY: Queued by `close` with `argv[0]` pointing to a live refcounted RPC `Channel`.
    let (ch_id, streamtype, detach) = unsafe {
        let ch = *argv;
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        let fields = live.with(|c| (c.id, c.kind, c.detach));
        channel::decref(ch);
        reovim_upcall_l6a_reovim_api_direct_remote_ui_disconnect(fields.0, ptr::null_mut(), false);
        fields
    };
    let ui_chan = reovim_base::editor_globals::ui_client_channel_id();
    let is_ui = ui_chan != 0 && ch_id == ui_chan;
    if is_ui {
        ui_client_attach_to_restarted_server();
    }
    let ui_reattached = is_ui && reovim_base::editor_globals::ui_client_channel_id() != ch_id;
    if should_exit_on_close(
        streamtype,
        detach,
        is_ui,
        ui_reattached,
        reovim_base::editor_globals::ui_client_error_exit(),
    ) {
        proc::exit_on_closed_native(0);
    }
}
pub(crate) fn free(ch: Channel) {
    // SAFETY: `ch` is an RPC `Channel` being destroyed with zero remaining references.
    unsafe {
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        let (unpacker, frames_items, info) = live.with_mut(|c| {
            let unpacker = mem::replace(&mut c.rpc.unpacker, ptr::null_mut());
            let frames_items = mem::replace(&mut c.rpc.frames, Frames::empty()).items;
            let info = mem::replace(&mut c.rpc.info, empty_dict());
            (unpacker, frames_items, info)
        });
        if !unpacker.is_null() {
            unpacker::reovim_unpacker_teardown(unpacker);
            drop(Box::from_raw(unpacker));
        }
        reovim_xfree(frames_items.cast());
        reovim_api_api_free_dict_native(info);
    }
}
fn close_error(live: LiveChannel<'_>, message: Option<&CStr>, level: i32) {
    let (ch_id, frames_items, frames_size, unpacker) =
        live.with(|c| (c.id, c.rpc.frames.items, c.rpc.frames.size, c.rpc.unpacker));
    if !frames_items.is_null() && frames_size > 0 {
        let value = string(message);
        // SAFETY: `frames_items` holds `frames_size` live `Frame*` entries and `unpacker` is initialized.
        unsafe {
            let arena = ptr::addr_of_mut!((*unpacker).arena);
            for &frame in core::slice::from_raw_parts(frames_items, frames_size) {
                if (*frame).returned.get() {
                    continue;
                }
                let data = match message {
                    Some(s) if !s.is_empty() => reovim_arena_strdup(arena, s.as_ptr().cast()),
                    _ => c"".as_ptr().cast_mut().cast(),
                };
                (*frame).complete(
                    true,
                    obj_string(String {
                        data,
                        size: value.size,
                    }),
                    reovim_arena_finish(arena),
                );
            }
        }
    }
    channel::close(ch_id, ClosePart::Rpc as i32, ptr::null_mut());
    let msg = message.map_or(std::borrow::Cow::Borrowed(""), |s| s.to_string_lossy());
    crate::logging::log_line(
        level,
        c"reovim_rpc_log_error",
        51,
        true,
        format_args!("RPC: {msg}"),
    );
}
const RPC_WRITE_BUF_SIZE: usize = 65_536;

fn buffer_init(chans: &[Channel]) -> packer::Buffer {
    // SAFETY: `chans` contains live RPC `Channel`s on the main editor thread.
    unsafe {
        for &ch in chans {
            let Some(live) = LiveChannel::from_raw(ch) else {
                continue;
            };
            let ui = live.with(|c| c.rpc.ui);
            if !ui.is_null() && read::<bool>(ui, retired::REMOTE_UI_INCOMPLETE) {
                reovim_upcall_l6a_reovim_api_direct_remote_ui_flush_pending_data(ui);
            }
        }
        let block = reovim_xmalloc(RPC_WRITE_BUF_SIZE).cast::<u8>();
        packer::Buffer {
            start: block,
            cursor: block,
            end: block.wrapping_add(RPC_WRITE_BUF_SIZE),
            data: chans.as_ptr().cast_mut().cast(),
            integer: chans.len() as i64,
            flush,
        }
    }
}
fn buffer_finish(buffer: &mut packer::Buffer) {
    // SAFETY: `buffer` was initialized by `buffer_init` with `cursor >= start`.
    unsafe {
        let len = buffer.cursor.addr().saturating_sub(buffer.start.addr());
        if len > 0 {
            let b = wstream::reovim_event_wstream_wstream_new_buffer(
                buffer.start.cast(),
                len,
                buffer.integer as usize,
                Some(channel::free_bytes),
            );
            let chans =
                core::slice::from_raw_parts(buffer.data.cast::<Channel>(), buffer.integer as usize);
            for &ch in chans {
                channel_write(ch, b);
            }
        } else {
            reovim_xfree(buffer.start.cast());
        }
    }
}
unsafe extern "C" fn flush(buffer: *mut packer::Buffer) {
    // SAFETY: Packer flush callback receives the `Buffer` initialized by `buffer_init`.
    unsafe {
        let buf = &mut *buffer;
        buffer_finish(buf);
        let chans = core::slice::from_raw_parts(buf.data.cast::<Channel>(), buf.integer as usize);
        *buf = buffer_init(chans);
    }
}
fn serialize_request(chans: &[Channel], request: u32, method: Option<&CStr>, args: Array) {
    let mut buffer = buffer_init(chans);
    let mut prefix = [0u8; 7];
    let prefix_len = encode_request_prefix(request, &mut prefix);
    // SAFETY: `buffer` is initialized by `buffer_init` and `args` follows the C API `Array` contract.
    unsafe {
        packer::reovim_rpc_mpack_raw(prefix.as_ptr(), prefix_len, &mut buffer);
        packer::reovim_rpc_mpack_str(string(method), &mut buffer);
        packer::reovim_rpc_mpack_object_array(args, &mut buffer);
    }
    buffer_finish(&mut buffer);
}
fn serialize_response(
    ch: Channel,
    handler: unpacker::Handler,
    kind: i32,
    response: u32,
    err: &mut Error,
    result: &mut Object,
) {
    if err.kind != -1 && kind == RPC_NOTIFICATION {
        // SAFETY: `err` holds a live `ApiError` and `reovim_upcall_l6a_handle_nvim_paste` returns the static paste handler.
        let handled = unsafe {
            if same(handler.function, reovim_upcall_l6a_handle_nvim_paste()) {
                crate::message::semsg_fmt(
                    c"paste: %s",
                    &[crate::message::FormatArg::from_ptr(err.message)],
                );
                reovim_api_api_clear_error_native(&raw mut *err);
                true
            } else {
                false
            }
        };
        if !handled {
            let err_msg = opt_cstr(err.message);
            let mut items = [integer(err.kind as i64), obj_string(string(err_msg))];
            let args = Array {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            };
            serialize_request(
                core::slice::from_ref(&ch),
                0,
                Some(c"nvim_error_event"),
                args,
            );
        }
        return;
    }
    let mut buffer = buffer_init(core::slice::from_ref(&ch));
    let has_err = err.kind != -1;
    let mut prefix = [0u8; 17];
    let prefix_len =
        encode_response_prefix(response, has_err.then_some(err.kind as i64), &mut prefix);
    // SAFETY: `buffer` is initialized by `buffer_init` and `err`/`result` follow the C API contract.
    unsafe {
        packer::reovim_rpc_mpack_raw(prefix.as_ptr(), prefix_len, &mut buffer);
        if has_err {
            let nil_byte = [0xc0u8; 1];
            let err_msg = opt_cstr(err.message);
            packer::reovim_rpc_mpack_str(string(err_msg), &mut buffer);
            packer::reovim_rpc_mpack_raw(nil_byte.as_ptr(), 1, &mut buffer);
        } else {
            packer::reovim_rpc_mpack_object(&raw mut *result, &mut buffer);
        }
    }
    buffer_finish(&mut buffer);
}
pub(crate) fn get_info(ch: Channel, key: *const u8) -> *const u8 {
    let key_bytes = cstr_bytes(key);
    // SAFETY: `ch` is a live `Channel`; `info.items` holds `info.size` valid `ApiPair` entries.
    unsafe {
        let Some(live) = LiveChannel::from_raw(ch) else {
            return ptr::null();
        };
        let (is_rpc, info) = live.with(|c| (c.is_rpc, c.rpc.info));
        if !is_rpc || info.items.is_null() || info.size == 0 {
            return ptr::null();
        }
        core::slice::from_raw_parts(info.items, info.size)
            .iter()
            .find(|pair| match_info_pair_key(pair, key_bytes))
            .map_or(ptr::null(), |pair| pair.value.data.string.data)
    }
}
pub(crate) fn set_info(channel_id: u64, info: Dict) {
    let ch = find(channel_id);
    // SAFETY: Main thread; transfers ownership of `info` into the live RPC `Channel` state.
    let live = unsafe {
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        let old_info = live.with_mut(|c| mem::replace(&mut c.rpc.info, info));
        reovim_api_api_free_dict_native(old_info);
        live
    };
    let p = get_info(ch, c"type".as_ptr().cast());
    let client = if p.is_null() {
        0
    } else {
        client_type_from_bytes(cstr_bytes(p))
    };
    live.with_mut(|c| c.rpc.client = client);
    channel::info_changed(ch, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_type_from_bytes_all_known_and_unknown() {
        assert_eq!(client_type_from_bytes(b"remote"), 0);
        assert_eq!(client_type_from_bytes(b"ui"), 1);
        assert_eq!(client_type_from_bytes(b"embedder"), 2);
        assert_eq!(client_type_from_bytes(b"host"), 3);
        assert_eq!(client_type_from_bytes(b"plugin"), 4);
        assert_eq!(client_type_from_bytes(b"msgpack-rpc"), 5);
        assert_eq!(client_type_from_bytes(b"unknown"), -1);
        assert_eq!(client_type_from_bytes(b""), -1);
        assert_eq!(
            ClientType::from_bytes(b"msgpack-rpc"),
            Some(ClientType::MsgpackRpc)
        );
        assert_eq!(ClientType::from_bytes(b"unknown"), None);
    }

    #[test]
    fn stream_offsets_valid_and_invalid() {
        assert_eq!(
            channel::instream_offset(0),
            Some(channel::PROCESS + super::super::proc_host::INPUT)
        );
        assert_eq!(channel::instream_offset(1), Some(channel::SOCKET_OFFSET));
        assert_eq!(channel::instream_offset(2), Some(channel::STDIO_OUT));
        assert_eq!(channel::instream_offset(3), None);

        assert_eq!(
            channel::outstream_offset(0),
            Some(channel::PROCESS + super::super::proc_host::OUT)
        );
        assert_eq!(channel::outstream_offset(1), Some(channel::SOCKET_OFFSET));
        assert_eq!(channel::outstream_offset(2), Some(channel::STDIO_IN));
        assert_eq!(channel::outstream_offset(4), None);
    }

    #[test]
    fn message_truncation_and_nul_termination() {
        let mut msg = Message::new();
        let _ = write!(msg, "Invalid channel: {}", 42);
        assert_eq!(msg.as_bytes(), b"Invalid channel: 42");
        assert_eq!(msg.as_cstr(), c"Invalid channel: 42");
        assert_eq!(msg.bytes[msg.len], 0);

        let mut big = Message::new();
        big.append(&[b'a'; 300]);
        assert_eq!(big.len, 255);
        assert_eq!(big.as_bytes(), &[b'a'; 255]);
        assert_eq!(big.bytes[255], 0);
    }

    #[test]
    fn request_id_capacity_headers_and_log_level() {
        assert_eq!(next_request_id(0), (1, 2));
        assert_eq!(next_request_id(1), (1, 2));
        assert_eq!(next_request_id(u32::MAX), (u32::MAX, 0));

        assert_eq!(next_frame_capacity(0), 2);
        assert_eq!(next_frame_capacity(2), 4);
        assert_eq!(next_frame_capacity(8), 16);

        assert_eq!(request_header_bytes(1), [0x94, 0]);
        assert_eq!(request_header_bytes(0), [0x93, 2]);

        assert_eq!(close_error_log_level(retired::UV_EPIPE), 2);
        assert_eq!(close_error_log_level(retired::UV_EPIPE - 1), 4);

        let mut frames = Frames::empty();
        assert!(frames.is_empty());
        assert_eq!(frames.capacity, 0);
        assert!(frames.items.is_null());
        assert!(find_frame(&frames, 1).is_null());
        frames.size = 1;
        frames.pop_one();
        assert!(frames.is_empty());
        let pending = Frame::pending(7);
        assert_eq!(pending.request, 7);
        assert!(!pending.returned.get());
        assert!(!pending.errored.get());
        assert!(pending.memory.get().is_null());
    }

    #[test]
    fn should_exit_on_close_policy() {
        // UI channel exits unless reattached or proc with negative ui_error_exit
        assert!(should_exit_on_close(1, false, true, false, 0));
        assert!(!should_exit_on_close(1, false, true, true, 0));
        assert!(!should_exit_on_close(0, false, true, false, -1));
        assert!(should_exit_on_close(0, false, true, false, 0));
        // Non-UI stdio channel exits unless detached
        assert!(should_exit_on_close(2, false, false, false, 0));
        assert!(!should_exit_on_close(2, true, false, false, 0));
        // Non-UI socket/proc does not exit
        assert!(!should_exit_on_close(1, false, false, false, 0));
        assert!(!should_exit_on_close(0, false, false, false, 0));
    }

    #[test]
    fn prefix_encoders_cover_requests_notifications_and_responses() {
        let mut req_buf = [0u8; 7];
        assert_eq!(encode_request_prefix(0, &mut req_buf), 2);
        assert_eq!(&req_buf[..2], &[0x93, 2]);

        assert_eq!(encode_request_prefix(7, &mut req_buf), 3);
        assert_eq!(&req_buf[..3], &[0x94, 0, 7]);

        assert_eq!(encode_request_prefix(300, &mut req_buf), 5);
        assert_eq!(&req_buf[..5], &[0x94, 0, 0xcd, 0x01, 0x2c]);

        let mut resp_buf = [0u8; 17];
        assert_eq!(encode_response_prefix(4, None, &mut resp_buf), 4);
        assert_eq!(&resp_buf[..4], &[0x94, 1, 4, 0xc0]);

        assert_eq!(encode_response_prefix(4, Some(1), &mut resp_buf), 5);
        assert_eq!(&resp_buf[..5], &[0x94, 1, 4, 0x92, 1]);

        assert_eq!(encode_response_prefix(4, Some(-40), &mut resp_buf), 6);
        assert_eq!(&resp_buf[..6], &[0x94, 1, 4, 0x92, 0xd0, (-40i8) as u8]);
    }

    #[test]
    fn dispatch_and_unpacker_classifications() {
        assert_eq!(UnpackedKind::from_raw(3), UnpackedKind::Redraw);
        assert_eq!(UnpackedKind::from_raw(1), UnpackedKind::Response);
        assert_eq!(UnpackedKind::from_raw(0), UnpackedKind::RequestOrNotify);
        assert_eq!(UnpackedKind::from_raw(2), UnpackedKind::RequestOrNotify);

        assert_eq!(
            classify_dispatch(true, true, false, false),
            DispatchRoute::BeforeBlocking
        );
        assert_eq!(
            classify_dispatch(true, true, true, false),
            DispatchRoute::Immediate
        );
        assert_eq!(
            classify_dispatch(true, false, false, false),
            DispatchRoute::Immediate
        );
        assert_eq!(
            classify_dispatch(false, false, false, true),
            DispatchRoute::ResizeOneshot
        );
        assert_eq!(
            classify_dispatch(false, false, false, false),
            DispatchRoute::ChannelEvents
        );
    }

    #[test]
    fn resolve_rpc_error_and_info_pair_matching() {
        let msg = c"boom";
        let api_str = String {
            data: msg.as_ptr().cast_mut().cast(),
            size: 4,
        };
        assert_eq!(
            resolve_rpc_error(RpcErrorValue::String(api_str)),
            (0, api_str.data.cast_const())
        );
        assert_eq!(
            resolve_rpc_error(RpcErrorValue::KindAndString {
                kind: 1,
                text: api_str,
            }),
            (1, api_str.data.cast_const())
        );
        let (_, fallback) = resolve_rpc_error(RpcErrorValue::KindAndString {
            kind: 2,
            text: api_str,
        });
        assert_eq!(cstr_bytes(fallback), b"unknown error");
        let (_, other) = resolve_rpc_error(RpcErrorValue::Other);
        assert_eq!(cstr_bytes(other), b"unknown error");

        let key = c"type";
        let pair = crate::script::api_object::ApiPair {
            key: String {
                data: key.as_ptr().cast_mut().cast(),
                size: 4,
            },
            value: Object {
                kind: 4,
                data: ApiData { string: api_str },
            },
        };
        assert!(match_info_pair_key(&pair, b"type"));
        assert!(!match_info_pair_key(&pair, b"name"));

        let int_pair = crate::script::api_object::ApiPair {
            key: pair.key,
            value: Object {
                kind: 2,
                data: ApiData { integer: 1 },
            },
        };
        assert!(!match_info_pair_key(&int_pair, b"type"));
    }
}
