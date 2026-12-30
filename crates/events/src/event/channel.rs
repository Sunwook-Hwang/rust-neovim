//! The channels: jobs, sockets, the standard streams, and terminals without a job.
//!
//! A channel is in the table under its id while something counts a reference to it. A callback of a
//! channel can close it and can run the event loop: nothing here is borrowed while one runs.
#[path = "channel_retired.rs"]
pub mod retired;
use super::{
    loop_state,
    multiqueue::Queue,
    proc::{self, ProcId, Start},
    rpc_channel as rpc, server, socket,
    stream::{self, StreamId},
};
use crate::event::libuv_proc::retired::environment_texts;
use crate::runtime_rs::uv::legacy::StreamHandle;
use crate::script::api_build::{Slots, arena_bytes, pair};
use crate::script::api_object::{
    ApiArray as Array, ApiData, ApiDict, ApiObject as Object, ApiPair, ApiString as String,
    boolean, dictionary, empty_string, integer, string as obj_string,
};
use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_object_to_vim_native as reovim_api_object_to_vim_native;
use crate::{
    allocation::Arena,
    autocmd::dispatch::direct::has_event,
    upcalls_l6_grid::{
        reovim_upcall_l6g_terminal_receive as reovim_terminal_receive,
        reovim_upcall_l6g_terminal_set_state as reovim_terminal_set_state,
    },
    value::{
        Callback, Value,
        abi_types::{
            CallbackReader, ChannelFacts, ChannelKind, JobRequest, TerminalJob, TerminalOptions,
        },
        event::EventScope,
        shared::{OwnedDict, OwnedList},
    },
};
use core::{
    cell::{Cell, RefCell},
    ffi::CStr,
    mem::ManuallyDrop,
    ptr,
};
use reovim_base::errors::{E_INVCHAN, E_INVSTREAM, E_INVSTREAMRPC};
use reovim_base::terminal_id::TerminalId;
use reovim_base::terminal_throttle::{
    TerminalThrottle, begin_loop_turn, input_waiting, loop_turn_gen, request_yield_to_loop,
};
use reovim_base::typed_refs::{LiveBufferMut, buf as buf_fields};
use reovim_state::event::channel_facade::NO_REF;
use reovim_state::option_callbacks::HeldCallback;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

thread_local! {
    /// Nothing drops it at the end of the thread: a callback could not give its function back then.
    static CHANNELS: ManuallyDrop<RefCell<BTreeMap<u64, Rc<Channel>>>> =
        const { ManuallyDrop::new(RefCell::new(BTreeMap::new())) };
    /// Shared per-turn time budget and round-robin paused list for `:terminal` PTY streams.
    static TERM_THROTTLE: RefCell<TerminalThrottle> = const { RefCell::new(TerminalThrottle::new()) };
    /// Guards against re-entrant `resume_throttled_terminals` if a watcher polls the loop.
    static RESUMING_TERMINALS: Cell<bool> = const { Cell::new(false) };
}

struct TerminalResumeGuard;

impl Drop for TerminalResumeGuard {
    fn drop(&mut self) {
        RESUMING_TERMINALS.set(false);
    }
}

fn resume_throttled_terminals() {
    if RESUMING_TERMINALS.replace(true) {
        let needs_event = TERM_THROTTLE.with_borrow_mut(TerminalThrottle::schedule_if_needed);
        if needs_event {
            loop_state::schedule_terminal_resume(resume_throttled_terminals);
        }
        return;
    }
    let _guard = TerminalResumeGuard;
    begin_loop_turn();
    let turn = loop_turn_gen();
    let now = reovim_base::uv_native::os::uv_hrtime();
    let limit = TERM_THROTTLE.with_borrow_mut(|throttle| throttle.begin_resume_turn(turn, now));
    for _ in 0..limit {
        let now = reovim_base::uv_native::os::uv_hrtime();
        let Some(id) = TERM_THROTTLE
            .with_borrow_mut(|throttle| throttle.pop_next_to_resume(now, input_waiting()))
        else {
            break;
        };
        let Some(ch) = find(id) else {
            continue;
        };
        if !ch.throttle_paused.replace(false) {
            continue;
        }
        let Some(out) = ch.outstream().filter(|&s| !stream::is_closed(Some(s))) else {
            continue;
        };
        out.resume_throttle();
    }
    let (has_more, needs_event) = TERM_THROTTLE.with_borrow_mut(|throttle| {
        let needs_event = throttle.schedule_if_needed();
        (!throttle.is_empty(), needs_event)
    });
    if needs_event {
        loop_state::schedule_terminal_resume(resume_throttled_terminals);
    }
    if has_more {
        request_yield_to_loop();
    }
}

fn feed_terminal_budgeted(term: TerminalId, bytes: &[u8]) -> (usize, bool) {
    if bytes.is_empty() {
        return (0, false);
    }
    let turn = loop_turn_gen();
    let mut offset = 0usize;
    let mut should_pause = false;
    while offset < bytes.len() {
        let now = reovim_base::uv_native::os::uv_hrtime();
        let (step, pause) = TERM_THROTTLE.with_borrow_mut(|throttle| {
            throttle.next_slice(turn, now, bytes.len() - offset, input_waiting(), offset > 0)
        });
        if step == 0 {
            should_pause = pause;
            break;
        }
        reovim_terminal_receive(term, &bytes[offset..offset + step]);
        offset += step;
        if pause {
            should_pause = true;
            break;
        }
    }
    if !should_pause && offset == bytes.len() {
        let now = reovim_base::uv_native::os::uv_hrtime();
        should_pause = TERM_THROTTLE
            .with_borrow(|throttle| throttle.should_yield_after_chunk(turn, now, input_waiting()));
    }
    (offset, should_pause)
}
const LIST_LEN: isize = -3;
const CHAN_OPEN: i32 = 24;
const CHAN_INFO: i32 = 23;
pub(crate) const WINDOWS: bool = cfg!(windows);
const CLOSED_STREAM: &CStr = c"Can't send data to closed stream";
const RAW_TO_RPC: &CStr = c"Can't send raw data to rpc channel";

/// What a channel writes to and reads from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transport {
    Job {
        process: Option<ProcId>,
        /// Width and height that the terminal of the process was started with.
        size: (u16, u16),
    },
    Socket(Option<StreamId>),
    Stdio {
        input: Option<StreamId>,
        output: Option<StreamId>,
    },
    Stderr {
        closed: bool,
    },
    Internal {
        /// The Lua function for the keys of the terminal.
        callback: i32,
        closed: bool,
    },
}

impl Transport {
    fn new(kind: ChannelKind) -> Self {
        match kind {
            ChannelKind::Job => Self::Job {
                process: None,
                size: (0, 0),
            },
            ChannelKind::Socket => Self::Socket(None),
            ChannelKind::Stdio => Self::Stdio {
                input: None,
                output: None,
            },
            ChannelKind::Stderr => Self::Stderr { closed: false },
            ChannelKind::Internal => Self::Internal {
                callback: NO_REF,
                closed: false,
            },
        }
    }
}

/// The side of a channel that shows its output to a callback or a dictionary.
struct Reader {
    /// Its own count, so that it stays while it runs.
    callback: RefCell<Rc<HeldCallback>>,
    dict: RefCell<Option<OwnedDict>>,
    buffer: RefCell<Vec<u8>>,
    eof: Cell<bool>,
    buffered: bool,
    forward_error: bool,
    /// The name of the stream.
    name: Cell<&'static CStr>,
}

impl Reader {
    fn new(given: CallbackReader) -> Self {
        Self {
            callback: RefCell::new(Rc::new(given.callback)),
            dict: RefCell::new(given.dict),
            buffer: RefCell::default(),
            eof: Cell::new(false),
            buffered: given.buffered,
            forward_error: given.forward_error,
            name: Cell::new(c""),
        }
    }

    /// Somebody wants the output.
    fn is_set(&self) -> bool {
        !self.callback.borrow().is_none() || self.dict.borrow().is_some()
    }

    /// Gives the callback, the dictionary and the bytes back.
    fn free(&self) {
        let callback = self.callback.take();
        let dict = self.dict.take();
        let bytes = self.buffer.take();
        drop((callback, dict, bytes));
    }
}

#[derive(Clone, Copy)]
enum ReaderSlot {
    Data,
    Err,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub(super) enum ClosePart {
    Stdin = 0,
    Stdout = 1,
    Stderr = 2,
    Rpc = 3,
    All = 4,
    Other = -1,
}

impl ClosePart {
    #[inline]
    fn from_raw(part: i32) -> Self {
        match part {
            0 => Self::Stdin,
            1 => Self::Stdout,
            2 => Self::Stderr,
            3 => Self::Rpc,
            4 => Self::All,
            _ => Self::Other,
        }
    }

    #[inline]
    fn is_main(self) -> bool {
        matches!(self, Self::Rpc | Self::All)
    }
}

pub(super) struct Channel {
    /// 0 for a channel that was given up before anybody knew it.
    id: Cell<u64>,
    refs: Cell<usize>,
    pub(super) kind: ChannelKind,
    pub(super) events: Option<Queue>,
    transport: Cell<Transport>,
    is_rpc: Cell<bool>,
    pub(super) detach: Cell<bool>,
    pub(super) rpc: rpc::State,
    term: Cell<Option<TerminalId>>,
    data: Reader,
    err: Reader,
    on_exit: RefCell<Rc<HeldCallback>>,
    exit_status: Cell<i32>,
    busy: Cell<bool>,
    scheduled: Cell<bool>,
    /// True while this channel's id is queued in `TERM_THROTTLE` (O(1) duplicate guard).
    throttle_paused: Cell<bool>,
}

impl Channel {
    fn new(
        id: u64,
        kind: ChannelKind,
        events: Option<Queue>,
        [data, err]: [CallbackReader; 2],
        on_exit: HeldCallback,
    ) -> Self {
        Self {
            id: Cell::new(id),
            refs: Cell::new(1),
            kind,
            events,
            transport: Cell::new(Transport::new(kind)),
            is_rpc: Cell::new(false),
            detach: Cell::new(false),
            rpc: rpc::State::empty(),
            term: Cell::new(None),
            data: Reader::new(data),
            err: Reader::new(err),
            on_exit: RefCell::new(Rc::new(on_exit)),
            exit_status: Cell::new(-1),
            busy: Cell::new(false),
            scheduled: Cell::new(false),
            throttle_paused: Cell::new(false),
        }
    }

    pub(super) fn id(&self) -> u64 {
        self.id.get()
    }

    pub(super) fn is_rpc_open(&self) -> bool {
        self.is_rpc.get() && !self.rpc.closed.get()
    }

    pub(super) fn is_rpc(&self) -> bool {
        self.is_rpc.get()
    }

    pub(super) fn set_rpc(&self) {
        self.is_rpc.set(true);
    }

    fn process(&self) -> Option<ProcId> {
        match self.transport.get() {
            Transport::Job { process, .. } => process,
            _ => None,
        }
    }

    pub(super) fn instream(&self) -> Option<StreamId> {
        match self.transport.get() {
            Transport::Job { process, .. } => proc::streams(process)[0],
            Transport::Socket(stream) => stream,
            Transport::Stdio { output, .. } => output,
            Transport::Stderr { .. } | Transport::Internal { .. } => None,
        }
    }

    pub(super) fn outstream(&self) -> Option<StreamId> {
        match self.transport.get() {
            Transport::Job { process, .. } => proc::streams(process)[1],
            Transport::Socket(stream) => stream,
            Transport::Stdio { input, .. } => input,
            Transport::Stderr { .. } | Transport::Internal { .. } => None,
        }
    }

    fn proc_err(&self) -> Option<StreamId> {
        proc::streams(self.process())[2]
    }

    fn reader(&self, slot: ReaderSlot) -> &Reader {
        match slot {
            ReaderSlot::Data => &self.data,
            ReaderSlot::Err => &self.err,
        }
    }

    /// Takes the Lua function for the keys of an internal channel away, and closes that side for
    /// `closed`.
    fn take_internal_callback(&self, close: bool) -> i32 {
        let Transport::Internal { callback, closed } = self.transport.get() else {
            return NO_REF;
        };
        self.transport.set(Transport::Internal {
            callback: NO_REF,
            closed: closed || close,
        });
        callback
    }

    pub(super) fn incref(&self) {
        self.refs.set(self.refs.get().wrapping_add(1));
    }
}

fn next_id() -> u64 {
    retired::next_chan_id()
}
fn value() -> Value {
    Value::unknown()
}
fn string(p: Option<&CStr>) -> Object {
    let s = match p {
        None => empty_string(),
        Some(s) => String {
            data: s.as_ptr().cast_mut().cast(),
            size: s.to_bytes().len(),
        },
    };
    obj_string(s)
}
fn stream_kind_name(kind: ChannelKind) -> &'static CStr {
    match kind {
        ChannelKind::Job => c"job",
        ChannelKind::Stdio => c"stdio",
        ChannelKind::Stderr => c"stderr",
        ChannelKind::Socket | ChannelKind::Internal => c"socket",
    }
}
fn channel_mode_name(is_rpc: bool, has_term: bool) -> &'static CStr {
    if is_rpc {
        c"rpc"
    } else if has_term {
        c"terminal"
    } else {
        c"bytes"
    }
}

/// The id of a new channel of `kind`, and the one that is next then: the standard streams have an id
/// of their own.
fn alloc_channel_id(kind: ChannelKind, next_id: u64) -> (u64, u64) {
    match kind {
        ChannelKind::Stdio => (1, next_id),
        ChannelKind::Stderr => (2, next_id),
        _ => (next_id, next_id.wrapping_add(1)),
    }
}
pub(super) fn find(id: u64) -> Option<Rc<Channel>> {
    CHANNELS.with(|all| all.borrow().get(&id).cloned())
}
pub(super) fn find_open_rpc(id: u64) -> Option<Rc<Channel>> {
    find(id).filter(|ch| ch.is_rpc_open())
}
fn put(ch: Rc<Channel>) {
    CHANNELS.with(|all| all.borrow_mut().insert(ch.id(), ch));
}
fn remove(id: u64) {
    let gone = CHANNELS.with(|all| all.borrow_mut().remove(&id));
    drop(gone);
}
fn snapshot() -> Vec<Rc<Channel>> {
    CHANNELS.with(|all| all.borrow().values().cloned().collect())
}
pub(super) fn snapshot_rpc() -> Vec<Rc<Channel>> {
    let mut all = snapshot();
    all.retain(|ch| ch.is_rpc());
    all
}
fn sorted_ids() -> Vec<u64> {
    CHANNELS.with(|all| all.borrow().keys().copied().collect())
}
pub(crate) fn facts(id: u64) -> Option<ChannelFacts> {
    find(id).map(|ch| ChannelFacts {
        kind: ch.kind,
        process: ch.process(),
        events: ch.events,
        is_rpc: ch.is_rpc(),
        term: ch.term.get(),
    })
}
/// Shows `visit` each callback and dictionary of the channels, for the garbage collector.
pub(crate) fn for_each_callback(visit: &mut dyn FnMut(&Callback, Option<&OwnedDict>)) {
    for ch in snapshot() {
        for reader in [&ch.data, &ch.err] {
            visit(&reader.callback.borrow(), reader.dict.borrow().as_ref());
        }
        visit(&ch.on_exit.borrow(), None);
    }
}
/// Puts a call behind the events of a channel.
pub(super) fn enqueue(events: Option<Queue>, call: impl FnOnce() + 'static) {
    if let Some(events) = events {
        events.put(call);
    }
}
fn alloc(kind: ChannelKind) -> Rc<Channel> {
    alloc_with(kind, Default::default(), HeldCallback::NONE)
}
fn alloc_with(
    kind: ChannelKind,
    readers: [CallbackReader; 2],
    on_exit: HeldCallback,
) -> Rc<Channel> {
    let (id, next) = alloc_channel_id(kind, next_id());
    retired::set_next_chan_id(next);
    assert!(id <= i64::MAX as u64);
    let events = loop_state::main_events().map(Queue::child);
    let ch = Rc::new(Channel::new(id, kind, events, readers, on_exit));
    put(Rc::clone(&ch));
    ch
}
pub(crate) fn incref(id: u64) -> bool {
    let ch = find(id);
    if let Some(ch) = &ch {
        ch.incref();
    }
    ch.is_some()
}
pub(crate) fn decref_id(id: u64) {
    if let Some(ch) = find(id) {
        decref(&ch);
    }
}
pub(super) fn decref(ch: &Rc<Channel>) {
    ch.refs.set(ch.refs.get().wrapping_sub(1));
    if ch.refs.get() == 0 {
        let ch = Rc::clone(ch);
        loop_state::queue(move || free_event(&ch));
    }
}
/// Ends a channel without references.
fn free_event(ch: &Channel) {
    remove(ch.id());
    if ch.is_rpc() {
        rpc::free(ch);
    }
    proc::forget(ch.process());
    ch.data.free();
    ch.err.free();
    let on_exit = ch.on_exit.take();
    drop(on_exit);
    if let Some(events) = ch.events {
        events.free();
    }
}
/// Recycles `next_id` back to `destroyed_id` only when no later channel took an id.
#[inline]
fn recycle_channel_id(next_id: u64, destroyed_id: u64) -> u64 {
    let prev = next_id.wrapping_sub(1);
    if destroyed_id != 0 && destroyed_id == prev {
        prev
    } else {
        next_id
    }
}
/// Gives a channel up that nobody knows yet, recycling its id when no newer channel took one.
fn destroy_early(ch: &Rc<Channel>) {
    let id = ch.id.replace(0);
    if id == 0 {
        return;
    }
    retired::set_next_chan_id(recycle_channel_id(next_id(), id));
    remove(id);
    // The garbage collector does not see them any more.
    ch.data.free();
    ch.err.free();
    let on_exit = ch.on_exit.take();
    drop(on_exit);
    decref(ch);
}
pub(crate) fn close(id: u64, part: i32) -> Result<(), &'static CStr> {
    let Some(ch) = find(id) else {
        // A second close is fine. Which parts the channel had is not known any more.
        return if id < next_id() {
            Ok(())
        } else {
            Err(E_INVCHAN)
        };
    };
    let close_part = ClosePart::from_raw(part);
    let main = close_part.is_main();
    let (input, output) = (ch.instream(), ch.outstream());
    if main {
        if ch.is_rpc() {
            rpc::close(&ch);
        } else if close_part == ClosePart::Rpc {
            return Err(E_INVSTREAM);
        }
    } else if matches!(close_part, ClosePart::Stdin | ClosePart::Stdout) && ch.is_rpc() {
        return Err(E_INVSTREAMRPC);
    }
    match ch.kind {
        ChannelKind::Socket => {
            if !main {
                return Err(E_INVSTREAM);
            }
            stream::may_close(input);
        }
        ChannelKind::Job => {
            let proc_err = ch.proc_err();
            if close_part == ClosePart::Stdin || main {
                stream::may_close(input);
            }
            if close_part == ClosePart::Stdout || main {
                stream::may_close(output);
            }
            if matches!(close_part, ClosePart::Stderr | ClosePart::All) {
                stream::may_close(proc_err);
            }
            if close_part == ClosePart::All {
                proc::with_pty(ch.process(), |pty| pty.close_master());
            }
        }
        ChannelKind::Stdio => {
            if close_part == ClosePart::Stdin || main {
                stream::may_close(output);
            }
            if close_part == ClosePart::Stdout || main {
                stream::may_close(input);
            }
            if close_part == ClosePart::Stderr {
                return Err(E_INVSTREAM);
            }
        }
        ChannelKind::Stderr => {
            if !matches!(close_part, ClosePart::Stderr | ClosePart::All) {
                return Err(E_INVSTREAM);
            }
            if ch.transport.replace(Transport::Stderr { closed: true })
                == (Transport::Stderr { closed: false })
            {
                if !reovim_base::editor_globals::exiting() {
                    retired::stderr_redirect();
                }
                decref(&ch);
            }
        }
        ChannelKind::Internal => {
            if !main {
                return Err(E_INVSTREAM);
            }
            if let Some(term) = ch.term.get() {
                crate::upcalls::reovim_lua_free_ref(ch.take_internal_callback(true));
                retired::terminal_close(term, 0);
                ch.exit_status.set(0);
            } else {
                decref(&ch);
            }
        }
    }
    Ok(())
}
/// Waits until the screen that got the last copy has it, as closing its channel drops what is not written. One that
/// reads nothing for two seconds has no more time.
fn finish_copy() {
    let limit = Duration::from_secs(2);
    let start = Instant::now();
    let unwritten = || {
        let input = find(reovim_base::clipboard_screens::copied_to()?)?.instream()?;
        (input.unwritten() > 0).then_some(())
    };
    while unwritten().is_some() {
        let left = limit.saturating_sub(start.elapsed());
        if left.is_zero() {
            break;
        }
        loop_state::run_fast_or_poll(left.as_millis().max(1) as i64);
    }
}
pub(crate) fn teardown() {
    finish_copy();
    TERM_THROTTLE.with_borrow_mut(TerminalThrottle::reset);
    loop_state::clear_terminal_resume();
    for id in sorted_ids() {
        let _ = close(id, ClosePart::All as i32);
    }
}
pub(crate) fn init() {
    TERM_THROTTLE.with_borrow_mut(TerminalThrottle::reset);
    loop_state::clear_terminal_resume();
    server::on_client(from_connection);
    alloc(ChannelKind::Stderr);
}
pub(crate) fn create_event(id: u64) {
    if let Some(ch) = find(id) {
        info_changed(&ch, true);
    }
}
pub(crate) fn send(id: u64, bytes: &[u8]) -> Result<usize, &'static CStr> {
    let ch = find(id).ok_or(E_INVCHAN)?;
    match ch.transport.get() {
        Transport::Stderr { closed: true } => Err(CLOSED_STREAM),
        Transport::Stderr { closed: false } => {
            reovim_base::clipboard_screens::script_sent(bytes);
            Ok(retired::write_all(2, bytes))
        }
        Transport::Internal { closed, .. } => {
            if ch.is_rpc() {
                return Err(RAW_TO_RPC);
            }
            let term = ch.term.get().filter(|_| !closed).ok_or(CLOSED_STREAM)?;
            reovim_terminal_receive(term, bytes);
            Ok(bytes.len())
        }
        Transport::Job { .. } | Transport::Socket(_) | Transport::Stdio { .. } => {
            let input = ch.instream();
            let input = input.filter(|&input| !stream::is_closed(Some(input)));
            let input = input.ok_or(CLOSED_STREAM)?;
            if ch.is_rpc() {
                return Err(RAW_TO_RPC);
            }
            let sent = input.write(Rc::new(bytes.to_vec())) == 0;
            Ok(if sent { bytes.len() } else { 0 })
        }
    }
}
fn buffer_list(bytes: &[u8]) -> OwnedList {
    let list = OwnedList::with_capacity(LIST_LEN);
    list.append_bytes(b"");
    crate::upcalls_l4_eval::reovim_upcall_l4e_x_append_lines(&list, bytes);
    list
}
fn output(ch: &Rc<Channel>, bytes: &[u8], eof: bool, slot: ReaderSlot) -> usize {
    let mut consumed = bytes.len();
    let mut pause_after = false;
    if let Some(term) = ch.term.get() {
        let flushing_exit = ch.outstream().is_some_and(StreamId::is_flushing_exit);
        if flushing_exit {
            if !bytes.is_empty() {
                reovim_terminal_receive(term, bytes);
            }
        } else {
            let (take, should_pause) = feed_terminal_budgeted(term, bytes);
            consumed = take;
            pause_after = should_pause;
        }
    }
    let slice = &bytes[..consumed];
    let eof_now = eof && consumed == bytes.len();
    if pause_after
        && !eof_now
        && let Some(out) = ch.outstream().filter(|&s| !stream::is_closed(Some(s)))
    {
        out.pause_throttle(true);
        if !ch.throttle_paused.replace(true) {
            let schedule_resume =
                TERM_THROTTLE.with_borrow_mut(|throttle| throttle.enqueue_paused(ch.id()));
            if schedule_resume {
                loop_state::schedule_terminal_resume(resume_throttled_terminals);
            }
        }
    }
    let reader = ch.reader(slot);
    if eof_now {
        reader.eof.set(true);
    }
    if WINDOWS && reader.forward_error && !slice.is_empty() {
        return retired::write_all(1, slice);
    }
    if reader.is_set() && (!slice.is_empty() || eof_now) {
        if !slice.is_empty() {
            reader.buffer.borrow_mut().extend_from_slice(slice);
        }
        schedule(ch);
    }
    slice.len()
}
/// Starts to read `stream`, called `name`, whose output goes to the reader at `slot` of the channel.
fn read_into(ch: &Rc<Channel>, stream: Option<StreamId>, slot: ReaderSlot, name: &'static CStr) {
    ch.reader(slot).name.set(name);
    if let Some(stream) = stream {
        let ch = Rc::clone(ch);
        stream.start(Some(Rc::new(move |bytes: &[u8], eof| {
            output(&ch, bytes, eof, slot)
        })));
    }
}
fn schedule(ch: &Rc<Channel>) {
    if !ch.scheduled.replace(true) && !ch.busy.get() {
        enqueue_event(ch);
    }
}
/// Puts the event that calls the callbacks behind the others. It has a reference of its own.
fn enqueue_event(ch: &Rc<Channel>) {
    ch.incref();
    let queued = Rc::clone(ch);
    enqueue(ch.events, move || event(&queued));
}
fn event(ch: &Rc<Channel>) {
    ch.busy.set(true);
    ch.scheduled.set(false);
    let status = ch.exit_status.get();
    reader_callbacks(ch, ReaderSlot::Data);
    reader_callbacks(ch, ReaderSlot::Err);
    if status > -1 {
        exit_callback(ch);
        ch.exit_status.set(-1);
    }
    ch.busy.set(false);
    if ch.scheduled.get() {
        enqueue_event(ch);
    }
    decref(ch);
}
fn reader_callbacks(ch: &Channel, slot: ReaderSlot) {
    let reader = ch.reader(slot);
    let eof = reader.eof.get();
    if reader.buffered {
        if eof {
            if reader.dict.borrow().is_some() {
                output_to_dict(ch, reader);
            } else {
                reader_callback(ch, reader);
            }
            reader.eof.set(false);
        }
        return;
    }
    if !reader.buffer.borrow().is_empty() {
        reader_callback(ch, reader);
    }
    if eof {
        reader_callback(ch, reader);
        reader.eof.set(false);
    }
}
/// Gives the whole output to the dictionary, which has no such key yet.
fn output_to_dict(ch: &Channel, reader: &Reader) {
    let name = reader.name.get();
    let list = buffer_list(&reader.buffer.borrow());
    let added = reader.dict.borrow_mut().as_mut().is_none_or(|dict| {
        let free = !dict.contains_key(name.to_bytes());
        if free {
            dict.add_list(name.to_bytes(), list);
        }
        free
    });
    if !added {
        retired::channel_error(retired::ChannelError::DuplicateStreamKey {
            name: Some(name),
            id: ch.id(),
        });
    }
}
/// The process of a job channel ended with `status`, and gives its reference to the channel back.
fn proc_exit(id: u64, status: i32) {
    let Some(ch) = find(id) else {
        return;
    };
    if let Some(term) = ch.term.get() {
        retired::terminal_close(term, status);
    }
    if !reovim_base::editor_globals::exiting()
        && reovim_base::editor_globals::ui_client_channel_id() == id
    {
        retired::ui_client_attach_to_restarted_server();
        if reovim_base::editor_globals::ui_client_channel_id() == id {
            proc::exit_on_closed_native(status);
        }
    }
    if status >= 0 {
        let wanted = !ch.on_exit.borrow().is_none();
        if wanted {
            schedule(&ch);
        }
        ch.exit_status.set(status);
    }
    decref(&ch);
}
/// The process of a job channel is suspended, or goes on.
fn proc_state(id: u64, suspended: bool) {
    if let Some(term) = find(id).and_then(|ch| ch.term.get()) {
        reovim_terminal_set_state(term, suspended);
    }
}
/// Calls `callback` with the id of the channel, `given` and the name of the event.
fn call(ch: &Channel, callback: &Callback, given: Value, name: &'static CStr) {
    let mut argv = [
        Value::from(ch.id() as i64),
        given,
        Value::from(name),
        value(),
    ];
    let mut ret = value();
    crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(callback, &mut argv, &mut ret);
    ret.clear();
}
/// Gives what was read to the callback of `reader`.
fn reader_callback(ch: &Channel, reader: &Reader) {
    let bytes = reader.buffer.take();
    let callback = Rc::clone(&reader.callback.borrow());
    let lines = buffer_list(&bytes);
    call(ch, &callback, lines.into(), reader.name.get());
}
fn exit_callback(ch: &Channel) {
    let status = Value::number(ch.exit_status.get().into());
    let callback = Rc::clone(&ch.on_exit.borrow());
    call(ch, &callback, status, c"exit");
}

/// The process behind a terminal.
struct PtyJob(Rc<Channel>);

impl TerminalJob for PtyJob {
    fn pause(&self, pause: bool) {
        let output = self.0.outstream();
        if let Some(output) = output.filter(|&output| !stream::is_closed(Some(output))) {
            output.pause(pause);
        }
    }
    fn write(&self, bytes: &[u8]) {
        let input = self.0.instream();
        if let Some(input) = input.filter(|&input| !stream::is_closed(Some(input))) {
            input.write(Rc::new(bytes.to_vec()));
        }
    }
    fn resize(&self, width: u16, height: u16) {
        proc::with_pty(self.0.process(), |pty| pty.resize(width, height));
    }
    fn resume(&self) {
        proc::resume(self.0.process());
    }
    fn close(&self) {
        proc::stop(self.0.process());
        let ch = Rc::clone(&self.0);
        enqueue(self.0.events, move || term_delayed(ch));
    }
}

/// Makes `buffer` the terminal of the channel `id`, when that is there.
pub(crate) fn terminal_alloc(mut buffer: LiveBufferMut<'_>, id: u64) {
    let Some(ch) = find(id) else {
        return;
    };
    let Transport::Job {
        size: (width, height),
        ..
    } = ch.transport.get()
    else {
        return;
    };
    buffer.write(buf_fields::CHANNEL, id as i64);
    // `term_delayed` gives the reference of the terminal back.
    ch.incref();
    let term = crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_alloc(
        buffer,
        TerminalOptions {
            job: Rc::new(PtyJob(Rc::clone(&ch))),
            width,
            height,
            force_crlf: false,
        },
    );
    ch.term.set(Some(term));
}
/// Destroys the terminal of a channel when all that was written is out.
fn term_delayed(ch: Rc<Channel>) {
    if stream::requests(ch.instream()) != 0 || stream::requests(ch.outstream()) != 0 {
        enqueue(ch.events, move || term_delayed(ch));
        return;
    }
    destroy_terminal(&ch);
    decref(&ch);
}
fn destroy_terminal(ch: &Channel) {
    if ch.throttle_paused.replace(false)
        && TERM_THROTTLE.with_borrow_mut(|throttle| throttle.remove(ch.id()))
    {
        loop_state::clear_terminal_resume();
    }
    if ch.term.get().is_some_and(retired::terminal_destroy) {
        ch.term.set(None);
    }
}
/// Opens a channel for a terminal without a job, whose keys go to the Lua function `callback`.
pub(crate) fn open_internal(callback: i32) -> u64 {
    let ch = alloc(ChannelKind::Internal);
    ch.transport.set(Transport::Internal {
        callback,
        closed: false,
    });
    ch.id()
}
pub(crate) fn internal_input(id: u64) -> Option<i32> {
    match find(id)?.transport.get() {
        Transport::Internal { callback, .. } => (callback != NO_REF).then_some(callback),
        _ => None,
    }
}
pub(crate) fn set_terminal(id: u64, term: TerminalId) {
    if let Some(ch) = find(id) {
        ch.term.set(Some(term));
    }
}
/// The terminal of an internal channel closes, and gives its reference back.
pub(crate) fn terminal_closed(id: u64) {
    if let Some(ch) = find(id) {
        destroy_terminal(&ch);
        crate::upcalls::reovim_lua_free_ref(ch.take_internal_callback(false));
        decref(&ch);
    }
}
pub(crate) fn set_detach(id: u64, detach: bool) -> bool {
    find(id).map(|ch| ch.detach.set(detach)).is_some()
}
pub(super) fn info_changed(ch: &Rc<Channel>, new: bool) {
    let event = if new { CHAN_OPEN } else { CHAN_INFO };
    if has_event(event) {
        ch.incref();
        let ch = Rc::clone(ch);
        loop_state::queue(move || info_event(&ch, event));
    }
}
fn info_event(ch: &Rc<Channel>, event: i32) {
    let v_event = EventScope::enter();
    let mut arena = Arena::new();
    let info = info(ch.id(), Some(&mut arena));
    let mut tv = value();
    reovim_api_object_to_vim_native(dictionary(info), &mut tv);
    assert_eq!(tv.kind(), 5);
    v_event.insert(b"info", tv);
    v_event.set_keys_readonly();
    crate::autocmd::dispatch::fire(reovim_base::autocmd_event::AutoEvent::current(event).forced());
    drop(v_event);
    drop(arena);
    decref(ch);
}
pub(crate) fn job_running(id: u64) -> bool {
    find(id).is_some_and(|ch| proc::is_running(ch.process()))
}
fn add(d: &mut Slots<ApiPair>, key: &'static CStr, value: Object) {
    d.push(pair(key, value));
}
pub(crate) fn info(id: u64, mut arena: Option<&mut Arena>) -> ApiDict {
    let Some(ch) = find(id) else {
        return ApiDict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
    };
    let mut d = Slots::pairs(arena.as_deref_mut(), 9);
    add(&mut d, c"id", integer(ch.id() as i64));
    match ch.kind {
        ChannelKind::Job => {
            let process = ch.process();
            if let Some(name) = proc::with_pty(process, |pty| pty.tty_name()) {
                let name = name.unwrap_or_default();
                let name = arena_bytes(arena.as_deref_mut(), name.to_bytes());
                add(&mut d, c"pty", name.into());
            }
            let words = proc::argv(process);
            let mut argv = Slots::objects(arena.as_deref_mut(), words.len());
            for word in &*words {
                argv.push(arena_bytes(arena.as_deref_mut(), word.to_bytes()).into());
            }
            add(&mut d, c"argv", argv.into_array().into());
        }
        ChannelKind::Internal => add(&mut d, c"internal", boolean(true)),
        _ => {}
    }
    add(&mut d, c"stream", string(Some(stream_kind_name(ch.kind))));
    let is_rpc = ch.is_rpc();
    let term = ch.term.get().filter(|_| !is_rpc);
    if is_rpc {
        let copy = |info: &_| crate::script::api_own::copy_pairs(info, arena.as_deref_mut());
        let client = ch.rpc.with_info(copy);
        add(&mut d, c"client", dictionary(client));
    } else if let Some(term) = term {
        let buffer = retired::terminal_buf(term);
        let buf_obj = Object {
            kind: 8,
            data: ApiData {
                integer: buffer as i64,
            },
        };
        add(&mut d, c"buf", buf_obj);
        add(&mut d, c"buffer", buf_obj);
        add(&mut d, c"exitcode", integer(ch.exit_status.get().into()));
    }
    let mode = channel_mode_name(is_rpc, term.is_some());
    add(&mut d, c"mode", string(Some(mode)));
    d.into_dict()
}
pub(crate) fn all_info(mut arena: Option<&mut Arena>) -> Array {
    let ordered = sorted_ids();
    let mut all = Slots::objects(arena.as_deref_mut(), ordered.len());
    for id in ordered {
        all.push(dictionary(info(id, arena.as_deref_mut())));
    }
    all.into_array()
}
#[inline]
fn job_stream_flags(
    is_pty: bool,
    rpc_mode: bool,
    data_set: bool,
    err_set: bool,
    forward_error: bool,
    detach: bool,
    no_input: bool,
) -> (bool, bool, bool, Option<bool>) {
    let has_in = !no_input;
    if is_pty {
        (has_in, true, false, None)
    } else {
        let has_out = rpc_mode || data_set;
        let mut has_err = err_set;
        let mut fwd_err = forward_error;
        if WINDOWS && !has_err && fwd_err && detach {
            has_err = true;
            fwd_err = false;
        }
        (has_in, has_out, has_err, Some(fwd_err))
    }
}
/// Starts a job. `Err` has the result of `jobstart()`, after the error message.
pub(crate) fn job_start(job: JobRequest) -> Result<u64, i64> {
    let ch = alloc_with(ChannelKind::Job, [job.out, job.err], job.on_exit);
    if job.pty && job.detach {
        retired::channel_error(retired::ChannelError::PtyDetach);
        destroy_early(&ch);
        return Err(0);
    }
    let id = ch.id();
    let cmd = job
        .exepath
        .as_ref()
        .or(job.argv.first())
        .cloned()
        .unwrap_or_default();
    let (has_in, has_out, has_err, fwd_err) = job_stream_flags(
        job.pty,
        job.rpc,
        ch.data.is_set(),
        ch.err.is_set(),
        ch.err.forward_error,
        job.detach,
        job.no_input,
    );
    let or = |size: u16, default| if size > 0 { size } else { default };
    let size = (or(job.width, 80), or(job.height, 24));
    let started = ProcId::spawn(Start {
        argv: job.argv,
        exepath: job.exepath,
        cwd: job.cwd,
        // nvim makes the environment of a job in a pty after the fork: its errors stay in the child.
        env: job
            .env
            .as_ref()
            .map(|env| environment_texts(env, job.pty && cfg!(unix))),
        events: ch.events,
        pty: job.pty.then_some(size),
        input: has_in,
        out: has_out,
        err: has_err,
        forward_err: fwd_err.unwrap_or(false),
        detach: job.detach,
        overlapped: job.overlapped,
        noinherit: WINDOWS,
        on_exit: Some(Box::new(move |status| proc_exit(id, status))),
        on_state: Some(Box::new(move |suspended| proc_state(id, suspended))),
    });
    drop(job.env);
    let process = match started {
        Ok(process) => process,
        Err(errno) => {
            retired::channel_error(retired::ChannelError::JobSpawn {
                name: Some(cmd.as_c_str()),
                errno,
            });
            destroy_early(&ch);
            return Err(-1);
        }
    };
    ch.transport.set(Transport::Job {
        process: Some(process),
        size,
    });
    if job.rpc {
        rpc::start(&ch);
    } else if has_out {
        read_into(&ch, ch.outstream(), ReaderSlot::Data, c"stdout");
    }
    if has_err {
        read_into(&ch, ch.proc_err(), ReaderSlot::Err, c"stderr");
    }
    Ok(ch.id())
}
/// Gives a connected socket to its channel, which loses a reference when the socket is closed.
fn own_socket(ch: &Rc<Channel>, socket: StreamId) {
    ch.transport.set(Transport::Socket(Some(socket)));
    let ch = Rc::clone(ch);
    socket.on_closed(move || decref(&ch));
}
pub(crate) fn connect(
    tcp: bool,
    address: &CStr,
    rpc_mode: bool,
    out: CallbackReader,
    timeout: i32,
) -> Result<u64, &'static CStr> {
    let ch;
    if !tcp && rpc_mode && server::owns(address) {
        ch = alloc(ChannelKind::Internal);
        rpc::start(&ch);
    } else {
        let readers = [out, CallbackReader::default()];
        ch = alloc_with(ChannelKind::Socket, readers, HeldCallback::NONE);
        let socket = match socket::connect(tcp, address, timeout) {
            Ok(socket) => socket,
            Err(message) => {
                decref(&ch);
                return Err(message);
            }
        };
        own_socket(&ch, socket);
        if rpc_mode {
            rpc::start(&ch);
        } else {
            read_into(&ch, Some(socket), ReaderSlot::Data, c"data");
        }
    }
    info_changed(&ch, true);
    Ok(ch.id())
}
/// Makes a channel of the client that waits at `server`.
fn from_connection(server: StreamHandle) {
    let ch = alloc(ChannelKind::Socket);
    let socket = match socket::accept(server) {
        Ok(socket) => socket,
        Err(status) => {
            retired::log_accept_error(status);
            destroy_early(&ch);
            return;
        }
    };
    own_socket(&ch, socket);
    rpc::start(&ch);
    info_changed(&ch, true);
}
fn setup_stdio_fds() -> (i32, i32) {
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
            if retired::console_noop(4, 0) == 0 && (restart || retired::console_noop(5, 0) == 0) {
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
        retired::stdio_to_stderr();
    }
    (input, output)
}
pub(crate) fn from_stdio(rpc_mode: bool, out: CallbackReader) -> Result<u64, &'static CStr> {
    if !reovim_base::editor_globals::headless_mode()
        && !reovim_base::editor_globals::embedded_mode()
    {
        return Err(c"can only be opened in headless mode");
    }
    if retired::did_stdio() {
        return Err(c"channel was already open");
    }
    retired::set_did_stdio(true);
    let readers = [out, CallbackReader::default()];
    let ch = alloc_with(ChannelKind::Stdio, readers, HeldCallback::NONE);
    let (input, output) = setup_stdio_fds();
    let input = StreamId::from_fd(input).ok();
    let output = StreamId::from_fd(output).ok();
    ch.transport.set(Transport::Stdio { input, output });
    if rpc_mode {
        rpc::start(&ch);
    } else {
        read_into(&ch, input, ReaderSlot::Data, c"stdin");
    }
    Ok(ch.id())
}
#[cfg(test)]
pub(super) fn test_socket_channel(id: u64) -> Rc<Channel> {
    Rc::new(Channel::new(
        id,
        ChannelKind::Socket,
        None,
        Default::default(),
        HeldCallback::NONE,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_that_a_job_gets() {
        assert_eq!(
            job_stream_flags(true, false, false, false, false, false, false),
            (true, true, false, None)
        );
        assert_eq!(
            job_stream_flags(false, true, false, false, true, false, true),
            (false, true, false, Some(true))
        );
        assert_eq!(
            job_stream_flags(false, false, true, true, false, false, false),
            (true, true, true, Some(false))
        );
    }

    #[test]
    fn main_part_of_a_channel() {
        assert!(ClosePart::from_raw(3).is_main());
        assert!(ClosePart::from_raw(4).is_main());
        assert!(!ClosePart::from_raw(0).is_main());
        assert!(!ClosePart::from_raw(2).is_main());
        assert_eq!(ClosePart::from_raw(7), ClosePart::Other);
    }

    #[test]
    fn stream_kind_and_channel_mode_names() {
        assert_eq!(stream_kind_name(ChannelKind::Job), c"job");
        assert_eq!(stream_kind_name(ChannelKind::Stdio), c"stdio");
        assert_eq!(stream_kind_name(ChannelKind::Stderr), c"stderr");
        assert_eq!(stream_kind_name(ChannelKind::Socket), c"socket");
        assert_eq!(stream_kind_name(ChannelKind::Internal), c"socket");

        assert_eq!(channel_mode_name(true, false), c"rpc");
        assert_eq!(channel_mode_name(true, true), c"rpc");
        assert_eq!(channel_mode_name(false, true), c"terminal");
        assert_eq!(channel_mode_name(false, false), c"bytes");
    }

    #[test]
    fn alloc_channel_id_reserved_and_sequential() {
        assert_eq!(alloc_channel_id(ChannelKind::Stdio, 3), (1, 3));
        assert_eq!(alloc_channel_id(ChannelKind::Stderr, 3), (2, 3));
        assert_eq!(alloc_channel_id(ChannelKind::Job, 3), (3, 4));
        assert_eq!(alloc_channel_id(ChannelKind::Socket, 10), (10, 11));
    }

    #[test]
    fn recycle_channel_id_only_reclaims_latest_id() {
        assert_eq!(recycle_channel_id(11, 10), 10);
        assert_eq!(recycle_channel_id(12, 10), 12);
        assert_eq!(recycle_channel_id(1, 0), 1);
    }

    #[test]
    fn destroy_early_handles_concurrent_alloc_and_extra_refs_without_abort() {
        let saved_next = next_id();
        retired::set_next_chan_id(9102);
        let ch = channel(9100, ChannelKind::Socket);
        ch.incref();
        put(Rc::clone(&ch));
        destroy_early(&ch);
        assert_eq!(ch.id(), 0);
        assert!(find(9100).is_none());
        assert_eq!(next_id(), 9102);
        assert_eq!(ch.refs.get(), 1);
        // Second call after id cleared is a safe no-op.
        destroy_early(&ch);
        assert_eq!(ch.refs.get(), 1);
        retired::set_next_chan_id(saved_next);
    }

    fn channel(id: u64, kind: ChannelKind) -> Rc<Channel> {
        let readers = Default::default();
        Rc::new(Channel::new(id, kind, None, readers, HeldCallback::NONE))
    }

    #[test]
    fn a_channel_is_found_by_its_id_until_it_is_removed() {
        for id in [9002, 9001, 9003] {
            put(channel(id, ChannelKind::Socket));
        }
        assert_eq!(find(9001).map(|ch| ch.id()), Some(9001));
        assert!(find(9999).is_none());
        let ids = sorted_ids();
        assert!(ids.windows(2).all(|w| w[0] < w[1]));
        assert!([9001, 9002, 9003].iter().all(|id| ids.contains(id)));
        assert!(snapshot_rpc().is_empty());
        let held = find(9001).expect("9001 is there");
        remove(9001);
        assert!(find(9001).is_none());
        assert_eq!(held.id(), 9001);
        assert!(!incref(9001));
        assert!(incref(9002));
        remove(9002);
        remove(9003);
    }

    #[test]
    fn the_input_of_an_internal_channel_is_taken_once() {
        let ch = channel(9010, ChannelKind::Internal);
        ch.transport.set(Transport::Internal {
            callback: 7,
            closed: false,
        });
        put(Rc::clone(&ch));
        assert_eq!(internal_input(9010), Some(7));
        assert_eq!(ch.take_internal_callback(true), 7);
        assert_eq!(internal_input(9010), None);
        assert_eq!(ch.take_internal_callback(false), NO_REF);
        assert_eq!(
            ch.transport.get(),
            Transport::Internal {
                callback: NO_REF,
                closed: true
            }
        );
        assert!(facts(9010).is_some_and(|facts| facts.process.is_none() && facts.term.is_none()));
        assert_eq!(send(9010, b"x"), Err(CLOSED_STREAM));
        remove(9010);
    }
}
