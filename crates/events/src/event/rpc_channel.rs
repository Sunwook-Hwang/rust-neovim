//! RPC channel ownership, request scheduling and transport serialization.
//! Raw field reads are deliberate: dispatch, queue insertion and UI callbacks may reenter.
use super::{
    channel,
    loop_state::{read, write},
    multiqueue as q, packer, proc, rstream, unpacker, wstream,
};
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
        reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xrealloc,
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
unsafe fn state(ch: Channel) -> *mut State {
    // SAFETY: `ch` is a live `Channel` allocation; `CHANNEL_RPC` is the verified `rpc` field offset.
    unsafe { ch.byte_add(retired::CHANNEL_RPC).cast() }
}
unsafe fn id(ch: Channel) -> u64 {
    // SAFETY: `ch` is a live `Channel` allocation; `CHANNEL_ID` is the verified `id` field offset.
    unsafe { read(ch, retired::CHANNEL_ID) }
}
unsafe fn text<'a>(p: *const u8) -> &'a [u8] {
    // SAFETY: Caller guarantees `p` is a valid NUL-terminated C string.
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
unsafe fn string(p: *const u8) -> String {
    // SAFETY: `p` is either null or a valid NUL-terminated C string.
    unsafe {
        String {
            data: p.cast_mut(),
            size: if p.is_null() { 0 } else { text(p).len() },
        }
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
unsafe fn find(channel_id: u64) -> Channel {
    // SAFETY: Main thread; checks registered channel table and RPC state.
    unsafe {
        let ch = channel::find(channel_id);
        if ch.is_null() || !read::<bool>(ch, retired::CHANNEL_IS_RPC) || (*state(ch)).closed {
            ptr::null_mut()
        } else {
            ch
        }
    }
}
unsafe fn instream(ch: Channel) -> *mut c_void {
    // SAFETY: `ch` is a live `Channel` with a valid streamtype (0, 1, or 2).
    unsafe {
        let off = instream_offset(read::<i32>(ch, retired::CHANNEL_STREAMTYPE))
            .unwrap_or_else(|| std::process::abort());
        ch.byte_add(off)
    }
}
unsafe fn outstream(ch: Channel) -> *mut c_void {
    // SAFETY: `ch` is a live `Channel` with a valid streamtype (0, 1, or 2).
    unsafe {
        let off = outstream_offset(read::<i32>(ch, retired::CHANNEL_STREAMTYPE))
            .unwrap_or_else(|| std::process::abort());
        ch.byte_add(off)
    }
}
unsafe fn enqueue(
    queue: *mut q::Queue,
    cb: unsafe extern "C" fn(*mut *mut c_void),
    a: *mut c_void,
    b: *mut c_void,
) {
    // SAFETY: `queue` is a live `MultiQueue` and `cb` expects `(a, b)` in `argv[0..2]`.
    unsafe {
        let mut event = q::Event {
            handler: Some(cb),
            argv: [ptr::null_mut(); 10],
        };
        event.argv[0] = a;
        event.argv[1] = b;
        q::reovim_multiqueue_put_event(queue, event)
    }
}
pub(crate) unsafe fn init() {
    // SAFETY: Editor startup on main thread; creates child queue from `main_loop.events`.
    unsafe { *retired::before_blocking() = q::reovim_multiqueue_new_child(*retired::events()) }
}
pub(crate) unsafe fn start(ch: Channel) {
    // SAFETY: `ch` is a newly created `Channel` transitioning to RPC mode.
    unsafe {
        channel::incref(ch);
        write(ch, retired::CHANNEL_IS_RPC, true);
        let rpc = state(ch);
        (*rpc).closed = false;
        (*rpc).unpacker = reovim_xcalloc(1, mem::size_of::<unpacker::Unpacker>()).cast();
        unpacker::reovim_unpacker_init((*rpc).unpacker);
        (*rpc).next_request = 1;
        (*rpc).info = EMPTY_DICT;
        (*rpc).frames = Frames {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if read::<i32>(ch, retired::CHANNEL_STREAMTYPE) != 4 {
            let out = outstream(ch);
            rstream::reovim_event_rstream_rstream_start(out, Some(receive), ch);
        }
    }
}
pub(crate) unsafe fn send_event(channel_id: u64, name: *const u8, args: Array) -> bool {
    // SAFETY: `name` is a valid NUL-terminated C string and `args` follows the C API `Array` contract.
    unsafe {
        let ch = if channel_id != 0 {
            find(channel_id)
        } else {
            ptr::null_mut()
        };
        if channel_id != 0 && ch.is_null() {
            return false;
        }
        if ch.is_null() {
            broadcast(name, args)
        } else {
            let mut channel = ch;
            serialize_request(&mut channel, 1, 0, name, args)
        }
        true
    }
}
unsafe fn invalid(err: *mut Error, channel_id: u64) {
    let mut msg = Message::new();
    let _ = write!(msg, "Invalid channel: {channel_id}");
    // SAFETY: `err` is a valid `ApiError*` and `msg.bytes` is NUL-terminated.
    unsafe {
        reovim_upcall_l6a_reovim_api_indirect_reovim_rpc_error(err.cast(), 0, msg.bytes.as_ptr());
    }
}
pub(crate) unsafe fn send_call(
    channel_id: u64,
    name: *const u8,
    args: Array,
    memory: *mut *mut Block,
    err: *mut Error,
) -> Object {
    // SAFETY: Caller obeys the Neovim `rpc_send_call` C ABI on the main thread.
    unsafe {
        let ch = find(channel_id);
        if ch.is_null() {
            invalid(err, channel_id);
            return EMPTY;
        }
        channel::incref(ch);
        let rpc = state(ch);
        // Zero denotes a notification on the wire, never a synchronous request.
        let (request, next) = next_request_id((*rpc).next_request);
        (*rpc).next_request = next;
        let mut channel = ch;
        serialize_request(&mut channel, 1, request, name, args);
        let mut frame = Frame {
            request,
            returned: false,
            errored: false,
            result: EMPTY,
            memory: ptr::null_mut(),
        };
        let stack = ptr::addr_of_mut!((*rpc).frames);
        if (*stack).size == (*stack).capacity {
            let n = next_frame_capacity((*stack).capacity);
            (*stack).items =
                reovim_xrealloc((*stack).items.cast(), n * mem::size_of::<*mut Frame>()).cast();
            (*stack).capacity = n;
        }
        let frame_ptr = ptr::addr_of_mut!(frame);
        (*stack).items.add((*stack).size).write(frame_ptr);
        (*stack).size += 1;
        loop {
            if (*frame_ptr).returned || (*rpc).closed {
                break;
            }
            let events = read::<*mut q::Queue>(ch, retired::CHANNEL_EVENTS);
            if !events.is_null() && !q::reovim_multiqueue_empty(events) {
                q::reovim_multiqueue_process_events(events);
            } else {
                super::loop_state::reovim_event_loop_loop_poll_events(retired::main_loop_ptr(), -1);
            }
        }
        (*stack).size -= 1;
        if !frame.returned {
            invalid(err, channel_id);
            channel::decref(ch);
            return EMPTY;
        }
        if frame.errored {
            let mut kind = 0;
            let mut message = c"unknown error".as_ptr().cast();
            if frame.result.kind == 4 {
                message = frame.result.data.string.data;
            } else if frame.result.kind == 5 {
                let a = frame.result.data.array;
                if a.size == 2
                    && (*a.items).kind == 2
                    && matches!((*a.items).data.integer, 0 | 1)
                    && (*a.items.add(1)).kind == 4
                {
                    kind = (*a.items).data.integer as i32;
                    message = (*a.items.add(1)).data.string.data;
                }
            }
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
            let p = (*state(ch)).unpacker;
            (*p).data = buf;
            (*p).size = count;
            parse(ch);
            if (*p).state >= 0 {
                consumed = count - (*p).size;
            }
        }
        if eof {
            let mut msg = Message::new();
            let _ = write!(msg, "ch {} was closed by the peer", id(ch));
            close_error(ch, msg.bytes.as_ptr(), 2);
        }
        channel::decref(ch);
        consumed
    }
}
unsafe fn find_frame(rpc: *mut State, request: u32) -> *mut Frame {
    // SAFETY: `rpc` is a live `State` whose `frames.items` has `frames.size` valid `Frame*` entries.
    unsafe {
        let stack = &(*rpc).frames;
        for i in (0..stack.size).rev() {
            let f = *stack.items.add(i);
            if (*f).request == request {
                return f;
            }
        }
        ptr::null_mut()
    }
}
unsafe fn parse(ch: Channel) {
    // SAFETY: `ch` is a live RPC `Channel` with an initialized unpacker.
    unsafe {
        let p = (*state(ch)).unpacker;
        while unpacker::reovim_unpacker_advance(p) {
            if (*p).kind == 3 {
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
            } else if (*p).kind == 1 {
                let rpc = state(ch);
                let frame = if (*rpc).client == 5 {
                    find_frame(rpc, (*p).request)
                } else if (*rpc).frames.size > 0 {
                    *(*rpc).frames.items.add((*rpc).frames.size - 1)
                } else {
                    ptr::null_mut()
                };
                if frame.is_null() || (*p).request != (*frame).request {
                    let mut msg = Message::new();
                    let _ = write!(
                        msg,
                        "ch {} (type={}) returned a response with an unknown request id {}. Ensure the client is properly synchronized",
                        id(ch),
                        (*rpc).client as u32,
                        (*p).request
                    );
                    close_error(ch, msg.bytes.as_ptr(), 4);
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
            } else {
                if (*p).result.kind != 5 {
                    close_error(
                        ch,
                        c"msgpack-rpc request args must be an array".as_ptr().cast(),
                        4,
                    );
                    return;
                }
                handle(ch, p, (*p).result.data.array);
            }
        }
        if (*p).state < 0 {
            close_error(ch, (*p).unpack_error.message, 2);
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
unsafe fn handle(ch: Channel, p: *mut unpacker::Unpacker, args: Array) {
    // SAFETY: `ch` is a live RPC `Channel` and `p` holds a parsed request or notification.
    unsafe {
        assert!(matches!((*p).kind, 0 | 2));
        if (*p).handler.function.is_none() {
            send_error(
                ch,
                (*p).handler,
                (*p).kind,
                (*p).request,
                (*p).unpack_error.message,
            );
            reovim_api_api_clear_error_native(ptr::addr_of_mut!((*p).unpack_error));
            reovim_arena_mem_free(reovim_arena_finish(ptr::addr_of_mut!((*p).arena)));
            return;
        }
        let event = reovim_xmalloc(mem::size_of::<Request>()).cast::<Request>();
        event.write(Request {
            kind: (*p).kind,
            channel: ch,
            handler: (*p).handler,
            args,
            request: (*p).request,
            arena: ptr::read(ptr::addr_of!((*p).arena)),
        });
        (*p).arena = arena();
        channel::incref(ch);
        if (*p).handler.fast {
            if same(
                (*p).handler.function,
                reovim_upcall_l6a_handle_nvim_get_mode(),
            ) && !input_blocking()
            {
                enqueue(
                    *retired::before_blocking(),
                    request_event,
                    event.cast(),
                    ptr::null_mut(),
                );
            } else {
                let mut argv = event.cast();
                request_event(&mut argv);
            }
        } else if same(
            (*p).handler.function,
            reovim_upcall_l6a_handle_nvim_ui_try_resize(),
        ) {
            let mut ev = q::Event {
                handler: Some(request_event),
                argv: [ptr::null_mut(); 10],
            };
            ev.argv[0] = event.cast();
            let once = q::reovim_event_create_oneshot(ev, 2);
            q::reovim_multiqueue_put_event(read(ch, retired::CHANNEL_EVENTS), once);
            q::reovim_multiqueue_put_event(*retired::resize_events_ptr(), once);
        } else {
            enqueue(
                read(ch, retired::CHANNEL_EVENTS),
                request_event,
                event.cast(),
                ptr::null_mut(),
            );
        }
    }
}
unsafe extern "C" fn request_event(argv: *mut *mut c_void) {
    // SAFETY: Queued by `handle` with `argv[0]` owning a heap-allocated `Request`.
    unsafe {
        let e = (*argv).cast::<Request>();
        let ch = (*e).channel;
        let handler = (*e).handler;
        let mut err = error();
        if !(*state(ch)).closed {
            let mut result = handler.function.expect("validated handler")(
                id(ch),
                (*e).args,
                ptr::addr_of_mut!((*e).arena),
                &mut err,
            );
            if (*e).kind == 0 || err.kind != -1 {
                serialize_response(ch, handler, (*e).kind, (*e).request, &mut err, &mut result);
            }
            if handler.allocated {
                reovim_api_api_free_object_native(result);
            }
        }
        reovim_arena_mem_free(reovim_arena_finish(ptr::addr_of_mut!((*e).arena)));
        channel::decref(ch);
        reovim_xfree(e.cast());
        reovim_api_api_clear_error_native(&mut err);
    }
}
pub(crate) unsafe fn write_raw(channel_id: u64, buffer: *mut wstream::Buffer) -> bool {
    // SAFETY: Transfers ownership of `buffer` to the channel or releases it if channel is gone.
    unsafe {
        let ch = find(channel_id);
        if ch.is_null() {
            wstream::reovim_event_wstream_wstream_release_wbuffer(buffer);
            false
        } else {
            channel_write(ch, buffer)
        }
    }
}
unsafe fn channel_write(ch: Channel, buffer: *mut wstream::Buffer) -> bool {
    // SAFETY: `ch` is a live RPC `Channel` and `buffer` is an owned `WBuffer`.
    unsafe {
        if (*state(ch)).closed {
            wstream::reovim_event_wstream_wstream_release_wbuffer(buffer);
            return false;
        }
        let err = if read::<i32>(ch, retired::CHANNEL_STREAMTYPE) == 4 {
            channel::incref(ch);
            let events = read::<*mut q::Queue>(ch, retired::CHANNEL_EVENTS);
            if events.is_null() {
                let mut argv = [ch, buffer.cast()];
                internal_read(argv.as_mut_ptr());
            } else {
                enqueue(events, internal_read, ch, buffer.cast());
            }
            0
        } else {
            wstream::reovim_event_wstream_wstream_write_try(instream(ch), buffer)
        };
        if err != 0 {
            let mut msg = Message::new();
            let _ = write!(msg, "ch {}: stream write failed: ", id(ch));
            msg.append(text(UvError(err).message_ptr()));
            msg.append(b". RPC canceled; closing channel");
            close_error(ch, msg.bytes.as_ptr(), close_error_log_level(err));
        }
        err == 0
    }
}
unsafe extern "C" fn internal_read(argv: *mut *mut c_void) {
    // SAFETY: Queued by `channel_write` with `argv[0] = ch` (refcounted) and `argv[1] = WBuffer*`.
    unsafe {
        let ch = *argv;
        let buffer = (*argv.add(1)).cast::<wstream::Buffer>();
        let p = (*state(ch)).unpacker;
        (*p).data = (*buffer).data.cast();
        (*p).size = (*buffer).size;
        parse(ch);
        if (*p).size > 0 && !(*state(ch)).closed {
            close_error(ch, c"internal channel: internal error".as_ptr().cast(), 4);
        }
        channel::decref(ch);
        wstream::reovim_event_wstream_wstream_release_wbuffer(buffer);
    }
}
unsafe fn send_error(
    ch: Channel,
    handler: unpacker::Handler,
    kind: i32,
    request: u32,
    message: *const u8,
) {
    // SAFETY: `ch` is a live RPC `Channel` and `message` is a valid NUL-terminated C string.
    unsafe {
        let mut err = error();
        reovim_upcall_l6a_reovim_api_indirect_reovim_rpc_error((&raw mut err).cast(), 0, message);
        let mut result = EMPTY;
        serialize_response(ch, handler, kind, request, &mut err, &mut result);
        reovim_api_api_clear_error_native(&mut err);
    }
}
struct Broadcast {
    inline: [Channel; 4],
    items: *mut Channel,
    size: usize,
    capacity: usize,
}
unsafe extern "C" fn collect(ch: Channel, data: *mut c_void) {
    // SAFETY: `data` points to the stack-local `Broadcast` collector in `broadcast`.
    unsafe {
        let list = data.cast::<Broadcast>();
        if !read::<bool>(ch, retired::CHANNEL_IS_RPC) {
            return;
        }
        if (*list).size == (*list).capacity {
            let n = (*list).capacity * 2;
            if (*list).items == ptr::addr_of_mut!((*list).inline).cast() {
                let items = reovim_xmalloc(n * mem::size_of::<Channel>()).cast::<Channel>();
                ptr::copy_nonoverlapping((*list).items, items, (*list).size);
                (*list).items = items;
            } else {
                (*list).items =
                    reovim_xrealloc((*list).items.cast(), n * mem::size_of::<Channel>()).cast();
            }
            (*list).capacity = n;
        }
        (*list).items.add((*list).size).write(ch);
        (*list).size += 1;
    }
}
unsafe fn broadcast(name: *const u8, args: Array) {
    // SAFETY: Main thread; collects all RPC channels and serializes the event to them.
    unsafe {
        let mut list = Broadcast {
            inline: [ptr::null_mut(); 4],
            items: ptr::null_mut(),
            size: 0,
            capacity: 4,
        };
        list.items = list.inline.as_mut_ptr();
        channel::each(collect, ptr::addr_of_mut!(list).cast());
        if list.size > 0 {
            serialize_request(list.items, list.size, 0, name, args);
        }
        if list.items != list.inline.as_mut_ptr() {
            reovim_xfree(list.items.cast());
        }
    }
}
pub(crate) unsafe fn close(ch: Channel) {
    // SAFETY: `ch` is a live RPC `Channel` on the main thread.
    unsafe {
        let rpc = state(ch);
        if (*rpc).closed {
            return;
        }
        (*rpc).closed = true;
        enqueue(*retired::fast_events(), close_event, ch, ptr::null_mut());
    }
}
unsafe extern "C" fn close_event(argv: *mut *mut c_void) {
    // SAFETY: Queued by `close` with `argv[0]` pointing to a live refcounted RPC `Channel`.
    unsafe {
        let ch = *argv;
        assert!(!ch.is_null());
        channel::decref(ch);
        reovim_upcall_l6a_reovim_api_direct_remote_ui_disconnect(id(ch), ptr::null_mut(), false);
        let streamtype = read::<i32>(ch, retired::CHANNEL_STREAMTYPE);
        let is_ui = *retired::ui_channel() != 0 && id(ch) == *retired::ui_channel();
        if is_ui {
            ui_client_attach_to_restarted_server();
        }
        let ui_reattached = is_ui && *retired::ui_channel() != id(ch);
        if should_exit_on_close(
            streamtype,
            read::<bool>(ch, retired::CHANNEL_DETACH),
            is_ui,
            ui_reattached,
            reovim_base::editor_globals::ui_client_error_exit(),
        ) {
            proc::exit_on_closed_native(0);
        }
    }
}
pub(crate) unsafe fn free(ch: Channel) {
    // SAFETY: `ch` is an RPC `Channel` being destroyed with zero remaining references.
    unsafe {
        let rpc = state(ch);
        unpacker::reovim_unpacker_teardown((*rpc).unpacker);
        reovim_xfree((*rpc).unpacker.cast());
        reovim_xfree((*rpc).frames.items.cast());
        reovim_api_api_free_dict_native((*rpc).info);
    }
}
unsafe fn close_error(ch: Channel, message: *const u8, level: i32) {
    // SAFETY: `ch` is a live RPC `Channel` and `message` is a valid NUL-terminated C string.
    unsafe {
        let rpc = state(ch);
        for i in 0..(*rpc).frames.size {
            let frame = *(*rpc).frames.items.add(i);
            if (*frame).returned {
                continue;
            }
            (*frame).returned = true;
            (*frame).errored = true;
            let arena = ptr::addr_of_mut!((*(*rpc).unpacker).arena);
            let value = string(message);
            let data = if value.size == 0 {
                c"".as_ptr().cast_mut().cast()
            } else {
                reovim_arena_strdup(arena, message)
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
        channel::close(id(ch), 3, ptr::null_mut());
        let msg = crate::logging::cstr_lossy(message);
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

unsafe fn buffer_init(chans: *mut Channel, count: usize, buffer: *mut packer::Buffer) {
    // SAFETY: `chans` points to `count` live RPC `Channel`s and `buffer` is writable.
    unsafe {
        for i in 0..count {
            let rpc = state(*chans.add(i));
            let ui = (*rpc).ui;
            if !ui.is_null() && read::<bool>(ui, retired::REMOTE_UI_INCOMPLETE) {
                reovim_upcall_l6a_reovim_api_direct_remote_ui_flush_pending_data(ui);
            }
        }
        let block = reovim_xmalloc(RPC_WRITE_BUF_SIZE).cast::<u8>();
        buffer.write(packer::Buffer {
            start: block,
            cursor: block,
            end: block.add(RPC_WRITE_BUF_SIZE),
            data: chans.cast(),
            integer: count as i64,
            flush,
        });
    }
}
unsafe extern "C" fn free_block(data: *mut c_void) {
    // SAFETY: Wstream buffer callback frees block allocated by `reovim_xmalloc`.
    unsafe { reovim_xfree(data) }
}
unsafe fn buffer_finish(buffer: *mut packer::Buffer) {
    // SAFETY: `buffer` was initialized by `buffer_init` with `cursor >= start`.
    unsafe {
        let len = (*buffer).cursor.offset_from((*buffer).start) as usize;
        if len > 0 {
            let b = wstream::reovim_event_wstream_wstream_new_buffer(
                (*buffer).start.cast(),
                len,
                (*buffer).integer as usize,
                Some(free_block),
            );
            let chans = (*buffer).data.cast::<Channel>();
            let mut i = 0;
            while i < (*buffer).integer {
                channel_write(*chans.add(i as usize), b);
                i += 1;
            }
        } else {
            reovim_xfree((*buffer).start.cast());
        }
    }
}
unsafe extern "C" fn flush(buffer: *mut packer::Buffer) {
    // SAFETY: Packer flush callback receives the `Buffer` initialized by `buffer_init`.
    unsafe {
        buffer_finish(buffer);
        buffer_init((*buffer).data.cast(), (*buffer).integer as usize, buffer);
    }
}
unsafe fn header(buffer: *mut packer::Buffer, value: u8) {
    // SAFETY: Caller guarantees `buffer.cursor < buffer.end`.
    unsafe {
        *(*buffer).cursor = value;
        (*buffer).cursor = (*buffer).cursor.add(1);
    }
}
unsafe fn serialize_request(
    chans: *mut Channel,
    count: usize,
    request: u32,
    method: *const u8,
    args: Array,
) {
    // SAFETY: `chans` points to `count` live RPC channels; `method` is NUL-terminated.
    unsafe {
        let mut buffer = mem::MaybeUninit::uninit();
        buffer_init(chans, count, buffer.as_mut_ptr());
        let mut buffer = buffer.assume_init();
        let [h0, h1] = request_header_bytes(request);
        header(&mut buffer, h0);
        header(&mut buffer, h1);
        if request != 0 {
            packer::uint(&mut buffer.cursor, request);
        }
        packer::reovim_rpc_mpack_str(string(method), &mut buffer);
        packer::reovim_rpc_mpack_object_array(args, &mut buffer);
        buffer_finish(&mut buffer);
    }
}
unsafe fn serialize_response(
    ch: Channel,
    handler: unpacker::Handler,
    kind: i32,
    response: u32,
    err: *mut Error,
    result: *mut Object,
) {
    // SAFETY: `ch` is a live RPC `Channel`; `err` and `result` are valid pointers.
    unsafe {
        if (*err).kind != -1 && kind == 2 {
            if same(handler.function, reovim_upcall_l6a_handle_nvim_paste()) {
                crate::message::semsg_fmt(
                    c"paste: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str((*err).message)],
                );
                reovim_api_api_clear_error_native(err);
            } else {
                let mut items = [
                    Object {
                        kind: 2,
                        data: ApiData {
                            integer: (*err).kind as i64,
                        },
                    },
                    Object {
                        kind: 4,
                        data: ApiData {
                            string: string((*err).message),
                        },
                    },
                ];
                let args = Array {
                    size: 2,
                    capacity: 2,
                    items: items.as_mut_ptr(),
                };
                let mut channel = ch;
                serialize_request(
                    &mut channel,
                    1,
                    0,
                    c"nvim_error_event".as_ptr().cast(),
                    args,
                );
            }
            return;
        }
        let mut channel = ch;
        let mut buffer = mem::MaybeUninit::uninit();
        buffer_init(&mut channel, 1, buffer.as_mut_ptr());
        let mut buffer = buffer.assume_init();
        header(&mut buffer, 0x94);
        header(&mut buffer, 1);
        packer::uint(&mut buffer.cursor, response);
        if (*err).kind != -1 {
            header(&mut buffer, 0x92);
            packer::reovim_rpc_mpack_integer(&mut buffer.cursor, (*err).kind as i64);
            packer::reovim_rpc_mpack_str(string((*err).message), &mut buffer);
            header(&mut buffer, 0xc0);
        } else {
            header(&mut buffer, 0xc0);
            packer::reovim_rpc_mpack_object(result, &mut buffer);
        }
        buffer_finish(&mut buffer);
    }
}
pub(crate) unsafe fn get_info(ch: Channel, key: *const u8) -> *const u8 {
    // SAFETY: `ch` is a live `Channel` and `key` is a valid NUL-terminated C string.
    unsafe {
        if !read::<bool>(ch, retired::CHANNEL_IS_RPC) {
            return ptr::null();
        }
        let info = (*state(ch)).info;
        for i in 0..info.size {
            let item = info.items.add(i);
            if text(key) == text((*item).key.data) && (*item).value.kind == 4 {
                return (*item).value.data.string.data;
            }
        }
        ptr::null()
    }
}
pub(crate) unsafe fn set_info(channel_id: u64, info: Dict) {
    // SAFETY: Main thread; transfers ownership of `info` into the RPC channel state.
    unsafe {
        let ch = find(channel_id);
        if ch.is_null() {
            std::process::abort()
        }
        let rpc = state(ch);
        reovim_api_api_free_dict_native((*rpc).info);
        (*rpc).info = info;
        let p = get_info(ch, c"type".as_ptr().cast());
        (*rpc).client = if p.is_null() {
            0
        } else {
            client_type_from_bytes(text(p))
        };
        channel::info_changed(ch, false);
    }
}
#[cfg(feature = "exitfree")]
pub(crate) unsafe fn free_all() {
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
}
