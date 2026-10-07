//! Channel lifecycle, byte/callback ownership and process/terminal connections.
//! Native libuv/OS/Terminal layouts are metadata; callbacks can reenter at every dispatch.
use super::{
    libuv_proc,
    loop_state::{read, write},
    multiqueue as q, proc, rpc_channel as rpc, rstream, server, socket, stream, wstream,
};
use crate::{
    allocation::{
        AllocationHost, Arena, reovim_arena_alloc, reovim_arena_finish, reovim_arena_mem_free,
        reovim_arena_strdup, reovim_xcalloc, reovim_xfree, reovim_xmemdup, reovim_xstrdup,
    },
    decoration::{
        ApiArray as Array, ApiData, ApiDict, ApiObject as Object, ApiPair, ApiString as String,
    },
    garray::{self, ArrayHost},
    maps::{self, Map},
    value::{
        self, Callback, Dict, List, Payload, Value, ValueHost,
        expression::{
            self, ExpressionHost,
            evaluator::{
                self, CallbackReader as Reader, EvaluatorHost,
                parser::{self, SavedEvent},
            },
        },
    },
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
type Channel = *mut c_void;
#[repr(C)]
pub struct TerminalOptions {
    pub data: Channel,
    pub width: u16,
    pub height: u16,
    pub pause: unsafe extern "C" fn(bool, Channel),
    pub write: unsafe extern "C" fn(*const u8, usize, Channel),
    pub resize: unsafe extern "C" fn(u16, u16, Channel),
    pub resume: unsafe extern "C" fn(Channel),
    pub close: unsafe extern "C" fn(Channel),
    pub force_crlf: bool,
}
#[repr(C)]
pub struct Host {
    pub allocation: *const AllocationHost,
    pub array: *const ArrayHost,
    pub values: *const ValueHost,
    pub expression: *const ExpressionHost,
    pub evaluator: *const EvaluatorHost,
    pub rpc: *const rpc::Host,
    pub rstream: *const super::rstream_host::Host,
    pub wstream: *const wstream::Host,
    pub proc: *const super::proc_host::Host,
    pub libuv: *const super::libuv_proc_host::Host,
    pub socket: *const super::socket_host::Host,
    pub server: *const server::Host,
    pub channels: *mut Map,
    pub next_id: *mut u64,
    pub did_stdio: *mut bool,
    pub print_callback: *mut Callback,
    pub loop_: *mut c_void,
    pub events: *mut *mut q::Queue,
    pub exiting: *const bool,
    pub headless: *const bool,
    pub embedded: *const bool,
    pub ui_channel: *const u64,
    pub curbuf: *mut *mut c_void,
    pub channel_size: usize,
    pub id: usize,
    pub refs: usize,
    pub events_offset: usize,
    pub kind: usize,
    pub process: usize,
    pub socket_offset: usize,
    pub stdio_in: usize,
    pub stdio_out: usize,
    pub err_closed: usize,
    pub internal_cb: usize,
    pub internal_closed: usize,
    pub is_rpc: usize,
    pub detach: usize,
    pub rpc_offset: usize,
    pub term: usize,
    pub data_reader: usize,
    pub err_reader: usize,
    pub exit_callback: usize,
    pub exit_status: usize,
    pub busy: usize,
    pub scheduled: usize,
    pub process_exepath: usize,
    pub process_state_cb: usize,
    pub process_cwd: usize,
    pub process_env: usize,
    pub process_overlapped: usize,
    pub process_noinherit: usize,
    pub pty_width: usize,
    pub pty_height: usize,
    pub buffer_channel: usize,
    pub watcher_address: usize,
    pub errors: [*const u8; 5],
    pub no_ref: i32,
    pub list_len: isize,
    pub chan_open: i32,
    pub chan_info: i32,
    pub windows: bool,
    pub debug: bool,
    pub translate: unsafe extern "C" fn(*const u8) -> *const u8,
    pub redirect_stderr: unsafe extern "C" fn(),
    pub fd_write: unsafe extern "C" fn(i32, *const u8, usize, bool) -> isize,
    pub fd_duplicate: unsafe extern "C" fn(i32) -> i32,
    pub fd_redirect: unsafe extern "C" fn(i32, i32) -> i32,
    pub console: unsafe extern "C" fn(i32, isize) -> isize,
    pub pty_init: unsafe extern "C" fn(*mut c_void, *mut c_void, Channel),
    pub pty_close_master: unsafe extern "C" fn(*mut c_void),
    pub pty_name: unsafe extern "C" fn(*mut c_void) -> *const u8,
    pub pty_resize: unsafe extern "C" fn(*mut c_void, u16, u16),
    pub pty_resume: unsafe extern "C" fn(*mut c_void),
    pub terminal_receive: unsafe extern "C" fn(*mut c_void, *const u8, usize),
    pub terminal_close: unsafe extern "C" fn(*mut *mut c_void, i32),
    pub terminal_destroy: unsafe extern "C" fn(*mut *mut c_void),
    pub terminal_state: unsafe extern "C" fn(*mut c_void, bool),
    pub terminal_alloc: unsafe extern "C" fn(*mut c_void, TerminalOptions) -> *mut c_void,
    pub terminal_buf: unsafe extern "C" fn(*mut c_void) -> i32,
    pub free_luaref: unsafe extern "C" fn(i32),
    pub shell_free: unsafe extern "C" fn(*mut *mut u8),
    pub error: unsafe extern "C" fn(i32, *const u8, u64),
    pub log: unsafe extern "C" fn(i32, i32),
    pub debug_source: unsafe extern "C" fn() -> *const u8,
    pub log_created: unsafe extern "C" fn(u64, *const u8, *const u8),
    pub object_to_vim: unsafe extern "C" fn(Object, *mut Value, *mut c_void),
    pub json: unsafe extern "C" fn(*mut Value) -> *mut u8,
    pub has_event: unsafe extern "C" fn(i32) -> bool,
    pub autocmd: unsafe extern "C" fn(i32, *const u8, *const u8, bool, *mut c_void) -> bool,
    pub restart: unsafe extern "C" fn(),
    pub exit: unsafe extern "C" fn(i32),
}
unsafe extern "C" {
    static reovim_channel_host: Host;
}
pub(crate) unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_channel_host }
}
fn arena() -> Arena {
    Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    }
}
fn value() -> Value {
    Value {
        kind: 0,
        lock: 0,
        data: Payload { number: 0 },
    }
}
fn number(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
fn string(p: *const u8) -> Object {
    unsafe {
        Object {
            kind: 4,
            data: ApiData {
                string: String {
                    data: p.cast_mut(),
                    size: if p.is_null() {
                        0
                    } else {
                        CStr::from_ptr(p.cast()).count_bytes()
                    },
                },
            },
        }
    }
}
fn dict(d: ApiDict) -> Object {
    Object {
        kind: 6,
        data: ApiData { dict: d },
    }
}
unsafe fn reader(ch: Channel, offset: usize) -> *mut Reader {
    unsafe { ch.byte_add(offset).cast() }
}
unsafe fn set(r: *mut Reader) -> bool {
    unsafe { (*r).callback.kind != 0 || !(*r).dict.is_null() }
}
unsafe fn rpc_state(ch: Channel, h: &Host) -> *mut rpc::State {
    unsafe { ch.byte_add(h.rpc_offset).cast() }
}
pub(crate) unsafe fn find(id: u64, h: &Host) -> Channel {
    unsafe {
        let p = maps::reovim_map_ref(
            h.channels,
            ptr::addr_of!(id).cast(),
            8,
            1,
            mem::size_of::<Channel>(),
            ptr::null_mut(),
            h.array,
        );
        if p.is_null() {
            ptr::null_mut()
        } else {
            p.cast::<Channel>().read()
        }
    }
}
unsafe fn put(ch: Channel, h: &Host) {
    unsafe {
        let id = read::<u64>(ch, h.id);
        let empty: Channel = ptr::null_mut();
        let p = maps::reovim_map_put_ref(
            h.channels,
            ptr::addr_of!(id).cast(),
            8,
            1,
            mem::size_of::<Channel>(),
            ptr::addr_of!(empty).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            h.array,
        );
        p.cast::<Channel>().write(ch);
    }
}
unsafe fn remove(id: u64, h: &Host) {
    unsafe {
        let mut key = id;
        let mut old: Channel = ptr::null_mut();
        maps::reovim_map_del(
            h.channels,
            ptr::addr_of_mut!(key).cast(),
            8,
            1,
            mem::size_of::<Channel>(),
            ptr::addr_of_mut!(old).cast(),
            ptr::null_mut(),
            h.array,
        );
    }
}
pub(crate) unsafe fn each(
    visit: unsafe extern "C" fn(Channel, *mut c_void),
    data: *mut c_void,
    h: &Host,
) {
    unsafe {
        let mut i = 0;
        while i < (*h.channels).set.hash.keys {
            let ch = (*h.channels)
                .values
                .cast::<Channel>()
                .add(i as usize)
                .read();
            visit(ch, data);
            i += 1;
        }
    }
}
unsafe fn enqueue(
    events: *mut q::Queue,
    callback: unsafe extern "C" fn(*mut *mut c_void),
    ch: Channel,
    arg: *mut c_void,
    h: &Host,
) {
    unsafe {
        let mut ev = q::Event {
            handler: Some(callback),
            argv: [ptr::null_mut(); 10],
        };
        ev.argv[0] = ch;
        ev.argv[1] = arg;
        q::reovim_multiqueue_put_event(events, ev, h.allocation)
    }
}
unsafe fn alloc(kind: i32, h: &Host) -> Channel {
    unsafe {
        let ch = reovim_xcalloc(1, h.channel_size, h.allocation);
        let id = match kind {
            2 => 1,
            3 => 2,
            _ => {
                let n = *h.next_id;
                *h.next_id = n.wrapping_add(1);
                n
            }
        };
        assert!(id <= i64::MAX as u64);
        write(ch, h.id, id);
        write(
            ch,
            h.events_offset,
            q::reovim_multiqueue_new_child(*h.events, h.allocation),
        );
        write(ch, h.refs, 1usize);
        write(ch, h.exit_status, -1i32);
        write(ch, h.kind, kind);
        write(ch, h.detach, false);
        put(ch, h);
        ch
    }
}
pub(crate) unsafe fn incref(ch: Channel, h: &Host) {
    unsafe {
        write(ch, h.refs, read::<usize>(ch, h.refs).wrapping_add(1));
    }
}
pub(crate) unsafe fn decref(ch: Channel, h: &Host) {
    unsafe {
        let refs = read::<usize>(ch, h.refs).wrapping_sub(1);
        write(ch, h.refs, refs);
        if refs == 0 {
            enqueue(*h.events, free_native, ch, ptr::null_mut(), h);
        }
    }
}
unsafe fn reader_free(r: *mut Reader, h: &Host) {
    unsafe {
        expression::reovim_callback_free(h.expression, ptr::addr_of_mut!((*r).callback));
        garray::reovim_ga_clear(h.array, ptr::addr_of_mut!((*r).buffer));
    }
}
unsafe fn reader_start(r: *mut Reader, name: *const u8, h: &Host) {
    unsafe {
        garray::reovim_ga_init(
            h.array,
            ptr::addr_of_mut!((*r).buffer),
            mem::size_of::<*mut u8>() as i32,
            32,
        );
        (*r).kind = name;
    }
}
unsafe fn destroy(ch: Channel, h: &Host) {
    unsafe {
        if read::<bool>(ch, h.is_rpc) {
            rpc::reovim_rpc_channel_rpc_free(ch, h.rpc);
        }
        if read::<i32>(ch, h.kind) == 0 {
            proc::reovim_event_proc_proc_free(ch.byte_add(h.process), h.proc);
        }
        reader_free(reader(ch, h.data_reader), h);
        reader_free(reader(ch, h.err_reader), h);
        expression::reovim_callback_free(h.expression, ch.byte_add(h.exit_callback).cast());
        q::reovim_multiqueue_free(read(ch, h.events_offset), h.allocation);
        reovim_xfree(ch, h.allocation);
    }
}
unsafe fn free_event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let ch = *argv;
        remove(read(ch, h.id), h);
        destroy(ch, h);
    }
}
unsafe fn destroy_early(ch: Channel, h: &Host) {
    unsafe {
        *h.next_id = (*h.next_id).wrapping_sub(1);
        if read::<u64>(ch, h.id) != *h.next_id {
            std::process::abort()
        }
        remove(read(ch, h.id), h);
        write(ch, h.id, 0u64);
        let refs = read::<usize>(ch, h.refs).wrapping_sub(1);
        write(ch, h.refs, refs);
        if refs != 0 {
            std::process::abort()
        }
        enqueue(*h.events, free_native, ch, ptr::null_mut(), h);
    }
}
pub(crate) unsafe fn close(id: u64, part: i32, error: *mut *const u8, h: &Host) -> bool {
    unsafe {
        let ch = find(id, h);
        let mut ignored = ptr::null();
        let err = if error.is_null() { &mut ignored } else { error };
        if ch.is_null() {
            if id < *h.next_id {
                return true;
            }
            *err = h.errors[0];
            return false;
        }
        let main = matches!(part, 3 | 4);
        if main {
            if read::<bool>(ch, h.is_rpc) {
                rpc::reovim_rpc_channel_rpc_close(ch, h.rpc);
            } else if part == 3 {
                *err = h.errors[1];
                return false;
            }
        } else if matches!(part, 0 | 1) && read::<bool>(ch, h.is_rpc) {
            *err = h.errors[2];
            return false;
        }
        let ph = &*h.proc;
        let sh = &*(*h.rstream).stream;
        match read::<i32>(ch, h.kind) {
            1 => {
                if !main {
                    *err = h.errors[1];
                    return false;
                }
                rstream::reovim_event_rstream_rstream_may_close(
                    ch.byte_add(h.socket_offset),
                    h.rstream,
                );
            }
            0 => {
                let p = ch.byte_add(h.process);
                if part == 0 || main {
                    stream::may_close(p.byte_add(ph.input), sh);
                }
                if part == 1 || main {
                    rstream::reovim_event_rstream_rstream_may_close(p.byte_add(ph.out), h.rstream);
                }
                if matches!(part, 2 | 4) {
                    rstream::reovim_event_rstream_rstream_may_close(p.byte_add(ph.err), h.rstream);
                }
                if read::<i32>(p, ph.kind) == ph.pty_kind && part == 4 {
                    (h.pty_close_master)(p);
                }
            }
            2 => {
                if part == 0 || main {
                    rstream::reovim_event_rstream_rstream_may_close(
                        ch.byte_add(h.stdio_in),
                        h.rstream,
                    );
                }
                if part == 1 || main {
                    stream::may_close(ch.byte_add(h.stdio_out), sh);
                }
                if part == 2 {
                    *err = h.errors[1];
                    return false;
                }
            }
            3 => {
                if !matches!(part, 2 | 4) {
                    *err = h.errors[1];
                    return false;
                }
                if !read::<bool>(ch, h.err_closed) {
                    write(ch, h.err_closed, true);
                    if !*h.exiting {
                        (h.redirect_stderr)();
                    }
                    decref(ch, h);
                }
            }
            4 => {
                if !main {
                    *err = h.errors[1];
                    return false;
                }
                if !read::<*mut c_void>(ch, h.term).is_null() {
                    (h.free_luaref)(read(ch, h.internal_cb));
                    write(ch, h.internal_cb, h.no_ref);
                    write(ch, h.internal_closed, true);
                    (h.terminal_close)(ch.byte_add(h.term).cast(), 0);
                    write(ch, h.exit_status, 0i32);
                } else {
                    decref(ch, h);
                }
            }
            _ => {}
        }
        true
    }
}
unsafe fn teardown(h: &Host) {
    unsafe {
        let mut i = 0;
        while i < (*h.channels).set.hash.keys {
            let ch = (*h.channels)
                .values
                .cast::<Channel>()
                .add(i as usize)
                .read();
            close(read(ch, h.id), 4, ptr::null_mut(), h);
            i += 1;
        }
    }
}
unsafe fn free_all(h: &Host) {
    unsafe {
        let mut i = 0;
        while i < (*h.channels).set.hash.keys {
            destroy(
                (*h.channels)
                    .values
                    .cast::<Channel>()
                    .add(i as usize)
                    .read(),
                h,
            );
            i += 1;
        }
        maps::reovim_map_destroy(h.channels, h.array);
        expression::reovim_callback_free(h.expression, h.print_callback);
    }
}
unsafe fn init(h: &Host) {
    unsafe {
        alloc(3, h);
        rpc::reovim_rpc_channel_rpc_init(h.rpc);
    }
}
unsafe fn create_event(ch: Channel, source: *const u8, h: &Host) {
    unsafe {
        if h.debug {
            let source = if source.is_null() {
                (h.debug_source)()
            } else {
                source
            };
            assert!(read::<u64>(ch, h.id) <= i64::MAX as u64);
            let mut arena = arena();
            let info = info(read(ch, h.id), &mut arena, h);
            let mut tv = value();
            (h.object_to_vim)(dict(info), &mut tv, ptr::null_mut());
            assert_eq!(tv.kind, 5);
            let json = (h.json)(&mut tv);
            (h.log_created)(read(ch, h.id), source, json);
            reovim_xfree(json.cast(), h.allocation);
            reovim_arena_mem_free(reovim_arena_finish(&mut arena, h.allocation), h.allocation);
        }
        info_changed(ch, true, h);
    }
}
unsafe fn close_callback(_s: *mut c_void, ch: Channel, h: &Host) {
    unsafe {
        decref(ch, h);
    }
}
unsafe fn instream(ch: Channel, h: &Host) -> *mut c_void {
    unsafe {
        ch.byte_add(match read::<i32>(ch, h.kind) {
            0 => h.process + (*h.proc).input,
            1 => h.socket_offset,
            2 => h.stdio_out,
            _ => std::process::abort(),
        })
    }
}
unsafe fn send(
    id: u64,
    data: *mut u8,
    len: usize,
    owned: bool,
    error: *mut *const u8,
    h: &Host,
) -> usize {
    unsafe {
        let ch = find(id, h);
        let mut written = 0;
        let mut release = true;
        if ch.is_null() {
            *error = (h.translate)(h.errors[0]);
        } else {
            match read::<i32>(ch, h.kind) {
                3 => {
                    if read::<bool>(ch, h.err_closed) {
                        *error = (h.translate)(h.errors[3]);
                    } else {
                        written = (h.fd_write)(2, data, len, false).max(0) as usize;
                    }
                }
                4 => {
                    if read::<bool>(ch, h.is_rpc) {
                        *error = (h.translate)(h.errors[4]);
                    } else {
                        let term = read::<*mut c_void>(ch, h.term);
                        if term.is_null() || read::<bool>(ch, h.internal_closed) {
                            *error = (h.translate)(h.errors[3]);
                        } else {
                            (h.terminal_receive)(term, data, len);
                            written = len;
                        }
                    }
                }
                _ => {
                    let input = instream(ch, h);
                    if read::<bool>(input, (*(*h.rstream).stream).closed) {
                        *error = (h.translate)(h.errors[3]);
                    } else if read::<bool>(ch, h.is_rpc) {
                        *error = (h.translate)(h.errors[4]);
                    } else {
                        let payload = if owned {
                            data.cast()
                        } else {
                            reovim_xmemdup(data.cast(), len, h.allocation)
                        };
                        let buffer = wstream::reovim_event_wstream_wstream_new_buffer(
                            payload,
                            len,
                            1,
                            Some(free_bytes),
                            h.wstream,
                        );
                        written = if wstream::reovim_event_wstream_wstream_write(
                            input, buffer, h.wstream,
                        ) == 0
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
            reovim_xfree(data.cast(), h.allocation);
        }
        written
    }
}
unsafe fn buffer_list(bytes: *const u8, len: usize, h: &Host) -> *mut List {
    unsafe {
        let list = value::reovim_tv_list_alloc(h.values, h.list_len);
        value::reovim_tv_list_append_string(h.values, list, c"".as_ptr().cast(), 0);
        if len > 0 {
            parser::reovim_encode_list_write(h.evaluator, list.cast(), bytes, len);
        }
        list
    }
}
unsafe fn output(
    _stream: *mut c_void,
    ch: Channel,
    bytes: *const u8,
    count: usize,
    eof: bool,
    r: *mut Reader,
    h: &Host,
) -> usize {
    unsafe {
        let term = read::<*mut c_void>(ch, h.term);
        if !term.is_null() {
            (h.terminal_receive)(term, bytes, count);
        }
        if eof {
            (*r).eof = true;
        }
        if h.windows && (*r).forward_error && count > 0 {
            return (h.fd_write)(1, bytes, count, false).max(0) as usize;
        }
        if set(r) {
            garray::reovim_ga_concat_len(h.array, ptr::addr_of_mut!((*r).buffer), bytes, count);
            schedule(ch, h);
        }
        count
    }
}
unsafe fn data(
    stream: *mut c_void,
    bytes: *const u8,
    count: usize,
    ch: Channel,
    eof: bool,
    h: &Host,
) -> usize {
    unsafe { output(stream, ch, bytes, count, eof, reader(ch, h.data_reader), h) }
}
unsafe fn stderr(
    stream: *mut c_void,
    bytes: *const u8,
    count: usize,
    ch: Channel,
    eof: bool,
    h: &Host,
) -> usize {
    unsafe { output(stream, ch, bytes, count, eof, reader(ch, h.err_reader), h) }
}
unsafe fn schedule(ch: Channel, h: &Host) {
    unsafe {
        if !read::<bool>(ch, h.scheduled) {
            if !read::<bool>(ch, h.busy) {
                enqueue(
                    read(ch, h.events_offset),
                    event_native,
                    ch,
                    ptr::null_mut(),
                    h,
                );
                incref(ch, h);
            }
            write(ch, h.scheduled, true);
        }
    }
}
unsafe fn event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let ch = *argv;
        write(ch, h.busy, true);
        write(ch, h.scheduled, false);
        let status = read::<i32>(ch, h.exit_status);
        reader_callbacks(ch, reader(ch, h.data_reader), h);
        reader_callbacks(ch, reader(ch, h.err_reader), h);
        if status > -1 {
            callback_call(ch, ptr::null_mut(), h);
            write(ch, h.exit_status, -1i32);
        }
        write(ch, h.busy, false);
        if read::<bool>(ch, h.scheduled) {
            enqueue(
                read(ch, h.events_offset),
                event_native,
                ch,
                ptr::null_mut(),
                h,
            );
            incref(ch, h);
        }
        decref(ch, h);
    }
}
unsafe fn reader_callbacks(ch: Channel, r: *mut Reader, h: &Host) {
    unsafe {
        if (*r).buffered {
            if (*r).eof {
                if !(*r).dict.is_null() {
                    if value::reovim_tv_dict_find(h.values, (*r).dict, (*r).kind, -1).is_null() {
                        let list = buffer_list((*r).buffer.data, (*r).buffer.len as usize, h);
                        value::reovim_tv_dict_add_list(
                            h.values,
                            (*r).dict,
                            (*r).kind,
                            CStr::from_ptr((*r).kind.cast()).count_bytes(),
                            list,
                        );
                    } else {
                        (h.error)(2, (*r).kind, read(ch, h.id));
                    }
                } else {
                    callback_call(ch, r, h);
                }
                (*r).eof = false;
            }
        } else {
            let eof = (*r).eof;
            if (*r).buffer.len > 0 {
                callback_call(ch, r, h);
            }
            if eof {
                callback_call(ch, r, h);
                (*r).eof = false;
            }
        }
    }
}
unsafe fn proc_exit(_p: *mut c_void, status: i32, ch: Channel, h: &Host) {
    unsafe {
        if !read::<*mut c_void>(ch, h.term).is_null() {
            (h.terminal_close)(ch.byte_add(h.term).cast(), status);
        }
        if !*h.exiting && *h.ui_channel == read::<u64>(ch, h.id) {
            (h.restart)();
            if *h.ui_channel == read::<u64>(ch, h.id) {
                (h.exit)(status);
            }
        }
        let exited = status >= 0;
        if exited && read::<Callback>(ch, h.exit_callback).kind != 0 {
            schedule(ch, h);
        }
        if exited {
            write(ch, h.exit_status, status);
        }
        decref(ch, h);
    }
}
unsafe fn proc_state(_p: *mut c_void, suspended: bool, ch: Channel, h: &Host) {
    unsafe {
        let term = read::<*mut c_void>(ch, h.term);
        if !term.is_null() {
            (h.terminal_state)(term, suspended);
        }
    }
}
unsafe fn callback_call(ch: Channel, r: *mut Reader, h: &Host) {
    unsafe {
        let mut argv = [value(); 4];
        argv[0] = Value {
            kind: 1,
            lock: 0,
            data: Payload {
                number: read::<u64>(ch, h.id) as i64,
            },
        };
        let callback;
        if !r.is_null() {
            let list = buffer_list((*r).buffer.data, (*r).buffer.len as usize, h);
            (*list).refs += 1;
            argv[1] = Value {
                kind: 4,
                lock: 0,
                data: Payload { list },
            };
            garray::reovim_ga_clear(h.array, ptr::addr_of_mut!((*r).buffer));
            callback = ptr::addr_of_mut!((*r).callback);
            argv[2].data = Payload {
                string: (*r).kind.cast_mut(),
            };
        } else {
            argv[1] = Value {
                kind: 1,
                lock: 0,
                data: Payload {
                    number: read::<i32>(ch, h.exit_status) as i64,
                },
            };
            callback = ch.byte_add(h.exit_callback).cast();
            argv[2].data = Payload {
                string: c"exit".as_ptr().cast_mut().cast(),
            };
        }
        argv[2].kind = 2;
        let mut ret = value();
        evaluator::reovim_callback_call(h.evaluator, callback, 3, argv.as_mut_ptr(), &mut ret);
        ((*h.values).clear)(&mut ret);
        if !r.is_null() {
            value::reovim_tv_list_unref(h.values, argv[1].data.list);
        }
    }
}
unsafe fn terminal_alloc(buf: *mut c_void, ch: Channel, h: &Host) {
    unsafe {
        let opts = TerminalOptions {
            data: ch,
            width: read(ch, h.pty_width),
            height: read(ch, h.pty_height),
            pause: pause_native,
            write: write_native,
            resize: resize_native,
            resume: resume_native,
            close: term_close_native,
            force_crlf: false,
        };
        write(buf, h.buffer_channel, read::<u64>(ch, h.id) as i64);
        incref(ch, h);
        let term = (h.terminal_alloc)(buf, opts);
        write(ch, h.term, term);
    }
}
unsafe fn term_pause(pause: bool, ch: Channel, h: &Host) {
    unsafe {
        let output = ch.byte_add(h.process + (*h.proc).out);
        if read::<bool>(output, (*(*h.rstream).stream).closed) {
            return;
        }
        if pause {
            rstream::reovim_event_rstream_rstream_stop_inner(output, h.rstream);
        } else {
            rstream::reovim_event_rstream_rstream_start_inner(output, h.rstream);
        }
    }
}
unsafe fn term_write(bytes: *const u8, len: usize, ch: Channel, h: &Host) {
    unsafe {
        let input = ch.byte_add(h.process + (*h.proc).input);
        if read::<bool>(input, (*(*h.rstream).stream).closed) {
            (h.log)(1, 0);
            return;
        }
        let data = reovim_xmemdup(bytes.cast(), len, h.allocation);
        let buf = wstream::reovim_event_wstream_wstream_new_buffer(
            data,
            len,
            1,
            Some(free_bytes),
            h.wstream,
        );
        wstream::reovim_event_wstream_wstream_write(input, buf, h.wstream);
    }
}
unsafe fn term_resize(width: u16, height: u16, ch: Channel, h: &Host) {
    unsafe {
        (h.pty_resize)(ch.byte_add(h.process), width, height);
    }
}
unsafe fn term_resume(ch: Channel, h: &Host) {
    unsafe {
        (h.pty_resume)(ch.byte_add(h.process));
    }
}
unsafe fn term_delayed(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let ch = *argv;
        let p = ch.byte_add(h.process);
        let sh = &*(*h.rstream).stream;
        let ph = &*h.proc;
        if read::<usize>(p.byte_add(ph.input), sh.pending_reqs) != 0
            || read::<usize>(p.byte_add(ph.out), sh.pending_reqs) != 0
        {
            enqueue(
                read(ch, h.events_offset),
                delayed_native,
                ch,
                ptr::null_mut(),
                h,
            );
            return;
        }
        if !read::<*mut c_void>(ch, h.term).is_null() {
            (h.terminal_destroy)(ch.byte_add(h.term).cast());
        }
        decref(ch, h);
    }
}
unsafe fn term_close(ch: Channel, h: &Host) {
    unsafe {
        proc::reovim_event_proc_proc_stop(ch.byte_add(h.process), h.proc);
        enqueue(
            read(ch, h.events_offset),
            delayed_native,
            ch,
            ptr::null_mut(),
            h,
        );
    }
}
pub(crate) unsafe fn info_changed(ch: Channel, new: bool, h: &Host) {
    unsafe {
        let event = if new { h.chan_open } else { h.chan_info };
        if (h.has_event)(event) {
            incref(ch, h);
            enqueue(*h.events, info_native, ch, event as isize as *mut c_void, h);
        }
    }
}
unsafe fn info_event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let ch = *argv;
        let event = *argv.add(1) as isize as i32;
        let mut saved = mem::MaybeUninit::<SavedEvent>::uninit();
        let v = parser::reovim_get_v_event(h.evaluator, saved.as_mut_ptr());
        let mut arena = arena();
        let info = info(read(ch, h.id), &mut arena, h);
        let mut tv = value();
        (h.object_to_vim)(dict(info), &mut tv, ptr::null_mut());
        assert_eq!(tv.kind, 5);
        value::reovim_tv_dict_add_dict(h.values, v, c"info".as_ptr().cast(), 4, tv.data.dict);
        value::reovim_tv_dict_set_keys_readonly(h.values, v);
        (h.autocmd)(event, ptr::null(), ptr::null(), true, *h.curbuf);
        parser::reovim_restore_v_event(h.evaluator, v, saved.as_mut_ptr());
        reovim_arena_mem_free(reovim_arena_finish(&mut arena, h.allocation), h.allocation);
        decref(ch, h);
    }
}
unsafe fn job_running(id: u64, h: &Host) -> bool {
    unsafe {
        let ch = find(id, h);
        if ch.is_null() || read::<i32>(ch, h.kind) != 0 {
            return false;
        }
        let p = ch.byte_add(h.process);
        read::<i32>(p, (*h.proc).status) < 0 && read::<u64>(p, (*h.proc).stopped_time) == 0
    }
}
unsafe fn add(d: *mut ApiDict, key: &CStr, value: Object) {
    unsafe {
        let i = (*d).size;
        (*d).items.add(i).write(ApiPair {
            key: String { data: key.as_ptr().cast_mut().cast(), size: key.count_bytes() },
            value,
        });
        (*d).size = i + 1;
    }
}
unsafe fn api_array(arena: *mut Arena, size: usize, h: &Host) -> Array {
    unsafe {
        Array {
            size: 0,
            capacity: size,
            items: reovim_arena_alloc(arena, size * mem::size_of::<Object>(), true, h.allocation)
                .cast(),
        }
    }
}
unsafe fn info(id: u64, arena: *mut Arena, h: &Host) -> ApiDict {
    unsafe {
        let ch = find(id, h);
        if ch.is_null() {
            return ApiDict {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            };
        }
        let mut d = ApiDict {
            size: 0,
            capacity: 9,
            items: reovim_arena_alloc(arena, 9 * mem::size_of::<ApiPair>(), true, h.allocation)
                .cast(),
        };
        add(
            &mut d,
            c"id",
            number(read::<u64>(ch, h.id) as i64),
        );
        let desc = match read::<i32>(ch, h.kind) {
            0 => {
                let p = ch.byte_add(h.process);
                if read::<i32>(p, (*h.proc).kind) == (*h.proc).pty_kind {
                    let name = (h.pty_name)(p);
                    let value = string(name);
                    let copied = if value.data.string.size == 0 {
                        if arena.is_null() {
                            reovim_xstrdup(c"".as_ptr().cast(), h.allocation)
                        } else {
                            c"".as_ptr().cast_mut().cast()
                        }
                    } else {
                        reovim_arena_strdup(arena, name, h.allocation)
                    };
                    add(&mut d, c"pty", string(copied));
                }
                let args = read::<*mut *mut u8>(p, (*h.proc).argv);
                let mut n = 0;
                if !args.is_null() {
                    while !(*args.add(n)).is_null() {
                        n += 1;
                    }
                }
                let mut a = if args.is_null() {
                    Array {
                        size: 0,
                        capacity: 0,
                        items: ptr::null_mut(),
                    }
                } else {
                    api_array(arena, n, h)
                };
                for i in 0..n {
                    a.items.add(i).write(string(*args.add(i)));
                    a.size += 1;
                }
                add(
                    &mut d,
                    c"argv",
                    Object {
                        kind: 5,
                        data: ApiData { array: a },
                    },
                );
                c"job"
            }
            2 => c"stdio",
            3 => c"stderr",
            4 => {
                add(
                    &mut d,
                    c"internal",
                    Object {
                        kind: 1,
                        data: ApiData { boolean: true },
                    },
                );
                c"socket"
            }
            _ => c"socket",
        };
        add(
            &mut d,
            c"stream",
            string(desc.as_ptr().cast()),
        );
        let mode = if read::<bool>(ch, h.is_rpc) {
            add(
                &mut d,
                c"client",
                dict((*rpc_state(ch, h)).info),
            );
            c"rpc"
        } else {
            let term = read::<*mut c_void>(ch, h.term);
            if !term.is_null() {
                // terminal_buf is a pure handle getter; both aliases describe one snapshot.
                let buffer = (h.terminal_buf)(term);
                add(
                    &mut d,
                    c"buf",
                    Object {
                        kind: 8,
                        data: ApiData {
                            integer: buffer as i64,
                        },
                    },
                );
                add(
                    &mut d,
                    c"buffer",
                    Object {
                        kind: 8,
                        data: ApiData {
                            integer: buffer as i64,
                        },
                    },
                );
                add(
                    &mut d,
                    c"exitcode",
                    number(read::<i32>(ch, h.exit_status) as i64),
                );
                c"terminal"
            } else {
                c"bytes"
            }
        };
        add(
            &mut d,
            c"mode",
            string(mode.as_ptr().cast()),
        );
        d
    }
}
unsafe fn compare(a: *const c_void, b: *const c_void, _h: &Host) -> i32 {
    unsafe {
        match a.cast::<i64>().read().cmp(&b.cast::<i64>().read()) {
            core::cmp::Ordering::Less => -1,
            core::cmp::Ordering::Equal => 0,
            core::cmp::Ordering::Greater => 1,
        }
    }
}
unsafe fn all_info(arena: *mut Arena, h: &Host) -> Array {
    unsafe {
        let n = (*h.channels).set.hash.size as usize;
        let ids =
            reovim_arena_alloc(arena, n * mem::size_of::<i64>(), true, h.allocation).cast::<i64>();
        let count = (*h.channels).set.hash.keys as usize;
        assert!(count <= n);
        for i in 0..count {
            ids.add(i)
                .write((*h.channels).set.keys.cast::<u64>().add(i).read() as i64);
        }
        let ordered = if count == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(ids, count)
        };
        ordered.sort_unstable();
        let mut a = api_array(arena, count, h);
        for &id in ordered.iter() {
            a.items.add(a.size).write(dict(info(id as u64, arena, h)));
            a.size += 1;
        }
        a
    }
}
// Process/native platform initialization leaves OS-owned structs with their exact native layout.
#[allow(clippy::too_many_arguments)] // Native job ABI arguments.
unsafe fn job_start(
    argv: *mut *mut u8,
    exepath: *const u8,
    out: *const Reader,
    err: *const Reader,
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
    h: &Host,
) -> Channel {
    unsafe {
        let ch = alloc(0, h);
        ptr::copy_nonoverlapping(out, reader(ch, h.data_reader), 1);
        ptr::copy_nonoverlapping(err, reader(ch, h.err_reader), 1);
        write(ch, h.exit_callback, on_exit);
        let p = ch.byte_add(h.process);
        if pty {
            if detach {
                (h.error)(0, ptr::null(), 0);
                (h.shell_free)(argv);
                if !env.is_null() {
                    value::reovim_tv_dict_free(h.values, env);
                }
                destroy_early(ch, h);
                *status = 0;
                return ptr::null_mut();
            }
            (h.pty_init)(p, h.loop_, ch);
            if width > 0 {
                write(ch, h.pty_width, width);
            }
            if height > 0 {
                write(ch, h.pty_height, height);
            }
        } else {
            libuv_proc::reovim_event_libuv_proc_init(p, h.loop_, ch, h.libuv);
        }
        let ph = &*h.proc;
        write(p, ph.argv, argv);
        write(p, h.process_exepath, exepath);
        write(
            p,
            ph.cb,
            Some(proc_exit_native as unsafe extern "C" fn(*mut c_void, i32, Channel)),
        );
        write(
            p,
            h.process_state_cb,
            Some(proc_state_native as unsafe extern "C" fn(*mut c_void, bool, Channel)),
        );
        write(p, ph.events, read::<*mut q::Queue>(ch, h.events_offset));
        write(p, ph.detach, detach);
        write(p, h.process_cwd, cwd);
        write(p, h.process_env, env);
        write(p, h.process_overlapped, overlapped);
        if h.windows {
            write(p, h.process_noinherit, true);
        }
        let path = read::<*const u8>(p, h.process_exepath);
        let path = if path.is_null() { *argv } else { path };
        let cmd = reovim_xstrdup(path, h.allocation);
        let has_out;
        let mut has_err;
        if read::<i32>(p, ph.kind) == ph.pty_kind {
            has_out = true;
            has_err = false;
        } else {
            has_out = rpc_mode || set(reader(ch, h.data_reader));
            has_err = set(reader(ch, h.err_reader));
            write(p, ph.fwd_err, (*reader(ch, h.err_reader)).forward_error);
            if h.windows && !has_err && read::<bool>(p, ph.fwd_err) && read::<bool>(p, ph.detach) {
                has_err = true;
                write(p, ph.fwd_err, false);
            }
        }
        let has_in = stdin == 0;
        let result = proc::reovim_event_proc_proc_spawn(p, has_in, has_out, has_err, h.proc);
        if result != 0 {
            (h.error)(1, cmd.cast(), result as i64 as u64);
            reovim_xfree(cmd.cast(), h.allocation);
            let env = read::<*mut Dict>(p, h.process_env);
            if !env.is_null() {
                value::reovim_tv_dict_free(h.values, env);
            }
            destroy_early(ch, h);
            *status = read::<i32>(p, ph.status) as i64;
            return ptr::null_mut();
        }
        reovim_xfree(cmd.cast(), h.allocation);
        let env = read::<*mut Dict>(p, h.process_env);
        if !env.is_null() {
            value::reovim_tv_dict_free(h.values, env);
        }
        if has_in {
            wstream::reovim_event_wstream_wstream_init(p.byte_add(ph.input), 0, h.wstream);
        }
        if has_out {
            rstream::reovim_event_rstream_rstream_init(p.byte_add(ph.out), h.rstream);
        }
        if rpc_mode {
            rpc::reovim_rpc_channel_rpc_start(ch, h.rpc);
        } else if has_out {
            reader_start(reader(ch, h.data_reader), c"stdout".as_ptr().cast(), h);
            rstream::reovim_event_rstream_rstream_start(
                p.byte_add(ph.out),
                Some(data_native),
                ch,
                h.rstream,
            );
        }
        if has_err {
            reader_start(reader(ch, h.err_reader), c"stderr".as_ptr().cast(), h);
            rstream::reovim_event_rstream_rstream_init(p.byte_add(ph.err), h.rstream);
            rstream::reovim_event_rstream_rstream_start(
                p.byte_add(ph.err),
                Some(stderr_native),
                ch,
                h.rstream,
            );
        }
        *status = read::<u64>(ch, h.id) as i64;
        ch
    }
}
#[allow(clippy::too_many_arguments)] // Native connect ABI plus its uv request scratch.
unsafe fn connect(
    tcp: bool,
    address: *const u8,
    rpc_mode: bool,
    out: *const Reader,
    timeout: i32,
    error: *mut *const u8,
    req: *mut c_void,
    h: &Host,
) -> u64 {
    unsafe {
        let ch;
        if !tcp && rpc_mode && server::reovim_server_owns_pipe_address(address, h.server) {
            ch = alloc(4, h);
            write(ch, h.internal_cb, h.no_ref);
            rpc::reovim_rpc_channel_rpc_start(ch, h.rpc);
        } else {
            ch = alloc(1, h);
            let socket = ch.byte_add(h.socket_offset);
            if !socket::reovim_event_socket_connect(
                h.loop_, socket, tcp, address, timeout, error, req, h.socket,
            ) {
                decref(ch, h);
                return 0;
            }
            let sh = &*(*h.rstream).stream;
            write(
                socket,
                sh.internal_close_cb,
                Some(close_native as unsafe extern "C" fn(*mut c_void, Channel)),
            );
            write(socket, sh.internal_data, ch);
            wstream::reovim_event_wstream_wstream_init(socket, 0, h.wstream);
            rstream::reovim_event_rstream_rstream_init(socket, h.rstream);
            if rpc_mode {
                rpc::reovim_rpc_channel_rpc_start(ch, h.rpc);
            } else {
                ptr::copy_nonoverlapping(out, reader(ch, h.data_reader), 1);
                reader_start(reader(ch, h.data_reader), c"data".as_ptr().cast(), h);
                rstream::reovim_event_rstream_rstream_start(
                    socket,
                    Some(data_native),
                    ch,
                    h.rstream,
                );
            }
        }
        create_event(ch, address, h);
        read(ch, h.id)
    }
}
unsafe fn from_connection(watcher: *mut c_void, h: &Host) {
    unsafe {
        let ch = alloc(1, h);
        let socket = ch.byte_add(h.socket_offset);
        let result = socket::reovim_event_socket_socket_watcher_accept(watcher, socket, h.socket);
        if result != 0 {
            (h.log)(0, result);
            destroy_early(ch, h);
            return;
        }
        let sh = &*(*h.rstream).stream;
        write(
            socket,
            sh.internal_close_cb,
            Some(close_native as unsafe extern "C" fn(*mut c_void, Channel)),
        );
        write(socket, sh.internal_data, ch);
        wstream::reovim_event_wstream_wstream_init(socket, 0, h.wstream);
        rstream::reovim_event_rstream_rstream_init(socket, h.rstream);
        rpc::reovim_rpc_channel_rpc_start(ch, h.rpc);
        create_event(ch, watcher.byte_add(h.watcher_address).cast(), h);
    }
}
unsafe fn from_stdio(rpc_mode: bool, out: *const Reader, error: *mut *const u8, h: &Host) -> u64 {
    unsafe {
        if !*h.headless && !*h.embedded {
            *error = (h.translate)(c"can only be opened in headless mode".as_ptr().cast());
            return 0;
        }
        if *h.did_stdio {
            *error = (h.translate)(c"channel was already open".as_ptr().cast());
            return 0;
        }
        *h.did_stdio = true;
        let ch = alloc(2, h);
        let mut input = 0;
        let mut output = 1;
        if h.windows {
            if *h.embedded && (h.console)(0, 0) != 0 {
                input = (h.fd_duplicate)(0);
                (h.console)(1, input as isize);
                output = (h.fd_duplicate)(1);
                (h.console)(1, output as isize);
                let restart = (h.console)(2, 0) != 0;
                if restart {
                    (h.console)(3, 0);
                }
                if (h.console)(4, 0) == 0 && (restart || (h.console)(5, 0) == 0) {
                    (h.console)(6, 0);
                    let window = (h.console)(4, 0);
                    (h.console)(7, window);
                }
                (h.console)(8, 0);
                (h.console)(9, 0);
                (h.console)(10, 0);
            }
        } else if *h.embedded {
            input = (h.fd_duplicate)(0);
            output = (h.fd_duplicate)(1);
            (h.fd_redirect)(2, 1);
            (h.fd_redirect)(2, 0);
        }
        rstream::reovim_event_rstream_rstream_init_fd(
            h.loop_,
            ch.byte_add(h.stdio_in),
            input,
            h.rstream,
        );
        wstream::reovim_event_wstream_wstream_init_fd(
            h.loop_,
            ch.byte_add(h.stdio_out),
            output,
            0,
            h.wstream,
        );
        if rpc_mode {
            rpc::reovim_rpc_channel_rpc_start(ch, h.rpc);
        } else {
            ptr::copy_nonoverlapping(out, reader(ch, h.data_reader), 1);
            reader_start(reader(ch, h.data_reader), c"stdin".as_ptr().cast(), h);
            rstream::reovim_event_rstream_rstream_start(
                ch.byte_add(h.stdio_in),
                Some(data_native),
                ch,
                h.rstream,
            );
        }
        read(ch, h.id)
    }
}
unsafe extern "C" fn free_native(argv: *mut *mut c_void) {
    unsafe {
        free_event(argv, native_host());
    }
}
unsafe extern "C" fn event_native(argv: *mut *mut c_void) {
    unsafe {
        event(argv, native_host());
    }
}
unsafe extern "C" fn info_native(argv: *mut *mut c_void) {
    unsafe {
        info_event(argv, native_host());
    }
}
unsafe extern "C" fn delayed_native(argv: *mut *mut c_void) {
    unsafe {
        term_delayed(argv, native_host());
    }
}
unsafe extern "C" fn close_native(s: *mut c_void, ch: Channel) {
    unsafe {
        close_callback(s, ch, native_host());
    }
}
unsafe extern "C" fn data_native(
    s: *mut c_void,
    b: *const u8,
    n: usize,
    ch: Channel,
    eof: bool,
) -> usize {
    unsafe { data(s, b, n, ch, eof, native_host()) }
}
unsafe extern "C" fn stderr_native(
    s: *mut c_void,
    b: *const u8,
    n: usize,
    ch: Channel,
    eof: bool,
) -> usize {
    unsafe { stderr(s, b, n, ch, eof, native_host()) }
}
unsafe extern "C" fn proc_exit_native(p: *mut c_void, status: i32, ch: Channel) {
    unsafe {
        proc_exit(p, status, ch, native_host());
    }
}
unsafe extern "C" fn proc_state_native(p: *mut c_void, suspended: bool, ch: Channel) {
    unsafe {
        proc_state(p, suspended, ch, native_host());
    }
}
unsafe extern "C" fn pause_native(pause: bool, ch: Channel) {
    unsafe {
        term_pause(pause, ch, native_host());
    }
}
unsafe extern "C" fn write_native(b: *const u8, n: usize, ch: Channel) {
    unsafe {
        term_write(b, n, ch, native_host());
    }
}
unsafe extern "C" fn resize_native(w: u16, ht: u16, ch: Channel) {
    unsafe {
        term_resize(w, ht, ch, native_host());
    }
}
unsafe extern "C" fn resume_native(ch: Channel) {
    unsafe {
        term_resume(ch, native_host());
    }
}
unsafe extern "C" fn term_close_native(ch: Channel) {
    unsafe {
        term_close(ch, native_host());
    }
}
unsafe extern "C" fn free_bytes(p: *mut c_void) {
    unsafe { reovim_xfree(p, native_host().allocation) }
}
macro_rules! export{($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native channel/stream/value layouts and deferred callback lifetimes match the host.
 #[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty,)*h:*const Host)->$ret{unsafe{$kernel($($arg,)*&*h)}}
}}
export!(reovim_channel_channel_teardown,teardown,()->());
export!(reovim_channel_channel_free_all_mem,free_all,()->());
export!(reovim_channel_channel_close,close,(id:u64,part:i32,error:*mut *const u8)->bool);
export!(reovim_channel_channel_init,init,()->());
export!(reovim_channel_channel_alloc,alloc,(kind:i32)->Channel);
export!(reovim_channel_channel_create_event,create_event,(ch:Channel,source:*const u8)->());
export!(reovim_channel_channel_incref,incref,(ch:Channel)->());
export!(reovim_channel_channel_decref,decref,(ch:Channel)->());
export!(reovim_channel_callback_reader_free,reader_free,(r:*mut Reader)->());
export!(reovim_channel_callback_reader_start,reader_start,(r:*mut Reader,name:*const u8)->());
export!(reovim_channel_channel_destroy,destroy,(ch:Channel)->());
export!(reovim_channel_free_channel_event,free_event,(argv:*mut *mut c_void)->());
export!(reovim_channel_channel_destroy_early,destroy_early,(ch:Channel)->());
export!(reovim_channel_close_cb,close_callback,(s:*mut c_void,ch:Channel)->());
export!(reovim_channel_channel_job_start,job_start,(argv:*mut *mut u8,exepath:*const u8,out:*const Reader,err:*const Reader,on_exit:Callback,pty:bool,rpc_mode:bool,overlapped:bool,detach:bool,stdin:i32,cwd:*const u8,width:u16,height:u16,env:*mut Dict,status:*mut i64)->Channel);
export!(reovim_channel_channel_connect,connect,(tcp:bool,address:*const u8,rpc_mode:bool,out:*const Reader,timeout:i32,error:*mut *const u8,req:*mut c_void)->u64);
export!(reovim_channel_channel_from_connection,from_connection,(watcher:*mut c_void)->());
export!(reovim_channel_channel_from_stdio,from_stdio,(rpc_mode:bool,out:*const Reader,error:*mut *const u8)->u64);
export!(reovim_channel_channel_send,send,(id:u64,data:*mut u8,len:usize,owned:bool,error:*mut *const u8)->usize);
export!(reovim_channel_buffer_to_tv_list,buffer_list,(bytes:*const u8,len:usize)->*mut List);
export!(reovim_channel_on_channel_data,data,(s:*mut c_void,bytes:*const u8,n:usize,ch:Channel,eof:bool)->usize);
export!(reovim_channel_on_job_stderr,stderr,(s:*mut c_void,bytes:*const u8,n:usize,ch:Channel,eof:bool)->usize);
export!(reovim_channel_on_channel_output,output,(s:*mut c_void,ch:Channel,bytes:*const u8,n:usize,eof:bool,r:*mut Reader)->usize);
export!(reovim_channel_schedule_channel_event,schedule,(ch:Channel)->());
export!(reovim_channel_on_channel_event,event,(argv:*mut *mut c_void)->());
export!(reovim_channel_channel_reader_callbacks,reader_callbacks,(ch:Channel,r:*mut Reader)->());
export!(reovim_channel_channel_proc_exit_cb,proc_exit,(p:*mut c_void,status:i32,ch:Channel)->());
export!(reovim_channel_channel_proc_state_cb,proc_state,(p:*mut c_void,suspended:bool,ch:Channel)->());
export!(reovim_channel_channel_callback_call,callback_call,(ch:Channel,r:*mut Reader)->());
export!(reovim_channel_channel_terminal_alloc,terminal_alloc,(buf:*mut c_void,ch:Channel)->());
export!(reovim_channel_term_read_pause,term_pause,(pause:bool,ch:Channel)->());
export!(reovim_channel_term_write,term_write,(bytes:*const u8,len:usize,ch:Channel)->());
export!(reovim_channel_term_resize,term_resize,(width:u16,height:u16,ch:Channel)->());
export!(reovim_channel_term_resume,term_resume,(ch:Channel)->());
export!(reovim_channel_term_delayed_free,term_delayed,(argv:*mut *mut c_void)->());
export!(reovim_channel_term_close,term_close,(ch:Channel)->());
export!(reovim_channel_channel_info_changed,info_changed,(ch:Channel,new:bool)->());
export!(reovim_channel_set_info_event,info_event,(argv:*mut *mut c_void)->());
export!(reovim_channel_channel_job_running,job_running,(id:u64)->bool);
export!(reovim_channel_channel_info,info,(id:u64,arena:*mut Arena)->ApiDict);
export!(reovim_channel_int64_t_cmp,compare,(a:*const c_void,b:*const c_void)->i32);
export!(reovim_channel_channel_all_info,all_info,(arena:*mut Arena)->Array);

// Existing Rust consumers receive these Rust function pointers directly. The C ABI
// signatures stay unchanged; all state access still uses the canonical Native host.
macro_rules! native_export {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native arguments/layout and deferred callbacks obey the statically registered channel host.
 #[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret {unsafe{$kernel($($arg,)*native_host())}}
}}
native_export!(reovim_channel_find_native,find,(id:u64)->Channel);
native_export!(reovim_channel_incref_native,incref,(ch:Channel)->());
native_export!(reovim_channel_decref_native,decref,(ch:Channel)->());
native_export!(reovim_channel_close_native,close,(id:u64,part:i32,error:*mut *const u8)->bool);
native_export!(reovim_channel_info_changed_native,info_changed,(ch:Channel,new:bool)->());
native_export!(reovim_channel_each_native,each,(visit:unsafe extern "C" fn(Channel,*mut c_void),data:*mut c_void)->());
native_export!(reovim_channel_from_connection_native,from_connection,(watcher:*mut c_void)->());
native_export!(reovim_channel_reader_free_native,reader_free,(r:*mut Reader)->());
native_export!(reovim_channel_create_event_native,create_event,(ch:Channel,source:*const u8)->());
native_export!(reovim_channel_terminal_alloc_native,terminal_alloc,(buf:*mut c_void,ch:Channel)->());
native_export!(reovim_channel_job_running_native,job_running,(id:u64)->bool);
native_export!(reovim_channel_send_native,send,(id:u64,data:*mut u8,len:usize,owned:bool,error:*mut *const u8)->usize);
native_export!(reovim_channel_info_native,info,(id:u64,arena:*mut Arena)->ApiDict);
native_export!(reovim_channel_all_info_native,all_info,(arena:*mut Arena)->Array);
/// # Safety
/// By-value callback readers move their owned callback/buffer references into the new channel.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_channel_job_start_native(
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
    unsafe {
        job_start(
            argv,
            exepath,
            ptr::addr_of!(out),
            ptr::addr_of!(err),
            on_exit,
            pty,
            rpc_mode,
            overlapped,
            detach,
            stdin,
            cwd,
            width,
            height,
            env,
            status,
            native_host(),
        )
    }
}
/// # Safety
/// The by-value callback reader transfers its owned references only on successful creation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_channel_from_stdio_native(
    rpc_mode: bool,
    out: Reader,
    error: *mut *const u8,
) -> u64 {
    unsafe { from_stdio(rpc_mode, ptr::addr_of!(out), error, native_host()) }
}

crate::foundations::layout!(
    reovim_channel_layout,
    TerminalOptions {
        data,
        width,
        height,
        pause,
        write,
        resize,
        resume,
        close,
        force_crlf
    },
    Reader {
        callback,
        dict,
        buffer,
        eof,
        buffered,
        forward_error,
        kind
    },
    Host {
        allocation,
        array,
        values,
        expression,
        evaluator,
        rpc,
        rstream,
        wstream,
        proc,
        libuv,
        socket,
        server,
        channels,
        next_id,
        did_stdio,
        print_callback,
        loop_,
        events,
        exiting,
        headless,
        embedded,
        ui_channel,
        curbuf,
        channel_size,
        id,
        refs,
        events_offset,
        kind,
        process,
        socket_offset,
        stdio_in,
        stdio_out,
        err_closed,
        internal_cb,
        internal_closed,
        is_rpc,
        detach,
        rpc_offset,
        term,
        data_reader,
        err_reader,
        exit_callback,
        exit_status,
        busy,
        scheduled,
        process_exepath,
        process_state_cb,
        process_cwd,
        process_env,
        process_overlapped,
        process_noinherit,
        pty_width,
        pty_height,
        buffer_channel,
        watcher_address,
        errors,
        no_ref,
        list_len,
        chan_open,
        chan_info,
        windows,
        debug,
        translate,
        redirect_stderr,
        fd_write,
        fd_duplicate,
        fd_redirect,
        console,
        pty_init,
        pty_close_master,
        pty_name,
        pty_resize,
        pty_resume,
        terminal_receive,
        terminal_close,
        terminal_destroy,
        terminal_state,
        terminal_alloc,
        terminal_buf,
        free_luaref,
        shell_free,
        error,
        log,
        debug_source,
        log_created,
        object_to_vim,
        json,
        has_event,
        autocmd,
        restart,
        exit
    }
);
