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
    garray, maps,
    os_shell::reovim_shell_free_argv,
    script::api_object::{
        ApiArray as Array, ApiData, ApiDict, ApiObject as Object, ApiPair, ApiString as String,
    },
    terminal::{reovim_terminal_receive, reovim_terminal_set_state},
    value::{
        self, Callback, Dict, List, Payload, Value,
        expression::{
            self,
            evaluator::{
                self, CallbackReader as Reader,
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
pub(crate) const ID: usize = 0;
pub(crate) const INTERNAL_CB: usize = 32;
pub(crate) const INTERNAL_CLOSED: usize = 36;
pub(crate) const DETACH: usize = 1753;
pub(crate) const RPC_OFFSET: usize = 1760;
pub(crate) const TERM: usize = 1848;
pub(crate) const NO_REF: i32 = -2;
pub(crate) const WINDOWS: bool = cfg!(windows);
pub(crate) const DEBUG: bool = false;
pub type Host = u8;
pub(crate) mod channel_hf {
    use super::{
        super::{
            libuv_proc, libuv_proc_host, multiqueue as q, proc_host, rpc_channel as rpc,
            rstream_host, server, socket_host, wstream,
        },
        retired,
    };
    use crate::{
        allocation::AllocationHost,
        foundations::{garray_retired::reovim_array_host, memory_retired::reovim_allocation_host},
        garray::ArrayHost,
        maps::Map,
        startup::globals_retired,
        value::{
            Callback, ValueHost,
            expression::{
                ExpressionHost,
                evaluator::{EvaluatorHost, retired::hosts::reovim_expression_host},
            },
        },
    };
    use core::ffi::c_void;
    #[inline(always)]
    pub(crate) fn allocation() -> *const AllocationHost {
        &raw const reovim_allocation_host
    }
    #[inline(always)]
    pub(crate) fn array() -> *const ArrayHost {
        &raw const reovim_array_host
    }
    #[inline(always)]
    pub(crate) fn values() -> *const ValueHost {
        &raw const crate::value::typval_retired::reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn expression() -> *const ExpressionHost {
        (&raw const reovim_expression_host).cast()
    }
    #[inline(always)]
    pub(crate) fn evaluator() -> *const EvaluatorHost {
        &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
    }
    #[inline(always)]
    pub(crate) fn rpc() -> *const rpc::Host {
        &raw const rpc::retired::reovim_rpc_channel_host
    }
    #[inline(always)]
    pub(crate) fn rstream() -> *const rstream_host::Host {
        &raw const libuv_proc::retired::reovim_rstream_host
    }
    #[inline(always)]
    pub(crate) fn wstream() -> *const wstream::Host {
        &raw const libuv_proc::retired::reovim_wstream_host
    }
    #[inline(always)]
    pub(crate) fn proc() -> *const proc_host::Host {
        &raw const libuv_proc::retired::reovim_proc_host
    }
    #[inline(always)]
    pub(crate) fn libuv() -> *const libuv_proc_host::Host {
        &raw const libuv_proc::retired::reovim_libuv_proc_host
    }
    #[inline(always)]
    pub(crate) fn socket() -> *const socket_host::Host {
        &raw const libuv_proc::retired::reovim_socket_host
    }
    #[inline(always)]
    pub(crate) fn server() -> *const server::Host {
        &raw const libuv_proc::retired::reovim_server_host
    }
    #[inline(always)]
    pub(crate) fn channels() -> *mut Map {
        (&raw mut globals_retired::channels).cast()
    }
    #[inline(always)]
    pub(crate) fn next_id() -> *mut u64 {
        &raw mut retired::NEXT_CHAN_ID
    }
    #[inline(always)]
    pub(crate) fn did_stdio() -> *mut bool {
        &raw mut retired::DID_STDIO
    }
    #[inline(always)]
    pub(crate) fn print_callback() -> *mut Callback {
        (&raw mut globals_retired::on_print).cast()
    }
    #[inline(always)]
    pub(crate) fn loop_() -> *mut c_void {
        (&raw mut globals_retired::main_loop).cast()
    }
    #[inline(always)]
    pub(crate) fn events() -> *mut *mut q::Queue {
        (&raw mut globals_retired::main_loop)
            .wrapping_byte_add(retired::LOOP_EVENTS_OFFSET)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn exiting() -> *const bool {
        (&raw const globals_retired::exiting).cast()
    }
    #[inline(always)]
    pub(crate) fn headless() -> *const bool {
        (&raw const globals_retired::headless_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn embedded() -> *const bool {
        (&raw const globals_retired::embedded_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn ui_channel() -> *const u64 {
        (&raw const globals_retired::ui_client_channel_id).cast()
    }
    #[inline(always)]
    pub(crate) fn curbuf() -> *mut *mut c_void {
        (&raw mut globals_retired::curbuf).cast()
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
pub(crate) unsafe fn native_host() -> &'static Host {
    &retired::reovim_channel_host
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
unsafe fn rpc_state(ch: Channel, _h: &Host) -> *mut rpc::State {
    unsafe { ch.byte_add(RPC_OFFSET).cast() }
}
pub(crate) unsafe fn find(id: u64, _h: &Host) -> Channel {
    unsafe {
        let p = maps::reovim_map_ref(
            channel_hf::channels(),
            ptr::addr_of!(id).cast(),
            8,
            1,
            mem::size_of::<Channel>(),
            ptr::null_mut(),
            channel_hf::array(),
        );
        if p.is_null() {
            ptr::null_mut()
        } else {
            p.cast::<Channel>().read()
        }
    }
}
unsafe fn put(ch: Channel, _h: &Host) {
    unsafe {
        let id = read::<u64>(ch, ID);
        let empty: Channel = ptr::null_mut();
        let p = maps::reovim_map_put_ref(
            channel_hf::channels(),
            ptr::addr_of!(id).cast(),
            8,
            1,
            mem::size_of::<Channel>(),
            ptr::addr_of!(empty).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            channel_hf::array(),
        );
        p.cast::<Channel>().write(ch);
    }
}
unsafe fn remove(id: u64, _h: &Host) {
    unsafe {
        let mut key = id;
        let mut old: Channel = ptr::null_mut();
        maps::reovim_map_del(
            channel_hf::channels(),
            ptr::addr_of_mut!(key).cast(),
            8,
            1,
            mem::size_of::<Channel>(),
            ptr::addr_of_mut!(old).cast(),
            ptr::null_mut(),
            channel_hf::array(),
        );
    }
}
pub(crate) unsafe fn each(
    visit: unsafe extern "C" fn(Channel, *mut c_void),
    data: *mut c_void,
    _h: &Host,
) {
    unsafe {
        let mut i = 0;
        while i < (*channel_hf::channels()).set.hash.keys {
            let ch = (*channel_hf::channels())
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
    _h: &Host,
) {
    unsafe {
        let mut ev = q::Event {
            handler: Some(callback),
            argv: [ptr::null_mut(); 10],
        };
        ev.argv[0] = ch;
        ev.argv[1] = arg;
        q::reovim_multiqueue_put_event(events, ev, channel_hf::allocation())
    }
}
unsafe fn alloc(kind: i32, h: &Host) -> Channel {
    unsafe {
        let ch = reovim_xcalloc(1, CHANNEL_SIZE, channel_hf::allocation());
        let id = match kind {
            2 => 1,
            3 => 2,
            _ => {
                let n = *channel_hf::next_id();
                *channel_hf::next_id() = n.wrapping_add(1);
                n
            }
        };
        assert!(id <= i64::MAX as u64);
        write(ch, ID, id);
        write(
            ch,
            EVENTS_OFFSET,
            q::reovim_multiqueue_new_child(*channel_hf::events(), channel_hf::allocation()),
        );
        write(ch, REFS, 1usize);
        write(ch, EXIT_STATUS, -1i32);
        write(ch, KIND, kind);
        write(ch, DETACH, false);
        put(ch, h);
        ch
    }
}
pub(crate) unsafe fn incref(ch: Channel, _h: &Host) {
    unsafe {
        write(ch, REFS, read::<usize>(ch, REFS).wrapping_add(1));
    }
}
pub(crate) unsafe fn decref(ch: Channel, h: &Host) {
    unsafe {
        let refs = read::<usize>(ch, REFS).wrapping_sub(1);
        write(ch, REFS, refs);
        if refs == 0 {
            enqueue(*channel_hf::events(), free_native, ch, ptr::null_mut(), h);
        }
    }
}
unsafe fn reader_free(r: *mut Reader, _h: &Host) {
    unsafe {
        expression::reovim_callback_free(
            channel_hf::expression(),
            ptr::addr_of_mut!((*r).callback),
        );
        garray::reovim_ga_clear(channel_hf::array(), ptr::addr_of_mut!((*r).buffer));
    }
}
unsafe fn reader_start(r: *mut Reader, name: *const u8, _h: &Host) {
    unsafe {
        garray::reovim_ga_init(
            channel_hf::array(),
            ptr::addr_of_mut!((*r).buffer),
            mem::size_of::<*mut u8>() as i32,
            32,
        );
        (*r).kind = name;
    }
}
unsafe fn destroy(ch: Channel, h: &Host) {
    unsafe {
        if read::<bool>(ch, IS_RPC) {
            rpc::reovim_rpc_channel_rpc_free(ch, channel_hf::rpc());
        }
        if read::<i32>(ch, KIND) == 0 {
            proc::reovim_event_proc_proc_free(ch.byte_add(PROCESS), channel_hf::proc());
        }
        reader_free(reader(ch, DATA_READER), h);
        reader_free(reader(ch, ERR_READER), h);
        expression::reovim_callback_free(
            channel_hf::expression(),
            ch.byte_add(EXIT_CALLBACK).cast(),
        );
        q::reovim_multiqueue_free(read(ch, EVENTS_OFFSET), channel_hf::allocation());
        reovim_xfree(ch, channel_hf::allocation());
    }
}
unsafe fn free_event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let ch = *argv;
        remove(read(ch, ID), h);
        destroy(ch, h);
    }
}
unsafe fn destroy_early(ch: Channel, h: &Host) {
    unsafe {
        *channel_hf::next_id() = (*channel_hf::next_id()).wrapping_sub(1);
        if read::<u64>(ch, ID) != *channel_hf::next_id() {
            std::process::abort()
        }
        remove(read(ch, ID), h);
        write(ch, ID, 0u64);
        let refs = read::<usize>(ch, REFS).wrapping_sub(1);
        write(ch, REFS, refs);
        if refs != 0 {
            std::process::abort()
        }
        enqueue(*channel_hf::events(), free_native, ch, ptr::null_mut(), h);
    }
}
pub(crate) unsafe fn close(id: u64, part: i32, error: *mut *const u8, h: &Host) -> bool {
    unsafe {
        let ch = find(id, h);
        let mut ignored = ptr::null();
        let err = if error.is_null() { &mut ignored } else { error };
        if ch.is_null() {
            if id < *channel_hf::next_id() {
                return true;
            }
            *err = channel_hf::errors()[0];
            return false;
        }
        let main = matches!(part, 3 | 4);
        if main {
            if read::<bool>(ch, IS_RPC) {
                rpc::reovim_rpc_channel_rpc_close(ch, channel_hf::rpc());
            } else if part == 3 {
                *err = channel_hf::errors()[1];
                return false;
            }
        } else if matches!(part, 0 | 1) && read::<bool>(ch, IS_RPC) {
            *err = channel_hf::errors()[2];
            return false;
        }
        let _ph = &*channel_hf::proc();
        let sh = &*super::rstream_host::rstream_hf::stream();
        match read::<i32>(ch, KIND) {
            1 => {
                if !main {
                    *err = channel_hf::errors()[1];
                    return false;
                }
                rstream::reovim_event_rstream_rstream_may_close(
                    ch.byte_add(SOCKET_OFFSET),
                    channel_hf::rstream(),
                );
            }
            0 => {
                let p = ch.byte_add(PROCESS);
                if part == 0 || main {
                    stream::may_close(p.byte_add(crate::event::proc_host::INPUT), sh);
                }
                if part == 1 || main {
                    rstream::reovim_event_rstream_rstream_may_close(
                        p.byte_add(crate::event::proc_host::OUT),
                        channel_hf::rstream(),
                    );
                }
                if matches!(part, 2 | 4) {
                    rstream::reovim_event_rstream_rstream_may_close(
                        p.byte_add(crate::event::proc_host::ERR),
                        channel_hf::rstream(),
                    );
                }
                if read::<i32>(p, proc_host::KIND) == crate::event::proc_host::PTY_KIND && part == 4
                {
                    retired::pty_proc_close_master(p);
                }
            }
            2 => {
                if part == 0 || main {
                    rstream::reovim_event_rstream_rstream_may_close(
                        ch.byte_add(STDIO_IN),
                        channel_hf::rstream(),
                    );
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
                        retired::reovim_channel_stderr_redirect();
                    }
                    decref(ch, h);
                }
            }
            4 => {
                if !main {
                    *err = channel_hf::errors()[1];
                    return false;
                }
                if !read::<*mut c_void>(ch, TERM).is_null() {
                    retired::api_free_luaref(read(ch, INTERNAL_CB));
                    write(ch, INTERNAL_CB, NO_REF);
                    write(ch, INTERNAL_CLOSED, true);
                    retired::terminal_close(ch.byte_add(TERM).cast(), 0);
                    write(ch, EXIT_STATUS, 0i32);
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
        while i < (*channel_hf::channels()).set.hash.keys {
            let ch = (*channel_hf::channels())
                .values
                .cast::<Channel>()
                .add(i as usize)
                .read();
            close(read(ch, ID), 4, ptr::null_mut(), h);
            i += 1;
        }
    }
}
unsafe fn free_all(h: &Host) {
    unsafe {
        let mut i = 0;
        while i < (*channel_hf::channels()).set.hash.keys {
            destroy(
                (*channel_hf::channels())
                    .values
                    .cast::<Channel>()
                    .add(i as usize)
                    .read(),
                h,
            );
            i += 1;
        }
        maps::reovim_map_destroy(channel_hf::channels(), channel_hf::array());
        expression::reovim_callback_free(channel_hf::expression(), channel_hf::print_callback());
    }
}
unsafe fn init(h: &Host) {
    unsafe {
        alloc(3, h);
        rpc::reovim_rpc_channel_rpc_init(channel_hf::rpc());
    }
}
unsafe fn create_event(ch: Channel, source: *const u8, h: &Host) {
    unsafe {
        if DEBUG {
            let source = if source.is_null() {
                retired::reovim_channel_debug_source()
            } else {
                source
            };
            assert!(read::<u64>(ch, ID) <= i64::MAX as u64);
            let mut arena = arena();
            let info = info(read(ch, ID), &mut arena, h);
            let mut tv = value();
            reovim_api_object_to_vim_native(dict(info), &mut tv, ptr::null_mut());
            assert_eq!(tv.kind, 5);
            let json = retired::reovim_channel_json(&mut tv);
            retired::reovim_channel_log_created(read(ch, ID), source, json);
            reovim_xfree(json.cast(), channel_hf::allocation());
            reovim_arena_mem_free(
                reovim_arena_finish(&mut arena, channel_hf::allocation()),
                channel_hf::allocation(),
            );
        }
        info_changed(ch, true, h);
    }
}
unsafe fn close_callback(_s: *mut c_void, ch: Channel, h: &Host) {
    unsafe {
        decref(ch, h);
    }
}
unsafe fn instream(ch: Channel, _h: &Host) -> *mut c_void {
    unsafe {
        ch.byte_add(match read::<i32>(ch, KIND) {
            0 => PROCESS + crate::event::proc_host::INPUT,
            1 => SOCKET_OFFSET,
            2 => STDIO_OUT,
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
            *error = retired::reovim_channel_translate(channel_hf::errors()[0]);
        } else {
            match read::<i32>(ch, KIND) {
                3 => {
                    if read::<bool>(ch, ERR_CLOSED) {
                        *error = retired::reovim_channel_translate(channel_hf::errors()[3]);
                    } else {
                        written = retired::os_write(2, data, len, false).max(0) as usize;
                    }
                }
                4 => {
                    if read::<bool>(ch, IS_RPC) {
                        *error = retired::reovim_channel_translate(channel_hf::errors()[4]);
                    } else {
                        let term = read::<*mut c_void>(ch, TERM);
                        if term.is_null() || read::<bool>(ch, INTERNAL_CLOSED) {
                            *error = retired::reovim_channel_translate(channel_hf::errors()[3]);
                        } else {
                            reovim_terminal_receive(term, data, len);
                            written = len;
                        }
                    }
                }
                _ => {
                    let input = instream(ch, h);
                    if read::<bool>(input, super::stream_host::CLOSED) {
                        *error = retired::reovim_channel_translate(channel_hf::errors()[3]);
                    } else if read::<bool>(ch, IS_RPC) {
                        *error = retired::reovim_channel_translate(channel_hf::errors()[4]);
                    } else {
                        let payload = if owned {
                            data.cast()
                        } else {
                            reovim_xmemdup(data.cast(), len, channel_hf::allocation())
                        };
                        let buffer = wstream::reovim_event_wstream_wstream_new_buffer(
                            payload,
                            len,
                            1,
                            Some(free_bytes),
                            channel_hf::wstream(),
                        );
                        written = if wstream::reovim_event_wstream_wstream_write(
                            input,
                            buffer,
                            channel_hf::wstream(),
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
            reovim_xfree(data.cast(), channel_hf::allocation());
        }
        written
    }
}
unsafe fn buffer_list(bytes: *const u8, len: usize, _h: &Host) -> *mut List {
    unsafe {
        let list = value::reovim_tv_list_alloc(channel_hf::values(), LIST_LEN);
        value::reovim_tv_list_append_string(channel_hf::values(), list, c"".as_ptr().cast(), 0);
        if len > 0 {
            parser::reovim_encode_list_write(channel_hf::evaluator(), list.cast(), bytes, len);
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
        if set(r) {
            garray::reovim_ga_concat_len(
                channel_hf::array(),
                ptr::addr_of_mut!((*r).buffer),
                bytes,
                count,
            );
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
    unsafe { output(stream, ch, bytes, count, eof, reader(ch, DATA_READER), h) }
}
unsafe fn stderr(
    stream: *mut c_void,
    bytes: *const u8,
    count: usize,
    ch: Channel,
    eof: bool,
    h: &Host,
) -> usize {
    unsafe { output(stream, ch, bytes, count, eof, reader(ch, ERR_READER), h) }
}
unsafe fn schedule(ch: Channel, h: &Host) {
    unsafe {
        if !read::<bool>(ch, SCHEDULED) {
            if !read::<bool>(ch, BUSY) {
                enqueue(
                    read(ch, EVENTS_OFFSET),
                    event_native,
                    ch,
                    ptr::null_mut(),
                    h,
                );
                incref(ch, h);
            }
            write(ch, SCHEDULED, true);
        }
    }
}
unsafe fn event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let ch = *argv;
        write(ch, BUSY, true);
        write(ch, SCHEDULED, false);
        let status = read::<i32>(ch, EXIT_STATUS);
        reader_callbacks(ch, reader(ch, DATA_READER), h);
        reader_callbacks(ch, reader(ch, ERR_READER), h);
        if status > -1 {
            callback_call(ch, ptr::null_mut(), h);
            write(ch, EXIT_STATUS, -1i32);
        }
        write(ch, BUSY, false);
        if read::<bool>(ch, SCHEDULED) {
            enqueue(
                read(ch, EVENTS_OFFSET),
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
                    if value::reovim_tv_dict_find(channel_hf::values(), (*r).dict, (*r).kind, -1)
                        .is_null()
                    {
                        let list = buffer_list((*r).buffer.data, (*r).buffer.len as usize, h);
                        value::reovim_tv_dict_add_list(
                            channel_hf::values(),
                            (*r).dict,
                            (*r).kind,
                            CStr::from_ptr((*r).kind.cast()).count_bytes(),
                            list,
                        );
                    } else {
                        retired::reovim_channel_error(2, (*r).kind, read(ch, ID));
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
            schedule(ch, h);
        }
        if exited {
            write(ch, EXIT_STATUS, status);
        }
        decref(ch, h);
    }
}
unsafe fn proc_state(_p: *mut c_void, suspended: bool, ch: Channel, _h: &Host) {
    unsafe {
        let term = read::<*mut c_void>(ch, TERM);
        if !term.is_null() {
            reovim_terminal_set_state(term, suspended);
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
                number: read::<u64>(ch, ID) as i64,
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
            garray::reovim_ga_clear(channel_hf::array(), ptr::addr_of_mut!((*r).buffer));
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
        evaluator::reovim_callback_call(
            channel_hf::evaluator(),
            callback,
            3,
            argv.as_mut_ptr(),
            &mut ret,
        );
        crate::value::typval_retired::entry_tv_clear(&mut ret);
        if !r.is_null() {
            value::reovim_tv_list_unref(channel_hf::values(), argv[1].data.list);
        }
    }
}
unsafe fn terminal_alloc(buf: *mut c_void, ch: Channel, h: &Host) {
    unsafe {
        let opts = TerminalOptions {
            data: ch,
            width: read(ch, PTY_WIDTH),
            height: read(ch, PTY_HEIGHT),
            pause: pause_native,
            write: write_native,
            resize: resize_native,
            resume: resume_native,
            close: term_close_native,
            force_crlf: false,
        };
        write(buf, BUFFER_CHANNEL, read::<u64>(ch, ID) as i64);
        incref(ch, h);
        let term = retired::terminal_alloc(buf, opts);
        write(ch, TERM, term);
    }
}
unsafe fn term_pause(pause: bool, ch: Channel, _h: &Host) {
    unsafe {
        let output = ch.byte_add(PROCESS + crate::event::proc_host::OUT);
        if read::<bool>(output, super::stream_host::CLOSED) {
            return;
        }
        if pause {
            rstream::reovim_event_rstream_rstream_stop_inner(output, channel_hf::rstream());
        } else {
            rstream::reovim_event_rstream_rstream_start_inner(output, channel_hf::rstream());
        }
    }
}
unsafe fn term_write(bytes: *const u8, len: usize, ch: Channel, _h: &Host) {
    unsafe {
        let input = ch.byte_add(PROCESS + crate::event::proc_host::INPUT);
        if read::<bool>(input, super::stream_host::CLOSED) {
            retired::reovim_channel_log(1, 0);
            return;
        }
        let data = reovim_xmemdup(bytes.cast(), len, channel_hf::allocation());
        let buf = wstream::reovim_event_wstream_wstream_new_buffer(
            data,
            len,
            1,
            Some(free_bytes),
            channel_hf::wstream(),
        );
        wstream::reovim_event_wstream_wstream_write(input, buf, channel_hf::wstream());
    }
}
unsafe fn term_resize(width: u16, height: u16, ch: Channel, _h: &Host) {
    unsafe {
        retired::pty_proc_resize(ch.byte_add(PROCESS), width, height);
    }
}
unsafe fn term_resume(ch: Channel, _h: &Host) {
    unsafe {
        retired::pty_proc_resume(ch.byte_add(PROCESS));
    }
}
unsafe fn term_delayed(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let ch = *argv;
        let p = ch.byte_add(PROCESS);
        let _ph = &*channel_hf::proc();
        if read::<usize>(
            p.byte_add(crate::event::proc_host::INPUT),
            stream_host::PENDING_REQS,
        ) != 0
            || read::<usize>(
                p.byte_add(crate::event::proc_host::OUT),
                stream_host::PENDING_REQS,
            ) != 0
        {
            enqueue(
                read(ch, EVENTS_OFFSET),
                delayed_native,
                ch,
                ptr::null_mut(),
                h,
            );
            return;
        }
        if !read::<*mut c_void>(ch, TERM).is_null() {
            retired::terminal_destroy(ch.byte_add(TERM).cast());
        }
        decref(ch, h);
    }
}
unsafe fn term_close(ch: Channel, h: &Host) {
    unsafe {
        proc::reovim_event_proc_proc_stop(ch.byte_add(PROCESS), channel_hf::proc());
        enqueue(
            read(ch, EVENTS_OFFSET),
            delayed_native,
            ch,
            ptr::null_mut(),
            h,
        );
    }
}
pub(crate) unsafe fn info_changed(ch: Channel, new: bool, h: &Host) {
    unsafe {
        let event = if new { CHAN_OPEN } else { CHAN_INFO };
        if has_event(event) {
            incref(ch, h);
            enqueue(
                *channel_hf::events(),
                info_native,
                ch,
                event as isize as *mut c_void,
                h,
            );
        }
    }
}
unsafe fn info_event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let ch = *argv;
        let event = *argv.add(1) as isize as i32;
        let mut saved = mem::MaybeUninit::<SavedEvent>::uninit();
        let v = parser::reovim_get_v_event(channel_hf::evaluator(), saved.as_mut_ptr());
        let mut arena = arena();
        let info = info(read(ch, ID), &mut arena, h);
        let mut tv = value();
        reovim_api_object_to_vim_native(dict(info), &mut tv, ptr::null_mut());
        assert_eq!(tv.kind, 5);
        value::reovim_tv_dict_add_dict(
            channel_hf::values(),
            v,
            c"info".as_ptr().cast(),
            4,
            tv.data.dict,
        );
        value::reovim_tv_dict_set_keys_readonly(channel_hf::values(), v);
        retired::reovim_channel_autocmd(
            event,
            ptr::null(),
            ptr::null(),
            true,
            *channel_hf::curbuf(),
        );
        parser::reovim_restore_v_event(channel_hf::evaluator(), v, saved.as_mut_ptr());
        reovim_arena_mem_free(
            reovim_arena_finish(&mut arena, channel_hf::allocation()),
            channel_hf::allocation(),
        );
        decref(ch, h);
    }
}
unsafe fn job_running(id: u64, h: &Host) -> bool {
    unsafe {
        let ch = find(id, h);
        if ch.is_null() || read::<i32>(ch, KIND) != 0 {
            return false;
        }
        let p = ch.byte_add(PROCESS);
        read::<i32>(p, proc_host::STATUS) < 0 && read::<u64>(p, proc_host::STOPPED_TIME) == 0
    }
}
unsafe fn add(d: *mut ApiDict, key: &CStr, value: Object) {
    unsafe {
        let i = (*d).size;
        (*d).items.add(i).write(ApiPair {
            key: String {
                data: key.as_ptr().cast_mut().cast(),
                size: key.count_bytes(),
            },
            value,
        });
        (*d).size = i + 1;
    }
}
unsafe fn api_array(arena: *mut Arena, size: usize, _h: &Host) -> Array {
    unsafe {
        Array {
            size: 0,
            capacity: size,
            items: reovim_arena_alloc(
                arena,
                size * mem::size_of::<Object>(),
                true,
                channel_hf::allocation(),
            )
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
            items: reovim_arena_alloc(
                arena,
                9 * mem::size_of::<ApiPair>(),
                true,
                channel_hf::allocation(),
            )
            .cast(),
        };
        add(&mut d, c"id", number(read::<u64>(ch, ID) as i64));
        let desc = match read::<i32>(ch, KIND) {
            0 => {
                let p = ch.byte_add(PROCESS);
                if read::<i32>(p, proc_host::KIND) == crate::event::proc_host::PTY_KIND {
                    let name = retired::pty_proc_tty_name(p);
                    let value = string(name);
                    let copied = if value.data.string.size == 0 {
                        if arena.is_null() {
                            reovim_xstrdup(c"".as_ptr().cast(), channel_hf::allocation())
                        } else {
                            c"".as_ptr().cast_mut().cast()
                        }
                    } else {
                        reovim_arena_strdup(arena, name, channel_hf::allocation())
                    };
                    add(&mut d, c"pty", string(copied));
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
        add(&mut d, c"stream", string(desc.as_ptr().cast()));
        let mode = if read::<bool>(ch, IS_RPC) {
            add(&mut d, c"client", dict((*rpc_state(ch, h)).info));
            c"rpc"
        } else {
            let term = read::<*mut c_void>(ch, TERM);
            if !term.is_null() {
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
                c"terminal"
            } else {
                c"bytes"
            }
        };
        add(&mut d, c"mode", string(mode.as_ptr().cast()));
        d
    }
}
unsafe fn all_info(arena: *mut Arena, h: &Host) -> Array {
    unsafe {
        let n = (*channel_hf::channels()).set.hash.size as usize;
        let ids = reovim_arena_alloc(
            arena,
            n * mem::size_of::<i64>(),
            true,
            channel_hf::allocation(),
        )
        .cast::<i64>();
        let count = (*channel_hf::channels()).set.hash.keys as usize;
        assert!(count <= n);
        for i in 0..count {
            ids.add(i).write(
                (*channel_hf::channels())
                    .set
                    .keys
                    .cast::<u64>()
                    .add(i)
                    .read() as i64,
            );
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
        ptr::copy_nonoverlapping(out, reader(ch, DATA_READER), 1);
        ptr::copy_nonoverlapping(err, reader(ch, ERR_READER), 1);
        write(ch, EXIT_CALLBACK, on_exit);
        let p = ch.byte_add(PROCESS);
        if pty {
            if detach {
                retired::reovim_channel_error(0, ptr::null(), 0);
                reovim_shell_free_argv(argv);
                if !env.is_null() {
                    value::reovim_tv_dict_free(channel_hf::values(), env);
                }
                destroy_early(ch, h);
                *status = 0;
                return ptr::null_mut();
            }
            retired::reovim_channel_pty_init(p, channel_hf::loop_(), ch);
            if width > 0 {
                write(ch, PTY_WIDTH, width);
            }
            if height > 0 {
                write(ch, PTY_HEIGHT, height);
            }
        } else {
            libuv_proc::reovim_event_libuv_proc_init(
                p,
                channel_hf::loop_(),
                ch,
                channel_hf::libuv(),
            );
        }
        write(p, crate::event::proc_host::ARGV, argv);
        write(p, PROCESS_EXEPATH, exepath);
        write(
            p,
            proc_host::CB,
            Some(proc_exit_native as unsafe extern "C" fn(*mut c_void, i32, Channel)),
        );
        write(
            p,
            PROCESS_STATE_CB,
            Some(proc_state_native as unsafe extern "C" fn(*mut c_void, bool, Channel)),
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
        let cmd = reovim_xstrdup(path, channel_hf::allocation());
        let has_out;
        let mut has_err;
        if read::<i32>(p, proc_host::KIND) == crate::event::proc_host::PTY_KIND {
            has_out = true;
            has_err = false;
        } else {
            has_out = rpc_mode || set(reader(ch, DATA_READER));
            has_err = set(reader(ch, ERR_READER));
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
        let result =
            proc::reovim_event_proc_proc_spawn(p, has_in, has_out, has_err, channel_hf::proc());
        if result != 0 {
            retired::reovim_channel_error(1, cmd.cast(), result as i64 as u64);
            reovim_xfree(cmd.cast(), channel_hf::allocation());
            let env = read::<*mut Dict>(p, PROCESS_ENV);
            if !env.is_null() {
                value::reovim_tv_dict_free(channel_hf::values(), env);
            }
            destroy_early(ch, h);
            *status = read::<i32>(p, proc_host::STATUS) as i64;
            return ptr::null_mut();
        }
        reovim_xfree(cmd.cast(), channel_hf::allocation());
        let env = read::<*mut Dict>(p, PROCESS_ENV);
        if !env.is_null() {
            value::reovim_tv_dict_free(channel_hf::values(), env);
        }
        if has_in {
            wstream::reovim_event_wstream_wstream_init(
                p.byte_add(crate::event::proc_host::INPUT),
                0,
                channel_hf::wstream(),
            );
        }
        if has_out {
            rstream::reovim_event_rstream_rstream_init(
                p.byte_add(crate::event::proc_host::OUT),
                channel_hf::rstream(),
            );
        }
        if rpc_mode {
            rpc::reovim_rpc_channel_rpc_start(ch, channel_hf::rpc());
        } else if has_out {
            reader_start(reader(ch, DATA_READER), c"stdout".as_ptr().cast(), h);
            rstream::reovim_event_rstream_rstream_start(
                p.byte_add(crate::event::proc_host::OUT),
                Some(data_native),
                ch,
                channel_hf::rstream(),
            );
        }
        if has_err {
            reader_start(reader(ch, ERR_READER), c"stderr".as_ptr().cast(), h);
            rstream::reovim_event_rstream_rstream_init(
                p.byte_add(crate::event::proc_host::ERR),
                channel_hf::rstream(),
            );
            rstream::reovim_event_rstream_rstream_start(
                p.byte_add(crate::event::proc_host::ERR),
                Some(stderr_native),
                ch,
                channel_hf::rstream(),
            );
        }
        *status = read::<u64>(ch, ID) as i64;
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
        if !tcp
            && rpc_mode
            && server::reovim_server_owns_pipe_address(address, channel_hf::server())
        {
            ch = alloc(4, h);
            write(ch, INTERNAL_CB, NO_REF);
            rpc::reovim_rpc_channel_rpc_start(ch, channel_hf::rpc());
        } else {
            ch = alloc(1, h);
            let socket = ch.byte_add(SOCKET_OFFSET);
            if !socket::reovim_event_socket_connect(
                channel_hf::loop_(),
                socket,
                tcp,
                address,
                timeout,
                error,
                req,
                channel_hf::socket(),
            ) {
                decref(ch, h);
                return 0;
            }
            write(
                socket,
                super::stream_host::INTERNAL_CLOSE_CB,
                Some(close_native as unsafe extern "C" fn(*mut c_void, Channel)),
            );
            write(socket, super::stream_host::INTERNAL_DATA, ch);
            wstream::reovim_event_wstream_wstream_init(socket, 0, channel_hf::wstream());
            rstream::reovim_event_rstream_rstream_init(socket, channel_hf::rstream());
            if rpc_mode {
                rpc::reovim_rpc_channel_rpc_start(ch, channel_hf::rpc());
            } else {
                ptr::copy_nonoverlapping(out, reader(ch, DATA_READER), 1);
                reader_start(reader(ch, DATA_READER), c"data".as_ptr().cast(), h);
                rstream::reovim_event_rstream_rstream_start(
                    socket,
                    Some(data_native),
                    ch,
                    channel_hf::rstream(),
                );
            }
        }
        create_event(ch, address, h);
        read(ch, ID)
    }
}
unsafe fn from_connection(watcher: *mut c_void, h: &Host) {
    unsafe {
        let ch = alloc(1, h);
        let socket = ch.byte_add(SOCKET_OFFSET);
        let result = socket::reovim_event_socket_socket_watcher_accept(
            watcher,
            socket,
            channel_hf::socket(),
        );
        if result != 0 {
            retired::reovim_channel_log(0, result);
            destroy_early(ch, h);
            return;
        }
        write(
            socket,
            super::stream_host::INTERNAL_CLOSE_CB,
            Some(close_native as unsafe extern "C" fn(*mut c_void, Channel)),
        );
        write(socket, super::stream_host::INTERNAL_DATA, ch);
        wstream::reovim_event_wstream_wstream_init(socket, 0, channel_hf::wstream());
        rstream::reovim_event_rstream_rstream_init(socket, channel_hf::rstream());
        rpc::reovim_rpc_channel_rpc_start(ch, channel_hf::rpc());
        create_event(ch, watcher.byte_add(WATCHER_ADDRESS).cast(), h);
    }
}
unsafe fn from_stdio(rpc_mode: bool, out: *const Reader, error: *mut *const u8, h: &Host) -> u64 {
    unsafe {
        if !*channel_hf::headless() && !*channel_hf::embedded() {
            *error = retired::reovim_channel_translate(
                c"can only be opened in headless mode".as_ptr().cast(),
            );
            return 0;
        }
        if *channel_hf::did_stdio() {
            *error = retired::reovim_channel_translate(c"channel was already open".as_ptr().cast());
            return 0;
        }
        *channel_hf::did_stdio() = true;
        let ch = alloc(2, h);
        let mut input = 0;
        let mut output = 1;
        if WINDOWS {
            if *channel_hf::embedded() && retired::reovim_channel_console(0, 0) != 0 {
                input = retired::reovim_channel_fd_duplicate(0);
                retired::reovim_channel_console(1, input as isize);
                output = retired::reovim_channel_fd_duplicate(1);
                retired::reovim_channel_console(1, output as isize);
                let restart = retired::reovim_channel_console(2, 0) != 0;
                if restart {
                    retired::reovim_channel_console(3, 0);
                }
                if retired::reovim_channel_console(4, 0) == 0
                    && (restart || retired::reovim_channel_console(5, 0) == 0)
                {
                    retired::reovim_channel_console(6, 0);
                    let window = retired::reovim_channel_console(4, 0);
                    retired::reovim_channel_console(7, window);
                }
                retired::reovim_channel_console(8, 0);
                retired::reovim_channel_console(9, 0);
                retired::reovim_channel_console(10, 0);
            }
        } else if *channel_hf::embedded() {
            input = retired::reovim_channel_fd_duplicate(0);
            output = retired::reovim_channel_fd_duplicate(1);
            retired::reovim_channel_fd_redirect(2, 1);
            retired::reovim_channel_fd_redirect(2, 0);
        }
        rstream::reovim_event_rstream_rstream_init_fd(
            channel_hf::loop_(),
            ch.byte_add(STDIO_IN),
            input,
            channel_hf::rstream(),
        );
        wstream::reovim_event_wstream_wstream_init_fd(
            channel_hf::loop_(),
            ch.byte_add(STDIO_OUT),
            output,
            0,
            channel_hf::wstream(),
        );
        if rpc_mode {
            rpc::reovim_rpc_channel_rpc_start(ch, channel_hf::rpc());
        } else {
            ptr::copy_nonoverlapping(out, reader(ch, DATA_READER), 1);
            reader_start(reader(ch, DATA_READER), c"stdin".as_ptr().cast(), h);
            rstream::reovim_event_rstream_rstream_start(
                ch.byte_add(STDIO_IN),
                Some(data_native),
                ch,
                channel_hf::rstream(),
            );
        }
        read(ch, ID)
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
    unsafe { reovim_xfree(p, channel_hf::allocation()) }
}
macro_rules! export{($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native channel/stream/value layouts and deferred callback lifetimes match the host.
 pub unsafe extern "C" fn $name($($arg:$ty,)*h:*const Host)->$ret{unsafe{$kernel($($arg,)*&*h)}}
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
export!(reovim_channel_channel_job_start,job_start,(argv:*mut *mut u8,exepath:*const u8,out:*const Reader,err:*const Reader,on_exit:Callback,pty:bool,rpc_mode:bool,overlapped:bool,detach:bool,stdin:i32,cwd:*const u8,width:u16,height:u16,env:*mut Dict,status:*mut i64)->Channel);
export!(reovim_channel_channel_connect,connect,(tcp:bool,address:*const u8,rpc_mode:bool,out:*const Reader,timeout:i32,error:*mut *const u8,req:*mut c_void)->u64);
export!(reovim_channel_channel_from_connection,from_connection,(watcher:*mut c_void)->());
export!(reovim_channel_channel_from_stdio,from_stdio,(rpc_mode:bool,out:*const Reader,error:*mut *const u8)->u64);
export!(reovim_channel_channel_send,send,(id:u64,data:*mut u8,len:usize,owned:bool,error:*mut *const u8)->usize);
export!(reovim_channel_on_channel_data,data,(s:*mut c_void,bytes:*const u8,n:usize,ch:Channel,eof:bool)->usize);
export!(reovim_channel_on_job_stderr,stderr,(s:*mut c_void,bytes:*const u8,n:usize,ch:Channel,eof:bool)->usize);
export!(reovim_channel_channel_reader_callbacks,reader_callbacks,(ch:Channel,r:*mut Reader)->());
export!(reovim_channel_channel_terminal_alloc,terminal_alloc,(buf:*mut c_void,ch:Channel)->());
export!(reovim_channel_channel_info_changed,info_changed,(ch:Channel,new:bool)->());
export!(reovim_channel_channel_job_running,job_running,(id:u64)->bool);
export!(reovim_channel_channel_info,info,(id:u64,arena:*mut Arena)->ApiDict);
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
pub unsafe extern "C" fn reovim_channel_from_stdio_native(
    rpc_mode: bool,
    out: Reader,
    error: *mut *const u8,
) -> u64 {
    unsafe { from_stdio(rpc_mode, ptr::addr_of!(out), error, native_host()) }
}
