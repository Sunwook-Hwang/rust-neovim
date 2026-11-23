//! Startup and shutdown ordering for the editor's main event loop.
use core::{ffi::c_void, ptr};

unsafe extern "C" {
    fn loop_init(main_loop: *mut c_void, data: *mut c_void);
    fn env_init();
    fn multiqueue_new_child(parent: *mut c_void) -> *mut c_void;
    fn autocmd_init();
    fn signal_init();
    fn channel_init();
    fn terminal_init();
    fn ui_init();

    fn multiqueue_process_events(queue: *mut c_void);
    fn loop_poll_events(main_loop: *mut c_void, timeout: i64) -> bool;
    fn input_stop();
    fn server_teardown();
    fn channel_teardown();
    fn proc_teardown(main_loop: *mut c_void);
    fn timer_teardown();
    fn signal_teardown();
    fn terminal_teardown();
    fn loop_close(main_loop: *mut c_void, wait: bool) -> bool;

    static mut exiting: bool;
    static mut ui_client_channel_id: u64;
    static mut ui_client_exit_status: i32;
    static mut used_stdin: bool;
    fn ui_client_stop();
    fn ui_flush();
    fn ui_call_stop();
    fn ml_close_all(delete_files: bool);
    fn stream_set_blocking(fd: i32, blocking: bool) -> i32;
}

/// # Safety
/// The three pointers refer to the native main loop, its events field and the resize queue slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_event_init(
    main_loop: *mut c_void,
    events: *const *mut c_void,
    resize_events: *mut *mut c_void,
) {
    unsafe {
        loop_init(main_loop, ptr::null_mut());
        env_init();
        *resize_events = multiqueue_new_child(*events);
        autocmd_init();
        signal_init();
        channel_init();
        terminal_init();
        ui_init();
    }
}

/// # Safety
/// The caller owns the main loop and passes its current event queue, possibly null during startup.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_event_teardown(
    main_loop: *mut c_void,
    events: *mut c_void,
) -> bool {
    unsafe {
        if events.is_null() {
            input_stop();
            return true;
        }
        multiqueue_process_events(events);
        loop_poll_events(main_loop, 0);
        input_stop();
        server_teardown();
        channel_teardown();
        proc_teardown(main_loop);
        timer_teardown();
        signal_teardown();
        terminal_teardown();
        loop_close(main_loop, true)
    }
}

/// # Safety
/// Called during process exit with valid native event and platform terminal services.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_os_exit(
    mut status: i32,
    teardown: unsafe extern "C" fn() -> bool,
    drain_output: unsafe extern "C" fn(),
) -> i32 {
    unsafe {
        exiting = true;
        if ui_client_channel_id != 0 {
            ui_client_stop();
            if status == 0 {
                status = ui_client_exit_status;
            }
        } else {
            ui_flush();
            ui_call_stop();
        }
        if !teardown() && status == 0 {
            status = 1;
        }
        // Teardown can dispatch queued events. Read the live channel again.
        if ui_client_channel_id != 0 {
            drain_output();
        } else {
            ml_close_all(true);
        }
        if used_stdin {
            stream_set_blocking(0, true);
        }
        status
    }
}

pub mod leave;
