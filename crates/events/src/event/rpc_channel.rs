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
        ApiString as String,
    },
};
use core::{
    ffi::{CStr, c_void},
    fmt::{self, Write},
    mem, ptr,
};
type Channel = *mut c_void;
const EMPTY: Object = Object {
    kind: 0,
    data: ApiData { integer: 0 },
};
const EMPTY_DICT: Dict = Dict {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
#[repr(C)]
pub struct Frame {
    pub request: u32,
    pub returned: bool,
    pub errored: bool,
    pub result: Object,
    pub memory: *mut Block,
}
#[repr(C)]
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
#[repr(C)]
pub struct Request {
    pub kind: i32,
    pub channel: Channel,
    pub handler: unpacker::Handler,
    pub args: Array,
    pub request: u32,
    pub arena: Arena,
}
#[repr(C)]
struct RpcChannelRepr {
    id: u64,
    _refs: usize,
    events: *mut q::Queue,
    streamtype: i32,
    _pad_streamtype: i32,
    _payload: [u64; 215],
    is_rpc: bool,
    detach: bool,
    _pad_rpc: [u8; 6],
    rpc: State,
}

const _: () = {
    use core::mem::offset_of;
    assert!(offset_of!(RpcChannelRepr, id) == retired::CHANNEL_ID);
    assert!(offset_of!(RpcChannelRepr, events) == retired::CHANNEL_EVENTS);
    assert!(offset_of!(RpcChannelRepr, streamtype) == retired::CHANNEL_STREAMTYPE);
    assert!(offset_of!(RpcChannelRepr, is_rpc) == retired::CHANNEL_IS_RPC);
    assert!(offset_of!(RpcChannelRepr, detach) == retired::CHANNEL_DETACH);
    assert!(offset_of!(RpcChannelRepr, rpc) == retired::CHANNEL_RPC);
};

impl RpcChannelRepr {
    #[inline]
    fn raw_ptr(&mut self) -> *mut c_void {
        (&raw mut *self).cast()
    }

    #[inline]
    fn is_rpc_open(&self) -> bool {
        self.is_rpc && !self.rpc.closed
    }

    #[inline]
    fn instream_ptr(&mut self) -> *mut c_void {
        let off = instream_offset(self.streamtype).unwrap_or_else(|| std::process::abort());
        self.raw_ptr().wrapping_byte_add(off)
    }

    #[inline]
    fn outstream_ptr(&mut self) -> *mut c_void {
        let off = outstream_offset(self.streamtype).unwrap_or_else(|| std::process::abort());
        self.raw_ptr().wrapping_byte_add(off)
    }
}

#[path = "rpc_channel_retired.rs"]
pub mod retired;

pub(crate) fn client_type_from_bytes(name: &[u8]) -> i32 {
    match name {
        b"remote" => 0,
        b"msgpack-rpc" => 5,
        b"ui" => 1,
        b"embedder" => 2,
        b"host" => 3,
        b"plugin" => 4,
        _ => -1,
    }
}
pub(crate) fn instream_offset(streamtype: i32) -> Option<usize> {
    match streamtype {
        0 => Some(retired::CHANNEL_PROC_IN),
        1 => Some(retired::CHANNEL_SOCKET),
        2 => Some(retired::CHANNEL_STDIO_OUT),
        _ => None,
    }
}
pub(crate) fn outstream_offset(streamtype: i32) -> Option<usize> {
    match streamtype {
        0 => Some(retired::CHANNEL_PROC_OUT),
        1 => Some(retired::CHANNEL_SOCKET),
        2 => Some(retired::CHANNEL_STDIO_IN),
        _ => None,
    }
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
    if is_ui_channel {
        !(ui_reattached || (streamtype == 0 && ui_error_exit < 0))
    } else {
        streamtype == 2 && !detach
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
    key == cstr_bytes(pair.key.data) && pair.value.kind == 4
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
    let ch = channel::find(channel_id);
    if ch.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Main thread; `channel::find` returned a live registered `Channel`.
    let open = unsafe { (*ch.cast::<RpcChannelRepr>()).is_rpc_open() };
    if open { ch } else { ptr::null_mut() }
}
fn enqueue(
    queue: *mut q::Queue,
    cb: unsafe extern "C" fn(*mut *mut c_void),
    a: *mut c_void,
    b: *mut c_void,
) {
    let mut event = q::Event {
        handler: Some(cb),
        argv: [ptr::null_mut(); 10],
    };
    event.argv[0] = a;
    event.argv[1] = b;
    // SAFETY: `queue` is a live `MultiQueue` and `cb` expects `(a, b)` in `argv[0..2]`.
    unsafe { q::reovim_multiqueue_put_event(queue, event) }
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
        let (streamtype, out) = {
            let ch_ref = &mut *ch.cast::<RpcChannelRepr>();
            ch_ref.is_rpc = true;
            ch_ref.rpc = State {
                closed: false,
                unpacker,
                ui: ch_ref.rpc.ui,
                next_request: 1,
                frames: Frames::empty(),
                info: EMPTY_DICT,
                client: ch_ref.rpc.client,
            };
            let out = if ch_ref.streamtype != 4 {
                ch_ref.outstream_ptr()
            } else {
                ptr::null_mut()
            };
            (ch_ref.streamtype, out)
        };
        if streamtype != 4 {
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
        if ch.is_null() {
            invalid(&mut *err, channel_id);
            return EMPTY;
        }
        channel::incref(ch);
        let request = {
            let rpc = &mut (*ch.cast::<RpcChannelRepr>()).rpc;
            // Zero denotes a notification on the wire, never a synchronous request.
            let (request, next) = next_request_id(rpc.next_request);
            rpc.next_request = next;
            request
        };
        let method = opt_cstr(name);
        serialize_request(core::slice::from_ref(&ch), request, method, args);
        let mut frame = Frame {
            request,
            returned: false,
            errored: false,
            result: EMPTY,
            memory: ptr::null_mut(),
        };
        let frame_ptr = &raw mut frame;
        {
            let stack = &mut (*ch.cast::<RpcChannelRepr>()).rpc.frames;
            if stack.size == stack.capacity {
                let n = next_frame_capacity(stack.capacity);
                stack.items =
                    reovim_xrealloc(stack.items.cast(), n * mem::size_of::<*mut Frame>()).cast();
                stack.capacity = n;
            }
            stack.items.add(stack.size).write(frame_ptr);
            stack.size += 1;
        }
        loop {
            let (closed, events) = {
                let ch_ref = &*ch.cast::<RpcChannelRepr>();
                (ch_ref.rpc.closed, ch_ref.events)
            };
            if (*frame_ptr).returned || closed {
                break;
            }
            if !events.is_null() && !q::reovim_multiqueue_empty(events) {
                q::reovim_multiqueue_process_events(events);
            } else {
                super::loop_state::reovim_event_loop_loop_poll_events(retired::main_loop_ptr(), -1);
            }
        }
        (*ch.cast::<RpcChannelRepr>()).rpc.frames.size -= 1;
        if !frame.returned {
            invalid(&mut *err, channel_id);
            channel::decref(ch);
            return EMPTY;
        }
        if frame.errored {
            let payload = match frame.result.kind {
                4 => RpcErrorValue::String(frame.result.data.string),
                5 => {
                    let a = frame.result.data.array;
                    let items = if a.items.is_null() || a.size == 0 {
                        &[]
                    } else {
                        core::slice::from_raw_parts(a.items, a.size)
                    };
                    if items.len() == 2 && items[0].kind == 2 && items[1].kind == 4 {
                        RpcErrorValue::KindAndString {
                            kind: items[0].data.integer,
                            text: items[1].data.string,
                        }
                    } else {
                        RpcErrorValue::Other
                    }
                }
                _ => RpcErrorValue::Other,
            };
            let (kind, message) = resolve_rpc_error(payload);
            reovim_upcall_l6a_reovim_api_indirect_reovim_rpc_error(err.cast(), kind, message);
            reovim_arena_mem_free(frame.memory);
            frame.memory = ptr::null_mut();
        }
        channel::decref(ch);
        *memory = frame.memory;
        if frame.errored { EMPTY } else { frame.result }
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
    unsafe {
        channel::incref(ch);
        let mut consumed = 0;
        if count > 0 {
            let p = (*ch.cast::<RpcChannelRepr>()).rpc.unpacker;
            (*p).data = buf;
            (*p).size = count;
            parse(ch);
            if (*p).state >= 0 {
                consumed = count - (*p).size;
            }
        }
        if eof {
            let ch_id = (*ch.cast::<RpcChannelRepr>()).id;
            let mut msg = Message::new();
            let _ = write!(msg, "ch {ch_id} was closed by the peer");
            close_error(ch, Some(msg.as_cstr()), 2);
        }
        channel::decref(ch);
        consumed
    }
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
fn parse(ch: Channel) {
    // SAFETY: `ch` is a live RPC `Channel` with an initialized unpacker.
    unsafe {
        let p = (*ch.cast::<RpcChannelRepr>()).rpc.unpacker;
        while unpacker::reovim_unpacker_advance(p) {
            match UnpackedKind::from_raw((*p).kind) {
                UnpackedKind::Redraw => {
                    if reovim_base::editor_globals::ui_client_attached() {
                        if (*p).has_line {
                            ui_client_event_raw_line(ptr::addr_of_mut!((*p).line).cast());
                            (*p).has_line = false;
                        } else if (*p).result.kind == 5
                            && let Some(callback) = (*p).ui.function
                        {
                            callback((*p).result.data.array);
                        }
                    }
                    reovim_arena_mem_free(reovim_arena_finish(ptr::addr_of_mut!((*p).arena)));
                }
                UnpackedKind::Response => {
                    let (ch_id, client, frame) = {
                        let ch_ref = &*ch.cast::<RpcChannelRepr>();
                        let frame = if ch_ref.rpc.client == 5 {
                            find_frame(&ch_ref.rpc.frames, (*p).request)
                        } else if !ch_ref.rpc.frames.items.is_null() && ch_ref.rpc.frames.size > 0 {
                            core::slice::from_raw_parts(
                                ch_ref.rpc.frames.items,
                                ch_ref.rpc.frames.size,
                            )
                            .last()
                            .copied()
                            .unwrap_or(ptr::null_mut())
                        } else {
                            ptr::null_mut()
                        };
                        (ch_ref.id, ch_ref.rpc.client, frame)
                    };
                    if frame.is_null() || (*p).request != (*frame).request {
                        let mut msg = Message::new();
                        let _ = write!(
                            msg,
                            "ch {ch_id} (type={}) returned a response with an unknown request id {}. Ensure the client is properly synchronized",
                            client as u32,
                            (*p).request
                        );
                        close_error(ch, Some(msg.as_cstr()), 4);
                        return;
                    }
                    (*frame).returned = true;
                    (*frame).errored = (*p).error.kind != 0;
                    (*frame).result = if (*frame).errored {
                        (*p).error
                    } else {
                        (*p).result
                    };
                    (*frame).memory = reovim_arena_finish(ptr::addr_of_mut!((*p).arena));
                }
                UnpackedKind::RequestOrNotify => {
                    if (*p).result.kind != 5 {
                        close_error(ch, Some(c"msgpack-rpc request args must be an array"), 4);
                        return;
                    }
                    handle(ch, &mut *p, (*p).result.data.array);
                }
            }
        }
        if (*p).state < 0 {
            let msg = opt_cstr((*p).unpack_error.message);
            close_error(ch, msg, 2);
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
fn handle(ch: Channel, p: &mut unpacker::Unpacker, args: Array) {
    assert!(matches!(p.kind, 0 | 2));
    // SAFETY: `ch` is a live RPC `Channel` and `p` holds a parsed request or notification.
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
                enqueue(
                    *retired::before_blocking(),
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
                let events = (*ch.cast::<RpcChannelRepr>()).events;
                q::reovim_multiqueue_put_event(events, once);
                q::reovim_multiqueue_put_event(*retired::resize_events_ptr(), once);
            }
            DispatchRoute::ChannelEvents => {
                let events = (*ch.cast::<RpcChannelRepr>()).events;
                enqueue(events, request_event, event.cast(), ptr::null_mut());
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
        let (closed, ch_id) = {
            let ch_ref = &*ch.cast::<RpcChannelRepr>();
            (ch_ref.rpc.closed, ch_ref.id)
        };
        if !closed {
            let mut result = handler.function.expect("validated handler")(
                ch_id,
                e.args,
                &raw mut e.arena,
                &mut err,
            );
            if e.kind == 0 || err.kind != -1 {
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
        if ch.is_null() {
            wstream::reovim_event_wstream_wstream_release_wbuffer(buffer);
            return false;
        }
        let (closed, streamtype, events, instream, ch_id) = {
            let ch_ref = &mut *ch.cast::<RpcChannelRepr>();
            let instream = if ch_ref.streamtype == 4 {
                ptr::null_mut()
            } else {
                ch_ref.instream_ptr()
            };
            (
                ch_ref.rpc.closed,
                ch_ref.streamtype,
                ch_ref.events,
                instream,
                ch_ref.id,
            )
        };
        if closed {
            wstream::reovim_event_wstream_wstream_release_wbuffer(buffer);
            return false;
        }
        let err = if streamtype == 4 {
            channel::incref(ch);
            if events.is_null() {
                let mut argv = [ch, buffer.cast()];
                internal_read(argv.as_mut_ptr());
            } else {
                enqueue(events, internal_read, ch, buffer.cast());
            }
            0
        } else {
            wstream::reovim_event_wstream_wstream_write_try(instream, buffer)
        };
        if err != 0 {
            let mut msg = Message::new();
            let _ = write!(msg, "ch {ch_id}: stream write failed: ");
            msg.append(cstr_bytes(UvError(err).message_ptr()));
            msg.append(b". RPC canceled; closing channel");
            close_error(ch, Some(msg.as_cstr()), close_error_log_level(err));
        }
        err == 0
    }
}
unsafe extern "C" fn internal_read(argv: *mut *mut c_void) {
    // SAFETY: Queued by `channel_write` with `argv[0] = ch` (refcounted) and `argv[1] = WBuffer*`.
    unsafe {
        let ch = *argv;
        let buffer = (*argv.add(1)).cast::<wstream::Buffer>();
        let p = (*ch.cast::<RpcChannelRepr>()).rpc.unpacker;
        (*p).data = (*buffer).data.cast();
        (*p).size = (*buffer).size;
        parse(ch);
        if (*p).size > 0 && !(*ch.cast::<RpcChannelRepr>()).rpc.closed {
            close_error(ch, Some(c"internal channel: internal error"), 4);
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
    let rpc_channels: Vec<Channel> = channel::snapshot()
        .into_iter()
        .filter(|&ch| {
            // SAFETY: `channel::snapshot` returns live registered `Channel` pointers on the main thread.
            unsafe { (*ch.cast::<RpcChannelRepr>()).is_rpc }
        })
        .collect();
    if !rpc_channels.is_empty() {
        serialize_request(&rpc_channels, 0, name, args);
    }
}
pub(crate) fn close(ch: Channel) {
    // SAFETY: `ch` is a live RPC `Channel` on the main thread.
    unsafe {
        let rpc = &mut (*ch.cast::<RpcChannelRepr>()).rpc;
        if rpc.closed {
            return;
        }
        rpc.closed = true;
        enqueue(*retired::fast_events(), close_event, ch, ptr::null_mut());
    }
}
unsafe extern "C" fn close_event(argv: *mut *mut c_void) {
    // SAFETY: Queued by `close` with `argv[0]` pointing to a live refcounted RPC `Channel`.
    unsafe {
        let ch = *argv;
        assert!(!ch.is_null());
        let (ch_id, streamtype, detach) = {
            let ch_ref = &*ch.cast::<RpcChannelRepr>();
            (ch_ref.id, ch_ref.streamtype, ch_ref.detach)
        };
        channel::decref(ch);
        reovim_upcall_l6a_reovim_api_direct_remote_ui_disconnect(ch_id, ptr::null_mut(), false);
        let is_ui = *retired::ui_channel() != 0 && ch_id == *retired::ui_channel();
        if is_ui {
            ui_client_attach_to_restarted_server();
        }
        let ui_reattached = is_ui && *retired::ui_channel() != ch_id;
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
}
pub(crate) fn free(ch: Channel) {
    // SAFETY: `ch` is an RPC `Channel` being destroyed with zero remaining references.
    unsafe {
        let (unpacker, frames_items, info) = {
            let rpc = &mut (*ch.cast::<RpcChannelRepr>()).rpc;
            let unpacker = mem::replace(&mut rpc.unpacker, ptr::null_mut());
            let frames_items = mem::replace(&mut rpc.frames, Frames::empty()).items;
            let info = mem::replace(&mut rpc.info, EMPTY_DICT);
            (unpacker, frames_items, info)
        };
        if !unpacker.is_null() {
            unpacker::reovim_unpacker_teardown(unpacker);
            drop(Box::from_raw(unpacker));
        }
        reovim_xfree(frames_items.cast());
        reovim_api_api_free_dict_native(info);
    }
}
fn close_error(ch: Channel, message: Option<&CStr>, level: i32) {
    // SAFETY: `ch` is a live RPC `Channel` and `message` is a valid C string if `Some`.
    unsafe {
        let (ch_id, frames_items, frames_size, unpacker) = {
            let ch_ref = &*ch.cast::<RpcChannelRepr>();
            (
                ch_ref.id,
                ch_ref.rpc.frames.items,
                ch_ref.rpc.frames.size,
                ch_ref.rpc.unpacker,
            )
        };
        if !frames_items.is_null() && frames_size > 0 {
            let arena = ptr::addr_of_mut!((*unpacker).arena);
            let value = string(message);
            for &frame in core::slice::from_raw_parts(frames_items, frames_size) {
                if (*frame).returned {
                    continue;
                }
                (*frame).returned = true;
                (*frame).errored = true;
                let data = match message {
                    Some(s) if !s.is_empty() => reovim_arena_strdup(arena, s.as_ptr().cast()),
                    _ => c"".as_ptr().cast_mut().cast(),
                };
                (*frame).result = Object {
                    kind: 4,
                    data: ApiData {
                        string: String {
                            data,
                            size: value.size,
                        },
                    },
                };
                (*frame).memory = reovim_arena_finish(arena);
            }
        }
        channel::close(ch_id, 3, ptr::null_mut());
        let msg = message.map_or(std::borrow::Cow::Borrowed(""), |s| s.to_string_lossy());
        crate::logging::log_fmt(
            level,
            ptr::null(),
            c"reovim_rpc_log_error",
            51,
            true,
            format_args!("RPC: {msg}"),
        );
    }
}
const RPC_WRITE_BUF_SIZE: usize = 65_536;

fn buffer_init(chans: &[Channel]) -> packer::Buffer {
    // SAFETY: `chans` contains live RPC `Channel`s on the main editor thread.
    unsafe {
        for &ch in chans {
            let ui = (*ch.cast::<RpcChannelRepr>()).rpc.ui;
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
unsafe extern "C" fn free_block(data: *mut c_void) {
    // SAFETY: Wstream buffer callback frees block allocated by `reovim_xmalloc`.
    unsafe { reovim_xfree(data) }
}
fn buffer_finish(buffer: &mut packer::Buffer) {
    // SAFETY: `buffer` was initialized by `buffer_init` with `cursor >= start`.
    unsafe {
        let len = buffer.cursor.offset_from(buffer.start) as usize;
        if len > 0 {
            let b = wstream::reovim_event_wstream_wstream_new_buffer(
                buffer.start.cast(),
                len,
                buffer.integer as usize,
                Some(free_block),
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
    if err.kind != -1 && kind == 2 {
        // SAFETY: `err` holds a live `ApiError` and `handler` is a valid RPC dispatch descriptor.
        unsafe {
            if same(handler.function, reovim_upcall_l6a_handle_nvim_paste()) {
                crate::message::semsg_fmt(
                    c"paste: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(err.message)],
                );
                reovim_api_api_clear_error_native(&raw mut *err);
            } else {
                let err_msg = opt_cstr(err.message);
                let mut items = [
                    Object {
                        kind: 2,
                        data: ApiData {
                            integer: err.kind as i64,
                        },
                    },
                    Object {
                        kind: 4,
                        data: ApiData {
                            string: string(err_msg),
                        },
                    },
                ];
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
        let ch_ref = &*ch.cast::<RpcChannelRepr>();
        if !ch_ref.is_rpc {
            return ptr::null();
        }
        let info = ch_ref.rpc.info;
        if info.items.is_null() || info.size == 0 {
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
    if ch.is_null() {
        std::process::abort()
    }
    // SAFETY: Main thread; transfers ownership of `info` into the live RPC `Channel` state.
    unsafe {
        let old_info = {
            let rpc = &mut (*ch.cast::<RpcChannelRepr>()).rpc;
            mem::replace(&mut rpc.info, info)
        };
        reovim_api_api_free_dict_native(old_info);
        let p = get_info(ch, c"type".as_ptr().cast());
        (*ch.cast::<RpcChannelRepr>()).rpc.client = if p.is_null() {
            0
        } else {
            client_type_from_bytes(cstr_bytes(p))
        };
        channel::info_changed(ch, false);
    }
}
#[cfg(feature = "exitfree")]
pub(crate) fn free_all() {
    // SAFETY: Runs under `exitfree` shutdown; frees `ch_before_blocking_events`.
    unsafe { q::reovim_multiqueue_free(*retired::before_blocking()) }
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
    }

    #[test]
    fn stream_offsets_valid_and_invalid() {
        assert_eq!(instream_offset(0), Some(retired::CHANNEL_PROC_IN));
        assert_eq!(instream_offset(1), Some(retired::CHANNEL_SOCKET));
        assert_eq!(instream_offset(2), Some(retired::CHANNEL_STDIO_OUT));
        assert_eq!(instream_offset(3), None);

        assert_eq!(outstream_offset(0), Some(retired::CHANNEL_PROC_OUT));
        assert_eq!(outstream_offset(1), Some(retired::CHANNEL_SOCKET));
        assert_eq!(outstream_offset(2), Some(retired::CHANNEL_STDIO_IN));
        assert_eq!(outstream_offset(4), None);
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

        let frames = Frames::empty();
        assert!(frames.is_empty());
        assert_eq!(frames.capacity, 0);
        assert!(frames.items.is_null());
        assert!(find_frame(&frames, 1).is_null());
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
