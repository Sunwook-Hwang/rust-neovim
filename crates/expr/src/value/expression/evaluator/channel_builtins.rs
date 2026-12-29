//! Channel builtin argument control uses Rust value serialization and job lookup.
use super::*;
use crate::event::channel::{self, CallbackReader, ChannelHold, ChannelKind};
use crate::event::{
    loop_state::{main_events, root_of_loop, run_waiting},
    multiqueue::Queue,
};
use crate::message::output::set_print_callback;
use reovim_features::safe_facade::{DictRef, ListRef, TypvalRef};
use reovim_state::event::proc;

const UNIX: bool = cfg!(unix);
const PARTS: [i32; 5] = [4, 0, 1, 2, 3];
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
fn init_num_ret(ret: &mut Value, is_secure: bool) -> bool {
    ValueMut::from_value(ret).set_number(0);
    !is_secure
}

fn invalid() {
    safe_tv::emit_error(c"E474: Invalid argument");
}

pub fn reovim_f_chanclose(args: &mut [Value], ret: &mut Value) {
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
    let closed = funcs_retired::native::reovim_channel_close_native(chan_id as u64, part);
    if let Err(message) = closed {
        safe_tv::emit_error(message);
    }
    ValueMut::from_value(ret).set_number(i64::from(closed.is_ok()));
}

pub fn reovim_f_chansend(args: &mut [Value], ret: &mut Value) {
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
    if arg1.kind() == UNKNOWN {
        invalid();
        return;
    }
    let id = id_num as u64;
    let blob_slice = (arg1.kind() == BLOB).then(|| arg1.blob_bytes());
    if blob_slice.as_ref().is_some_and(|bytes| bytes.is_empty()) {
        return;
    }
    let sent = if let Some(bytes) = blob_slice {
        funcs_retired::native::reovim_channel_send_native(id, &bytes)
    } else {
        let crlf = !UNIX && channel::facts(id).is_some_and(|channel| channel.term.is_some());
        let system::SystemInput::Text(input) = system::reovim_system_save_string(arg1, false, crlf)
        else {
            return;
        };
        funcs_retired::native::reovim_channel_send_native(id, &input)
    };
    ValueMut::from_value(ret).set_number(sent.unwrap_or(0) as i64);
    if let Err(message) = sent {
        safe_tv::emit_error(message);
    }
}

pub fn reovim_f_jobpid(args: &mut [Value], ret: &mut Value) {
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
    let Some(channel) = system::reovim_system_find_job(id as u64, true) else {
        return;
    };
    ValueMut::from_value(ret).set_number(i64::from(proc::pid(channel.process)));
}

pub fn reovim_f_jobresize(args: &mut [Value], ret: &mut Value) {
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
    let Some(channel) = system::reovim_system_find_job(id as u64, true) else {
        return;
    };
    let resized = proc::with_pty(channel.process, |pty| pty.resize(cols as u16, rows as u16));
    if resized.is_none() {
        safe_tv::emit_error(c"E904: channel is not a pty");
        return;
    }
    ValueMut::from_value(ret).set_number(1);
}

pub fn reovim_f_jobstop(args: &mut [Value], ret: &mut Value) {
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
    let Some(channel) = system::reovim_system_find_job(id as u64, false) else {
        return;
    };
    let closed = if channel.is_rpc {
        let part = ChannelStream::Rpc.part_id();
        funcs_retired::native::reovim_channel_close_native(id as u64, part)
    } else {
        Ok(())
    };
    proc::stop(channel.process);
    ValueMut::from_value(ret).set_number(1);
    if let Err(message) = closed {
        safe_tv::emit_error(message);
    }
}

pub fn reovim_f_sockconnect(args: &mut [Value], ret: &mut Value) {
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
    if args.get(2).is_some_and(|v| v.kind() != DICT) {
        safe_tv::emit_string_error(c"E475: Invalid argument: %s", c"expected dictionary");
        return;
    }
    let Some(sock_mode) = SocketMode::parse(mode_bytes) else {
        safe_tv::emit_string_error(c"E475: Invalid argument: %s", c"invalid mode");
        return;
    };
    let mut addressbuf = [0u8; 65];
    let address = safe_tv::get_string_buf(arg1, &mut addressbuf).unwrap_or(c"");
    let mut reader = CallbackReader::default();
    let mut rpc = false;
    let options = args.get(2).and_then(Value::as_dict).cloned();
    if let Some(dict) = options {
        rpc = dict.number(b"rpc").unwrap_or(0) != 0;
        let Some(on_data) = dict.callback(b"on_data") else {
            return;
        };
        reader.callback = on_data.into();
        reader.buffered = dict.number(b"data_buffered").unwrap_or(0) != 0;
        if reader.buffered && reader.callback.is_none() {
            reader.dict = Some(dict);
        }
    }
    let opened =
        funcs_retired::native::channel_connect(sock_mode.is_tcp(), address, rpc, reader, 50);
    if let Err(msg) = opened {
        safe_tv::emit_string_error(c"connection failed: %s", msg);
    }
    ValueMut::from_value(ret).set_number(opened.unwrap_or(0) as i64);
}

pub fn reovim_f_stdioopen(args: &mut [Value], ret: &mut Value) {
    let Some(arg0) = args.first().filter(|v| v.kind() == DICT) else {
        invalid();
        return;
    };
    let mut reader = CallbackReader::default();
    let mut rpc = false;
    set_print_callback(Callback::None);
    let options = arg0.as_dict().cloned();
    if let Some(dict) = options {
        rpc = dict.number(b"rpc").unwrap_or(0) != 0;
        let Some(on_stdin) = dict.callback(b"on_stdin") else {
            return;
        };
        reader.callback = on_stdin.into();
        let Some(print) = dict.callback(b"on_print") else {
            return;
        };
        set_print_callback(print);
        reader.buffered = dict.number(b"stdin_buffered").unwrap_or(0) != 0;
        if reader.buffered && reader.callback.is_none() {
            reader.dict = Some(dict);
        }
    }
    let opened = funcs_retired::native::reovim_channel_from_stdio_native(rpc, reader);
    if let Err(msg) = opened {
        safe_tv::emit_string_error(c"E905: Couldn't open stdio channel: %s", msg);
    }
    ValueMut::from_value(ret).set_number(opened.unwrap_or(0) as i64);
}

/// Runs the events of a channel; the ones that come next wait in `parent`.
fn move_events(events: Option<Queue>, parent: Option<Queue>) {
    let (Some(events), Some(parent)) = (events, parent) else {
        return;
    };
    events.run();
    events.set_parent(parent);
}

pub fn reovim_jobwait(args: &mut [Value], result: &mut Value) {
    if !init_num_ret(result, safe_tv::is_secure()) {
        return;
    }
    let Some(list_arg) = args.first().filter(|v| v.kind() == LIST) else {
        channel_builtins_funcs_retired::jobwait_invalid();
        return;
    };
    if args.get(1).is_some_and(|v| v.kind() != NUMBER) {
        channel_builtins_funcs_retired::jobwait_invalid();
        return;
    }
    let list_len = |v: &Value| safe_tv::list_ref(v).map_or(0, |l| l.items.len());
    let job_ids: Vec<Option<u64>> = safe_tv::list_ref(list_arg).map_or_else(Vec::new, |list| {
        ListRef::from_ref(list)
            .iter()
            .map(|v| v.as_number().map(|n| n as u64))
            .collect()
    });
    // Each job stays in the table of the channels until its status is read.
    let mut jobs: Vec<Option<ChannelHold>> = Vec::with_capacity(job_ids.len());
    let queue = root_of_loop();
    let mut remaining = args
        .get(1)
        .and_then(|v| TypvalRef::from_ref(v).as_number())
        .filter(|&ms| ms >= 0)
        .map_or(-1, |ms| ms as i32);
    for job_id in job_ids {
        let job = job_id.and_then(|id| Some((id, channel::facts(id)?)));
        let Some((id, channel)) = job.filter(|(_, channel)| channel.kind == ChannelKind::Job)
        else {
            jobs.push(None);
            continue;
        };
        if !proc::is_running(channel.process) {
            proc::wait(channel.process, -1, None);
            jobs.push(None);
            continue;
        }
        jobs.push(ChannelHold::new(id));
        if proc::status(channel.process) < 0 {
            move_events(channel.events, Some(queue));
        }
    }
    let process_of = |job: &ChannelHold| job.facts().and_then(|channel| channel.process);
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
        if let Some(Some(job)) = jobs.get(i) {
            if proc::wait(process_of(job), remaining, Some(queue)) < 0 {
                break;
            }
            if remaining > 0 {
                let now = funcs_retired::native::os_hrtime();
                remaining =
                    0.min(remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i32));
                before = now;
            }
        }
        i += 1;
    }
    let final_len = list_len(list_arg);
    let mut statuses = Vec::with_capacity(final_len);
    jobs.resize_with(final_len.max(jobs.len()), || None);
    for job in jobs.into_iter().take(final_len) {
        statuses.push(job.map_or(-3, |job| {
            move_events(
                job.facts().and_then(|channel| channel.events),
                main_events(),
            );
            i64::from(proc::status(process_of(&job)))
        }));
    }
    queue.free();
    if busy {
        funcs_retired::native::ui_busy_stop();
    }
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
