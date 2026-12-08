//! Channel builtin argument control uses Rust value serialization and job lookup.
use self::channel_builtins_funcs_retired::on_print;
use super::*;
use reovim_features::safe_facade::{DictRef, ListRef, TypvalRef};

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
fn chan_field<T>(channel: *mut u8, offset: usize) -> *mut T {
    channel.wrapping_add(offset).cast()
}

#[inline]
fn init_num_ret(ret: &mut Value, is_secure: bool) -> bool {
    ValueMut::from_value(ret).set_number(0);
    !is_secure
}

fn invalid() {
    safe_tv::emit_error(c"E474: Invalid argument");
}

pub(crate) fn reovim_f_chanclose(args: &mut [Value], ret: &mut Value) {
    if !init_num_ret(ret, safe_tv::is_secure()) {
        return;
    }
    let Some(chan_id) = args
        .first()
        .and_then(|v| TypvalRef::from_ref(v).as_number())
    else {
        invalid();
        return;
    };
    let part = match args.get(1) {
        None => PARTS[0],
        Some(arg1) => {
            let Some(stream_bytes) = TypvalRef::from_ref(arg1).as_str_bytes() else {
                invalid();
                return;
            };
            let Some(parsed) = ChannelStream::parse(stream_bytes) else {
                safe_tv::emit_string_error(
                    c"Invalid channel stream \"%s\"",
                    safe_tv::get_string(arg1),
                );
                return;
            };
            parsed.part_id()
        }
    };
    let mut error = ptr::null();
    // SAFETY: `chan_id` and `part` are validated; `error` is a valid out-pointer on the main thread.
    let (res, err_msg) = unsafe {
        let res =
            funcs_retired::native::reovim_channel_close_native(chan_id as u64, part, &mut error);
        let err_msg = (!res && !error.is_null()).then(|| CStr::from_ptr(error.cast()));
        (res, err_msg)
    };
    if let Some(msg) = err_msg {
        safe_tv::emit_error(msg);
    }
    ValueMut::from_value(ret).set_number(i64::from(res));
}

pub(crate) fn reovim_f_chansend(args: &mut [Value], ret: &mut Value) {
    if !init_num_ret(ret, safe_tv::is_secure()) {
        return;
    }
    let (Some(arg0), Some(arg1)) = (args.first(), args.get(1)) else {
        invalid();
        return;
    };
    let Some(id_num) = TypvalRef::from_ref(arg0).as_number() else {
        invalid();
        return;
    };
    let id = id_num as u64;
    let blob_slice = (arg1.kind == BLOB).then(|| safe_tv::blob_bytes(arg1));
    if matches!(blob_slice, Some(b) if b.is_empty()) {
        return;
    }
    let mut error = ptr::null();
    // SAFETY: `id`, `arg1`, and `error` are valid on the editor main thread; `data` points to `len` readable bytes.
    let (written, err_msg) = unsafe {
        let (data, len, owned) = if let Some(bytes) = blob_slice {
            (bytes.as_ptr().cast_mut(), bytes.len(), false)
        } else {
            let crlf = if UNIX {
                false
            } else {
                let channel = funcs_retired::native::reovim_channel_find_native(id).cast::<u8>();
                !channel.is_null()
                    && !(*chan_field::<*mut c_void>(channel, CHAN_TERM_OFFSET)).is_null()
            };
            let mut len = 0isize;
            let input = system::reovim_system_save_string(arg1, &mut len, false, crlf);
            if input.is_null() {
                return;
            }
            (input, len as usize, true)
        };
        let written =
            funcs_retired::native::reovim_channel_send_native(id, data, len, owned, &mut error);
        let err_msg = (!error.is_null()).then(|| CStr::from_ptr(error.cast()));
        (written, err_msg)
    };
    ValueMut::from_value(ret).set_number(written as i64);
    if let Some(msg) = err_msg {
        safe_tv::emit_error(msg);
    }
}

pub(crate) fn reovim_f_jobpid(args: &mut [Value], ret: &mut Value) {
    if !init_num_ret(ret, safe_tv::is_secure()) {
        return;
    }
    let Some(id) = args
        .first()
        .and_then(|v| TypvalRef::from_ref(v).as_number())
    else {
        invalid();
        return;
    };
    let channel = system::reovim_system_find_job(id as u64, true);
    if channel.is_null() {
        return;
    }
    // SAFETY: Non-null `channel` returned by `reovim_system_find_job` points to a live process `Channel`.
    let pid = unsafe { *chan_field::<i32>(channel, CHAN_PROC_OFFSET + PROC_PID_OFFSET) };
    ValueMut::from_value(ret).set_number(i64::from(pid));
}

pub(crate) fn reovim_f_jobresize(args: &mut [Value], ret: &mut Value) {
    if !init_num_ret(ret, safe_tv::is_secure()) {
        return;
    }
    let (Some(arg0), Some(arg1), Some(arg2)) = (args.first(), args.get(1), args.get(2)) else {
        invalid();
        return;
    };
    let (Some(id), Some(cols), Some(rows)) = (
        TypvalRef::from_ref(arg0).as_number(),
        TypvalRef::from_ref(arg1).as_number(),
        TypvalRef::from_ref(arg2).as_number(),
    ) else {
        invalid();
        return;
    };
    let channel = system::reovim_system_find_job(id as u64, true);
    if channel.is_null() {
        return;
    }
    // SAFETY: Non-null `channel` returned by `reovim_system_find_job` has an initialized `stream.proc`.
    let is_pty = unsafe {
        let is_pty = *chan_field::<i32>(channel, CHAN_PROC_OFFSET + PROC_TYPE_OFFSET) == PTY_TYPE;
        if is_pty {
            funcs_retired::native::pty_proc_resize(
                chan_field::<c_void>(channel, CHAN_PROC_OFFSET).cast(),
                cols as u16,
                rows as u16,
            );
        }
        is_pty
    };
    if !is_pty {
        safe_tv::emit_error(c"E904: channel is not a pty");
        return;
    }
    ValueMut::from_value(ret).set_number(1);
}

pub(crate) fn reovim_f_jobstop(args: &mut [Value], ret: &mut Value) {
    if !init_num_ret(ret, safe_tv::is_secure()) {
        return;
    }
    let Some(id) = args
        .first()
        .and_then(|v| TypvalRef::from_ref(v).as_number())
    else {
        invalid();
        return;
    };
    let channel = system::reovim_system_find_job(id as u64, false);
    if channel.is_null() {
        return;
    }
    let mut error = ptr::null();
    // SAFETY: Non-null `channel` returned by `reovim_system_find_job` is live on the main thread.
    let err_msg = unsafe {
        if *chan_field::<bool>(channel, CHAN_IS_RPC_OFFSET) {
            funcs_retired::native::reovim_channel_close_native(
                *chan_field::<u64>(channel, CHAN_ID_OFFSET),
                ChannelStream::Rpc.part_id(),
                &mut error,
            );
        }
        funcs_retired::native::proc_stop(chan_field::<c_void>(channel, CHAN_PROC_OFFSET).cast());
        (!error.is_null()).then(|| CStr::from_ptr(error.cast()))
    };
    ValueMut::from_value(ret).set_number(1);
    if let Some(msg) = err_msg {
        safe_tv::emit_error(msg);
    }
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
    let opts_dict = args.get(2).and_then(safe_tv::dict_ref);
    let mut reader = empty_callback_reader();
    let rpc = opts_dict.is_some_and(|dict| DictRef::from_ref(dict).get_number_def(c"rpc", 0) != 0);
    // SAFETY: `address` is NUL-terminated; `opts_dict` (when `Some`) is a live `Dict` on the main thread.
    let (id, err_msg) = unsafe {
        if let Some(dict) = opts_dict {
            let opts_ptr = ptr::from_ref(dict).cast_mut();
            if !crate::value::reovim_tv_dict_get_callback(
                opts_ptr,
                c"on_data".as_ptr().cast(),
                7,
                ptr::addr_of_mut!(reader.callback),
            ) {
                return;
            }
            reader.buffered = DictRef::from_ref(dict).get_number_def(c"data_buffered", 0) != 0;
            if reader.buffered && reader.callback.kind == 0 {
                reader.dict = opts_ptr;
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
        let err_msg = (!error.is_null()).then(|| CStr::from_ptr(error.cast()));
        (id, err_msg)
    };
    if let Some(msg) = err_msg {
        safe_tv::emit_string_error(c"connection failed: %s", msg);
    }
    ValueMut::from_value(ret).set_number(id as i64);
}

pub(crate) fn reovim_f_stdioopen(args: &mut [Value], ret: &mut Value) {
    let Some(arg0) = args.first().filter(|v| v.kind == DICT) else {
        invalid();
        return;
    };
    let mut reader = empty_callback_reader();
    let opts_dict = safe_tv::dict_ref(arg0);
    let dref = opts_dict.map(DictRef::from_ref);
    let rpc = dref.is_some_and(|d| d.get_number_def(c"rpc", 0) != 0);
    let opts = opts_dict.map_or(ptr::null_mut(), |d| ptr::from_ref(d).cast_mut());
    // SAFETY: `opts` (when non-null) is a live `Dict` on the main thread; `PRINT_CALLBACK` and `reader` are valid.
    let (id, err_msg) = unsafe {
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
        reader.buffered = dref.is_some_and(|d| d.get_number_def(c"stdin_buffered", 0) != 0);
        if reader.buffered && reader.callback.kind == 0 {
            reader.dict = opts;
        }
        let mut error = ptr::null();
        let id = funcs_retired::native::reovim_channel_from_stdio_native(rpc, reader, &mut error);
        let err_msg = (id == 0).then(|| {
            if !error.is_null() {
                CStr::from_ptr(error.cast())
            } else {
                c""
            }
        });
        (id, err_msg)
    };
    if let Some(msg) = err_msg {
        safe_tv::emit_string_error(c"E905: Couldn't open stdio channel: %s", msg);
    }
    ValueMut::from_value(ret).set_number(id as i64);
}

pub(crate) fn reovim_jobwait(args: &mut [Value], result: &mut Value) {
    if !init_num_ret(result, safe_tv::is_secure()) {
        return;
    }
    let Some(list_arg) = args.first().filter(|v| v.kind == LIST) else {
        channel_builtins_funcs_retired::jobwait_invalid();
        return;
    };
    if args.get(1).is_some_and(|v| v.kind != NUMBER) {
        channel_builtins_funcs_retired::jobwait_invalid();
        return;
    }
    let list_len = |v: &Value| safe_tv::list_ref(v).map_or(0, |l| l.len.max(0) as usize);
    let job_ids: Vec<Option<u64>> = safe_tv::list_ref(list_arg).map_or_else(Vec::new, |list| {
        ListRef::from_ref(list)
            .iter()
            .map(|v| v.as_number().map(|n| n as u64))
            .collect()
    });
    let mut jobs: Vec<*mut u8> = Vec::with_capacity(job_ids.len());
    let queue = channel_builtins_funcs_retired::jobwait_queue();
    let mut remaining = args
        .get(1)
        .and_then(|v| TypvalRef::from_ref(v).as_number())
        .filter(|&ms| ms >= 0)
        .map_or(-1, |ms| ms as i32);
    // SAFETY: `list_arg` is a live `LIST`, `queue` is a live `MultiQueue`, and all channel/UI calls run on the main thread.
    let statuses = unsafe {
        for job_id in job_ids {
            let channel = job_id.map_or(ptr::null_mut(), |id| {
                funcs_retired::native::reovim_channel_find_native(id).cast::<u8>()
            });
            if channel.is_null()
                || *chan_field::<i32>(channel, CHAN_STREAMTYPE_OFFSET) != STREAM_PROC
            {
                jobs.push(ptr::null_mut());
            } else if channel_builtins_funcs_retired::jobwait_stopped(chan_field::<c_void>(
                channel,
                CHAN_PROC_OFFSET,
            )) {
                funcs_retired::native::proc_wait(
                    chan_field::<c_void>(channel, CHAN_PROC_OFFSET),
                    -1,
                    ptr::null_mut(),
                );
                jobs.push(ptr::null_mut());
            } else {
                jobs.push(channel);
                funcs_retired::native::reovim_channel_incref_native(channel.cast());
                if *chan_field::<i32>(channel, CHAN_PROC_STATUS_OFFSET) < 0 {
                    let events = (*chan_field::<*mut c_void>(channel, CHAN_EVENTS_OFFSET)).cast();
                    funcs_retired::native::multiqueue_process_events(events);
                    funcs_retired::native::multiqueue_replace_parent(events, queue.cast());
                }
            }
        }
        let mut before = if remaining >= 0 {
            funcs_retired::native::os_hrtime()
        } else {
            0
        };
        let busy = remaining != 0;
        if busy {
            funcs_retired::native::ui_busy_start();
            funcs_retired::native::ui_flush();
        }
        let mut i = 0usize;
        while i < list_len(list_arg) {
            if remaining == 0 {
                break;
            }
            let channel = jobs.get(i).copied().unwrap_or(ptr::null_mut());
            if !channel.is_null() {
                if funcs_retired::native::proc_wait(
                    chan_field::<c_void>(channel, CHAN_PROC_OFFSET),
                    remaining,
                    queue.cast(),
                ) < 0
                {
                    break;
                }
                if remaining > 0 {
                    let now = funcs_retired::native::os_hrtime();
                    remaining = 0
                        .min(remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i32));
                    before = now;
                }
            }
            i += 1;
        }
        let final_len = list_len(list_arg);
        let mut statuses = Vec::with_capacity(final_len);
        for i in 0..final_len {
            let channel = jobs.get(i).copied().unwrap_or(ptr::null_mut());
            if channel.is_null() {
                statuses.push(-3);
            } else {
                let events = (*chan_field::<*mut c_void>(channel, CHAN_EVENTS_OFFSET)).cast();
                funcs_retired::native::multiqueue_process_events(events);
                funcs_retired::native::multiqueue_replace_parent(
                    events,
                    (*channel_builtins_funcs_retired::main_events()).cast(),
                );
                statuses.push(i64::from(*chan_field::<i32>(
                    channel,
                    CHAN_PROC_STATUS_OFFSET,
                )));
                funcs_retired::native::reovim_channel_decref_native(channel.cast());
            }
        }
        funcs_retired::native::multiqueue_free(queue.cast());
        if busy {
            funcs_retired::native::ui_busy_stop();
        }
        statuses
    };
    let mut out = safe_tv::ListOut::alloc_ret(result, statuses.len() as isize);
    for status in statuses {
        out.push_number(status);
    }
}

#[path = "channel_builtins_funcs_retired.rs"]
pub mod channel_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{ChannelStream, SocketMode};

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
}
