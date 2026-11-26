//! Timer and signal callbacks preserve queue versus immediate dispatch.
use super::{
    loop_state::{read, write},
    multiqueue as q,
    runtime::{self, Host, native_host, runtime_hf},
};
use crate::runtime_rs::uv::legacy;
use core::{ffi::c_void, ptr};
pub(crate) type TimeCallback = unsafe extern "C" fn(*mut c_void, *mut c_void);
type SignalCallback = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);
unsafe fn dispatch(
    queue: *mut q::Queue,
    handler: unsafe extern "C" fn(*mut *mut c_void),
    watcher: *mut c_void,
    _h: &Host,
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
                runtime_hf::allocation(),
            );
        }
    }
}
unsafe fn time_init(loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void, _h: &Host) {
    unsafe {
        let uv = watcher.byte_add(runtime::TIME_UV);
        legacy::init_timer(legacy::raw_loop(loop_), uv);
        legacy::set_handle_data(uv, watcher);
        write(watcher, runtime::TIME_DATA, data);
        write(
            watcher,
            runtime::TIME_EVENTS,
            read::<*mut q::Queue>(loop_, runtime::LOOP_FAST_EVENTS),
        );
        write(watcher, runtime::TIME_BLOCKABLE, false);
    }
}
unsafe fn time_start(
    watcher: *mut c_void,
    callback: TimeCallback,
    timeout: u64,
    repeat: u64,
    _h: &Host,
) {
    unsafe {
        write(watcher, runtime::TIME_CB, Some(callback));
        legacy::start_timer(
            watcher.byte_add(runtime::TIME_UV),
            legacy::time_watcher_tick,
            timeout,
            repeat,
        );
    }
}
unsafe fn time_stop(watcher: *mut c_void, _h: &Host) {
    unsafe {
        legacy::stop_timer(watcher.byte_add(runtime::TIME_UV));
    }
}
unsafe fn time_close(watcher: *mut c_void, callback: Option<TimeCallback>, _h: &Host) {
    unsafe {
        write(watcher, runtime::TIME_CLOSE_CB, callback);
        legacy::close_handle(
            watcher.byte_add(runtime::TIME_UV),
            Some(legacy::time_watcher_closed),
        );
    }
}
unsafe fn time_event(argv: *mut *mut c_void, _h: &Host) {
    unsafe {
        let w = *argv;
        let callback = read::<TimeCallback>(w, runtime::TIME_CB);
        callback(w, read(w, runtime::TIME_DATA));
    }
}
unsafe fn time_watcher(handle: *mut c_void, h: &Host) {
    unsafe {
        let w = legacy::handle_data(handle);
        let events = read::<*mut q::Queue>(w, runtime::TIME_EVENTS);
        if read::<bool>(w, runtime::TIME_BLOCKABLE)
            && !q::reovim_multiqueue_empty(events, runtime_hf::allocation())
        {
            return;
        }
        dispatch(events, time_event_native, w, h);
    }
}
unsafe fn time_close_event(argv: *mut *mut c_void, _h: &Host) {
    unsafe {
        let w = *argv;
        let callback = read::<TimeCallback>(w, runtime::TIME_CLOSE_CB);
        callback(w, read(w, runtime::TIME_DATA));
    }
}
unsafe fn time_close_callback(handle: *mut c_void, h: &Host) {
    unsafe {
        let w = legacy::handle_data(handle);
        if read::<Option<TimeCallback>>(w, runtime::TIME_CLOSE_CB).is_some() {
            dispatch(read(w, runtime::TIME_EVENTS), time_close_event_native, w, h);
        }
    }
}
unsafe fn signal_init(loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void, _h: &Host) {
    unsafe {
        let uv = watcher.byte_add(runtime::SIGNAL_UV);
        legacy::init_signal(legacy::raw_loop(loop_), uv);
        legacy::set_handle_data(uv, watcher);
        write(watcher, runtime::SIGNAL_DATA, data);
        write(watcher, runtime::SIGNAL_CB, None::<SignalCallback>);
        write(
            watcher,
            runtime::SIGNAL_EVENTS,
            read::<*mut q::Queue>(loop_, runtime::LOOP_FAST_EVENTS),
        );
    }
}
unsafe fn signal_start(watcher: *mut c_void, callback: SignalCallback, number: i32, _h: &Host) {
    unsafe {
        write(watcher, runtime::SIGNAL_CB, Some(callback));
        legacy::start_signal(
            watcher.byte_add(runtime::SIGNAL_UV),
            legacy::signal_watcher_notification,
            number,
        );
    }
}
unsafe fn signal_stop(watcher: *mut c_void, _h: &Host) {
    unsafe {
        legacy::stop_signal(watcher.byte_add(runtime::SIGNAL_UV));
    }
}
unsafe fn signal_close(watcher: *mut c_void, callback: Option<TimeCallback>, _h: &Host) {
    unsafe {
        write(watcher, runtime::SIGNAL_CLOSE_CB, callback);
        legacy::close_handle(
            watcher.byte_add(runtime::SIGNAL_UV),
            Some(legacy::signal_watcher_closed),
        );
    }
}
unsafe fn signal_event(argv: *mut *mut c_void, _h: &Host) {
    unsafe {
        let w = *argv;
        let callback = read::<SignalCallback>(w, runtime::SIGNAL_CB);
        callback(
            w,
            legacy::signal_number(w.byte_add(runtime::SIGNAL_UV)),
            read(w, runtime::SIGNAL_DATA),
        );
    }
}
unsafe fn signal_watcher(handle: *mut c_void, _number: i32, h: &Host) {
    unsafe {
        let w = legacy::handle_data(handle);
        dispatch(read(w, runtime::SIGNAL_EVENTS), signal_event_native, w, h);
    }
}
unsafe fn signal_close_callback(handle: *mut c_void, _h: &Host) {
    unsafe {
        let w = legacy::handle_data(handle);
        if let Some(callback) = read::<Option<TimeCallback>>(w, runtime::SIGNAL_CLOSE_CB) {
            callback(w, read(w, runtime::SIGNAL_DATA));
        }
    }
}
pub(crate) unsafe fn handle_time_watcher_tick(handle: *mut c_void) {
    unsafe { time_watcher(handle, native_host()) }
}
pub(crate) unsafe fn handle_time_watcher_closed(handle: *mut c_void) {
    unsafe { time_close_callback(handle, native_host()) }
}
unsafe extern "C" fn time_event_native(argv: *mut *mut c_void) {
    unsafe { time_event(argv, native_host()) }
}
unsafe extern "C" fn time_close_event_native(argv: *mut *mut c_void) {
    unsafe { time_close_event(argv, native_host()) }
}
pub(crate) unsafe fn handle_signal_watcher_notification(handle: *mut c_void, number: i32) {
    unsafe { signal_watcher(handle, number, native_host()) }
}
pub(crate) unsafe fn handle_signal_watcher_closed(handle: *mut c_void) {
    unsafe { signal_close_callback(handle, native_host()) }
}
unsafe extern "C" fn signal_event_native(argv: *mut *mut c_void) {
    unsafe { signal_event(argv, native_host()) }
}
macro_rules! export {
    ($name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native watcher/loop layout and static host services are valid; queued callbacks retain their watcher and callback until consumption.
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
export!(entry "signal_watcher_init", entry_signal_watcher_init, reovim_event_signal_signal_watcher_init, signal_init, (loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void) -> ());
export!(entry "signal_watcher_start", entry_signal_watcher_start, reovim_event_signal_signal_watcher_start, signal_start, (watcher: *mut c_void, callback: SignalCallback, number: i32) -> ());
export!(entry "signal_watcher_stop", entry_signal_watcher_stop, reovim_event_signal_signal_watcher_stop, signal_stop, (watcher: *mut c_void) -> ());
export!(entry "signal_watcher_close", entry_signal_watcher_close, reovim_event_signal_signal_watcher_close, signal_close, (watcher: *mut c_void, callback: Option<TimeCallback>) -> ());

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
