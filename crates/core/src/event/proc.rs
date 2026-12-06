//! Process lifetime, wait/kill policy and exit event sequencing.
use super::{
    loop_state::{self, read, write},
    multiqueue as q,
    proc_host::{self, Host, native_host},
    rstream_host, runtime as event_runtime, stream, stream_host,
};
use crate::runtime_rs::uv::legacy;
use crate::{
    allocation::reovim_xrealloc, os_shell::reovim_shell_free_argv, os_time::reovim_os_hrtime,
};
use core::{ffi::c_void, mem, ptr, slice};
use reovim_base::typed_refs::TypedRef;

/// Marker tag for Neovim `Proc` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcTag;

/// Zero-overhead typed non-null handle to a live `Proc`.
pub type ProcRef = TypedRef<ProcTag>;

/// Marker tag for Neovim `Loop` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoopTag;

/// Zero-overhead typed non-null handle to a live `Loop`.
pub type LoopRef = TypedRef<LoopTag>;

type Internal = unsafe extern "C" fn(*mut c_void);
type Exit = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);

fn advance_wait_remaining(remaining: i64, before_ns: u64, now_ns: u64) -> Option<i64> {
    if remaining == 0 {
        return None;
    }
    if remaining < 0 {
        return Some(remaining);
    }
    let elapsed_ms = (now_ns.wrapping_sub(before_ns) / 1_000_000) as i64;
    let next = remaining.wrapping_sub(elapsed_ms);
    (next > 0).then_some(next)
}

/// Removes the first occurrence of `target` from `items`, shifting tail left.
/// Returns the new slice length when found, or `None` if absent.
fn remove_child_slot<T: Copy + PartialEq>(items: &mut [T], target: T) -> Option<usize> {
    let idx = items.iter().position(|item| *item == target)?;
    let last = items.len() - 1;
    if idx < last {
        items.copy_within(idx + 1.., idx);
    }
    Some(last)
}

fn should_ignore_closed_during_teardown(
    tearing_down: bool,
    closed: bool,
    detach: bool,
    is_pty: bool,
) -> bool {
    tearing_down && closed && (detach || is_pty)
}

fn should_skip_stop(status: i32, stopped_time: u64) -> bool {
    status >= 0 || stopped_time != 0
}

unsafe fn runtime(_h: &Host) -> &'static super::runtime::Host {
    // SAFETY: Static native event runtime host is initialized before event loop use.
    unsafe { event_runtime::native_host() }
}
unsafe fn process(loop_: LoopRef, queue: *mut q::Queue, ms: i64, h: &Host) {
    // SAFETY: Caller guarantees `loop_` is a live `Loop` and `queue` is null or a valid `MultiQueue`.
    unsafe {
        let _r = runtime(h);
        if !queue.is_null() && !q::reovim_multiqueue_empty(queue) {
            q::reovim_multiqueue_process_events(queue);
        } else {
            loop_state::reovim_event_loop_loop_poll_events(loop_.as_ptr(), ms);
        }
    }
}
unsafe fn until(
    loop_: *mut c_void,
    queue: *mut q::Queue,
    ms: i64,
    h: &Host,
    mut done: impl FnMut() -> bool,
) {
    // SAFETY: Caller guarantees `loop_` is a live non-null `Loop` on the event loop thread.
    unsafe {
        let loop_ref = LoopRef::from_raw_unchecked(loop_);
        let mut remaining = ms;
        let mut before = if remaining > 0 { reovim_os_hrtime() } else { 0 };
        while !done() {
            process(loop_ref, queue, remaining, h);
            let now = if remaining > 0 { reovim_os_hrtime() } else { 0 };
            let Some(next) = advance_wait_remaining(remaining, before, now) else {
                break;
            };
            remaining = next;
            before = now;
        }
    }
}
unsafe fn dispatch(
    queue: *mut q::Queue,
    handler: unsafe extern "C" fn(*mut *mut c_void),
    value: *mut c_void,
    _h: &Host,
) {
    // SAFETY: Caller passes null or a valid `MultiQueue` and valid callback argument `value`.
    unsafe {
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = value;
        if queue.is_null() {
            handler(argv.as_mut_ptr());
        } else {
            q::reovim_multiqueue_put_event(
                queue,
                q::Event {
                    handler: Some(handler),
                    argv,
                },
            );
        }
    }
}
unsafe fn close_streams_ref(p: ProcRef, _h: &Host) {
    // SAFETY: Caller guarantees `p` is a live `Proc` with initialized stdio streams.
    unsafe {
        let sh = &*rstream_host::rstream_hf::stream();
        for offset in [
            crate::event::proc_host::INPUT,
            crate::event::proc_host::OUT,
            crate::event::proc_host::ERR,
        ] {
            stream::may_close(p.as_ptr().byte_add(offset), sh);
        }
    }
}
unsafe fn close_streams(p: *mut c_void, h: &Host) {
    // SAFETY: Caller guarantees `p` is a live non-null `Proc`.
    unsafe { close_streams_ref(ProcRef::from_raw_unchecked(p), h) }
}
unsafe fn free_ref(p: ProcRef, _h: &Host) {
    // SAFETY: Caller guarantees `p` is a live `Proc` owning its optional `argv` array.
    unsafe {
        let ptr = p.as_ptr();
        let argv = read::<*mut c_void>(ptr, crate::event::proc_host::ARGV);
        if !argv.is_null() {
            reovim_shell_free_argv(argv.cast());
            write(
                ptr,
                crate::event::proc_host::ARGV,
                ptr::null_mut::<c_void>(),
            );
        }
    }
}
unsafe fn free(p: *mut c_void, h: &Host) {
    // SAFETY: Caller guarantees `p` is a live non-null `Proc`.
    unsafe { free_ref(ProcRef::from_raw_unchecked(p), h) }
}
unsafe fn close_event(argv: *mut *mut c_void, h: &Host) {
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the live `Proc`.
    unsafe {
        let p = *argv;
        if let Some(cb) = read::<Option<Exit>>(p, proc_host::CB) {
            cb(
                p,
                read(p, proc_host::STATUS),
                read(p, crate::event::proc_host::DATA),
            );
        } else {
            free(p, h);
        }
    }
}
unsafe fn decref_ref(proc_ref: ProcRef, h: &Host) {
    // SAFETY: Caller guarantees `proc_ref` is a live `Proc` registered in its `Loop::children`.
    unsafe {
        let p = proc_ref.as_ptr();
        let count = read::<i32>(p, proc_host::REFCOUNT).wrapping_sub(1);
        write(p, proc_host::REFCOUNT, count);
        if count != 0 {
            return;
        }
        let loop_ = read::<*mut c_void>(p, crate::event::proc_host::LOOP);
        let size = read::<usize>(loop_, event_runtime::CHILDREN_SIZE);
        let items = read::<*mut *mut c_void>(loop_, event_runtime::CHILDREN_ITEMS);
        let children = slice::from_raw_parts_mut(items, size);
        let new_size = remove_child_slot(children, p).expect("proc missing from loop children");
        write(loop_, event_runtime::CHILDREN_SIZE, new_size);
        dispatch(
            read(p, crate::event::proc_host::EVENTS),
            close_event_native,
            p,
            h,
        );
    }
}
unsafe fn decref(p: *mut c_void, h: &Host) {
    // SAFETY: Caller guarantees `p` is a live non-null `Proc`.
    unsafe { decref_ref(ProcRef::from_raw_unchecked(p), h) }
}
unsafe fn close(p: *mut c_void, _h: &Host) {
    // SAFETY: Caller guarantees `p` is a live `Proc` on the event loop thread.
    unsafe {
        let kind = read::<i32>(p, proc_host::KIND);
        let closed = read::<bool>(p, proc_host::CLOSED);
        let detach = read::<bool>(p, proc_host::DETACH);
        if should_ignore_closed_during_teardown(
            *proc_host::proc_hf::tearing_down(),
            closed,
            detach,
            kind == crate::event::proc_host::PTY_KIND,
        ) {
            return;
        }
        assert!(!closed);
        write(p, proc_host::CLOSED, true);
        if detach && kind == proc_host::UV_KIND {
            legacy::unref_handle(legacy::process_slot(p));
        }
        if kind == proc_host::UV_KIND {
            super::libuv_proc::close(p, super::libuv_proc::native_host());
        } else if kind == crate::event::proc_host::PTY_KIND {
            super::libuv_proc::retired::pty_proc_close(p);
        }
    }
}
unsafe fn stop(p: *mut c_void, h: &Host) {
    // SAFETY: Caller guarantees `p` is a live `Proc` on the event loop thread.
    unsafe {
        if should_skip_stop(
            read::<i32>(p, proc_host::STATUS),
            read::<u64>(p, proc_host::STOPPED_TIME),
        ) {
            return;
        }
        write(p, proc_host::STOPPED_TIME, reovim_os_hrtime());
        let kind = read::<i32>(p, proc_host::KIND);
        if kind == proc_host::UV_KIND {
            write(
                p,
                crate::event::proc_host::EXIT_SIGNAL,
                proc_host::TERM_SIGNAL as u8,
            );
            super::libuv_proc::retired::reovim_proc_tree_kill(
                read(p, crate::event::proc_host::PID),
                proc_host::TERM_SIGNAL,
            );
        } else if kind == crate::event::proc_host::PTY_KIND {
            write(
                p,
                crate::event::proc_host::EXIT_SIGNAL,
                proc_host::HUP_SIGNAL as u8,
            );
            close_streams(p, h);
            super::libuv_proc::retired::pty_proc_close_master(p);
        }
        let loop_ = read::<*mut c_void>(p, crate::event::proc_host::LOOP);
        legacy::start_timer(
            loop_.byte_add(event_runtime::CHILDREN_KILL_TIMER),
            legacy::process_kill_timer,
            2000,
            0,
        );
    }
}
unsafe fn kill(handle: *mut c_void, _h: &Host) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let loop_ = legacy::handle_loop_owner(handle);
        let mut i = 0;
        while i < read::<usize>(loop_, event_runtime::CHILDREN_SIZE) {
            let p = *read::<*mut *mut c_void>(loop_, event_runtime::CHILDREN_ITEMS).add(i);
            i += 1;
            let time = read::<u64>(p, proc_host::STOPPED_TIME);
            if read::<i32>(p, proc_host::STATUS) >= 0 || time == 0 {
                continue;
            }
            if read::<i32>(p, proc_host::KIND) != crate::event::proc_host::PTY_KIND
                || time == u64::MAX
            {
                write(
                    p,
                    crate::event::proc_host::EXIT_SIGNAL,
                    crate::event::proc_host::KILL_SIGNAL as u8,
                );
                super::libuv_proc::retired::reovim_proc_tree_kill(
                    read(p, crate::event::proc_host::PID),
                    crate::event::proc_host::KILL_SIGNAL,
                );
            } else {
                write(
                    p,
                    crate::event::proc_host::EXIT_SIGNAL,
                    proc_host::TERM_SIGNAL as u8,
                );
                super::libuv_proc::retired::reovim_proc_tree_kill(
                    read(p, crate::event::proc_host::PID),
                    proc_host::TERM_SIGNAL,
                );
                write(p, proc_host::STOPPED_TIME, u64::MAX);
                legacy::start_timer(
                    loop_.byte_add(event_runtime::CHILDREN_KILL_TIMER),
                    legacy::process_kill_timer,
                    2000,
                    0,
                );
            }
        }
    }
}
unsafe fn spawn(p: *mut c_void, input: bool, out: bool, err: bool, h: &Host) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        assert!(!(err && read::<bool>(p, proc_host::FWD_ERR)));
        let sh = &*rstream_host::rstream_hf::stream();
        let loop_ = read::<*mut c_void>(p, crate::event::proc_host::LOOP);
        for (offset, enabled) in [
            (crate::event::proc_host::INPUT, input),
            (crate::event::proc_host::OUT, out),
            (crate::event::proc_host::ERR, err),
        ] {
            let s = p.byte_add(offset);
            if enabled {
                legacy::init_pipe(legacy::raw_loop(loop_), s.byte_add(stream_host::UV), 0);
            } else {
                write(s, stream_host::CLOSED, true);
            }
        }
        let kind = read::<i32>(p, proc_host::KIND);
        let status = if kind == proc_host::UV_KIND {
            super::libuv_proc::spawn(p, super::libuv_proc::native_host())
        } else {
            assert!(kind == crate::event::proc_host::PTY_KIND);
            super::libuv_proc::retired::pty_proc_spawn(p)
        };
        if status != 0 {
            for (offset, enabled) in [
                (crate::event::proc_host::INPUT, input),
                (crate::event::proc_host::OUT, out),
                (crate::event::proc_host::ERR, err),
            ] {
                if enabled {
                    legacy::close_handle(p.byte_add(offset).byte_add(stream_host::UV), None);
                }
            }
            if kind == proc_host::UV_KIND {
                legacy::close_handle(legacy::process_slot(p), None);
            } else {
                close(p, h);
            }
            free(p, h);
            write(p, proc_host::STATUS, -1i32);
            return status;
        }
        for (offset, enabled) in [
            (crate::event::proc_host::INPUT, input),
            (crate::event::proc_host::OUT, out),
            (crate::event::proc_host::ERR, err),
        ] {
            if enabled {
                let s = p.byte_add(offset);
                stream::init(ptr::null_mut(), s, -1, s.byte_add(stream_host::UV), sh);
                write(s, stream_host::INTERNAL_DATA, p);
                write(
                    s,
                    stream_host::INTERNAL_CLOSE_CB,
                    Some(stream_close_native as unsafe extern "C" fn(*mut c_void, *mut c_void)),
                );
                write(
                    p,
                    proc_host::REFCOUNT,
                    read::<i32>(p, proc_host::REFCOUNT).wrapping_add(1),
                );
            }
        }
        write(
            p,
            crate::event::proc_host::INTERNAL_EXIT_CB,
            Some(on_exit_native as Internal),
        );
        write(
            p,
            crate::event::proc_host::INTERNAL_CLOSE_CB,
            Some(decref_native as Internal),
        );
        write(
            p,
            proc_host::REFCOUNT,
            read::<i32>(p, proc_host::REFCOUNT).wrapping_add(1),
        );
        let size = read::<usize>(loop_, event_runtime::CHILDREN_SIZE);
        let capacity = read::<usize>(loop_, event_runtime::CHILDREN_CAPACITY);
        if size == capacity {
            let next = if capacity == 0 {
                2
            } else {
                capacity.wrapping_mul(2)
            };
            let items = reovim_xrealloc(
                read(loop_, event_runtime::CHILDREN_ITEMS),
                next.wrapping_mul(mem::size_of::<*mut c_void>()),
            );
            write(loop_, event_runtime::CHILDREN_ITEMS, items);
            write(loop_, event_runtime::CHILDREN_CAPACITY, next);
        }
        *read::<*mut *mut c_void>(loop_, event_runtime::CHILDREN_ITEMS).add(size) = p;
        write(loop_, event_runtime::CHILDREN_SIZE, size + 1);
        0
    }
}
unsafe fn teardown(loop_: *mut c_void, h: &Host) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        *proc_host::proc_hf::tearing_down() = true;
        let mut i = 0;
        while i < read::<usize>(loop_, event_runtime::CHILDREN_SIZE) {
            let p = *read::<*mut *mut c_void>(loop_, event_runtime::CHILDREN_ITEMS).add(i);
            i += 1;
            if read::<bool>(p, proc_host::DETACH)
                || read::<i32>(p, proc_host::KIND) == crate::event::proc_host::PTY_KIND
            {
                dispatch(
                    read(loop_, event_runtime::LOOP_EVENTS),
                    close_handles_native,
                    p,
                    h,
                );
            } else {
                stop(p, h);
            }
        }
        let events = read::<*mut q::Queue>(loop_, event_runtime::LOOP_EVENTS);
        until(loop_, events, -1, h, || {
            read::<usize>(loop_, event_runtime::CHILDREN_SIZE) == 0
                && q::reovim_multiqueue_empty(events)
        });
        super::libuv_proc::retired::pty_proc_teardown(loop_);
    }
}
unsafe fn wait(p: *mut c_void, ms: i32, mut events: *mut q::Queue, h: &Host) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let loop_ = read::<*mut c_void>(p, crate::event::proc_host::LOOP);
        let loop_ref = LoopRef::from_raw_unchecked(loop_);
        if read::<i32>(p, proc_host::REFCOUNT) == 0 {
            let status = read(p, proc_host::STATUS);
            process(loop_ref, read(p, crate::event::proc_host::EVENTS), 0, h);
            return status;
        }
        if events.is_null() {
            events = read(p, crate::event::proc_host::EVENTS);
        }
        write(
            p,
            proc_host::REFCOUNT,
            read::<i32>(p, proc_host::REFCOUNT).wrapping_add(1),
        );
        until(loop_, events, ms as i64, h, || {
            *proc_host::proc_hf::got_int() || read::<i32>(p, proc_host::REFCOUNT) == 1
        });
        if *proc_host::proc_hf::got_int() {
            *proc_host::proc_hf::got_int() = false;
            stop(p, h);
            if ms == -1 {
                until(loop_, events, -1, h, || {
                    read::<i32>(p, proc_host::REFCOUNT) == 1
                });
            } else {
                process(loop_ref, events, 0, h);
            }
            write(p, proc_host::STATUS, -2i32);
        }
        if read::<i32>(p, proc_host::REFCOUNT) == 1 {
            decref(p, h);
            let events = read::<*mut q::Queue>(p, crate::event::proc_host::EVENTS);
            if !events.is_null() {
                q::reovim_multiqueue_process_events(events);
            }
        } else {
            write(
                p,
                proc_host::REFCOUNT,
                read::<i32>(p, proc_host::REFCOUNT).wrapping_sub(1),
            );
        }
        read(p, proc_host::STATUS)
    }
}
unsafe fn flush(p: *mut c_void, s: *mut c_void, _h: &Host) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if s.is_null() || read::<bool>(s, stream_host::CLOSED) {
            return;
        }
        let kind = read::<i32>(p, proc_host::KIND);
        let mut maximum = usize::MAX;
        if proc_host::WINDOWS
            || kind != crate::event::proc_host::PTY_KIND
            || *proc_host::proc_hf::tearing_down()
        {
            let mut size = 0i32;
            if legacy::receive_buffer_size(s.byte_add(stream_host::UV), &mut size) != 0 {
                size = rstream_host::BLOCK_SIZE as i32;
            }
            maximum = read::<usize>(s, rstream_host::NUM_BYTES).wrapping_add(size as usize);
        }
        while !read::<bool>(s, stream_host::CLOSED)
            && read::<usize>(s, rstream_host::NUM_BYTES) < maximum
        {
            let before = read::<usize>(s, rstream_host::NUM_BYTES);
            if kind == crate::event::proc_host::PTY_KIND && !read::<bool>(s, rstream_host::DID_EOF)
            {
                super::libuv_proc::retired::pty_proc_flush_master(p);
            }
            loop_state::reovim_event_loop_loop_poll_events(
                read(p, crate::event::proc_host::LOOP),
                0,
            );
            let events = read::<*mut q::Queue>(s, stream_host::EVENTS);
            if !events.is_null() {
                q::reovim_multiqueue_process_events(events);
            }
            if before == read::<usize>(s, rstream_host::NUM_BYTES) {
                type Read =
                    unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut c_void, bool) -> usize;
                if let Some(cb) = read::<Option<Read>>(s, rstream_host::READ_CB)
                    && !read::<bool>(s, rstream_host::DID_EOF)
                {
                    cb(
                        s,
                        read(s, rstream_host::BUFFER),
                        0,
                        read(s, stream_host::CB_DATA),
                        true,
                    );
                }
                break;
            }
        }
    }
}
unsafe fn close_handles(argv: *mut *mut c_void, h: &Host) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let p = *argv;
        *proc_host::proc_hf::exit_delay() = (*proc_host::proc_hf::exit_delay()).wrapping_add(1);
        flush(p, p.byte_add(crate::event::proc_host::OUT), h);
        flush(p, p.byte_add(crate::event::proc_host::ERR), h);
        close_streams(p, h);
        close(p, h);
        *proc_host::proc_hf::exit_delay() = (*proc_host::proc_hf::exit_delay()).wrapping_sub(1);
    }
}
unsafe fn exit_event(argv: *mut *mut c_void, _h: &Host) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let status = *argv as isize as i32;
        let timer = proc_host::proc_hf::main_loop().byte_add(event_runtime::EXIT_DELAY_TIMER);
        if *proc_host::proc_hf::exit_delay() != 0 {
            legacy::set_handle_data(timer, *argv);
            legacy::start_timer(timer, legacy::process_exit_delay, 0, 0);
            return;
        }
        if !*proc_host::proc_hf::exiting() {
            if *proc_host::proc_hf::ui_channel() != 0 {
                reovim_base::editor_globals::set_ui_client_exit_status(status);
                super::libuv_proc::retired::reovim_proc_os_exit(status);
            } else {
                assert!(status == 0);
                super::libuv_proc::retired::reovim_proc_preserve_exit();
            }
        }
    }
}
unsafe fn exit_delay(_handle: *mut c_void, h: &Host) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let timer = proc_host::proc_hf::main_loop().byte_add(event_runtime::EXIT_DELAY_TIMER);
        legacy::stop_timer(timer);
        dispatch(
            read(
                proc_host::proc_hf::main_loop(),
                event_runtime::LOOP_FAST_EVENTS,
            ),
            exit_native,
            legacy::handle_data(timer),
            h,
        );
    }
}
pub unsafe fn exit_on_closed_native(status: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        exit_on_closed(status, native_host());
    }
}
unsafe fn exit_on_closed(status: i32, h: &Host) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        dispatch(
            read(
                proc_host::proc_hf::main_loop(),
                event_runtime::LOOP_FAST_EVENTS,
            ),
            exit_native,
            status as isize as *mut c_void,
            h,
        );
    }
}
unsafe fn on_exit(p: *mut c_void, h: &Host) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let queue = read::<*mut q::Queue>(p, crate::event::proc_host::EVENTS);
        dispatch(
            if queue.is_null() {
                read(
                    read(p, crate::event::proc_host::LOOP),
                    event_runtime::LOOP_EVENTS,
                )
            } else {
                queue
            },
            close_handles_native,
            p,
            h,
        );
    }
}
unsafe fn on_stream_close(_s: *mut c_void, data: *mut c_void, h: &Host) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        decref(data, h);
    }
}
unsafe extern "C" fn close_event_native(argv: *mut *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        close_event(argv, native_host());
    }
}
unsafe extern "C" fn close_handles_native(argv: *mut *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        close_handles(argv, native_host());
    }
}
unsafe extern "C" fn exit_native(argv: *mut *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        exit_event(argv, native_host());
    }
}
pub(crate) unsafe fn handle_process_exit_delay(handle: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        exit_delay(handle, native_host());
    }
}
pub(crate) unsafe fn handle_process_kill_timer(handle: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        kill(handle, native_host());
    }
}
unsafe extern "C" fn on_exit_native(p: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        on_exit(p, native_host());
    }
}
unsafe extern "C" fn decref_native(p: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        decref(p, native_host());
    }
}
unsafe extern "C" fn stream_close_native(s: *mut c_void, data: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        on_stream_close(s, data, native_host());
    }
}
macro_rules! export {
    (shim $name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native process/loop layout and callback lifetimes obey the static host contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { $kernel($($arg,)* &0) }
        }
    };
    (helper $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        #[allow(dead_code)]
        pub(crate) unsafe fn $helper($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { $kernel($($arg,)* &0) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C process entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this exported process entry point.
            unsafe { $kernel($($arg,)* native_host()) }
        }
        pub use $entry as $helper;
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C process entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
}
export!(entry "proc_spawn", entry_proc_spawn, reovim_event_proc_proc_spawn, spawn, (p: *mut c_void, input: bool, out: bool, err: bool) -> i32);
export!(entry "proc_teardown", entry_proc_teardown, reovim_event_proc_proc_teardown, teardown, (loop_: *mut c_void) -> ());
export!(entry "proc_close_streams", entry_proc_close_streams, close_streams, (p: *mut c_void) -> ());
export!(entry "proc_wait", entry_proc_wait, reovim_event_proc_proc_wait, wait, (p: *mut c_void, ms: i32, events: *mut q::Queue) -> i32);
export!(entry "proc_stop", entry_proc_stop, reovim_event_proc_proc_stop, stop, (p: *mut c_void) -> ());
export!(entry "proc_free", entry_proc_free, reovim_event_proc_proc_free, free, (p: *mut c_void) -> ());
export!(entry "exit_on_closed_chan", entry_exit_on_closed_chan, exit_on_closed, (status: i32) -> ());
export!(shim reovim_event_proc_children_kill_cb, kill, (handle: *mut c_void) -> ());
export!(shim reovim_event_proc_decref, decref, (p: *mut c_void) -> ());
export!(helper reovim_event_proc_on_proc_stream_close, on_stream_close, (s: *mut c_void, data: *mut c_void) -> ());

#[cfg(test)]
mod tests {
    use super::{
        advance_wait_remaining, remove_child_slot, should_ignore_closed_during_teardown,
        should_skip_stop,
    };

    #[test]
    fn wait_countdown_and_stop_teardown_predicates_match_contract() {
        assert_eq!(advance_wait_remaining(0, 0, 0), None);
        assert_eq!(advance_wait_remaining(-1, 0, 5_000_000), Some(-1));
        assert_eq!(advance_wait_remaining(50, 1_000_000, 11_000_000), Some(40));
        assert_eq!(advance_wait_remaining(10, 1_000_000, 11_000_000), None);

        assert!(should_ignore_closed_during_teardown(
            true, true, true, false
        ));
        assert!(should_ignore_closed_during_teardown(
            true, true, false, true
        ));
        assert!(!should_ignore_closed_during_teardown(
            false, true, true, true
        ));
        assert!(!should_ignore_closed_during_teardown(
            true, false, true, true
        ));
        assert!(!should_ignore_closed_during_teardown(
            true, true, false, false
        ));

        assert!(should_skip_stop(0, 0));
        assert!(should_skip_stop(-1, 123));
        assert!(!should_skip_stop(-1, 0));
    }

    #[test]
    fn remove_child_slot_compacts_tail_and_handles_missing_target() {
        let mut items = [10usize, 20, 30, 40];
        assert_eq!(remove_child_slot(&mut items, 20), Some(3));
        assert_eq!(&items[..3], &[10, 30, 40]);

        let mut single = [7usize];
        assert_eq!(remove_child_slot(&mut single, 7), Some(0));

        let mut miss = [1usize, 2];
        assert_eq!(remove_child_slot(&mut miss, 9), None);
    }
}
