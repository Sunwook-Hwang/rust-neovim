//! RPC channel ownership, request scheduling and transport serialization.
//! Raw field reads are deliberate: dispatch, queue insertion and UI callbacks may reenter.
use super::{
    channel, loop_state, multiqueue,
    packer::{self, Sink},
    proc,
    unpacker::{self, NoMessage, Unpacker},
};
use crate::autocmd::opt_cstr;
use crate::runtime_rs::uv::error::UvError;
use crate::script::api_own::{ApiOwned, OwnedError, OwnedObject, clear_error, set_error};
use crate::script::api_value::{ApiValue, array_items, dict_pairs, text_bytes, text_or_null};
use crate::upcalls_l5_input::reovim_upcall_l5i_os_input_blocking as input_blocking;
use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_direct_remote_ui_disconnect,
    reovim_upcall_l6a_reovim_api_direct_remote_ui_flush_pending_data,
};
use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_cl_attach_to_restarted_server as ui_client_attach_to_restarted_server,
    reovim_upcall_l6u_cl_event_raw_line as ui_client_event_raw_line,
};
use crate::{
    allocation::{Arena, HeapText},
    script::api_object::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String, integer, string as obj_string,
    },
};
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    fmt::{self, Write},
    ptr,
};
use std::rc::Rc;
type Channel = *mut c_void;
const EMPTY: Object = Object {
    kind: 0,
    data: ApiData { integer: 0 },
};
#[repr(C)]
pub struct Frame {
    pub request: u32,
    pub returned: Cell<bool>,
    pub errored: Cell<bool>,
    pub result: Cell<Object>,
    /// Holds `result`.
    pub memory: Cell<Arena>,
}
impl Frame {
    #[inline]
    const fn pending(request: u32) -> Self {
        Self {
            request,
            returned: Cell::new(false),
            errored: Cell::new(false),
            result: Cell::new(EMPTY),
            memory: Cell::new(Arena::new()),
        }
    }
    #[inline]
    fn complete(&self, errored: bool, result: Object, memory: Arena) {
        self.returned.set(true);
        self.errored.set(errored);
        self.result.set(result);
        self.memory.set(memory);
    }
}
#[repr(C)]
pub struct State {
    pub closed: Cell<bool>,
    /// It is away while it reads a message.
    pub unpacker: Cell<Option<Box<Unpacker>>>,
    pub next_request: Cell<u32>,
    pub frames: Cell<Vec<Rc<Frame>>>,
    pub info: Cell<ApiOwned<Dict>>,
    pub client: Cell<i32>,
}
impl State {
    /// Shows `read` the client info. It is taken out meanwhile: `read` must not ask for it again.
    pub fn with_info<R>(&self, read: impl FnOnce(&Dict) -> R) -> R {
        let info = self.info.take();
        let result = read(info.get());
        self.info.set(info);
        result
    }
    #[inline]
    pub(super) fn empty() -> Self {
        Self {
            closed: Cell::new(false),
            unpacker: Cell::new(None),
            next_request: Cell::new(0),
            frames: Cell::new(Vec::new()),
            info: Cell::default(),
            client: Cell::new(0),
        }
    }

    #[inline]
    fn with_frames<R>(&self, f: impl FnOnce(&mut Vec<Rc<Frame>>) -> R) -> R {
        let mut frames = self.frames.take();
        let out = f(&mut frames);
        self.frames.set(frames);
        out
    }

    #[inline]
    fn find_frame(&self, request: u32) -> Option<Rc<Frame>> {
        self.with_frames(|f| f.iter().rev().find(|fr| fr.request == request).cloned())
    }
}
pub struct Request {
    pub notification: bool,
    pub channel: Channel,
    pub handler: unpacker::Handler,
    pub args: Array,
    pub request: u32,
    pub arena: Arena,
}
use channel::{ClosePart, LiveChannel, StreamKind};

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

/// The kind and the text of an error response: a text, or a list of the kind and the text.
fn response_error(value: &Object) -> (i32, &[u8]) {
    match ApiValue::decode(value) {
        Some(ApiValue::String(text)) => return (0, text_bytes(text)),
        Some(ApiValue::Array(items)) => {
            if let [kind, text] = array_items(items)
                && let Some(ApiValue::Integer(kind @ (0 | 1))) = ApiValue::decode(kind)
                && let Some(ApiValue::String(text)) = ApiValue::decode(text)
            {
                return (kind as i32, text_bytes(text));
            }
        }
        _ => {}
    }
    (0, b"unknown error")
}

/// The text that the client gave for `key`.
fn info_text<'a>(info: &'a Dict, key: &[u8]) -> Option<&'a [u8]> {
    dict_pairs(info)
        .iter()
        .find_map(|pair| match ApiValue::decode(&pair.value) {
            Some(ApiValue::String(text)) if text_bytes(&pair.key) == key => text_or_null(text),
            _ => None,
        })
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
pub(crate) fn start(ch: Channel) {
    channel::incref(ch);
    // SAFETY: `ch` is a newly created `Channel` transitioning to RPC mode.
    unsafe {
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        let out = live.with_mut(|ch_ref| {
            ch_ref.is_rpc = true;
            ch_ref.rpc = State {
                closed: Cell::new(false),
                unpacker: Cell::default(),
                next_request: Cell::new(1),
                frames: Cell::new(Vec::new()),
                info: Cell::default(),
                client: Cell::new(ch_ref.rpc.client.get()),
            };
            if ch_ref.kind != StreamKind::Internal as i32 {
                ch_ref.outstream()
            } else {
                None
            }
        });
        if let Some(out) = out {
            out.start(Some(Rc::new(move |bytes: &[u8], eof| {
                receive(ch, bytes, eof)
            })));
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
    set_error(err, 0, msg.as_cstr().to_bytes());
}
pub(crate) fn send_call(
    channel_id: u64,
    name: *const u8,
    args: Array,
    memory: &mut Arena,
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
        let request = live.with(|ch_ref| {
            // Zero denotes a notification on the wire, never a synchronous request.
            let (request, next) = next_request_id(ch_ref.rpc.next_request.get());
            ch_ref.rpc.next_request.set(next);
            request
        });
        let method = opt_cstr(name);
        serialize_request(core::slice::from_ref(&ch), request, method, args);
        let frame = Rc::new(Frame::pending(request));
        live.with(|ch_ref| ch_ref.rpc.with_frames(|f| f.push(Rc::clone(&frame))));
        loop {
            let (closed, events) = live.with(|ch_ref| (ch_ref.rpc.closed.get(), ch_ref.events));
            if frame.returned.get() || closed {
                break;
            }
            if !loop_state::run_waiting(events) {
                loop_state::poll_main_loop(-1);
            }
        }
        live.with(|ch_ref| ch_ref.rpc.with_frames(|f| f.pop()));
        if !frame.returned.get() {
            invalid(&mut *err, channel_id);
            channel::decref(ch);
            return EMPTY;
        }
        let errored = frame.errored.get();
        let result = frame.result.get();
        if errored {
            let (kind, message) = response_error(&result);
            set_error(&mut *err, kind, message);
            drop(frame.memory.take());
        }
        channel::decref(ch);
        *memory = frame.memory.take();
        if errored { EMPTY } else { result }
    }
}
/// # Safety
/// `ch` is a live RPC channel, whose stream calls this.
unsafe fn receive(ch: Channel, bytes: &[u8], eof: bool) -> usize {
    // SAFETY: as above.
    let live = unsafe { LiveChannel::from_raw(ch) }.unwrap_or_else(|| std::process::abort());
    channel::incref(ch);
    let mut unread = bytes;
    let valid = bytes.is_empty() || parse(live, &mut unread);
    let consumed = if valid { bytes.len() - unread.len() } else { 0 };
    if eof {
        let ch_id = live.with(|c| c.id);
        let mut msg = Message::new();
        let _ = write!(msg, "ch {ch_id} was closed by the peer");
        close_error(live, Some(msg.as_cstr()), 2);
    }
    channel::decref(ch);
    consumed
}
/// Handles the messages in `input`, which moves over them. False says that the bytes are no messages.
fn parse(live: LiveChannel<'_>, input: &mut &[u8]) -> bool {
    loop {
        // Handling a message may run the event loop, and with it this function: the unpacker is back by then.
        let mut unpacker = live.with(|c| c.rpc.unpacker.take()).unwrap_or_default();
        let message = unpacker.next_message(input);
        live.with(|c| c.rpc.unpacker.set(Some(unpacker)));
        match message {
            Ok(message) => {
                if !handle(live, message) {
                    return true;
                }
            }
            Err(NoMessage::Incomplete) => return true,
            Err(NoMessage::Invalid(error)) => {
                close_error(live, error.message(), 2);
                return false;
            }
        }
    }
}
/// Handles a message. False says that the channel closes for it.
fn handle(live: LiveChannel<'_>, message: unpacker::Message) -> bool {
    use unpacker::Message as Got;
    match message {
        Got::Line(line) => {
            if reovim_base::editor_globals::ui_client_attached() {
                ui_client_event_raw_line(&line);
            }
            live.with(|c| {
                if let Some(mut unpacker) = c.rpc.unpacker.take() {
                    unpacker.reuse_line(line);
                    c.rpc.unpacker.set(Some(unpacker));
                }
            });
        }
        Got::Redraw { event, args, arena } => {
            if reovim_base::editor_globals::ui_client_attached()
                && let Some(ApiValue::Array(args)) = ApiValue::decode(&args)
                && let Some(callback) = event.function
            {
                // SAFETY: `arena` holds the arguments of the event until it returns.
                unsafe { callback(*args) };
            }
            drop(arena);
        }
        Got::Response {
            request,
            errored,
            result,
            arena,
        } => {
            let (ch_id, client, frame) = live.with(|ch_ref| {
                let client = ch_ref.rpc.client.get();
                let frame = if client == ClientType::MsgpackRpc as i32 {
                    ch_ref.rpc.find_frame(request)
                } else {
                    ch_ref.rpc.with_frames(|f| f.last().cloned())
                };
                (ch_ref.id, client, frame)
            });
            let Some(frame) = frame.filter(|f| f.request == request) else {
                let mut msg = Message::new();
                let _ = write!(
                    msg,
                    "ch {ch_id} (type={}) returned a response with an unknown request id {request}. Ensure the client is properly synchronized",
                    client as u32,
                );
                close_error(live, Some(msg.as_cstr()), 4);
                return false;
            };
            frame.complete(errored, result, arena);
        }
        Got::Request {
            notification,
            request,
            handler,
            args,
            error,
            arena,
        } => {
            let Some(ApiValue::Array(args)) = ApiValue::decode(&args) else {
                close_error(live, Some(c"msgpack-rpc request args must be an array"), 4);
                return false;
            };
            if handler.function.is_none() {
                send_error(
                    live.as_ptr(),
                    handler,
                    notification,
                    request,
                    error.message(),
                );
                return true;
            }
            dispatch(
                live,
                Request {
                    notification,
                    channel: live.as_ptr(),
                    handler,
                    args: *args,
                    request,
                    arena,
                },
            );
        }
    }
    true
}
fn dispatch(live: LiveChannel<'_>, request: Request) {
    let handler = request.handler;
    // The request has a reference of its own.
    channel::incref(request.channel);
    let route = classify_dispatch(
        handler.fast,
        handler.role == unpacker::Role::GetMode,
        input_blocking(),
        handler.role == unpacker::Role::ResizeUi,
    );
    // SAFETY: the reference taken above goes to the event, which runs once.
    let event = move || unsafe { request_event(request) };
    match route {
        DispatchRoute::BeforeBlocking => channel::enqueue(loop_state::before_blocking(), event),
        DispatchRoute::Immediate => event(),
        DispatchRoute::ResizeOneshot => {
            if let (Some(events), Some(resize)) =
                (live.with(|c| c.events), loop_state::resize_events())
            {
                multiqueue::put_once([events, resize], event);
            }
        }
        DispatchRoute::ChannelEvents => channel::enqueue(live.with(|c| c.events), event),
    }
}
/// # Safety
/// The channel of the request is live, and one of its references goes to this event.
unsafe fn request_event(mut e: Request) {
    // SAFETY: As above.
    unsafe {
        let ch = e.channel;
        let handler = e.handler;
        let mut err = error();
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        let (closed, ch_id) = live.with(|c| (c.rpc.closed.get(), c.id));
        if !closed {
            let mut result = handler.function.expect("validated handler")(
                ch_id,
                &e.args,
                &mut e.arena,
                &mut err,
            );
            if !e.notification || err.kind != -1 {
                serialize_response(
                    ch,
                    handler,
                    e.notification,
                    e.request,
                    &mut err,
                    &mut result,
                );
            }
            if handler.allocated {
                drop(OwnedObject::from_raw(result));
            }
        }
        drop(e.arena);
        channel::decref(ch);
        clear_error(&mut err);
    }
}
pub(crate) fn write_raw(channel_id: u64, bytes: Rc<Vec<u8>>) -> bool {
    channel_write(find(channel_id), bytes)
}
/// `UV_UNKNOWN`, for a write to a stream that is gone.
const UV_UNKNOWN: i32 = -4094;
fn channel_write(ch: Channel, bytes: Rc<Vec<u8>>) -> bool {
    // SAFETY: `ch` is null or a live RPC `Channel`.
    unsafe {
        let Some(live) = LiveChannel::from_raw(ch) else {
            return false;
        };
        let (closed, kind, events, instream, ch_id) = live.with_mut(|ch_ref| {
            let instream = if ch_ref.kind == StreamKind::Internal as i32 {
                None
            } else {
                ch_ref.instream()
            };
            (
                ch_ref.rpc.closed.get(),
                ch_ref.kind,
                ch_ref.events,
                instream,
                ch_ref.id,
            )
        });
        if closed {
            return false;
        }
        let err = if kind == StreamKind::Internal as i32 {
            channel::incref(ch);
            multiqueue::put_or_run(events, move || internal_read(ch, bytes));
            0
        } else {
            instream.map_or(UV_UNKNOWN, |stream| stream.write_now(bytes))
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
/// # Safety
/// `ch` is a live channel, and one of its references goes to this event.
unsafe fn internal_read(ch: Channel, bytes: Rc<Vec<u8>>) {
    // SAFETY: As above.
    unsafe {
        let live = LiveChannel::from_raw(ch).unwrap_or_else(|| std::process::abort());
        let mut unread = &bytes[..];
        parse(live, &mut unread);
        if !unread.is_empty() && !live.with(|c| c.rpc.closed.get()) {
            close_error(live, Some(c"internal channel: internal error"), 4);
        }
        channel::decref(ch);
    }
}
fn send_error(
    ch: Channel,
    handler: unpacker::Handler,
    notification: bool,
    request: u32,
    message: Option<&CStr>,
) {
    let mut err = OwnedError::default();
    set_error(err.slot(), 0, message.map_or(&[], CStr::to_bytes));
    let mut result = EMPTY;
    serialize_response(ch, handler, notification, request, err.slot(), &mut result);
}
fn broadcast(name: Option<&CStr>, args: Array) {
    let rpc_channels = channel::snapshot_rpc();
    if !rpc_channels.is_empty() {
        serialize_request(&rpc_channels, 0, name, args);
    }
}
pub(super) fn close(ch: LiveChannel<'_>) {
    let newly_closed = ch.with(|c| !c.rpc.closed.replace(true));
    if newly_closed {
        let ch = ch.as_ptr();
        // SAFETY: `close_event` gives the reference of the open RPC side back.
        loop_state::queue_fast(move || unsafe { close_event(ch) });
    }
}
/// # Safety
/// `ch` is a live RPC channel, and the reference of its RPC side goes to this event.
unsafe fn close_event(ch: Channel) {
    // SAFETY: As above.
    let (ch_id, streamtype, detach) = unsafe {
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
        let (unpacker, info) = live.with(|c| {
            let unpacker = c.rpc.unpacker.take();
            let _ = c.rpc.frames.take();
            (unpacker, c.rpc.info.take())
        });
        drop(unpacker);
        drop(info);
    }
}
fn close_error(live: LiveChannel<'_>, message: Option<&CStr>, level: i32) {
    let (ch_id, frames) = live.with(|c| (c.id, c.rpc.with_frames(|f| f.clone())));
    let text = message.map_or(&[][..], CStr::to_bytes);
    for frame in frames.iter().filter(|frame| !frame.returned.get()) {
        let mut arena = Arena::new();
        let result = String {
            data: arena.copy_text(text).as_mut_ptr(),
            size: text.len(),
        };
        frame.complete(true, obj_string(result), arena);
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

/// The bytes of one message for some channels.
struct RpcBuffer<'a> {
    channels: &'a [Channel],
    bytes: Vec<u8>,
}
impl<'a> RpcBuffer<'a> {
    fn new(channels: &'a [Channel]) -> Self {
        let buffer = Self {
            channels,
            bytes: Vec::new(),
        };
        buffer.finish_events();
        buffer
    }
    /// The UI on a channel may have sent a part of an event: its rest goes first.
    fn finish_events(&self) {
        for &ch in self.channels {
            // SAFETY: the channels of a message are live or null.
            let id = unsafe { LiveChannel::from_raw(ch) }.map(|live| live.with(|c| c.id));
            if let Some(id) = id {
                reovim_upcall_l6a_reovim_api_direct_remote_ui_flush_pending_data(id);
            }
        }
    }
    fn send(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let bytes = Rc::new(core::mem::take(&mut self.bytes));
        for &ch in self.channels {
            channel_write(ch, Rc::clone(&bytes));
        }
    }
}
impl Sink for RpcBuffer<'_> {
    const LIMIT: usize = RPC_WRITE_BUF_SIZE;
    fn packed(&self) -> &Vec<u8> {
        &self.bytes
    }
    fn packed_mut(&mut self) -> &mut Vec<u8> {
        &mut self.bytes
    }
    fn flush(&mut self) {
        self.send();
        self.finish_events();
    }
}
fn serialize_request(chans: &[Channel], request: u32, method: Option<&CStr>, args: Array) {
    let mut buffer = RpcBuffer::new(chans);
    let mut prefix = [0u8; 7];
    let prefix_len = encode_request_prefix(request, &mut prefix);
    packer::pack_raw(&prefix[..prefix_len], &mut buffer);
    packer::pack_str(method.map_or(&[], CStr::to_bytes), &mut buffer);
    packer::pack_array(args, &mut buffer);
    buffer.send();
}
fn serialize_response(
    ch: Channel,
    handler: unpacker::Handler,
    notification: bool,
    response: u32,
    err: &mut Error,
    result: &mut Object,
) {
    if err.kind != -1 && notification {
        // SAFETY: `err` holds a live `ApiError` whose message is null or NUL-terminated.
        let handled = unsafe {
            if handler.role == unpacker::Role::Paste {
                crate::message::semsg_fmt(
                    c"paste: %s",
                    &[crate::message::FormatArg::from_ptr(err.message)],
                );
                clear_error(&mut *err);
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
    let channels = [ch];
    let mut buffer = RpcBuffer::new(&channels);
    let has_err = err.kind != -1;
    let mut prefix = [0u8; 17];
    let prefix_len =
        encode_response_prefix(response, has_err.then_some(err.kind as i64), &mut prefix);
    packer::pack_raw(&prefix[..prefix_len], &mut buffer);
    if has_err {
        let text = opt_cstr(err.message).map_or(&[][..], CStr::to_bytes);
        packer::pack_str(text, &mut buffer);
        packer::pack_raw(&[0xc0], &mut buffer);
    } else {
        packer::pack(result, &mut buffer);
    }
    buffer.send();
}
/// The text that the client on `channel_id` gave for `key` in `nvim_set_client_info()`.
pub(crate) fn client_text(channel_id: u64, key: &[u8]) -> Option<HeapText> {
    // SAFETY: `find` gives null or a live channel.
    let live = unsafe { LiveChannel::from_raw(channel::find(channel_id)) }?;
    live.with(|c| {
        let text = |info: &Dict| info_text(info, key).map(HeapText::copy_of);
        c.is_rpc.then(|| c.rpc.with_info(text))?
    })
}
pub(crate) fn set_info(channel_id: u64, info: ApiOwned<Dict>) {
    let ch = find(channel_id);
    let kind = info_text(info.get(), b"type").map_or(0, client_type_from_bytes);
    // SAFETY: `find` gives null or a live channel.
    let live = unsafe { LiveChannel::from_raw(ch) }.unwrap_or_else(|| std::process::abort());
    let old = live.with(|c| c.rpc.info.replace(info));
    drop(old);
    live.with(|c| c.rpc.client.set(kind));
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

        assert_eq!(request_header_bytes(1), [0x94, 0]);
        assert_eq!(request_header_bytes(0), [0x93, 2]);

        assert_eq!(close_error_log_level(retired::UV_EPIPE), 2);
        assert_eq!(close_error_log_level(retired::UV_EPIPE - 1), 4);

        let state = State::empty();
        assert!(state.find_frame(1).is_none());
        let pending = Rc::new(Frame::pending(7));
        state.with_frames(|f| f.push(Rc::clone(&pending)));
        assert_eq!(state.find_frame(7).map(|f| f.request), Some(7));
        state.with_frames(|f| f.pop());
        assert!(state.find_frame(7).is_none());
        assert_eq!(pending.request, 7);
        assert!(!pending.returned.get());
        assert!(!pending.errored.get());
        assert!(pending.memory.take().is_empty());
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
    fn dispatch_classifications() {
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
    fn an_error_response_is_a_text_or_a_kind_and_a_text() {
        let info = ApiOwned::<Dict>::pair(b"type", text(b"boom"));
        assert_eq!(info_text(info.get(), b"type"), Some(&b"boom"[..]));
        assert_eq!(info_text(info.get(), b"name"), None);
        let number = ApiOwned::<Dict>::pair(b"type", OwnedObject::copy_of(&integer(1)));
        assert_eq!(info_text(number.get(), b"type"), None);

        let message = text(b"boom");
        assert_eq!(response_error(message.get()), (0, &b"boom"[..]));
        let list = |kind| {
            let items = [integer(kind), *message.get()];
            OwnedObject::copy_of(&crate::script::api_build::arena_array_of(None, &items).into())
        };
        assert_eq!(response_error(list(1).get()), (1, &b"boom"[..]));
        assert_eq!(response_error(list(2).get()), (0, &b"unknown error"[..]));
        assert_eq!(response_error(&integer(3)), (0, &b"unknown error"[..]));
    }

    fn text(bytes: &[u8]) -> OwnedObject {
        let borrowed = String {
            data: bytes.as_ptr().cast_mut(),
            size: bytes.len(),
        };
        OwnedObject::copy_of(&obj_string(borrowed))
    }
}
