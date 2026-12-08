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
use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_object_to_vim_native as reovim_api_object_to_vim_native;
use crate::{
    allocation::{
        Arena, reovim_arena_alloc, reovim_arena_finish, reovim_arena_mem_free, reovim_arena_strdup,
        reovim_xcalloc, reovim_xfree, reovim_xmemdup, reovim_xstrdup,
    },
    autocmd::dispatch::direct::has_event,
    garray,
    os_shell::reovim_shell_free_argv,
    script::api_object::{
        ApiArray as Array, ApiData, ApiDict, ApiObject as Object, ApiPair, ApiString as String,
    },
    upcalls_l6_grid::{
        reovim_upcall_l6g_terminal_receive as reovim_terminal_receive,
        reovim_upcall_l6g_terminal_set_state as reovim_terminal_set_state,
    },
    value::{self, Callback, Dict, List, Payload, Value, abi_types::CallbackReader as Reader},
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
use std::cell::RefCell;
use std::collections::BTreeMap;

thread_local! {
    static CHANNELS: RefCell<BTreeMap<u64, Channel>> = const { RefCell::new(BTreeMap::new()) };
}
type Channel = *mut c_void;
const CHANNEL_SIZE: usize = 2008;
const REFS: usize = 8;
const EVENTS_OFFSET: usize = 16;
const KIND: usize = 24;
const PROCESS: usize = 32;
const SOCKET_OFFSET: usize = 32;
const STDIO_IN: usize = 32;
const STDIO_OUT: usize = 496;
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
const BUFFER_CHANNEL: usize = 10176;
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
pub mod channel_hf {
    use super::{super::multiqueue as q, retired};
    use crate::startup::globals_retired;
    #[cfg(feature = "exitfree")]
    use crate::value::Callback;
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
    #[cfg(feature = "exitfree")]
    #[inline(always)]
    pub(crate) fn print_callback() -> *mut Callback {
        globals_retired::on_print.get().cast()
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
    pub(crate) fn exiting() -> *const bool {
        globals_retired::exiting.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn ui_channel() -> *const u64 {
        globals_retired::ui_client_channel_id
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn curbuf() -> *mut *mut c_void {
        globals_retired::curbuf.get().cast()
    }
    #[inline(always)]
    pub(crate) fn errors() -> [*const u8; 5] {
        [
            (&raw const globals_retired::e_invchan).cast(),
            (&raw const globals_retired::e_invstream).cast(),
            (&raw const globals_retired::e_invstreamrpc).cast(),
            c"Can't send data to closed stream".as_ptr().cast(),
            c"Can't send raw data to rpc channel".as_ptr().cast(),
        ]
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
fn string(p: Option<&CStr>) -> Object {
    Object {
        kind: 4,
        data: ApiData {
            string: match p {
                None => String {
                    data: ptr::null_mut(),
                    size: 0,
                },
                Some(s) => String {
                    data: s.as_ptr().cast_mut().cast(),
                    size: s.to_bytes().len(),
                },
            },
        },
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
fn set(r: &Reader) -> bool {
    r.callback.kind != 0 || !r.dict.is_null()
}
pub(crate) fn instream_offset(kind: i32) -> Option<usize> {
    match kind {
        0 => Some(PROCESS + crate::event::proc_host::INPUT),
        1 => Some(SOCKET_OFFSET),
        2 => Some(STDIO_OUT),
        _ => None,
    }
}
pub(crate) fn is_main_part(part: i32) -> bool {
    matches!(part, 3 | 4)
}
pub(crate) fn stream_kind_name(kind: i32) -> &'static CStr {
    match kind {
        0 => c"job",
        2 => c"stdio",
        3 => c"stderr",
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
    match kind {
        2 => (1, next_id),
        3 => (2, next_id),
        _ => (next_id, next_id.wrapping_add(1)),
    }
}
unsafe fn rpc_state(ch: Channel) -> *mut rpc::State {
    // SAFETY: `ch` is a live `Channel` allocation of `CHANNEL_SIZE` bytes; `RPC_OFFSET` is in-bounds.
    unsafe { ch.byte_add(RPC_OFFSET).cast() }
}
pub(crate) fn find(id: u64) -> Channel {
    CHANNELS.with_borrow(|m| m.get(&id).copied().unwrap_or(ptr::null_mut()))
}
pub(crate) fn for_each(cb: extern "C" fn(*mut c_void, *mut c_void), ctx: *mut c_void) {
    let snapshot: Vec<Channel> = CHANNELS.with_borrow(|m| m.values().copied().collect());
    for ch in snapshot {
        cb(ch, ctx);
    }
}
fn put(id: u64, ch: Channel) {
    CHANNELS.with_borrow_mut(|m| {
        m.insert(id, ch);
    });
}
fn remove(id: u64) {
    CHANNELS.with_borrow_mut(|m| {
        m.remove(&id);
    });
}
pub(crate) fn snapshot() -> Vec<Channel> {
    CHANNELS.with_borrow(|m| m.values().copied().collect())
}
fn sorted_ids() -> Vec<u64> {
    CHANNELS.with_borrow(|m| m.keys().copied().collect())
}
unsafe fn enqueue(
    events: *mut q::Queue,
    callback: unsafe extern "C" fn(*mut *mut c_void),
    ch: Channel,
    arg: *mut c_void,
) {
    // SAFETY: `events` is a live `MultiQueue` and `callback` expects `(ch, arg)` in `argv[0..2]`.
    unsafe {
        let mut ev = q::Event {
            handler: Some(callback),
            argv: [ptr::null_mut(); 10],
        };
        ev.argv[0] = ch;
        ev.argv[1] = arg;
        q::reovim_multiqueue_put_event(events, ev)
    }
}
pub(crate) unsafe fn alloc(kind: i32) -> Channel {
    // SAFETY: Main thread; allocates a zeroed `Channel` of `CHANNEL_SIZE` bytes and registers it.
    unsafe {
        let ch = reovim_xcalloc(1, CHANNEL_SIZE);
        let (id, next) = alloc_channel_id(kind, channel_hf::next_id());
        channel_hf::set_next_id(next);
        assert!(id <= i64::MAX as u64);
        write(ch, ID, id);
        write(
            ch,
            EVENTS_OFFSET,
            q::reovim_multiqueue_new_child(*channel_hf::events()),
        );
        write(ch, REFS, 1usize);
        write(ch, EXIT_STATUS, -1i32);
        write(ch, KIND, kind);
        write(ch, DETACH, false);
        put(id, ch);
        ch
    }
}
pub(crate) unsafe fn incref(ch: Channel) {
    // SAFETY: `ch` is a live `Channel` pointer.
    unsafe {
        write(ch, REFS, read::<usize>(ch, REFS).wrapping_add(1));
    }
}
pub(crate) unsafe fn decref(ch: Channel) {
    // SAFETY: `ch` is a live `Channel` pointer; when refs hit 0, deferred free is queued.
    unsafe {
        let refs = read::<usize>(ch, REFS).wrapping_sub(1);
        write(ch, REFS, refs);
        if refs == 0 {
            enqueue(*channel_hf::events(), free_event, ch, ptr::null_mut());
        }
    }
}
pub(crate) unsafe fn reader_free(r: *mut Reader) {
    // SAFETY: `r` points to an initialized `CallbackReader`.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(ptr::addr_of_mut!((*r).callback));
        garray::reovim_ga_clear(ptr::addr_of_mut!((*r).buffer));
    }
}
fn reader_start(r: &mut Reader, name: &'static CStr) {
    // SAFETY: `r.buffer` is freshly zeroed or cleared and `name` is a static NUL-terminated C string.
    unsafe {
        garray::reovim_ga_init(&raw mut r.buffer, mem::size_of::<*mut u8>() as i32, 32);
        r.kind = name.as_ptr().cast();
    }
}
unsafe fn destroy(ch: Channel) {
    // SAFETY: `ch` is a channel being torn down with zero remaining references.
    unsafe {
        if read::<bool>(ch, IS_RPC) {
            rpc::free(ch);
        }
        if read::<i32>(ch, KIND) == 0 {
            proc::reovim_event_proc_proc_free(ch.byte_add(PROCESS));
        }
        reader_free(reader(ch, DATA_READER));
        reader_free(reader(ch, ERR_READER));
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(ch.byte_add(EXIT_CALLBACK).cast());
        q::reovim_multiqueue_free(read(ch, EVENTS_OFFSET));
        reovim_xfree(ch);
    }
}
unsafe extern "C" fn free_event(argv: *mut *mut c_void) {
    // SAFETY: Queued by `decref`/`destroy_early` with `argv[0]` pointing to the `Channel`.
    unsafe {
        let ch = *argv;
        remove(read(ch, ID));
        destroy(ch);
    }
}
unsafe fn destroy_early(ch: Channel) {
    // SAFETY: `ch` was just allocated by `alloc` on the main thread and failed initialization.
    unsafe {
        let prev = channel_hf::next_id().wrapping_sub(1);
        channel_hf::set_next_id(prev);
        if read::<u64>(ch, ID) != prev {
            std::process::abort()
        }
        remove(read(ch, ID));
        write(ch, ID, 0u64);
        let refs = read::<usize>(ch, REFS).wrapping_sub(1);
        write(ch, REFS, refs);
        if refs != 0 {
            std::process::abort()
        }
        enqueue(*channel_hf::events(), free_event, ch, ptr::null_mut());
    }
}
pub(crate) unsafe fn close(id: u64, part: i32, error: *mut *const u8) -> bool {
    // SAFETY: Main thread; `error` is either null or a valid out-pointer for a static error string.
    unsafe {
        let ch = find(id);
        let mut ignored = ptr::null();
        let err = if error.is_null() { &mut ignored } else { error };
        if ch.is_null() {
            if id < channel_hf::next_id() {
                return true;
            }
            *err = channel_hf::errors()[0];
            return false;
        }
        let main = is_main_part(part);
        if main {
            if read::<bool>(ch, IS_RPC) {
                rpc::close(ch);
            } else if part == 3 {
                *err = channel_hf::errors()[1];
                return false;
            }
        } else if matches!(part, 0 | 1) && read::<bool>(ch, IS_RPC) {
            *err = channel_hf::errors()[2];
            return false;
        }
        let sh = &*super::rstream_host::rstream_hf::stream();
        match read::<i32>(ch, KIND) {
            1 => {
                if !main {
                    *err = channel_hf::errors()[1];
                    return false;
                }
                rstream::reovim_event_rstream_rstream_may_close(ch.byte_add(SOCKET_OFFSET));
            }
            0 => {
                let p = ch.byte_add(PROCESS);
                if part == 0 || main {
                    stream::may_close(p.byte_add(crate::event::proc_host::INPUT), sh);
                }
                if part == 1 || main {
                    rstream::reovim_event_rstream_rstream_may_close(
                        p.byte_add(crate::event::proc_host::OUT),
                    );
                }
                if matches!(part, 2 | 4) {
                    rstream::reovim_event_rstream_rstream_may_close(
                        p.byte_add(crate::event::proc_host::ERR),
                    );
                }
                if read::<i32>(p, proc_host::KIND) == crate::event::proc_host::PTY_KIND && part == 4
                {
                    retired::pty_proc_close_master(p);
                }
            }
            2 => {
                if part == 0 || main {
                    rstream::reovim_event_rstream_rstream_may_close(ch.byte_add(STDIO_IN));
                }
                if part == 1 || main {
                    stream::may_close(ch.byte_add(STDIO_OUT), sh);
                }
                if part == 2 {
                    *err = channel_hf::errors()[1];
                    return false;
                }
            }
            3 => {
                if !matches!(part, 2 | 4) {
                    *err = channel_hf::errors()[1];
                    return false;
                }
                if !read::<bool>(ch, ERR_CLOSED) {
                    write(ch, ERR_CLOSED, true);
                    if !*channel_hf::exiting() {
                        retired::stderr_redirect();
                    }
                    decref(ch);
                }
            }
            4 => {
                if !main {
                    *err = channel_hf::errors()[1];
                    return false;
                }
                if !read::<*mut c_void>(ch, TERM).is_null() {
                    crate::upcalls::reovim_lua_free_ref(read(ch, INTERNAL_CB));
                    write(ch, INTERNAL_CB, NO_REF);
                    write(ch, INTERNAL_CLOSED, true);
                    retired::terminal_close(ch.byte_add(TERM).cast(), 0);
                    write(ch, EXIT_STATUS, 0i32);
                } else {
                    decref(ch);
                }
            }
            _ => {}
        }
        true
    }
}
pub(crate) unsafe fn teardown() {
    // SAFETY: Main thread; closes every registered channel in `CHANNELS`.
    unsafe {
        for ch in snapshot() {
            close(read(ch, ID), 4, ptr::null_mut());
        }
    }
}
#[cfg(feature = "exitfree")]
pub(crate) unsafe fn free_all() {
    // SAFETY: Runs under `exitfree` shutdown; destroys all remaining channels and clears the table.
    unsafe {
        let remaining: Vec<Channel> = CHANNELS.with_borrow_mut(|m| {
            let v = m.values().copied().collect();
            m.clear();
            v
        });
        for ch in remaining {
            destroy(ch);
        }
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(channel_hf::print_callback());
    }
}
pub(crate) unsafe fn init() {
    // SAFETY: Editor startup on main thread; allocates stderr channel and initializes RPC subsystem.
    unsafe {
        alloc(3);
        rpc::init();
    }
}
pub(crate) unsafe fn create_event(ch: Channel, _source: *const u8) {
    // SAFETY: `ch` is a newly created live `Channel`.
    unsafe {
        info_changed(ch, true);
    }
}
unsafe extern "C" fn close_callback(_s: *mut c_void, ch: Channel) {
    // SAFETY: Stream close callback receives a live `Channel` holding a reference.
    unsafe {
        decref(ch);
    }
}
unsafe fn instream(ch: Channel) -> *mut c_void {
    // SAFETY: `ch` is a live `Channel` with a valid stream kind (0, 1, or 2).
    unsafe {
        let offset =
            instream_offset(read::<i32>(ch, KIND)).unwrap_or_else(|| std::process::abort());
        ch.byte_add(offset)
    }
}
pub(crate) unsafe fn send(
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
            *error = channel_hf::errors()[0];
        } else {
            match read::<i32>(ch, KIND) {
                3 => {
                    if read::<bool>(ch, ERR_CLOSED) {
                        *error = channel_hf::errors()[3];
                    } else {
                        written = retired::os_write(2, data, len, false).max(0) as usize;
                    }
                }
                4 => {
                    if read::<bool>(ch, IS_RPC) {
                        *error = channel_hf::errors()[4];
                    } else {
                        let term = read::<*mut c_void>(ch, TERM);
                        if term.is_null() || read::<bool>(ch, INTERNAL_CLOSED) {
                            *error = channel_hf::errors()[3];
                        } else {
                            reovim_terminal_receive(term, data, len);
                            written = len;
                        }
                    }
                }
                _ => {
                    let input = instream(ch);
                    if read::<bool>(input, super::stream_host::CLOSED) {
                        *error = channel_hf::errors()[3];
                    } else if read::<bool>(ch, IS_RPC) {
                        *error = channel_hf::errors()[4];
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
unsafe fn output(
    _stream: *mut c_void,
    ch: Channel,
    bytes: *const u8,
    count: usize,
    eof: bool,
    r: *mut Reader,
) -> usize {
    // SAFETY: `ch` is a live `Channel`, `r` is its data/err reader, and `bytes` is valid for `count` bytes.
    unsafe {
        let term = read::<*mut c_void>(ch, TERM);
        if !term.is_null() {
            reovim_terminal_receive(term, bytes, count);
        }
        if eof {
            (*r).eof = true;
        }
        if WINDOWS && (*r).forward_error && count > 0 {
            return retired::os_write(1, bytes, count, false).max(0) as usize;
        }
        if set(&*r) {
            garray::reovim_ga_concat_len(ptr::addr_of_mut!((*r).buffer), bytes, count);
            schedule(ch);
        }
        count
    }
}
unsafe extern "C" fn data(
    stream: *mut c_void,
    bytes: *const u8,
    count: usize,
    ch: Channel,
    eof: bool,
) -> usize {
    // SAFETY: Rstream read callback receives a live `Channel` and `count`-byte buffer.
    unsafe { output(stream, ch, bytes, count, eof, reader(ch, DATA_READER)) }
}
unsafe extern "C" fn stderr(
    stream: *mut c_void,
    bytes: *const u8,
    count: usize,
    ch: Channel,
    eof: bool,
) -> usize {
    // SAFETY: Rstream stderr callback receives a live `Channel` and `count`-byte buffer.
    unsafe { output(stream, ch, bytes, count, eof, reader(ch, ERR_READER)) }
}
unsafe fn schedule(ch: Channel) {
    // SAFETY: `ch` is a live `Channel` on the main thread.
    unsafe {
        if !read::<bool>(ch, SCHEDULED) {
            if !read::<bool>(ch, BUSY) {
                enqueue(read(ch, EVENTS_OFFSET), event, ch, ptr::null_mut());
                incref(ch);
            }
            write(ch, SCHEDULED, true);
        }
    }
}
unsafe extern "C" fn event(argv: *mut *mut c_void) {
    // SAFETY: Queued by `schedule` with `argv[0]` pointing to a refcounted `Channel`.
    unsafe {
        let ch = *argv;
        write(ch, BUSY, true);
        write(ch, SCHEDULED, false);
        let status = read::<i32>(ch, EXIT_STATUS);
        reader_callbacks(ch, reader(ch, DATA_READER));
        reader_callbacks(ch, reader(ch, ERR_READER));
        if status > -1 {
            callback_call(ch, ptr::null_mut());
            write(ch, EXIT_STATUS, -1i32);
        }
        write(ch, BUSY, false);
        if read::<bool>(ch, SCHEDULED) {
            enqueue(read(ch, EVENTS_OFFSET), event, ch, ptr::null_mut());
            incref(ch);
        }
        decref(ch);
    }
}
unsafe fn reader_callbacks(ch: Channel, r: *mut Reader) {
    // SAFETY: `ch` is a live `Channel` and `r` is one of its initialized `CallbackReader`s.
    unsafe {
        if (*r).buffered {
            if (*r).eof {
                if !(*r).dict.is_null() {
                    if value::reovim_tv_dict_find((*r).dict, (*r).kind, -1).is_null() {
                        let bytes = if (*r).buffer.len > 0 {
                            core::slice::from_raw_parts((*r).buffer.data, (*r).buffer.len as usize)
                        } else {
                            &[]
                        };
                        let list = buffer_list(bytes);
                        value::reovim_tv_dict_add_list(
                            (*r).dict,
                            (*r).kind,
                            CStr::from_ptr((*r).kind.cast()).count_bytes(),
                            list,
                        );
                    } else {
                        let kind_cstr =
                            (!(*r).kind.is_null()).then(|| CStr::from_ptr((*r).kind.cast()));
                        retired::channel_error(2, kind_cstr, read(ch, ID));
                    }
                } else {
                    callback_call(ch, r);
                }
                (*r).eof = false;
            }
        } else {
            let eof = (*r).eof;
            if (*r).buffer.len > 0 {
                callback_call(ch, r);
            }
            if eof {
                callback_call(ch, r);
                (*r).eof = false;
            }
        }
    }
}
unsafe extern "C" fn proc_exit(_p: *mut c_void, status: i32, ch: Channel) {
    // SAFETY: Process exit callback receives a live refcounted `Channel`.
    unsafe {
        if !read::<*mut c_void>(ch, TERM).is_null() {
            retired::terminal_close(ch.byte_add(TERM).cast(), status);
        }
        if !*channel_hf::exiting() && *channel_hf::ui_channel() == read::<u64>(ch, ID) {
            retired::ui_client_attach_to_restarted_server();
            if *channel_hf::ui_channel() == read::<u64>(ch, ID) {
                proc::exit_on_closed_native(status);
            }
        }
        let exited = status >= 0;
        if exited && read::<Callback>(ch, EXIT_CALLBACK).kind != 0 {
            schedule(ch);
        }
        if exited {
            write(ch, EXIT_STATUS, status);
        }
        decref(ch);
    }
}
unsafe extern "C" fn proc_state(_p: *mut c_void, suspended: bool, ch: Channel) {
    // SAFETY: Process state callback receives a live `Channel`.
    unsafe {
        let term = read::<*mut c_void>(ch, TERM);
        if !term.is_null() {
            reovim_terminal_set_state(term, suspended);
        }
    }
}
unsafe fn callback_call(ch: Channel, r: *mut Reader) {
    // SAFETY: `ch` is a live `Channel` and `r` is either null (exit callback) or a valid `Reader`.
    unsafe {
        let mut argv = [value(); 4];
        argv[0] = Value {
            kind: 1,
            lock: 0,
            data: Payload {
                number: read::<u64>(ch, ID) as i64,
            },
        };
        let callback;
        if !r.is_null() {
            let bytes = if (*r).buffer.len > 0 {
                core::slice::from_raw_parts((*r).buffer.data, (*r).buffer.len as usize)
            } else {
                &[]
            };
            let list = buffer_list(bytes);
            (*list).refs += 1;
            argv[1] = Value {
                kind: 4,
                lock: 0,
                data: Payload { list },
            };
            garray::reovim_ga_clear(ptr::addr_of_mut!((*r).buffer));
            callback = ptr::addr_of_mut!((*r).callback);
            argv[2].data = Payload {
                string: (*r).kind.cast_mut(),
            };
        } else {
            argv[1] = Value {
                kind: 1,
                lock: 0,
                data: Payload {
                    number: read::<i32>(ch, EXIT_STATUS) as i64,
                },
            };
            callback = ch.byte_add(EXIT_CALLBACK).cast();
            argv[2].data = Payload {
                string: c"exit".as_ptr().cast_mut().cast(),
            };
        }
        argv[2].kind = 2;
        let mut ret = value();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(
            callback,
            3,
            argv.as_mut_ptr(),
            &mut ret,
        );
        crate::value::typval_retired::entry_tv_clear(&mut ret);
        if !r.is_null() {
            value::reovim_tv_list_unref(argv[1].data.list);
        }
    }
}
pub(crate) unsafe fn terminal_alloc(buf: *mut c_void, ch: Channel) {
    // SAFETY: `buf` is a valid `buf_T*` and `ch` is a live PTY `Channel`.
    unsafe {
        let opts = crate::value::abi_types::TerminalOptions {
            data: ch,
            width: read(ch, PTY_WIDTH),
            height: read(ch, PTY_HEIGHT),
            read_pause_cb: term_pause as *const () as *mut c_void,
            write_cb: term_write as *const () as *mut c_void,
            resize_cb: term_resize as *const () as *mut c_void,
            resume_cb: term_resume as *const () as *mut c_void,
            close_cb: term_close as *const () as *mut c_void,
            force_crlf: false,
        };
        write(buf, BUFFER_CHANNEL, read::<u64>(ch, ID) as i64);
        incref(ch);
        let term = crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_alloc(buf, opts);
        write(ch, TERM, term);
    }
}
unsafe extern "C" fn term_pause(pause: bool, ch: Channel) {
    // SAFETY: Terminal callback receives a live PTY `Channel`.
    unsafe {
        let output = ch.byte_add(PROCESS + crate::event::proc_host::OUT);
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
        let input = ch.byte_add(PROCESS + crate::event::proc_host::INPUT);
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
        retired::pty_proc_resize(ch.byte_add(PROCESS), width, height);
    }
}
unsafe extern "C" fn term_resume(ch: Channel) {
    // SAFETY: Terminal callback receives a live PTY `Channel`.
    unsafe {
        retired::pty_proc_resume(ch.byte_add(PROCESS));
    }
}
unsafe extern "C" fn term_delayed(argv: *mut *mut c_void) {
    // SAFETY: Queued by `term_close` with `argv[0]` pointing to a refcounted PTY `Channel`.
    unsafe {
        let ch = *argv;
        let p = ch.byte_add(PROCESS);
        if read::<usize>(
            p.byte_add(crate::event::proc_host::INPUT),
            stream_host::PENDING_REQS,
        ) != 0
            || read::<usize>(
                p.byte_add(crate::event::proc_host::OUT),
                stream_host::PENDING_REQS,
            ) != 0
        {
            enqueue(read(ch, EVENTS_OFFSET), term_delayed, ch, ptr::null_mut());
            return;
        }
        if !read::<*mut c_void>(ch, TERM).is_null() {
            retired::terminal_destroy(ch.byte_add(TERM).cast());
        }
        decref(ch);
    }
}
unsafe extern "C" fn term_close(ch: Channel) {
    // SAFETY: Terminal callback receives a live PTY `Channel`.
    unsafe {
        proc::reovim_event_proc_proc_stop(ch.byte_add(PROCESS));
        enqueue(read(ch, EVENTS_OFFSET), term_delayed, ch, ptr::null_mut());
    }
}
pub(crate) unsafe fn info_changed(ch: Channel, new: bool) {
    // SAFETY: `ch` is a live `Channel` on the main thread.
    unsafe {
        let event = if new { CHAN_OPEN } else { CHAN_INFO };
        if has_event(event) {
            incref(ch);
            enqueue(
                *channel_hf::events(),
                info_event,
                ch,
                event as isize as *mut c_void,
            );
        }
    }
}
unsafe extern "C" fn info_event(argv: *mut *mut c_void) {
    // SAFETY: Queued by `info_changed` with `argv[0] = ch` and `argv[1] = event`.
    unsafe {
        let ch = *argv;
        let event = *argv.add(1) as isize as i32;
        let mut saved = crate::empty_saved_event();
        let v = crate::upcalls_l4_eval::reovim_upcall_l4e_p_get_v_event(&mut saved);
        let mut arena = arena();
        let info = info(read(ch, ID), &mut arena);
        let mut tv = value();
        reovim_api_object_to_vim_native(dict(info), &mut tv, ptr::null_mut());
        assert_eq!(tv.kind, 5);
        value::reovim_tv_dict_add_dict(v, c"info".as_ptr().cast(), 4, tv.data.dict);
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
pub(crate) unsafe fn job_running(id: u64) -> bool {
    // SAFETY: Main thread; inspects registered channel if present.
    unsafe {
        let ch = find(id);
        if ch.is_null() || read::<i32>(ch, KIND) != 0 {
            return false;
        }
        let p = ch.byte_add(PROCESS);
        read::<i32>(p, proc_host::STATUS) < 0 && read::<u64>(p, proc_host::STOPPED_TIME) == 0
    }
}
fn add(d: &mut ApiDict, key: &'static CStr, value: Object) {
    assert!(!d.items.is_null() && d.size < d.capacity);
    // SAFETY: `d.items` has `d.capacity` allocated `ApiPair` slots and `d.size < d.capacity`.
    unsafe {
        d.items.add(d.size).write(ApiPair {
            key: String {
                data: key.as_ptr().cast_mut().cast(),
                size: key.count_bytes(),
            },
            value,
        });
    }
    d.size += 1;
}
fn api_array(arena: Option<&mut Arena>, size: usize) -> Array {
    let arena_ptr = arena.map_or(ptr::null_mut(), |a| &raw mut *a);
    // SAFETY: `arena_ptr` is either null or a valid `Arena`.
    unsafe {
        Array {
            size: 0,
            capacity: size,
            items: reovim_arena_alloc(arena_ptr, size * mem::size_of::<Object>(), true).cast(),
        }
    }
}
pub(crate) unsafe fn info(id: u64, arena: *mut Arena) -> ApiDict {
    // SAFETY: Main thread; `arena` is either null or a valid `Arena`.
    unsafe {
        let ch = find(id);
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
            items: reovim_arena_alloc(arena, 9 * mem::size_of::<ApiPair>(), true).cast(),
        };
        add(&mut d, c"id", number(read::<u64>(ch, ID) as i64));
        let kind = read::<i32>(ch, KIND);
        if kind == 0 {
            let p = ch.byte_add(PROCESS);
            if read::<i32>(p, proc_host::KIND) == crate::event::proc_host::PTY_KIND {
                let name = retired::pty_proc_tty_name(p);
                let name_cstr = (!name.is_null()).then(|| CStr::from_ptr(name.cast()));
                let copied = if name_cstr.is_none_or(|s| s.to_bytes().is_empty()) {
                    if arena.is_null() {
                        reovim_xstrdup(c"".as_ptr().cast())
                    } else {
                        c"".as_ptr().cast_mut().cast()
                    }
                } else {
                    reovim_arena_strdup(arena, name)
                };
                let copied_cstr = (!copied.is_null()).then(|| CStr::from_ptr(copied.cast()));
                add(&mut d, c"pty", string(copied_cstr));
            }
            let args = read::<*mut *mut u8>(p, crate::event::proc_host::ARGV);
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
                api_array(arena.as_mut(), n)
            };
            for i in 0..n {
                let arg = *args.add(i);
                let arg_cstr = (!arg.is_null()).then(|| CStr::from_ptr(arg.cast()));
                a.items.add(i).write(string(arg_cstr));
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
        } else if kind == 4 {
            add(
                &mut d,
                c"internal",
                Object {
                    kind: 1,
                    data: ApiData { boolean: true },
                },
            );
        }
        let desc = stream_kind_name(kind);
        add(&mut d, c"stream", string(Some(desc)));
        let is_rpc = read::<bool>(ch, IS_RPC);
        let term = if is_rpc {
            ptr::null_mut()
        } else {
            read::<*mut c_void>(ch, TERM)
        };
        if is_rpc {
            add(&mut d, c"client", dict((*rpc_state(ch)).info));
        } else if !term.is_null() {
            // terminal_buf is a pure handle getter; both aliases describe one snapshot.
            let buffer = retired::terminal_buf(term);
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
                number(read::<i32>(ch, EXIT_STATUS) as i64),
            );
        }
        let mode = channel_mode_name(is_rpc, !term.is_null());
        add(&mut d, c"mode", string(Some(mode)));
        d
    }
}
pub(crate) unsafe fn all_info(arena: *mut Arena) -> Array {
    // SAFETY: Main thread; `arena` is either null or a valid `Arena`.
    unsafe {
        let ordered = sorted_ids();
        let mut a = api_array(arena.as_mut(), ordered.len());
        for id in ordered {
            a.items.add(a.size).write(dict(info(id, arena)));
            a.size += 1;
        }
        a
    }
}
// Process/native platform initialization leaves OS-owned structs with their exact native layout.
#[allow(clippy::too_many_arguments)] // Native job ABI arguments.
pub(crate) unsafe fn job_start(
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
        let ch = alloc(0);
        *reader(ch, DATA_READER) = out;
        *reader(ch, ERR_READER) = err;
        write(ch, EXIT_CALLBACK, on_exit);
        let p = ch.byte_add(PROCESS);
        if pty {
            if detach {
                retired::channel_error(0, None, 0);
                reovim_shell_free_argv(argv);
                if !env.is_null() {
                    value::reovim_tv_dict_free(env);
                }
                destroy_early(ch);
                *status = 0;
                return ptr::null_mut();
            }
            crate::upcalls_features::reovim_upcall_feat_pty_proc_init(p, channel_hf::loop_(), ch);
            if width > 0 {
                write(ch, PTY_WIDTH, width);
            }
            if height > 0 {
                write(ch, PTY_HEIGHT, height);
            }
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
        write(
            p,
            crate::event::proc_host::EVENTS,
            read::<*mut q::Queue>(ch, EVENTS_OFFSET),
        );
        write(p, proc_host::DETACH, detach);
        write(p, PROCESS_CWD, cwd);
        write(p, PROCESS_ENV, env);
        write(p, PROCESS_OVERLAPPED, overlapped);
        if WINDOWS {
            write(p, PROCESS_NOINHERIT, true);
        }
        let path = read::<*const u8>(p, PROCESS_EXEPATH);
        let path = if path.is_null() { *argv } else { path };
        let path_bytes = CStr::from_ptr(path.cast()).to_bytes();
        let mut cmd = Vec::with_capacity(path_bytes.len() + 1);
        cmd.extend_from_slice(path_bytes);
        cmd.push(0);
        let has_out;
        let mut has_err;
        if read::<i32>(p, proc_host::KIND) == crate::event::proc_host::PTY_KIND {
            has_out = true;
            has_err = false;
        } else {
            has_out = rpc_mode || set(&*reader(ch, DATA_READER));
            has_err = set(&*reader(ch, ERR_READER));
            write(
                p,
                proc_host::FWD_ERR,
                (*reader(ch, ERR_READER)).forward_error,
            );
            if WINDOWS
                && !has_err
                && read::<bool>(p, proc_host::FWD_ERR)
                && read::<bool>(p, proc_host::DETACH)
            {
                has_err = true;
                write(p, proc_host::FWD_ERR, false);
            }
        }
        let has_in = stdin == 0;
        let result = proc::reovim_event_proc_proc_spawn(p, has_in, has_out, has_err);
        if result != 0 {
            retired::channel_error(
                1,
                CStr::from_bytes_with_nul(&cmd).ok(),
                result as i64 as u64,
            );
            let env = read::<*mut Dict>(p, PROCESS_ENV);
            if !env.is_null() {
                value::reovim_tv_dict_free(env);
            }
            destroy_early(ch);
            *status = read::<i32>(p, proc_host::STATUS) as i64;
            return ptr::null_mut();
        }
        drop(cmd);
        let env = read::<*mut Dict>(p, PROCESS_ENV);
        if !env.is_null() {
            value::reovim_tv_dict_free(env);
        }
        if has_in {
            wstream::reovim_event_wstream_wstream_init(
                p.byte_add(crate::event::proc_host::INPUT),
                0,
            );
        }
        if has_out {
            rstream::reovim_event_rstream_rstream_init(p.byte_add(crate::event::proc_host::OUT));
        }
        if rpc_mode {
            rpc::start(ch);
        } else if has_out {
            reader_start(&mut *reader(ch, DATA_READER), c"stdout");
            rstream::reovim_event_rstream_rstream_start(
                p.byte_add(crate::event::proc_host::OUT),
                Some(data),
                ch,
            );
        }
        if has_err {
            reader_start(&mut *reader(ch, ERR_READER), c"stderr");
            rstream::reovim_event_rstream_rstream_init(p.byte_add(crate::event::proc_host::ERR));
            rstream::reovim_event_rstream_rstream_start(
                p.byte_add(crate::event::proc_host::ERR),
                Some(stderr),
                ch,
            );
        }
        *status = read::<u64>(ch, ID) as i64;
        ch
    }
}
#[allow(clippy::too_many_arguments)] // Native connect ABI plus its uv request scratch.
pub(crate) unsafe fn connect(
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
            ch = alloc(4);
            write(ch, INTERNAL_CB, NO_REF);
            rpc::start(ch);
        } else {
            ch = alloc(1);
            let socket = ch.byte_add(SOCKET_OFFSET);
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
                *reader(ch, DATA_READER) = ptr::read(out);
                reader_start(&mut *reader(ch, DATA_READER), c"data");
                rstream::reovim_event_rstream_rstream_start(socket, Some(data), ch);
            }
        }
        create_event(ch, address);
        read(ch, ID)
    }
}
pub(crate) unsafe fn connect_with_stack_req(
    tcp: bool,
    address: *const u8,
    rpc_mode: bool,
    on_output: Reader,
    timeout: i32,
    error: *mut *const u8,
) -> u64 {
    // `sizeof(uv_connect_t) == 96` on macOS arm64 / Linux x86_64.
    let mut request = [0u64; 12];
    // SAFETY: `request` provides 96-byte 8-byte-aligned scratch storage for `uv_connect_t`.
    unsafe {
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
}
pub(crate) unsafe fn from_connection(watcher: *mut c_void) {
    // SAFETY: `watcher` is a live `SocketWatcher` ready to accept an incoming connection.
    unsafe {
        let ch = alloc(1);
        let socket = ch.byte_add(SOCKET_OFFSET);
        let result = socket::reovim_event_socket_socket_watcher_accept(watcher, socket);
        if result != 0 {
            retired::log_accept_error(result);
            destroy_early(ch);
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
pub(crate) unsafe fn from_stdio(rpc_mode: bool, out: Reader, error: *mut *const u8) -> u64 {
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
        let ch = alloc(2);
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
                if retired::console_noop(4, 0) == 0 && (restart || retired::console_noop(5, 0) == 0)
                {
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
        rstream::reovim_event_rstream_rstream_init_fd(
            channel_hf::loop_(),
            ch.byte_add(STDIO_IN),
            input,
        );
        wstream::reovim_event_wstream_wstream_init_fd(
            channel_hf::loop_(),
            ch.byte_add(STDIO_OUT),
            output,
            0,
        );
        if rpc_mode {
            rpc::start(ch);
        } else {
            *reader(ch, DATA_READER) = out;
            reader_start(&mut *reader(ch, DATA_READER), c"stdin");
            rstream::reovim_event_rstream_rstream_start(ch.byte_add(STDIO_IN), Some(data), ch);
        }
        read(ch, ID)
    }
}
unsafe extern "C" fn free_bytes(p: *mut c_void) {
    // SAFETY: Wstream buffer callback frees payload allocated by `reovim_xmemdup`/`xmalloc`.
    unsafe { reovim_xfree(p) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instream_offset_and_main_part() {
        assert_eq!(
            instream_offset(0),
            Some(PROCESS + crate::event::proc_host::INPUT)
        );
        assert_eq!(instream_offset(1), Some(SOCKET_OFFSET));
        assert_eq!(instream_offset(2), Some(STDIO_OUT));
        assert_eq!(instream_offset(3), None);

        assert!(is_main_part(3));
        assert!(is_main_part(4));
        assert!(!is_main_part(0));
        assert!(!is_main_part(2));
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
        let mut a = 1u8;
        let mut b = 2u8;
        let mut c = 3u8;
        let pa = (&raw mut a).cast::<c_void>();
        let pb = (&raw mut b).cast::<c_void>();
        let pc = (&raw mut c).cast::<c_void>();
        put(9002, pb);
        put(9001, pa);
        put(9003, pc);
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
        remove(9001);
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
}
