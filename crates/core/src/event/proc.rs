//! Process lifetime, wait/kill policy and exit event sequencing.
use super::{
    loop_state::{self, read, write},
    multiqueue as q,
    proc_host::{self, Host, native_host},
    rstream_host, runtime as event_runtime, stream, stream_host,
};
use crate::{
    allocation::reovim_xrealloc, os_shell::reovim_shell_free_argv, os_time::reovim_os_hrtime,
};
use core::{ffi::c_void, mem, ptr};
type Internal = unsafe extern "C" fn(*mut c_void);
type Exit = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);
unsafe fn runtime(_h: &Host) -> &'static super::runtime::Host {
    unsafe { event_runtime::native_host() }
}
unsafe fn process(loop_: *mut c_void, queue: *mut q::Queue, ms: i64, h: &Host) {
    unsafe {
        let r = runtime(h);
        if !queue.is_null()
            && !q::reovim_multiqueue_empty(queue, event_runtime::runtime_hf::allocation())
        {
            q::reovim_multiqueue_process_events(queue, event_runtime::runtime_hf::allocation());
        } else {
            loop_state::reovim_event_loop_loop_poll_events(loop_, ms, r);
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
    unsafe {
        let mut remaining = ms;
        let mut before = if remaining > 0 { reovim_os_hrtime() } else { 0 };
        while !done() {
            process(loop_, queue, remaining, h);
            if remaining == 0 {
                break;
            }
            if remaining > 0 {
                let now = reovim_os_hrtime();
                remaining = remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i64);
                before = now;
                if remaining <= 0 {
                    break;
                }
            }
        }
    }
}
unsafe fn dispatch(
    queue: *mut q::Queue,
    handler: unsafe extern "C" fn(*mut *mut c_void),
    value: *mut c_void,
    _h: &Host,
) {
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
                event_runtime::runtime_hf::allocation(),
            );
        }
    }
}
unsafe fn close_streams(p: *mut c_void, _h: &Host) {
    unsafe {
        let sh = &*rstream_host::rstream_hf::stream();
        for offset in [
            crate::event::proc_host::INPUT,
            crate::event::proc_host::OUT,
            crate::event::proc_host::ERR,
        ] {
            stream::may_close(p.byte_add(offset), sh);
        }
    }
}
unsafe fn free(p: *mut c_void, _h: &Host) {
    unsafe {
        let argv = read::<*mut c_void>(p, crate::event::proc_host::ARGV);
        if !argv.is_null() {
            reovim_shell_free_argv(argv.cast());
            write(p, crate::event::proc_host::ARGV, ptr::null_mut::<c_void>());
        }
    }
}
unsafe fn close_event(argv: *mut *mut c_void, h: &Host) {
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
unsafe fn decref(p: *mut c_void, h: &Host) {
    unsafe {
        let count = read::<i32>(p, proc_host::REFCOUNT).wrapping_sub(1);
        write(p, proc_host::REFCOUNT, count);
        if count != 0 {
            return;
        }
        let loop_ = read::<*mut c_void>(p, crate::event::proc_host::LOOP);
        let size = read::<usize>(loop_, event_runtime::CHILDREN_SIZE);
        let items = read::<*mut *mut c_void>(loop_, event_runtime::CHILDREN_ITEMS);
        let mut i = 0;
        while i < size && *items.add(i) != p {
            i += 1;
        }
        assert!(i < size);
        if i < size - 1 {
            ptr::copy(items.add(i + 1), items.add(i), size - (i + 1));
        }
        write(loop_, event_runtime::CHILDREN_SIZE, size - 1);
        dispatch(
            read(p, crate::event::proc_host::EVENTS),
            close_event_native,
            p,
            h,
        );
    }
}
unsafe fn close(p: *mut c_void, _h: &Host) {
    unsafe {
        let kind = read::<i32>(p, proc_host::KIND);
        if *proc_host::proc_hf::tearing_down()
            && read::<bool>(p, proc_host::CLOSED)
            && (read::<bool>(p, proc_host::DETACH) || kind == crate::event::proc_host::PTY_KIND)
        {
            return;
        }
        assert!(!read::<bool>(p, proc_host::CLOSED));
        write(p, proc_host::CLOSED, true);
        if read::<bool>(p, proc_host::DETACH) && kind == proc_host::UV_KIND {
            proc_host::uv_unref(p.byte_add(proc_host::UV_PROCESS));
        }
        if kind == proc_host::UV_KIND {
            super::libuv_proc::close(p, super::libuv_proc::native_host());
        } else if kind == crate::event::proc_host::PTY_KIND {
            super::libuv_proc::retired::pty_proc_close(p);
        }
    }
}
unsafe fn stop(p: *mut c_void, h: &Host) {
    unsafe {
        if read::<i32>(p, proc_host::STATUS) >= 0 || read::<u64>(p, proc_host::STOPPED_TIME) != 0 {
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
        event_runtime::uv_timer_start(
            loop_.byte_add(event_runtime::CHILDREN_KILL_TIMER),
            kill_native,
            2000,
            0,
        );
    }
}
unsafe fn kill(handle: *mut c_void, _h: &Host) {
    unsafe {
        let loop_ = read::<*mut c_void>(
            read(handle, event_runtime::HANDLE_LOOP),
            event_runtime::UV_DATA,
        );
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
                event_runtime::uv_timer_start(
                    loop_.byte_add(event_runtime::CHILDREN_KILL_TIMER),
                    kill_native,
                    2000,
                    0,
                );
            }
        }
    }
}
unsafe fn spawn(p: *mut c_void, input: bool, out: bool, err: bool, h: &Host) -> i32 {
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
                stream_host::uv_pipe_init(
                    loop_.byte_add(event_runtime::LOOP_UV),
                    s.byte_add(stream_host::UV),
                    0,
                );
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
                    event_runtime::uv_close(p.byte_add(offset).byte_add(stream_host::UV), None);
                }
            }
            if kind == proc_host::UV_KIND {
                event_runtime::uv_close(p.byte_add(proc_host::UV_PROCESS), None);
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
                event_runtime::runtime_hf::allocation(),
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
                && q::reovim_multiqueue_empty(events, event_runtime::runtime_hf::allocation())
        });
        super::libuv_proc::retired::pty_proc_teardown(loop_);
    }
}
unsafe fn wait(p: *mut c_void, ms: i32, mut events: *mut q::Queue, h: &Host) -> i32 {
    unsafe {
        let loop_ = read::<*mut c_void>(p, crate::event::proc_host::LOOP);
        if read::<i32>(p, proc_host::REFCOUNT) == 0 {
            let status = read(p, proc_host::STATUS);
            process(loop_, read(p, crate::event::proc_host::EVENTS), 0, h);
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
                process(loop_, events, 0, h);
            }
            write(p, proc_host::STATUS, -2i32);
        }
        if read::<i32>(p, proc_host::REFCOUNT) == 1 {
            decref(p, h);
            let events = read::<*mut q::Queue>(p, crate::event::proc_host::EVENTS);
            if !events.is_null() {
                q::reovim_multiqueue_process_events(
                    events,
                    event_runtime::runtime_hf::allocation(),
                );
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
unsafe fn flush(p: *mut c_void, s: *mut c_void, h: &Host) {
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
            if proc_host::uv_recv_buffer_size(s.byte_add(stream_host::UV), &mut size) != 0 {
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
                runtime(h),
            );
            let events = read::<*mut q::Queue>(s, stream_host::EVENTS);
            if !events.is_null() {
                q::reovim_multiqueue_process_events(
                    events,
                    event_runtime::runtime_hf::allocation(),
                );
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
    unsafe {
        let status = *argv as isize as i32;
        let timer = proc_host::proc_hf::main_loop().byte_add(event_runtime::EXIT_DELAY_TIMER);
        if *proc_host::proc_hf::exit_delay() != 0 {
            write(timer, event_runtime::HANDLE_DATA, *argv);
            event_runtime::uv_timer_start(timer, exit_delay_native, 0, 0);
            return;
        }
        if !*proc_host::proc_hf::exiting() {
            if *proc_host::proc_hf::ui_channel() != 0 {
                *proc_host::proc_hf::ui_status() = status;
                super::libuv_proc::retired::reovim_proc_os_exit(status);
            } else {
                assert!(status == 0);
                super::libuv_proc::retired::reovim_proc_preserve_exit();
            }
        }
    }
}
unsafe fn exit_delay(_handle: *mut c_void, h: &Host) {
    unsafe {
        let timer = proc_host::proc_hf::main_loop().byte_add(event_runtime::EXIT_DELAY_TIMER);
        event_runtime::uv_timer_stop(timer);
        dispatch(
            read(
                proc_host::proc_hf::main_loop(),
                event_runtime::LOOP_FAST_EVENTS,
            ),
            exit_native,
            read(timer, event_runtime::HANDLE_DATA),
            h,
        );
    }
}
pub(crate) unsafe fn exit_on_closed_native(status: i32) {
    unsafe {
        exit_on_closed(status, native_host());
    }
}
unsafe fn exit_on_closed(status: i32, h: &Host) {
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
    unsafe {
        decref(data, h);
    }
}
unsafe extern "C" fn close_event_native(argv: *mut *mut c_void) {
    unsafe {
        close_event(argv, native_host());
    }
}
unsafe extern "C" fn close_handles_native(argv: *mut *mut c_void) {
    unsafe {
        close_handles(argv, native_host());
    }
}
unsafe extern "C" fn exit_native(argv: *mut *mut c_void) {
    unsafe {
        exit_event(argv, native_host());
    }
}
unsafe extern "C" fn exit_delay_native(handle: *mut c_void) {
    unsafe {
        exit_delay(handle, native_host());
    }
}
unsafe extern "C" fn kill_native(handle: *mut c_void) {
    unsafe {
        kill(handle, native_host());
    }
}
unsafe extern "C" fn on_exit_native(p: *mut c_void) {
    unsafe {
        on_exit(p, native_host());
    }
}
unsafe extern "C" fn decref_native(p: *mut c_void) {
    unsafe {
        decref(p, native_host());
    }
}
unsafe extern "C" fn stream_close_native(s: *mut c_void, data: *mut c_void) {
    unsafe {
        on_stream_close(s, data, native_host());
    }
}
macro_rules! export {
    (shim $name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native process/loop layout and callback lifetimes obey the static host contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty,)* h: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*h) }
        }
    };
    (helper $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        #[allow(dead_code)]
        pub(crate) unsafe fn $helper($($arg: $ty,)* h: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*h) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        pub(crate) unsafe fn $helper($($arg: $ty,)* h: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*h) }
        }
        /// # Safety
        /// Retains Neovim's C process entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C process entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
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
