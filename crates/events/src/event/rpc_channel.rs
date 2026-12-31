//! RPC channel ownership, request scheduling and transport serialization.
//! What handles a message can close the channel and can run the event loop: the state of a channel
//! is in cells, and nothing is borrowed from it meanwhile.
use super::{
    channel, loop_state, multiqueue,
    packer::{self, Sink},
    proc, stream,
    unpacker::{self, NoMessage, Unpacker},
};
use crate::runtime_rs::uv::error::UvError;
#[cfg(test)]
use crate::script::api_own::OwnedObject;
use crate::script::api_own::{ApiOwned, OwnedError, set_error};
use crate::script::api_value::{ApiValue, array_items, dict_pairs, text_bytes, text_or_null};
use crate::upcalls_l5_input::reovim_upcall_l5i_os_input_blocking as input_blocking;
use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_direct_remote_ui_disconnect as direct_ui_disconnect,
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
    ffi::CStr,
    fmt::{self, Write},
    ptr,
};
use std::rc::Rc;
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
struct Request {
    notification: bool,
    channel: Rc<Channel>,
    handler: unpacker::Handler,
    args: Array,
    request: u32,
    arena: Arena,
}
use crate::value::abi_types::ChannelKind;
use channel::{Channel, ClosePart};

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
    kind: ChannelKind,
    detach: bool,
    is_ui_channel: bool,
    ui_reattached: bool,
    ui_error_exit: i32,
) -> bool {
    if is_ui_channel {
        !(ui_reattached || (kind == ChannelKind::Job && ui_error_exit < 0))
    } else {
        kind == ChannelKind::Stdio && !detach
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
pub(super) fn start(ch: &Rc<Channel>) {
    ch.incref();
    ch.set_rpc();
    ch.rpc.next_request.set(1);
    if let Some(out) = ch.outstream() {
        let ch = Rc::clone(ch);
        out.start(Some(Rc::new(move |bytes: &[u8], eof| {
            receive(&ch, bytes, eof)
        })));
    }
}
pub(crate) fn send_event(channel_id: u64, method: Option<&CStr>, args: &mut [Object]) -> bool {
    if channel_id == 0 {
        broadcast(method, args);
        return true;
    }
    let Some(ch) = channel::find_open_rpc(channel_id) else {
        return false;
    };
    serialize_request(&[ch], 0, method, args);
    true
}
/// [`send_event`] with arguments of this process.
pub(crate) fn notify(channel_id: u64, method: &CStr, args: &[packer::Item<'_>]) -> bool {
    let (one, all);
    let channels: &[Rc<Channel>] = if channel_id == 0 {
        all = channel::snapshot_rpc();
        &all
    } else {
        let Some(ch) = channel::find_open_rpc(channel_id) else {
            return false;
        };
        one = [ch];
        &one
    };
    if !channels.is_empty() {
        let mut buffer = request_buffer(channels, 0, Some(method));
        packer::pack_items(args, &mut buffer);
        buffer.send();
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
    method: Option<&CStr>,
    args: &mut [Object],
    memory: &mut Arena,
    err: &mut Error,
) -> Object {
    let Some(ch) = channel::find_open_rpc(channel_id) else {
        invalid(err, channel_id);
        return EMPTY;
    };
    ch.incref();
    // Zero denotes a notification on the wire, never a synchronous request.
    let (request, next) = next_request_id(ch.rpc.next_request.get());
    ch.rpc.next_request.set(next);
    serialize_request(core::slice::from_ref(&ch), request, method, args);
    let frame = Rc::new(Frame::pending(request));
    ch.rpc.with_frames(|f| f.push(Rc::clone(&frame)));
    while !frame.returned.get() && !ch.rpc.closed.get() {
        if !loop_state::run_waiting(ch.events) {
            loop_state::poll_main_loop(-1);
        }
    }
    ch.rpc.with_frames(|f| f.pop());
    if !frame.returned.get() {
        invalid(err, channel_id);
        channel::decref(&ch);
        return EMPTY;
    }
    let errored = frame.errored.get();
    let result = frame.result.get();
    if errored {
        let (kind, message) = response_error(&result);
        set_error(err, kind, message);
        drop(frame.memory.take());
    }
    channel::decref(&ch);
    *memory = frame.memory.take();
    if errored { EMPTY } else { result }
}
/// Takes what the stream of the channel read, and says how much of it is used up.
fn receive(ch: &Rc<Channel>, bytes: &[u8], eof: bool) -> usize {
    if ch.rpc.closed.get() {
        return bytes.len();
    }
    ch.incref();
    let mut unread = bytes;
    let valid = bytes.is_empty() || parse(ch, &mut unread);
    let consumed = if valid { bytes.len() - unread.len() } else { 0 };
    if eof && !ch.rpc.closed.get() {
        let mut msg = Message::new();
        let _ = write!(msg, "ch {} was closed by the peer", ch.id());
        close_error(ch, Some(msg.as_cstr()), 2);
    }
    channel::decref(ch);
    consumed
}
/// Handles the messages in `input`, which moves over them. False says that the bytes are no messages.
fn parse(ch: &Rc<Channel>, input: &mut &[u8]) -> bool {
    loop {
        if ch.rpc.closed.get() {
            return true;
        }
        // Handling a message may run the event loop, and with it this function: the unpacker is back by then.
        let mut unpacker = ch.rpc.unpacker.take().unwrap_or_default();
        let message = unpacker.next_message(input);
        ch.rpc.unpacker.set(Some(unpacker));
        match message {
            Ok(message) => {
                if !handle(ch, message) {
                    return true;
                }
            }
            Err(NoMessage::Incomplete) => return true,
            Err(NoMessage::Invalid(error)) => {
                close_error(ch, error.message(), 2);
                return false;
            }
        }
    }
}
/// Handles a message. False says that the channel closes for it.
fn handle(ch: &Rc<Channel>, message: unpacker::Message) -> bool {
    use unpacker::Message as Got;
    match message {
        Got::Line(line) => {
            if reovim_base::editor_globals::ui_client_attached() {
                ui_client_event_raw_line(&line);
            }
            if let Some(mut unpacker) = ch.rpc.unpacker.take() {
                unpacker.reuse_line(line);
                ch.rpc.unpacker.set(Some(unpacker));
            }
        }
        Got::Redraw { event, args, arena } => {
            if reovim_base::editor_globals::ui_client_attached()
                && let Some(ApiValue::Array(args)) = ApiValue::decode(&args)
                && let Some(callback) = event.function
            {
                callback(*args);
            }
            drop(arena);
        }
        Got::Response {
            request,
            errored,
            result,
            arena,
        } => {
            let client = ch.rpc.client.get();
            let frame = if client == ClientType::MsgpackRpc as i32 {
                ch.rpc.find_frame(request)
            } else {
                ch.rpc.with_frames(|f| f.last().cloned())
            };
            let Some(frame) = frame.filter(|f| f.request == request) else {
                let mut msg = Message::new();
                let _ = write!(
                    msg,
                    "ch {} (type={}) returned a response with an unknown request id {request}. Ensure the client is properly synchronized",
                    ch.id(),
                    client as u32,
                );
                close_error(ch, Some(msg.as_cstr()), 4);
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
                close_error(ch, Some(c"msgpack-rpc request args must be an array"), 4);
                return false;
            };
            if handler.function.is_none() {
                send_error(ch, handler, notification, request, error.message());
                return true;
            }
            dispatch(Request {
                notification,
                channel: Rc::clone(ch),
                handler,
                args: *args,
                request,
                arena,
            });
        }
    }
    true
}
/// The editor can be waiting for this one, and runs nothing else meanwhile.
fn is_clipboard_answer(request: &Request) -> bool {
    request.handler.role == unpacker::Role::TermEvent
        && matches!(
            array_items(&request.args).first().and_then(ApiValue::decode),
            Some(ApiValue::String(event)) if text_bytes(event) == b"clipboard"
        )
}
fn dispatch(request: Request) {
    let handler = request.handler;
    let events = request.channel.events;
    // The request has a reference of its own.
    request.channel.incref();
    if handler.role == unpacker::Role::InputMouse {
        reovim_base::clipboard_screens::typed_at(request.channel.id());
    }
    let route = classify_dispatch(
        handler.fast || is_clipboard_answer(&request),
        handler.role == unpacker::Role::GetMode,
        input_blocking(),
        handler.role == unpacker::Role::ResizeUi,
    );
    let event = move || request_event(request);
    match route {
        DispatchRoute::BeforeBlocking => channel::enqueue(loop_state::before_blocking(), event),
        DispatchRoute::Immediate => event(),
        DispatchRoute::ResizeOneshot => {
            if let (Some(events), Some(resize)) = (events, loop_state::resize_events()) {
                multiqueue::put_once([events, resize], event);
            }
        }
        DispatchRoute::ChannelEvents => channel::enqueue(events, event),
    }
}
fn request_event(mut e: Request) {
    let ch = e.channel;
    let handler = e.handler;
    let mut err = OwnedError::default();
    if !ch.rpc.closed.get() {
        let function = handler.function.expect("validated handler");
        let mut reply = function(ch.id(), &e.args, &mut e.arena, err.slot());
        if !e.notification || err.has_error() {
            serialize_response(
                &ch,
                handler,
                e.notification,
                e.request,
                &mut err,
                reply.as_object_mut(),
            );
        }
    }
    drop(e.arena);
    channel::decref(&ch);
}
pub(crate) fn write_raw(channel_id: u64, bytes: Rc<Vec<u8>>) -> bool {
    channel::find_open_rpc(channel_id).is_some_and(|ch| channel_write(&ch, bytes))
}
/// `UV_UNKNOWN`, for a write to a stream that is gone.
const UV_UNKNOWN: i32 = -4094;
fn channel_write(ch: &Rc<Channel>, bytes: Rc<Vec<u8>>) -> bool {
    if ch.rpc.closed.get() {
        return false;
    }
    if ch.kind == ChannelKind::Internal {
        ch.incref();
        let to = Rc::clone(ch);
        multiqueue::put_or_run(ch.events, move || internal_read(&to, &bytes));
        return true;
    }
    let err = ch
        .instream()
        .filter(|&s| !stream::is_closed(Some(s)))
        .map_or(UV_UNKNOWN, |stream| stream.write_now(bytes));
    if err != 0 {
        let mut msg = Message::new();
        let _ = write!(msg, "ch {}: stream write failed: ", ch.id());
        msg.append(UvError(err).text().to_bytes());
        msg.append(b". RPC canceled; closing channel");
        close_error(ch, Some(msg.as_cstr()), close_error_log_level(err));
    }
    err == 0
}
/// Reads what was written to an internal channel, and gives the reference of the write back.
fn internal_read(ch: &Rc<Channel>, bytes: &[u8]) {
    let mut unread = bytes;
    parse(ch, &mut unread);
    if !unread.is_empty() && !ch.rpc.closed.get() {
        close_error(ch, Some(c"internal channel: internal error"), 4);
    }
    channel::decref(ch);
}
fn send_error(
    ch: &Rc<Channel>,
    handler: unpacker::Handler,
    notification: bool,
    request: u32,
    message: Option<&CStr>,
) {
    let mut err = OwnedError::default();
    set_error(err.slot(), 0, message.map_or(&[], CStr::to_bytes));
    let mut result = EMPTY;
    serialize_response(ch, handler, notification, request, &mut err, &mut result);
}
fn broadcast(name: Option<&CStr>, args: &mut [Object]) {
    let rpc_channels = channel::snapshot_rpc();
    if !rpc_channels.is_empty() {
        serialize_request(&rpc_channels, 0, name, args);
    }
}
pub(super) fn close(ch: &Rc<Channel>) {
    if !ch.rpc.closed.replace(true) {
        let ch = Rc::clone(ch);
        loop_state::queue_fast(move || close_event(&ch));
    }
}
/// Gives the reference of the RPC side back, and ends the editor when it lived for this channel.
fn close_event(ch: &Rc<Channel>) {
    let ch_id = ch.id();
    channel::decref(ch);
    direct_ui_disconnect(ch_id, None, false);
    let ui_chan = reovim_base::editor_globals::ui_client_channel_id();
    let is_ui = ui_chan != 0 && ch_id == ui_chan;
    if is_ui {
        ui_client_attach_to_restarted_server();
    }
    let ui_reattached = is_ui && reovim_base::editor_globals::ui_client_channel_id() != ch_id;
    if should_exit_on_close(
        ch.kind,
        ch.detach.get(),
        is_ui,
        ui_reattached,
        reovim_base::editor_globals::ui_client_error_exit(),
    ) {
        proc::exit_on_closed_native(0);
    }
}
pub(super) fn free(ch: &Channel) {
    let unpacker = ch.rpc.unpacker.take();
    let frames = ch.rpc.frames.take();
    let info = ch.rpc.info.take();
    drop((unpacker, frames, info));
}
fn close_error(ch: &Rc<Channel>, message: Option<&CStr>, level: i32) {
    let frames = ch.rpc.with_frames(|f| f.clone());
    let text = message.map_or(&[][..], CStr::to_bytes);
    for frame in frames.iter().filter(|frame| !frame.returned.get()) {
        let mut arena = Arena::new();
        let result = String {
            data: arena.text(text),
            size: text.len(),
        };
        frame.complete(true, obj_string(result), arena);
    }
    let _ = channel::close(ch.id(), ClosePart::Rpc as i32);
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
    channels: &'a [Rc<Channel>],
    bytes: Vec<u8>,
}
impl<'a> RpcBuffer<'a> {
    fn new(channels: &'a [Rc<Channel>]) -> Self {
        let buffer = Self {
            channels,
            bytes: Vec::new(),
        };
        buffer.finish_events();
        buffer
    }
    /// The UI on a channel may have sent a part of an event: its rest goes first.
    fn finish_events(&self) {
        for ch in self.channels {
            reovim_upcall_l6a_reovim_api_direct_remote_ui_flush_pending_data(ch.id());
        }
    }
    fn send(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let bytes = Rc::new(core::mem::take(&mut self.bytes));
        for ch in self.channels {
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
/// The start of a request: all but its arguments.
fn request_buffer<'a>(
    chans: &'a [Rc<Channel>],
    request: u32,
    method: Option<&CStr>,
) -> RpcBuffer<'a> {
    let mut buffer = RpcBuffer::new(chans);
    let mut prefix = [0u8; 7];
    let prefix_len = encode_request_prefix(request, &mut prefix);
    packer::pack_raw(&prefix[..prefix_len], &mut buffer);
    packer::pack_str(method.map_or(&[], CStr::to_bytes), &mut buffer);
    buffer
}
fn serialize_request(
    chans: &[Rc<Channel>],
    request: u32,
    method: Option<&CStr>,
    args: &mut [Object],
) {
    let mut buffer = request_buffer(chans, request, method);
    packer::pack_object_slice(args, &mut buffer);
    buffer.send();
}
fn serialize_response(
    ch: &Rc<Channel>,
    handler: unpacker::Handler,
    notification: bool,
    response: u32,
    err: &mut OwnedError,
    result: &mut Object,
) {
    if err.has_error() && notification {
        if handler.role == unpacker::Role::Paste {
            crate::message::semsg_fmt(c"paste: %s", &[err.message().into()]);
            *err = OwnedError::default();
        } else {
            let err_msg = err.message();
            let mut items = [integer(err.kind() as i64), obj_string(string(err_msg))];
            serialize_request(
                core::slice::from_ref(ch),
                0,
                Some(c"nvim_error_event"),
                &mut items,
            );
        }
        return;
    }
    let mut buffer = RpcBuffer::new(core::slice::from_ref(ch));
    let has_err = err.has_error();
    let mut prefix = [0u8; 17];
    let prefix_len =
        encode_response_prefix(response, has_err.then_some(err.kind() as i64), &mut prefix);
    packer::pack_raw(&prefix[..prefix_len], &mut buffer);
    if has_err {
        let text = err.message().map_or(&[][..], CStr::to_bytes);
        packer::pack_str(text, &mut buffer);
        packer::pack_raw(&[0xc0], &mut buffer);
    } else {
        packer::pack(result, &mut buffer);
    }
    buffer.send();
}
/// The text that the client on `channel_id` gave for `key` in `nvim_set_client_info()`.
pub(crate) fn client_text(channel_id: u64, key: &[u8]) -> Option<HeapText> {
    let ch = channel::find(channel_id).filter(|ch| ch.is_rpc())?;
    let text = |info: &Dict| info_text(info, key).map(HeapText::copy_of);
    ch.rpc.with_info(text)
}
pub(crate) fn set_info(channel_id: u64, info: ApiOwned<Dict>) -> Result<(), &'static CStr> {
    let Some(ch) = channel::find_open_rpc(channel_id) else {
        return Err(reovim_base::errors::E_INVCHAN);
    };
    let kind = info_text(info.get(), b"type").map_or(0, client_type_from_bytes);
    let old = ch.rpc.info.replace(info);
    drop(old);
    ch.rpc.client.set(kind);
    channel::info_changed(&ch, false);
    Ok(())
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
        assert!(should_exit_on_close(
            ChannelKind::Socket,
            false,
            true,
            false,
            0
        ));
        assert!(!should_exit_on_close(
            ChannelKind::Socket,
            false,
            true,
            true,
            0
        ));
        assert!(!should_exit_on_close(
            ChannelKind::Job,
            false,
            true,
            false,
            -1
        ));
        assert!(should_exit_on_close(
            ChannelKind::Job,
            false,
            true,
            false,
            0
        ));
        // Non-UI stdio channel exits unless detached
        assert!(should_exit_on_close(
            ChannelKind::Stdio,
            false,
            false,
            false,
            0
        ));
        assert!(!should_exit_on_close(
            ChannelKind::Stdio,
            true,
            false,
            false,
            0
        ));
        // Non-UI socket/proc does not exit
        assert!(!should_exit_on_close(
            ChannelKind::Socket,
            false,
            false,
            false,
            0
        ));
        assert!(!should_exit_on_close(
            ChannelKind::Job,
            false,
            false,
            false,
            0
        ));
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

    #[test]
    fn set_info_returns_invalid_channel_error_when_missing() {
        let info = ApiOwned::<Dict>::pair(b"type", text(b"ui"));
        assert_eq!(set_info(999_991, info), Err(reovim_base::errors::E_INVCHAN));
    }

    #[test]
    fn receive_drains_bytes_once_channel_is_closed() {
        let ch = channel::test_socket_channel(999_992);
        ch.rpc.closed.set(true);
        let payload = [0xc1u8, 0x94, 0x00];
        assert_eq!(receive(&ch, &payload, true), payload.len());
    }
}
