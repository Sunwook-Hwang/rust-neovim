//! RPC channel ownership, request scheduling and transport serialization.
//! Raw field reads are deliberate: dispatch, queue insertion and UI callbacks may reenter.
use super::{
    loop_state::{read, write},
    multiqueue as q, packer, rstream, unpacker, wstream,
};
use crate::{
    allocation::{
        AllocationHost, Arena, Block, reovim_alloc_block, reovim_arena_finish,
        reovim_arena_mem_free, reovim_arena_strdup, reovim_free_block, reovim_xcalloc,
        reovim_xfree, reovim_xmalloc, reovim_xrealloc,
    },
    decoration::{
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
#[repr(C)]
pub struct Host {
    pub allocation: *const AllocationHost,
    pub packer: *const packer::Host,
    pub unpacker: *const unpacker::Host,
    pub rstream: *const super::rstream_host::Host,
    pub wstream: *const wstream::Host,
    pub events: *mut *mut q::Queue,
    pub fast_events: *mut *mut q::Queue,
    pub before_blocking: *mut *mut q::Queue,
    pub resize_events: *mut *mut q::Queue,
    pub id: usize,
    pub rpc: usize,
    pub is_rpc: usize,
    pub streamtype: usize,
    pub detach: usize,
    pub channel_events: usize,
    pub proc_in: usize,
    pub proc_out: usize,
    pub socket: usize,
    pub stdio_in: usize,
    pub stdio_out: usize,
    pub incomplete: usize,
    pub ui_attached: *const bool,
    pub ui_channel: *const u64,
    pub ui_error_exit: *const i32,
    pub get_mode: Option<unpacker::Dispatch>,
    pub resize: Option<unpacker::Dispatch>,
    pub paste: Option<unpacker::Dispatch>,
    pub find: unsafe extern "C" fn(u64) -> Channel,
    pub incref: unsafe extern "C" fn(Channel),
    pub decref: unsafe extern "C" fn(Channel),
    pub close: unsafe extern "C" fn(u64, i32, *mut *const u8) -> bool,
    pub info_changed: unsafe extern "C" fn(Channel, bool),
    pub each: unsafe extern "C" fn(unsafe extern "C" fn(Channel, *mut c_void), *mut c_void),
    pub runtime: *const super::runtime::Host,
    pub main_loop: *mut c_void,
    pub blocking: unsafe extern "C" fn() -> bool,
    pub error: unsafe extern "C" fn(*mut Error, i32, *const u8),
    pub clear_error: unsafe extern "C" fn(*mut Error),
    pub free_object: unsafe extern "C" fn(Object),
    pub free_dict: unsafe extern "C" fn(Dict),
    pub copy_dict: unsafe extern "C" fn(Dict, *mut Arena) -> Dict,
    pub raw_line: unsafe extern "C" fn(*mut unpacker::GridEvent),
    pub flush_ui: unsafe extern "C" fn(*mut c_void),
    pub disconnect_ui: unsafe extern "C" fn(u64, *mut Error, bool),
    pub restart_ui: unsafe extern "C" fn(),
    pub exit: unsafe extern "C" fn(i32),
    pub log: unsafe extern "C" fn(i32, *const u8, u64, u32, *const u8),
    pub log_read: unsafe extern "C" fn(u64, usize, *mut c_void),
    pub log_error: unsafe extern "C" fn(i32, *const u8),
    pub paste_error: unsafe extern "C" fn(*const u8),
    pub strerror: unsafe extern "C" fn(i32) -> *const u8,
    pub epipe: i32,
}
unsafe extern "C" {
    static reovim_rpc_channel_host: Host;
}
pub(crate) unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_rpc_channel_host }
}
unsafe fn state(ch: Channel, h: &Host) -> *mut State {
    unsafe { ch.byte_add(h.rpc).cast() }
}
unsafe fn id(ch: Channel, h: &Host) -> u64 {
    unsafe { read(ch, h.id) }
}
unsafe fn text<'a>(p: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
unsafe fn string(p: *const u8) -> String {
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
struct Message {
    bytes: [u8; 256],
    len: usize,
}
impl Message {
    fn new() -> Self {
        Self {
            bytes: [0; 256],
            len: 0,
        }
    }
    fn append(&mut self, bytes: &[u8]) {
        let n = bytes.len().min(255 - self.len);
        self.bytes[self.len..self.len + n].copy_from_slice(&bytes[..n]);
        self.len += n;
    }
}
impl Write for Message {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.append(s.as_bytes());
        Ok(())
    }
}
unsafe fn find(channel_id: u64, h: &Host) -> Channel {
    unsafe {
        let ch = (h.find)(channel_id);
        if ch.is_null() || !read::<bool>(ch, h.is_rpc) || (*state(ch, h)).closed {
            ptr::null_mut()
        } else {
            ch
        }
    }
}
unsafe fn instream(ch: Channel, h: &Host) -> *mut c_void {
    unsafe {
        ch.byte_add(match read::<i32>(ch, h.streamtype) {
            0 => h.proc_in,
            1 => h.socket,
            2 => h.stdio_out,
            _ => std::process::abort(),
        })
    }
}
unsafe fn outstream(ch: Channel, h: &Host) -> *mut c_void {
    unsafe {
        ch.byte_add(match read::<i32>(ch, h.streamtype) {
            0 => h.proc_out,
            1 => h.socket,
            2 => h.stdio_in,
            _ => std::process::abort(),
        })
    }
}
unsafe fn enqueue(
    queue: *mut q::Queue,
    cb: unsafe extern "C" fn(*mut *mut c_void),
    a: *mut c_void,
    b: *mut c_void,
    h: &Host,
) {
    unsafe {
        let mut event = q::Event {
            handler: Some(cb),
            argv: [ptr::null_mut(); 10],
        };
        event.argv[0] = a;
        event.argv[1] = b;
        q::reovim_multiqueue_put_event(queue, event, h.allocation)
    }
}
unsafe fn init(h: &Host) {
    unsafe { *h.before_blocking = q::reovim_multiqueue_new_child(*h.events, h.allocation) }
}
unsafe fn start(ch: Channel, h: &Host) {
    unsafe {
        (h.incref)(ch);
        write(ch, h.is_rpc, true);
        let rpc = state(ch, h);
        (*rpc).closed = false;
        (*rpc).unpacker =
            reovim_xcalloc(1, mem::size_of::<unpacker::Unpacker>(), h.allocation).cast();
        unpacker::reovim_unpacker_init((*rpc).unpacker, h.unpacker);
        (*rpc).next_request = 1;
        (*rpc).info = EMPTY_DICT;
        (*rpc).frames = Frames {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if read::<i32>(ch, h.streamtype) != 4 {
            let out = outstream(ch, h);
            (h.log)(3, ptr::null(), id(ch, h), 0, ch.cast());
            rstream::reovim_event_rstream_rstream_start(out, Some(receive_native), ch, h.rstream);
        }
    }
}
unsafe fn send_event(channel_id: u64, name: *const u8, args: Array, h: &Host) -> bool {
    unsafe {
        let ch = if channel_id != 0 {
            find(channel_id, h)
        } else {
            ptr::null_mut()
        };
        if channel_id != 0 && ch.is_null() {
            return false;
        }
        (h.log)(
            2,
            c"->".as_ptr().cast(),
            if ch.is_null() { 0 } else { id(ch, h) },
            0,
            name,
        );
        if ch.is_null() {
            broadcast(name, args, h)
        } else {
            let mut channel = ch;
            serialize_request(&mut channel, 1, 0, name, args, h)
        }
        true
    }
}
unsafe fn invalid(err: *mut Error, channel_id: u64, h: &Host) {
    unsafe {
        let mut msg = Message::new();
        let _ = write!(msg, "Invalid channel: {channel_id}");
        (h.error)(err, 0, msg.bytes.as_ptr());
    }
}
unsafe fn send_call(
    channel_id: u64,
    name: *const u8,
    args: Array,
    memory: *mut *mut Block,
    err: *mut Error,
    h: &Host,
) -> Object {
    unsafe {
        let ch = find(channel_id, h);
        if ch.is_null() {
            invalid(err, channel_id, h);
            return EMPTY;
        }
        (h.incref)(ch);
        let rpc = state(ch, h);
        // Zero denotes a notification on the wire, never a synchronous request.
        let request = (*rpc).next_request.max(1);
        (*rpc).next_request = request.wrapping_add(1);
        let mut channel = ch;
        serialize_request(&mut channel, 1, request, name, args, h);
        (h.log)(0, c"->".as_ptr().cast(), id(ch, h), request, name);
        let mut frame = Frame {
            request,
            returned: false,
            errored: false,
            result: EMPTY,
            memory: ptr::null_mut(),
        };
        let stack = ptr::addr_of_mut!((*rpc).frames);
        if (*stack).size == (*stack).capacity {
            let n = if (*stack).capacity == 0 {
                2
            } else {
                (*stack).capacity * 2
            };
            (*stack).items = reovim_xrealloc(
                (*stack).items.cast(),
                n * mem::size_of::<*mut Frame>(),
                h.allocation,
            )
            .cast();
            (*stack).capacity = n;
        }
        let frame_ptr = ptr::addr_of_mut!(frame);
        (*stack).items.add((*stack).size).write(frame_ptr);
        (*stack).size += 1;
        loop {
            if (*frame_ptr).returned || (*rpc).closed {
                break;
            }
            let events = read::<*mut q::Queue>(ch, h.channel_events);
            if !events.is_null() && !q::reovim_multiqueue_empty(events, h.allocation) {
                q::reovim_multiqueue_process_events(events, h.allocation);
            } else {
                super::loop_state::reovim_event_loop_loop_poll_events(h.main_loop, -1, h.runtime);
            }
        }
        (*stack).size -= 1;
        if !frame.returned {
            invalid(err, channel_id, h);
            (h.decref)(ch);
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
            (h.error)(err, kind, message);
            reovim_arena_mem_free(frame.memory, h.allocation);
            frame.memory = ptr::null_mut();
        }
        (h.decref)(ch);
        *memory = frame.memory;
        if frame.errored { EMPTY } else { frame.result }
    }
}
unsafe fn receive(
    stream: *mut c_void,
    buf: *const u8,
    count: usize,
    ch: Channel,
    eof: bool,
    h: &Host,
) -> usize {
    unsafe {
        (h.incref)(ch);
        let mut consumed = 0;
        (h.log_read)(id(ch, h), count, stream);
        if count > 0 {
            let p = (*state(ch, h)).unpacker;
            (*p).data = buf;
            (*p).size = count;
            parse(ch, h);
            if (*p).state >= 0 {
                consumed = count - (*p).size;
            }
        }
        if eof {
            let mut msg = Message::new();
            let _ = write!(msg, "ch {} was closed by the peer", id(ch, h));
            close_error(ch, msg.bytes.as_ptr(), 2, h);
        }
        (h.decref)(ch);
        consumed
    }
}
unsafe fn find_frame(rpc: *mut State, request: u32, _h: &Host) -> *mut Frame {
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
unsafe fn parse(ch: Channel, h: &Host) {
    unsafe {
        let p = (*state(ch, h)).unpacker;
        while unpacker::reovim_unpacker_advance(p, h.unpacker) {
            if (*p).kind == 3 {
                if *h.ui_attached {
                    if (*p).has_line {
                        (h.raw_line)(ptr::addr_of_mut!((*p).line));
                        (*p).has_line = false;
                    } else if (*p).result.kind == 5
                        && let Some(callback) = (*p).ui.function
                    {
                        callback((*p).result.data.array);
                    }
                }
                reovim_arena_mem_free(
                    reovim_arena_finish(ptr::addr_of_mut!((*p).arena), h.allocation),
                    h.allocation,
                );
            } else if (*p).kind == 1 {
                let rpc = state(ch, h);
                let frame = if (*rpc).client == 5 {
                    find_frame(rpc, (*p).request, h)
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
                        id(ch, h),
                        (*rpc).client as u32,
                        (*p).request
                    );
                    close_error(ch, msg.bytes.as_ptr(), 4, h);
                    return;
                }
                (*frame).returned = true;
                (*frame).errored = (*p).error.kind != 0;
                (*frame).result = if (*frame).errored {
                    (*p).error
                } else {
                    (*p).result
                };
                (*frame).memory = reovim_arena_finish(ptr::addr_of_mut!((*p).arena), h.allocation);
                (h.log)(
                    1,
                    c"<-".as_ptr().cast(),
                    id(ch, h),
                    (*p).request,
                    if (*frame).errored {
                        c"[error]    ".as_ptr().cast()
                    } else {
                        c"[response] ".as_ptr().cast()
                    },
                );
            } else {
                (h.log)(
                    if (*p).kind == 2 { 2 } else { 0 },
                    c"<-".as_ptr().cast(),
                    id(ch, h),
                    (*p).request,
                    (*p).handler.name,
                );
                if (*p).result.kind != 5 {
                    close_error(
                        ch,
                        c"msgpack-rpc request args must be an array".as_ptr().cast(),
                        4,
                        h,
                    );
                    return;
                }
                handle(ch, p, (*p).result.data.array, h);
            }
        }
        if (*p).state < 0 {
            close_error(ch, (*p).unpack_error.message, 2, h);
            (h.clear_error)(ptr::addr_of_mut!((*p).unpack_error));
        }
    }
}
fn same(a: Option<unpacker::Dispatch>, b: Option<unpacker::Dispatch>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => ptr::fn_addr_eq(a, b),
        _ => false,
    }
}
unsafe fn handle(ch: Channel, p: *mut unpacker::Unpacker, args: Array, h: &Host) {
    unsafe {
        assert!(matches!((*p).kind, 0 | 2));
        if (*p).handler.function.is_none() {
            send_error(
                ch,
                (*p).handler,
                (*p).kind,
                (*p).request,
                (*p).unpack_error.message,
                h,
            );
            (h.clear_error)(ptr::addr_of_mut!((*p).unpack_error));
            reovim_arena_mem_free(
                reovim_arena_finish(ptr::addr_of_mut!((*p).arena), h.allocation),
                h.allocation,
            );
            return;
        }
        let event = reovim_xmalloc(mem::size_of::<Request>(), h.allocation).cast::<Request>();
        event.write(Request {
            kind: (*p).kind,
            channel: ch,
            handler: (*p).handler,
            args,
            request: (*p).request,
            arena: ptr::read(ptr::addr_of!((*p).arena)),
        });
        (*p).arena = arena();
        (h.incref)(ch);
        if (*p).handler.fast {
            if same((*p).handler.function, h.get_mode) && !(h.blocking)() {
                enqueue(
                    *h.before_blocking,
                    request_native,
                    event.cast(),
                    ptr::null_mut(),
                    h,
                );
            } else {
                let mut argv = event.cast();
                request_event(&mut argv, h);
            }
        } else if same((*p).handler.function, h.resize) {
            let mut ev = q::Event {
                handler: Some(request_native),
                argv: [ptr::null_mut(); 10],
            };
            ev.argv[0] = event.cast();
            let once = q::reovim_event_create_oneshot(ev, 2, h.allocation);
            q::reovim_multiqueue_put_event(read(ch, h.channel_events), once, h.allocation);
            q::reovim_multiqueue_put_event(*h.resize_events, once, h.allocation);
        } else {
            enqueue(
                read(ch, h.channel_events),
                request_native,
                event.cast(),
                ptr::null_mut(),
                h,
            );
            (h.log)(
                5,
                ptr::null(),
                id(ch, h),
                (*p).method_len as u32,
                (*p).handler.name,
            );
        }
    }
}
unsafe fn request_event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let e = (*argv).cast::<Request>();
        let ch = (*e).channel;
        let handler = (*e).handler;
        let mut err = error();
        if !(*state(ch, h)).closed {
            let mut result = handler.function.expect("validated handler")(
                id(ch, h),
                (*e).args,
                ptr::addr_of_mut!((*e).arena),
                &mut err,
            );
            if (*e).kind == 0 || err.kind != -1 {
                serialize_response(
                    ch,
                    handler,
                    (*e).kind,
                    (*e).request,
                    &mut err,
                    &mut result,
                    h,
                );
            }
            if handler.allocated {
                (h.free_object)(result);
            }
        }
        reovim_arena_mem_free(
            reovim_arena_finish(ptr::addr_of_mut!((*e).arena), h.allocation),
            h.allocation,
        );
        (h.decref)(ch);
        reovim_xfree(e.cast(), h.allocation);
        (h.clear_error)(&mut err);
    }
}
unsafe fn write_raw(channel_id: u64, buffer: *mut wstream::Buffer, h: &Host) -> bool {
    unsafe {
        let ch = find(channel_id, h);
        if ch.is_null() {
            wstream::reovim_event_wstream_wstream_release_wbuffer(buffer, h.wstream);
            false
        } else {
            channel_write(ch, buffer, h)
        }
    }
}
unsafe fn channel_write(ch: Channel, buffer: *mut wstream::Buffer, h: &Host) -> bool {
    unsafe {
        if (*state(ch, h)).closed {
            wstream::reovim_event_wstream_wstream_release_wbuffer(buffer, h.wstream);
            return false;
        }
        let err = if read::<i32>(ch, h.streamtype) == 4 {
            (h.incref)(ch);
            let events = read::<*mut q::Queue>(ch, h.channel_events);
            if events.is_null() {
                let mut argv = [ch, buffer.cast()];
                internal_read(argv.as_mut_ptr(), h);
            } else {
                enqueue(events, internal_native, ch, buffer.cast(), h);
            }
            0
        } else {
            wstream::reovim_event_wstream_wstream_write(instream(ch, h), buffer, h.wstream)
        };
        if err != 0 {
            let mut msg = Message::new();
            let _ = write!(msg, "ch {}: stream write failed: ", id(ch, h));
            msg.append(text((h.strerror)(err)));
            msg.append(b". RPC canceled; closing channel");
            close_error(
                ch,
                msg.bytes.as_ptr(),
                if err == h.epipe { 2 } else { 4 },
                h,
            );
        }
        err == 0
    }
}
unsafe fn internal_read(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let ch = *argv;
        let buffer = (*argv.add(1)).cast::<wstream::Buffer>();
        let p = (*state(ch, h)).unpacker;
        (*p).data = (*buffer).data.cast();
        (*p).size = (*buffer).size;
        parse(ch, h);
        if (*p).size > 0 && !(*state(ch, h)).closed {
            close_error(
                ch,
                c"internal channel: internal error".as_ptr().cast(),
                4,
                h,
            );
        }
        (h.decref)(ch);
        wstream::reovim_event_wstream_wstream_release_wbuffer(buffer, h.wstream);
    }
}
unsafe fn send_error(
    ch: Channel,
    handler: unpacker::Handler,
    kind: i32,
    request: u32,
    message: *const u8,
    h: &Host,
) {
    unsafe {
        let mut err = error();
        (h.error)(&mut err, 0, message);
        let mut result = EMPTY;
        serialize_response(ch, handler, kind, request, &mut err, &mut result, h);
        (h.clear_error)(&mut err);
    }
}
struct Broadcast {
    inline: [Channel; 4],
    items: *mut Channel,
    size: usize,
    capacity: usize,
    host: *const Host,
}
unsafe extern "C" fn collect(ch: Channel, data: *mut c_void) {
    unsafe {
        let list = data.cast::<Broadcast>();
        let h = &*(*list).host;
        if !read::<bool>(ch, h.is_rpc) {
            return;
        }
        if (*list).size == (*list).capacity {
            let n = (*list).capacity * 2;
            if (*list).items == ptr::addr_of_mut!((*list).inline).cast() {
                let items =
                    reovim_xmalloc(n * mem::size_of::<Channel>(), h.allocation).cast::<Channel>();
                ptr::copy_nonoverlapping((*list).items, items, (*list).size);
                (*list).items = items;
            } else {
                (*list).items = reovim_xrealloc(
                    (*list).items.cast(),
                    n * mem::size_of::<Channel>(),
                    h.allocation,
                )
                .cast();
            }
            (*list).capacity = n;
        }
        (*list).items.add((*list).size).write(ch);
        (*list).size += 1;
    }
}
unsafe fn broadcast(name: *const u8, args: Array, h: &Host) {
    unsafe {
        let mut list = Broadcast {
            inline: [ptr::null_mut(); 4],
            items: ptr::null_mut(),
            size: 0,
            capacity: 4,
            host: h,
        };
        list.items = list.inline.as_mut_ptr();
        (h.each)(collect, ptr::addr_of_mut!(list).cast());
        if list.size > 0 {
            serialize_request(list.items, list.size, 0, name, args, h);
        }
        if list.items != list.inline.as_mut_ptr() {
            reovim_xfree(list.items.cast(), h.allocation);
        }
    }
}
unsafe fn close(ch: Channel, h: &Host) {
    unsafe {
        let rpc = state(ch, h);
        if (*rpc).closed {
            return;
        }
        (*rpc).closed = true;
        enqueue(*h.fast_events, close_native, ch, ptr::null_mut(), h);
    }
}
unsafe fn close_event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let ch = *argv;
        assert!(!ch.is_null());
        (h.decref)(ch);
        (h.disconnect_ui)(id(ch, h), ptr::null_mut(), false);
        if *h.ui_channel != 0 && id(ch, h) == *h.ui_channel {
            (h.restart_ui)();
            if *h.ui_channel != id(ch, h)
                || (read::<i32>(ch, h.streamtype) == 0 && *h.ui_error_exit < 0)
            {
                return;
            }
            (h.exit)(0);
        } else if read::<i32>(ch, h.streamtype) == 2 && !read::<bool>(ch, h.detach) {
            (h.exit)(0);
        }
    }
}
unsafe fn free(ch: Channel, h: &Host) {
    unsafe {
        let rpc = state(ch, h);
        unpacker::reovim_unpacker_teardown((*rpc).unpacker, h.unpacker);
        reovim_xfree((*rpc).unpacker.cast(), h.allocation);
        reovim_xfree((*rpc).frames.items.cast(), h.allocation);
        (h.free_dict)((*rpc).info);
    }
}
unsafe fn close_error(ch: Channel, message: *const u8, level: i32, h: &Host) {
    unsafe {
        let rpc = state(ch, h);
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
                reovim_arena_strdup(arena, message, h.allocation)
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
            (*frame).memory = reovim_arena_finish(arena, h.allocation);
        }
        (h.close)(id(ch, h), 3, ptr::null_mut());
        (h.log_error)(level, message);
    }
}
unsafe fn buffer_init(chans: *mut Channel, count: usize, buffer: *mut packer::Buffer, h: &Host) {
    unsafe {
        for i in 0..count {
            let rpc = state(*chans.add(i), h);
            let ui = (*rpc).ui;
            if !ui.is_null() && read::<bool>(ui, h.incomplete) {
                (h.flush_ui)(ui);
            }
        }
        let block = reovim_alloc_block(h.allocation).cast::<u8>();
        buffer.write(packer::Buffer {
            start: block,
            cursor: block,
            end: block.add(4096),
            data: chans.cast(),
            integer: count as i64,
            flush: flush_native,
        });
    }
}
unsafe extern "C" fn free_block(data: *mut c_void) {
    unsafe { reovim_free_block(data, native_host().allocation) }
}
unsafe fn buffer_finish(buffer: *mut packer::Buffer, h: &Host) {
    unsafe {
        let len = (*buffer).cursor.offset_from((*buffer).start) as usize;
        if len > 0 {
            let b = wstream::reovim_event_wstream_wstream_new_buffer(
                (*buffer).start.cast(),
                len,
                (*buffer).integer as usize,
                Some(free_block),
                h.wstream,
            );
            let chans = (*buffer).data.cast::<Channel>();
            let mut i = 0;
            while i < (*buffer).integer {
                channel_write(*chans.add(i as usize), b, h);
                i += 1;
            }
        } else {
            reovim_free_block((*buffer).start.cast(), h.allocation);
        }
    }
}
unsafe fn flush(buffer: *mut packer::Buffer, h: &Host) {
    unsafe {
        buffer_finish(buffer, h);
        buffer_init((*buffer).data.cast(), (*buffer).integer as usize, buffer, h);
    }
}
unsafe fn header(buffer: *mut packer::Buffer, value: u8) {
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
    h: &Host,
) {
    unsafe {
        let mut buffer = mem::MaybeUninit::uninit();
        buffer_init(chans, count, buffer.as_mut_ptr(), h);
        let mut buffer = buffer.assume_init();
        header(&mut buffer, if request != 0 { 0x94 } else { 0x93 });
        header(&mut buffer, if request != 0 { 0 } else { 2 });
        if request != 0 {
            packer::uint(&mut buffer.cursor, request);
        }
        packer::reovim_rpc_mpack_str(string(method), &mut buffer, h.packer);
        packer::reovim_rpc_mpack_object_array(args, &mut buffer, h.packer);
        buffer_finish(&mut buffer, h);
    }
}
unsafe fn serialize_response(
    ch: Channel,
    handler: unpacker::Handler,
    kind: i32,
    response: u32,
    err: *mut Error,
    result: *mut Object,
    h: &Host,
) {
    unsafe {
        if (*err).kind != -1 && kind == 2 {
            if same(handler.function, h.paste) {
                (h.paste_error)((*err).message);
                (h.clear_error)(err);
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
                    h,
                );
            }
            return;
        }
        let mut channel = ch;
        let mut buffer = mem::MaybeUninit::uninit();
        buffer_init(&mut channel, 1, buffer.as_mut_ptr(), h);
        let mut buffer = buffer.assume_init();
        header(&mut buffer, 0x94);
        header(&mut buffer, 1);
        packer::uint(&mut buffer.cursor, response);
        if (*err).kind != -1 {
            header(&mut buffer, 0x92);
            packer::reovim_rpc_mpack_integer(&mut buffer.cursor, (*err).kind as i64, h.packer);
            packer::reovim_rpc_mpack_str(string((*err).message), &mut buffer, h.packer);
            header(&mut buffer, 0xc0);
        } else {
            header(&mut buffer, 0xc0);
            packer::reovim_rpc_mpack_object(result, &mut buffer, h.packer);
        }
        buffer_finish(&mut buffer, h);
        (h.log)(
            1,
            c"->".as_ptr().cast(),
            id(ch, h),
            response,
            if (*err).kind != -1 {
                c"[error]    ".as_ptr().cast()
            } else {
                c"[response] ".as_ptr().cast()
            },
        );
    }
}
unsafe fn get_info(ch: Channel, key: *const u8, h: &Host) -> *const u8 {
    unsafe {
        if !read::<bool>(ch, h.is_rpc) {
            return ptr::null();
        }
        let info = (*state(ch, h)).info;
        for i in 0..info.size {
            let item = info.items.add(i);
            if text(key) == text((*item).key.data) && (*item).value.kind == 4 {
                return (*item).value.data.string.data;
            }
        }
        ptr::null()
    }
}
unsafe fn set_info(channel_id: u64, info: Dict, h: &Host) {
    unsafe {
        let ch = find(channel_id, h);
        if ch.is_null() {
            std::process::abort()
        }
        let rpc = state(ch, h);
        (h.free_dict)((*rpc).info);
        (*rpc).info = info;
        let p = get_info(ch, c"type".as_ptr().cast(), h);
        (*rpc).client = if p.is_null() {
            0
        } else {
            match text(p) {
                b"remote" => 0,
                b"msgpack-rpc" => 5,
                b"ui" => 1,
                b"embedder" => 2,
                b"host" => 3,
                b"plugin" => 4,
                _ => -1,
            }
        };
        (h.info_changed)(ch, false);
    }
}
unsafe fn client_info(ch: Channel, h: &Host) -> Dict {
    unsafe { (h.copy_dict)((*state(ch, h)).info, ptr::null_mut()) }
}
unsafe fn free_all(h: &Host) {
    unsafe { q::reovim_multiqueue_free(*h.before_blocking, h.allocation) }
}
unsafe fn log_request(dir: *const u8, channel_id: u64, request: u32, name: *const u8, h: &Host) {
    unsafe { (h.log)(0, dir, channel_id, request, name) }
}
unsafe fn log_response(dir: *const u8, channel_id: u64, kind: *const u8, request: u32, h: &Host) {
    unsafe { (h.log)(1, dir, channel_id, request, kind) }
}
unsafe fn log_notify(dir: *const u8, channel_id: u64, name: *const u8, h: &Host) {
    unsafe { (h.log)(2, dir, channel_id, 0, name) }
}
unsafe extern "C" fn receive_native(
    s: *mut c_void,
    b: *const u8,
    n: usize,
    ch: Channel,
    eof: bool,
) -> usize {
    unsafe { receive(s, b, n, ch, eof, native_host()) }
}
unsafe extern "C" fn request_native(argv: *mut *mut c_void) {
    unsafe { request_event(argv, native_host()) }
}
unsafe extern "C" fn internal_native(argv: *mut *mut c_void) {
    unsafe { internal_read(argv, native_host()) }
}
unsafe extern "C" fn close_native(argv: *mut *mut c_void) {
    unsafe { close_event(argv, native_host()) }
}
unsafe extern "C" fn flush_native(buffer: *mut packer::Buffer) {
    unsafe { flush(buffer, native_host()) }
}
macro_rules! export{($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native channel state/layout, borrowed frame lifetime and queued callback ownership match the host.
 #[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty,)*h:*const Host)->$ret{unsafe{$kernel($($arg,)*&*h)}}
}}
export!(reovim_rpc_channel_rpc_init,init,()->());
export!(reovim_rpc_channel_rpc_start,start,(ch:Channel)->());
export!(reovim_rpc_channel_find_rpc_channel,find,(channel_id:u64)->Channel);
export!(reovim_rpc_channel_rpc_send_event,send_event,(channel_id:u64,name:*const u8,args:Array)->bool);
export!(reovim_rpc_channel_rpc_send_call,send_call,(channel_id:u64,name:*const u8,args:Array,memory:*mut *mut Block,err:*mut Error)->Object);
export!(reovim_rpc_channel_receive_msgpack,receive,(stream:*mut c_void,buf:*const u8,count:usize,ch:Channel,eof:bool)->usize);
export!(reovim_rpc_channel_find_call_frame,find_frame,(rpc:*mut State,request:u32)->*mut Frame);
export!(reovim_rpc_channel_parse_msgpack,parse,(ch:Channel)->());
export!(reovim_rpc_channel_handle_request,handle,(ch:Channel,p:*mut unpacker::Unpacker,args:Array)->());
export!(reovim_rpc_channel_request_event,request_event,(argv:*mut *mut c_void)->());
export!(reovim_rpc_channel_rpc_write_raw,write_raw,(channel_id:u64,buffer:*mut wstream::Buffer)->bool);
export!(reovim_rpc_channel_channel_write,channel_write,(ch:Channel,buffer:*mut wstream::Buffer)->bool);
export!(reovim_rpc_channel_internal_read_event,internal_read,(argv:*mut *mut c_void)->());
export!(reovim_rpc_channel_send_error,send_error,(ch:Channel,handler:unpacker::Handler,kind:i32,request:u32,message:*const u8)->());
export!(reovim_rpc_channel_broadcast_event,broadcast,(name:*const u8,args:Array)->());
export!(reovim_rpc_channel_rpc_close,close,(ch:Channel)->());
export!(reovim_rpc_channel_rpc_close_event,close_event,(argv:*mut *mut c_void)->());
export!(reovim_rpc_channel_rpc_free,free,(ch:Channel)->());
export!(reovim_rpc_channel_chan_close_on_err,close_error,(ch:Channel,message:*const u8,level:i32)->());
export!(reovim_rpc_channel_serialize_request,serialize_request,(chans:*mut Channel,count:usize,request:u32,method:*const u8,args:Array)->());
export!(reovim_rpc_channel_serialize_response,serialize_response,(ch:Channel,handler:unpacker::Handler,kind:i32,response:u32,err:*mut Error,result:*mut Object)->());
export!(reovim_rpc_channel_packer_buffer_init_channels,buffer_init,(chans:*mut Channel,count:usize,buffer:*mut packer::Buffer)->());
export!(reovim_rpc_channel_packer_buffer_finish_channels,buffer_finish,(buffer:*mut packer::Buffer)->());
export!(reovim_rpc_channel_channel_flush_callback,flush,(buffer:*mut packer::Buffer)->());
export!(reovim_rpc_channel_rpc_set_client_info,set_info,(channel_id:u64,info:Dict)->());
export!(reovim_rpc_channel_rpc_client_info,client_info,(ch:Channel)->Dict);
export!(reovim_rpc_channel_get_client_info,get_info,(ch:Channel,key:*const u8)->*const u8);
export!(reovim_rpc_channel_rpc_free_all_mem,free_all,()->());
export!(reovim_rpc_channel_log_request,log_request,(dir:*const u8,channel_id:u64,request:u32,name:*const u8)->());
export!(reovim_rpc_channel_log_response,log_response,(dir:*const u8,channel_id:u64,kind:*const u8,request:u32)->());
export!(reovim_rpc_channel_log_notify,log_notify,(dir:*const u8,channel_id:u64,name:*const u8)->());

crate::foundations::layout!(
    reovim_rpc_channel_layout,
    Frame {
        request,
        returned,
        errored,
        result,
        memory
    },
    Frames {
        size,
        capacity,
        items
    },
    State {
        closed,
        unpacker,
        ui,
        next_request,
        frames,
        info,
        client
    },
    Request {
        kind,
        channel,
        handler,
        args,
        request,
        arena
    },
    Host {
        allocation,
        packer,
        unpacker,
        rstream,
        wstream,
        events,
        fast_events,
        before_blocking,
        resize_events,
        id,
        rpc,
        is_rpc,
        streamtype,
        detach,
        channel_events,
        proc_in,
        proc_out,
        socket,
        stdio_in,
        stdio_out,
        incomplete,
        ui_attached,
        ui_channel,
        ui_error_exit,
        get_mode,
        resize,
        paste,
        find,
        incref,
        decref,
        close,
        info_changed,
        each,
        runtime,
        main_loop,
        blocking,
        error,
        clear_error,
        free_object,
        free_dict,
        copy_dict,
        raw_line,
        flush_ui,
        disconnect_ui,
        restart_ui,
        exit,
        log,
        log_read,
        log_error,
        paste_error,
        strerror,
        epipe
    }
);
