//! Channel builtin argument control uses Rust value serialization and job lookup.
use self::channel_builtins_funcs_retired::on_print;
use super::*;
use reovim_features::safe_facade::{DictRef, ListRef, TypvalRef};
use reovim_state::typed_refs::{FieldOffset, LiveRef};

const UNIX: bool = cfg!(unix);
const PARTS: [i32; 5] = [4, 0, 1, 2, 3];
const PTY_TYPE: i32 = 1;
const PRINT_CALLBACK: *mut Callback = on_print.get().cast();
/// `kChannelStreamProc`.
const STREAM_PROC: i32 = 0;

/// `offsetof(Channel, id)`.
const CHAN_ID_OFFSET: usize = 0;
/// `offsetof(Channel, events)`.
const CHAN_EVENTS_OFFSET: usize = 16;
/// `offsetof(Channel, streamtype)`.
const CHAN_STREAMTYPE_OFFSET: usize = 24;
/// `offsetof(Channel, stream.proc)` / `offsetof(Channel, stream.pty)`.
const CHAN_PROC_OFFSET: usize = 32;
/// `offsetof(Channel, stream.proc.status)`.
const CHAN_PROC_STATUS_OFFSET: usize = 60;
/// `offsetof(Channel, is_rpc)`.
const CHAN_IS_RPC_OFFSET: usize = 1752;
/// `offsetof(Channel, term)`.
const CHAN_TERM_OFFSET: usize = 1848;
/// `offsetof(Proc, type)`.
const PROC_TYPE_OFFSET: usize = 0;
/// `offsetof(Proc, pid)`.
const PROC_PID_OFFSET: usize = 24;

struct ChannelTag;
struct ProcTag;
type ChannelHandle = LiveRef<'static, ChannelTag>;

const CH_ID: FieldOffset<ChannelTag, u64> = FieldOffset::new(CHAN_ID_OFFSET);
const CH_EVENTS: FieldOffset<ChannelTag, *mut c_void> = FieldOffset::new(CHAN_EVENTS_OFFSET);
const CH_STREAMTYPE: FieldOffset<ChannelTag, i32> = FieldOffset::new(CHAN_STREAMTYPE_OFFSET);
const CH_PROC: FieldOffset<ChannelTag, c_void> = FieldOffset::new(CHAN_PROC_OFFSET);
const CH_PROC_STATUS: FieldOffset<ChannelTag, i32> = FieldOffset::new(CHAN_PROC_STATUS_OFFSET);
const CH_IS_RPC: FieldOffset<ChannelTag, bool> = FieldOffset::new(CHAN_IS_RPC_OFFSET);
const CH_TERM: FieldOffset<ChannelTag, *mut c_void> = FieldOffset::new(CHAN_TERM_OFFSET);
const PROC_TYPE: FieldOffset<ProcTag, i32> = FieldOffset::new(PROC_TYPE_OFFSET);
const PROC_PID: FieldOffset<ProcTag, i32> = FieldOffset::new(PROC_PID_OFFSET);

/// Typed channel stream selector for `chanclose()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChannelStream {
    Stdin = 1,
    Stdout = 2,
    Stderr = 3,
    Rpc = 4,
}

impl ChannelStream {
    #[inline]
    pub(crate) fn parse(name: &[u8]) -> Option<Self> {
        match name {
            b"stdin" => Some(Self::Stdin),
            b"stdout" => Some(Self::Stdout),
            b"stderr" => Some(Self::Stderr),
            b"rpc" => Some(Self::Rpc),
            _ => None,
        }
    }

    #[inline]
    pub(crate) const fn part_id(self) -> i32 {
        PARTS[self as usize]
    }
}

/// Typed transport mode for `sockconnect()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SocketMode {
    Tcp,
    Pipe,
}

impl SocketMode {
    #[inline]
    pub(crate) fn parse(mode: &[u8]) -> Option<Self> {
        match mode {
            b"tcp" => Some(Self::Tcp),
            b"pipe" => Some(Self::Pipe),
            _ => None,
        }
    }

    #[inline]
    pub(crate) const fn is_tcp(self) -> bool {
        matches!(self, Self::Tcp)
    }
}

#[inline]
fn find_channel(id: u64) -> Option<ChannelHandle> {
    // SAFETY: Main-thread channel lookup via `ChannelTable` returns null or a live `Channel`.
    unsafe { LiveRef::from_raw(funcs_retired::native::reovim_channel_find_native(id)) }
}

#[inline]
fn find_job(id: u64, show: bool) -> Option<ChannelHandle> {
    // SAFETY: Non-null pointer from `reovim_system_find_job` is a live `Channel` on the main thread.
    unsafe { LiveRef::from_raw(system::reovim_system_find_job(id, show).cast()) }
}

#[inline]
fn init_num_ret(ret: &mut Value, is_secure: bool) -> bool {
    ValueMut::from_value(ret).set_number(0);
    !is_secure
}

fn invalid() {
    safe_tv::emit_error(c"E474: Invalid argument");
}

#[inline]
fn list_len(v: &Value) -> usize {
    safe_tv::list_ref(v).map_or(0, |l| ListRef::from_ref(l).len().max(0) as usize)
}

/// Resolves the initial `jobwait()` timeout in milliseconds (`-1` means wait indefinitely).
#[inline]
pub(crate) fn initial_jobwait_timeout(arg1: Option<&Value>) -> i32 {
    match arg1.and_then(|v| TypvalRef::from_ref(v).as_number()) {
        Some(ms) if ms >= 0 => ms as i32,
        _ => -1,
    }
}

/// Decrements a positive `jobwait()` timeout budget by elapsed nanoseconds.
#[inline]
pub(crate) fn next_jobwait_timeout(remaining: i32, before_ns: u64, now_ns: u64) -> i32 {
    0.min(remaining.wrapping_sub((now_ns.wrapping_sub(before_ns) / 1_000_000) as i32))
}

fn close_channel(id: u64, part: i32, emit_on_false_only: bool) -> bool {
    let mut error = ptr::null();
    // SAFETY: `id` and `part` are validated; `error` is a valid out-pointer on the main thread.
    unsafe {
        let res = funcs_retired::native::reovim_channel_close_native(id, part, &mut error);
        if (!emit_on_false_only && !error.is_null()) || (emit_on_false_only && !res) {
            (crate::value::typval_retired::reovim_value_message)(error);
        }
        res
    }
}

pub(crate) fn reovim_f_chanclose(args: &mut [Value], ret: &mut Value) {
    if !init_num_ret(ret, safe_tv::is_secure()) {
        return;
    }
    let Some(chan_id) = TypvalRef::from_ref(&args[0]).as_number() else {
        invalid();
        return;
    };
    let mut part = PARTS[0];
    if let Some(arg1) = args.get(1) {
        let Some(stream_bytes) = TypvalRef::from_ref(arg1).as_str_bytes() else {
            invalid();
            return;
        };
        let Some(parsed) = ChannelStream::parse(stream_bytes) else {
            safe_tv::emit_string_error(c"Invalid channel stream \"%s\"", safe_tv::get_string(arg1));
            return;
        };
        part = parsed.part_id();
    }
    let res = close_channel(chan_id as u64, part, true);
    ValueMut::from_value(ret).set_number(i64::from(res));
}

pub(crate) fn reovim_f_chansend(args: &mut [Value], ret: &mut Value) {
    if !init_num_ret(ret, safe_tv::is_secure()) {
        return;
    }
    let Some(arg1) = args.get(1) else {
        invalid();
        return;
    };
    let Some(id_num) = TypvalRef::from_ref(&args[0]).as_number() else {
        invalid();
        return;
    };
    let id = id_num as u64;
    let crlf = if UNIX {
        false
    } else {
        find_channel(id).is_some_and(|ch| !ch.read(CH_TERM).is_null())
    };
    let (input, len) = if arg1.kind == BLOB {
        let bytes = safe_tv::blob_bytes(arg1);
        if bytes.is_empty() {
            return;
        }
        (crate::value::duplicate_bytes(bytes), bytes.len())
    } else {
        let mut len = 0isize;
        let ptr = system::reovim_system_save_string(arg1, &mut len, false, crlf);
        if ptr.is_null() {
            return;
        }
        (ptr, len as usize)
    };
    let mut error = ptr::null();
    // SAFETY: `input` is an owned heap buffer of `len` bytes; `error` is a valid out-pointer on the main thread.
    let sent = unsafe {
        let sent = funcs_retired::native::reovim_channel_send_native(
            id,
            input,
            len,
            true,
            &mut error,
        );
        if !error.is_null() {
            (crate::value::typval_retired::reovim_value_message)(error);
        }
        sent
    };
    ValueMut::from_value(ret).set_number(sent as i64);
}

pub(crate) fn reovim_f_jobpid(args: &mut [Value], ret: &mut Value) {
    if !init_num_ret(ret, safe_tv::is_secure()) {
        return;
    }
    let Some(id) = TypvalRef::from_ref(&args[0]).as_number() else {
        invalid();
        return;
    };
    let Some(ch) = find_job(id as u64, true) else {
        return;
    };
    let pid = ch.sub_ref::<ProcTag, _>(CH_PROC).read(PROC_PID);
    ValueMut::from_value(ret).set_number(i64::from(pid));
}

pub(crate) fn reovim_f_jobresize(args: &mut [Value], ret: &mut Value) {
    if !init_num_ret(ret, safe_tv::is_secure()) {
        return;
    }
    if args.len() < 3 {
        invalid();
        return;
    }
    let (Some(id), Some(cols), Some(rows)) = (
        TypvalRef::from_ref(&args[0]).as_number(),
        TypvalRef::from_ref(&args[1]).as_number(),
        TypvalRef::from_ref(&args[2]).as_number(),
    ) else {
        invalid();
        return;
    };
    let Some(ch) = find_job(id as u64, true) else {
        return;
    };
    let proc = ch.sub_ref::<ProcTag, _>(CH_PROC);
    if proc.read(PROC_TYPE) != PTY_TYPE {
        safe_tv::emit_error(c"E904: channel is not a pty");
        return;
    }
    // SAFETY: `proc` is a live PTY `Proc` on the editor main thread.
    unsafe {
        funcs_retired::native::pty_proc_resize(proc.as_ptr().cast(), cols as u16, rows as u16);
    }
    ValueMut::from_value(ret).set_number(1);
}

pub(crate) fn reovim_f_jobstop(args: &mut [Value], ret: &mut Value) {
    if !init_num_ret(ret, safe_tv::is_secure()) {
        return;
    }
    let Some(id) = TypvalRef::from_ref(&args[0]).as_number() else {
        invalid();
        return;
    };
    let Some(ch) = find_job(id as u64, false) else {
        return;
    };
    if ch.read(CH_IS_RPC) {
        close_channel(ch.read(CH_ID), PARTS[4], false);
    }
    // SAFETY: `ch` is a live job `Channel` on the editor main thread.
    unsafe {
        funcs_retired::native::proc_stop(ch.field_ptr(CH_PROC).cast());
    }
    ValueMut::from_value(ret).set_number(1);
}

pub(crate) fn reovim_f_sockconnect(args: &mut [Value], ret: &mut Value) {
    let (Some(arg0), Some(arg1)) = (args.first(), args.get(1)) else {
        invalid();
        return;
    };
    let (Some(mode_bytes), Some(_)) = (
        TypvalRef::from_ref(arg0).as_str_bytes(),
        TypvalRef::from_ref(arg1).as_str_bytes(),
    ) else {
        invalid();
        return;
    };
    if args.get(2).is_some_and(|v| v.kind != DICT) {
        safe_tv::emit_string_error(c"E475: Invalid argument: %s", c"expected dictionary");
        return;
    }
    let Some(sock_mode) = SocketMode::parse(mode_bytes) else {
        safe_tv::emit_string_error(c"E475: Invalid argument: %s", c"invalid mode");
        return;
    };
    let mut addressbuf = [0u8; 65];
    let address = safe_tv::get_string_buf(arg1, &mut addressbuf).unwrap_or(c"");
    let mut rpc = false;
    let mut reader = empty_callback_reader();
    let opts_ptr = args.get(2).and_then(|v| TypvalRef::from_ref(v).as_dict_ptr());
    if let Some(arg2) = args.get(2)
        && let Some(dref) = safe_tv::dict_ref(arg2).map(DictRef::from_ref)
    {
        rpc = dref.get_number_def(c"rpc", 0) != 0;
        reader.buffered = dref.get_number_def(c"data_buffered", 0) != 0;
    }
    // SAFETY: `opts_ptr` (when `Some`) is a live `Dict` and `address` is a NUL-terminated `CStr` on the main thread.
    let id = unsafe {
        if let Some(opts) = opts_ptr {
            if !crate::value::reovim_tv_dict_get_callback(
                opts,
                c"on_data".as_ptr().cast(),
                7,
                ptr::addr_of_mut!(reader.callback),
            ) {
                return;
            }
            if reader.buffered && reader.callback.kind == 0 {
                reader.dict = opts;
            }
        }
        let mut error = ptr::null();
        let id = funcs_retired::native::channel_connect(
            sock_mode.is_tcp(),
            address.as_ptr().cast(),
            rpc,
            reader,
            50,
            &mut error,
        );
        if !error.is_null() {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"connection failed: %s".as_ptr().cast(),
                error,
            );
        }
        id
    };
    ValueMut::from_value(ret).set_number(id as i64);
}

pub(crate) fn reovim_f_stdioopen(args: &mut [Value], ret: &mut Value) {
    if args[0].kind != DICT {
        invalid();
        return;
    }
    let mut reader = empty_callback_reader();
    let opts = TypvalRef::from_ref(&args[0])
        .as_dict_ptr()
        .unwrap_or(ptr::null_mut());
    let dref = safe_tv::dict_ref(&args[0]).map(DictRef::from_ref);
    let rpc = dref.is_some_and(|d| d.get_number_def(c"rpc", 0) != 0);
    reader.buffered = dref.is_some_and(|d| d.get_number_def(c"stdin_buffered", 0) != 0);
    // SAFETY: `opts` is null or a live `Dict` on the main thread; `PRINT_CALLBACK` is static storage.
    let id = unsafe {
        if !crate::value::reovim_tv_dict_get_callback(
            opts,
            c"on_stdin".as_ptr().cast(),
            8,
            ptr::addr_of_mut!(reader.callback),
        ) {
            return;
        }
        if !crate::value::reovim_tv_dict_get_callback(
            opts,
            c"on_print".as_ptr().cast(),
            8,
            PRINT_CALLBACK,
        ) {
            return;
        }
        if reader.buffered && reader.callback.kind == 0 {
            reader.dict = opts;
        }
        let mut error = ptr::null();
        let id = funcs_retired::native::reovim_channel_from_stdio_native(rpc, reader, &mut error);
        if id == 0 {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E905: Couldn't open stdio channel: %s".as_ptr().cast(),
                error,
            );
        }
        id
    };
    ValueMut::from_value(ret).set_number(id as i64);
}

pub(crate) fn reovim_jobwait(args: &mut [Value], result: &mut Value) {
    if !init_num_ret(result, safe_tv::is_secure()) {
        return;
    }
    if args[0].kind != LIST || args.get(1).is_some_and(|v| v.kind != NUMBER) {
        channel_builtins_funcs_retired::jobwait_invalid();
        return;
    }
    let mut jobs: Vec<Option<ChannelHandle>> = Vec::with_capacity(list_len(&args[0]));
    let queue = channel_builtins_funcs_retired::jobwait_queue();
    let mut remaining = initial_jobwait_timeout(args.get(1));
    let busy = remaining != 0;

    // SAFETY: `args[0]` is a valid `LIST`, `queue` is an owned multiqueue, and all channel/proc FFI calls run on the editor main thread.
    unsafe {
        for item in safe_tv::ListIter::from_val(&args[0]) {
            let ch = TypvalRef::from_ref(item)
                .as_number()
                .and_then(|n| find_channel(n as u64))
                .filter(|ch| ch.read(CH_STREAMTYPE) == STREAM_PROC);
            match ch {
                None => jobs.push(None),
                Some(ch)
                    if channel_builtins_funcs_retired::jobwait_stopped(ch.field_ptr(CH_PROC)) =>
                {
                    funcs_retired::native::proc_wait(
                        ch.field_ptr(CH_PROC),
                        -1,
                        ptr::null_mut(),
                    );
                    jobs.push(None);
                }
                Some(ch) => {
                    jobs.push(Some(ch));
                    funcs_retired::native::reovim_channel_incref_native(ch.as_ptr());
                    if ch.read(CH_PROC_STATUS) < 0 {
                        let events = ch.read(CH_EVENTS);
                        funcs_retired::native::multiqueue_process_events(events.cast());
                        funcs_retired::native::multiqueue_replace_parent(
                            events.cast(),
                            queue.cast(),
                        );
                    }
                }
            }
        }
        let mut before = if remaining > 0 {
            funcs_retired::native::os_hrtime()
        } else {
            0
        };
        if busy {
            funcs_retired::native::ui_busy_start();
            funcs_retired::native::ui_flush();
        }
        let mut i = 0usize;
        while i < list_len(&args[0]) {
            if remaining == 0 {
                break;
            }
            if let Some(ch) = jobs.get(i).copied().flatten() {
                if funcs_retired::native::proc_wait(
                    ch.field_ptr(CH_PROC),
                    remaining,
                    queue.cast(),
                ) < 0
                {
                    break;
                }
                if remaining > 0 {
                    let now = funcs_retired::native::os_hrtime();
                    remaining = next_jobwait_timeout(remaining, before, now);
                    before = now;
                }
            }
            i += 1;
        }
        let final_len = list_len(&args[0]);
        let mut out = safe_tv::ListOut::alloc_ret(result, final_len as isize);
        for i in 0..final_len {
            match jobs.get(i).copied().flatten() {
                None => out.push_number(-3),
                Some(ch) => {
                    let events = ch.read(CH_EVENTS);
                    funcs_retired::native::multiqueue_process_events(events.cast());
                    funcs_retired::native::multiqueue_replace_parent(
                        events.cast(),
                        (*channel_builtins_funcs_retired::main_events()).cast(),
                    );
                    out.push_number(i64::from(ch.read(CH_PROC_STATUS)));
                    funcs_retired::native::reovim_channel_decref_native(ch.as_ptr());
                }
            }
        }
        funcs_retired::native::multiqueue_free(queue.cast());
        if busy {
            funcs_retired::native::ui_busy_stop();
        }
    }
}

#[path = "channel_builtins_funcs_retired.rs"]
pub mod channel_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{
        ChannelStream, NUMBER, STRING, SocketMode, Value, initial_jobwait_timeout,
        next_jobwait_timeout,
    };

    #[test]
    fn channel_stream_and_socket_mode_parsers_match_vim_names() {
        assert_eq!(ChannelStream::parse(b"stdin"), Some(ChannelStream::Stdin));
        assert_eq!(ChannelStream::parse(b"stdout"), Some(ChannelStream::Stdout));
        assert_eq!(ChannelStream::parse(b"stderr"), Some(ChannelStream::Stderr));
        assert_eq!(ChannelStream::parse(b"rpc"), Some(ChannelStream::Rpc));
        assert_eq!(ChannelStream::parse(b"other"), None);
        assert_eq!(ChannelStream::Rpc.part_id(), 3);

        assert_eq!(SocketMode::parse(b"tcp"), Some(SocketMode::Tcp));
        assert_eq!(SocketMode::parse(b"pipe"), Some(SocketMode::Pipe));
        assert_eq!(SocketMode::parse(b"udp"), None);
        assert!(SocketMode::Tcp.is_tcp());
        assert!(!SocketMode::Pipe.is_tcp());
    }

    #[test]
    fn jobwait_timeout_helpers_cover_absent_negative_and_positive_budgets() {
        let non_neg = Value::from_scalar(crate::value::ScalarSnapshot::Number(250), 0);
        let zero = Value::from_scalar(crate::value::ScalarSnapshot::Number(0), 0);
        let neg = Value::from_scalar(crate::value::ScalarSnapshot::Number(-5), 0);
        let str_val = Value {
            kind: STRING,
            lock: 0,
            data: crate::value::Payload {
                string: core::ptr::null_mut(),
            },
        };
        assert_eq!(non_neg.kind, NUMBER);
        assert_eq!(initial_jobwait_timeout(None), -1);
        assert_eq!(initial_jobwait_timeout(Some(&neg)), -1);
        assert_eq!(initial_jobwait_timeout(Some(&str_val)), -1);
        assert_eq!(initial_jobwait_timeout(Some(&zero)), 0);
        assert_eq!(initial_jobwait_timeout(Some(&non_neg)), 250);
        assert_eq!(next_jobwait_timeout(100, 1_000_000, 26_500_000), 0);
        assert_eq!(next_jobwait_timeout(10, 1_000_000, 26_500_000), -15);
    }
}
