//! Timer and signal callbacks preserve queue versus immediate dispatch.
use super::{
    loop_state::{read, write},
    multiqueue as q,
    runtime::{self, Host, native_host},
};
use core::{ffi::c_void, ptr};
pub(crate) type TimeCallback = unsafe extern "C" fn(*mut c_void, *mut c_void);
type SignalCallback = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);
unsafe fn dispatch(
    queue: *mut q::Queue,
    handler: unsafe extern "C" fn(*mut *mut c_void),
    watcher: *mut c_void,
    h: &Host,
) {
    unsafe {
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = watcher;
        if queue.is_null() {
            handler(argv.as_mut_ptr());
        } else {
            q::reovim_multiqueue_put_event(
                queue,
                q::Event {
                    handler: Some(handler),
                    argv,
                },
                h.allocation,
            );
        }
    }
}
unsafe fn time_init(loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void, h: &Host) {
    unsafe {
        let uv = watcher.byte_add(h.time_uv);
        runtime::uv_timer_init(loop_.byte_add(h.loop_uv), uv);
        write(uv, h.handle_data, watcher);
        write(watcher, h.time_data, data);
        write(
            watcher,
            h.time_events,
            read::<*mut q::Queue>(loop_, h.loop_fast_events),
        );
        write(watcher, h.time_blockable, false);
    }
}
unsafe fn time_start(
    watcher: *mut c_void,
    callback: TimeCallback,
    timeout: u64,
    repeat: u64,
    h: &Host,
) {
    unsafe {
        write(watcher, h.time_cb, Some(callback));
        runtime::uv_timer_start(watcher.byte_add(h.time_uv), time_native, timeout, repeat);
    }
}
unsafe fn time_stop(watcher: *mut c_void, h: &Host) {
    unsafe {
        runtime::uv_timer_stop(watcher.byte_add(h.time_uv));
    }
}
unsafe fn time_close(watcher: *mut c_void, callback: Option<TimeCallback>, h: &Host) {
    unsafe {
        write(watcher, h.time_close_cb, callback);
        runtime::uv_close(watcher.byte_add(h.time_uv), Some(time_close_native));
    }
}
unsafe fn time_event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let w = *argv;
        let callback = read::<TimeCallback>(w, h.time_cb);
        callback(w, read(w, h.time_data));
    }
}
unsafe fn time_watcher(handle: *mut c_void, h: &Host) {
    unsafe {
        let w = read::<*mut c_void>(handle, h.handle_data);
        let events = read::<*mut q::Queue>(w, h.time_events);
        if read::<bool>(w, h.time_blockable) && !q::reovim_multiqueue_empty(events, h.allocation) {
            return;
        }
        dispatch(events, time_event_native, w, h);
    }
}
unsafe fn time_close_event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let w = *argv;
        let callback = read::<TimeCallback>(w, h.time_close_cb);
        callback(w, read(w, h.time_data));
    }
}
unsafe fn time_close_callback(handle: *mut c_void, h: &Host) {
    unsafe {
        let w = read::<*mut c_void>(handle, h.handle_data);
        if read::<Option<TimeCallback>>(w, h.time_close_cb).is_some() {
            dispatch(read(w, h.time_events), time_close_event_native, w, h);
        }
    }
}
unsafe fn signal_init(loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void, h: &Host) {
    unsafe {
        let uv = watcher.byte_add(h.signal_uv);
        runtime::uv_signal_init(loop_.byte_add(h.loop_uv), uv);
        write(uv, h.handle_data, watcher);
        write(watcher, h.signal_data, data);
        write(watcher, h.signal_cb, None::<SignalCallback>);
        write(
            watcher,
            h.signal_events,
            read::<*mut q::Queue>(loop_, h.loop_fast_events),
        );
    }
}
unsafe fn signal_start(watcher: *mut c_void, callback: SignalCallback, number: i32, h: &Host) {
    unsafe {
        write(watcher, h.signal_cb, Some(callback));
        runtime::uv_signal_start(watcher.byte_add(h.signal_uv), signal_native, number);
    }
}
unsafe fn signal_stop(watcher: *mut c_void, h: &Host) {
    unsafe {
        runtime::uv_signal_stop(watcher.byte_add(h.signal_uv));
    }
}
unsafe fn signal_close(watcher: *mut c_void, callback: Option<TimeCallback>, h: &Host) {
    unsafe {
        write(watcher, h.signal_close_cb, callback);
        runtime::uv_close(watcher.byte_add(h.signal_uv), Some(signal_close_native));
    }
}
unsafe fn signal_event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let w = *argv;
        let callback = read::<SignalCallback>(w, h.signal_cb);
        callback(
            w,
            read(w.byte_add(h.signal_uv), h.signal_number),
            read(w, h.signal_data),
        );
    }
}
unsafe fn signal_watcher(handle: *mut c_void, _number: i32, h: &Host) {
    unsafe {
        let w = read::<*mut c_void>(handle, h.handle_data);
        dispatch(read(w, h.signal_events), signal_event_native, w, h);
    }
}
unsafe fn signal_close_callback(handle: *mut c_void, h: &Host) {
    unsafe {
        let w = read::<*mut c_void>(handle, h.handle_data);
        if let Some(callback) = read::<Option<TimeCallback>>(w, h.signal_close_cb) {
            callback(w, read(w, h.signal_data));
        }
    }
}
unsafe extern "C" fn time_native(handle: *mut c_void) {
    unsafe { time_watcher(handle, native_host()) }
}
unsafe extern "C" fn time_close_native(handle: *mut c_void) {
    unsafe { time_close_callback(handle, native_host()) }
}
unsafe extern "C" fn time_event_native(argv: *mut *mut c_void) {
    unsafe { time_event(argv, native_host()) }
}
unsafe extern "C" fn time_close_event_native(argv: *mut *mut c_void) {
    unsafe { time_close_event(argv, native_host()) }
}
unsafe extern "C" fn signal_native(handle: *mut c_void, number: i32) {
    unsafe { signal_watcher(handle, number, native_host()) }
}
unsafe extern "C" fn signal_close_native(handle: *mut c_void) {
    unsafe { signal_close_callback(handle, native_host()) }
}
unsafe extern "C" fn signal_event_native(argv: *mut *mut c_void) {
    unsafe { signal_event(argv, native_host()) }
}
macro_rules! export {
    ($name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native watcher/loop layout and static host services are valid; queued callbacks retain their watcher and callback until consumption.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty,)* host: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*host) }
        }
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C watcher entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native watcher/loop layout and static host services are valid; queued callbacks retain their watcher and callback until consumption.
        pub(crate) unsafe fn $helper($($arg: $ty,)* host: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*host) }
        }
        /// # Safety
        /// Retains Neovim's C watcher entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
}
export!(entry "time_watcher_init", entry_time_watcher_init, time_init, (loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void) -> ());
export!(entry "time_watcher_start", entry_time_watcher_start, time_start, (watcher: *mut c_void, callback: TimeCallback, timeout: u64, repeat: u64) -> ());
export!(entry "time_watcher_stop", entry_time_watcher_stop, time_stop, (watcher: *mut c_void) -> ());
export!(entry "time_watcher_close", entry_time_watcher_close, time_close, (watcher: *mut c_void, callback: Option<TimeCallback>) -> ());
export!(reovim_event_time_time_event, time_event, (argv: *mut *mut c_void) -> ());
export!(reovim_event_time_time_watcher_cb, time_watcher, (handle: *mut c_void) -> ());
export!(reovim_event_time_close_event, time_close_event, (argv: *mut *mut c_void) -> ());
export!(reovim_event_time_close_cb, time_close_callback, (handle: *mut c_void) -> ());
export!(entry "signal_watcher_init", entry_signal_watcher_init, reovim_event_signal_signal_watcher_init, signal_init, (loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void) -> ());
export!(entry "signal_watcher_start", entry_signal_watcher_start, reovim_event_signal_signal_watcher_start, signal_start, (watcher: *mut c_void, callback: SignalCallback, number: i32) -> ());
export!(entry "signal_watcher_stop", entry_signal_watcher_stop, reovim_event_signal_signal_watcher_stop, signal_stop, (watcher: *mut c_void) -> ());
export!(entry "signal_watcher_close", entry_signal_watcher_close, reovim_event_signal_signal_watcher_close, signal_close, (watcher: *mut c_void, callback: Option<TimeCallback>) -> ());
export!(reovim_event_signal_signal_event, signal_event, (argv: *mut *mut c_void) -> ());
export!(reovim_event_signal_signal_watcher_cb, signal_watcher, (handle: *mut c_void, number: i32) -> ());
export!(reovim_event_signal_close_cb, signal_close_callback, (handle: *mut c_void) -> ());

pub(crate) unsafe fn time_watcher_init(
    loop_: *mut c_void,
    watcher: *mut c_void,
    data: *mut c_void,
) {
    unsafe { entry_time_watcher_init(loop_, watcher, data) }
}

pub(crate) unsafe fn time_watcher_start(
    watcher: *mut c_void,
    callback: TimeCallback,
    timeout: u64,
    repeat: u64,
) {
    unsafe { entry_time_watcher_start(watcher, callback, timeout, repeat) }
}

pub(crate) unsafe fn time_watcher_stop(watcher: *mut c_void) {
    unsafe { entry_time_watcher_stop(watcher) }
}

pub(crate) unsafe fn time_watcher_close(watcher: *mut c_void, callback: Option<TimeCallback>) {
    unsafe { entry_time_watcher_close(watcher, callback) }
}
