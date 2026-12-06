//! Calls into the editor's existing deferred queue and loop poller.

use super::{handles, raw_main_loop};
use crate::{
    event::{loop_state, multiqueue, runtime},
    runtime_rs::uv::error::{UvError, UvResult},
};
use core::{cell::RefCell, ffi::c_void, ptr};

#[derive(Default)]
struct Scheduled {
    next: usize,
    callbacks: std::collections::HashMap<usize, Box<dyn FnOnce()>>,
}

thread_local! {
    static SCHEDULED: RefCell<Scheduled> = RefCell::new(Scheduled::default());
}

unsafe extern "C" fn dispatch(args: *mut *mut c_void) {
    handles::callback_boundary(|| {
        // SAFETY: the queue calls this handler with the ten event arguments.
        let id = unsafe { (*args).addr() };
        let callback = SCHEDULED.with(|scheduled| scheduled.borrow_mut().callbacks.remove(&id));
        if let Some(callback) = callback {
            callback();
        }
    });
}

pub fn schedule(callback: impl FnOnce() + 'static) -> UvResult<()> {
    handles::with_loop(|_| {
        let id = SCHEDULED.with(|scheduled| {
            let mut scheduled = scheduled.borrow_mut();
            let id = scheduled.next;
            scheduled.next = id.checked_add(1).ok_or(UvError::NO_MEMORY)?;
            scheduled.callbacks.insert(id, Box::new(callback));
            Ok(id)
        })?;
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = ptr::without_provenance_mut(id);
        // SAFETY: the registry verified the initialized editor loop on this thread. LOOP_EVENTS
        // is the same queue used by Lua's vim.schedule and accepts a by-value Event.
        unsafe {
            let queue = raw_main_loop()
                .byte_add(runtime::LOOP_EVENTS)
                .cast::<*mut multiqueue::Queue>()
                .read();
            multiqueue::entry_multiqueue_put_event(
                queue,
                multiqueue::Event {
                    handler: Some(dispatch),
                    argv,
                },
            );
        }
        Ok(())
    })
}

pub fn discard_scheduled() {
    let callbacks =
        SCHEDULED.with(|scheduled| std::mem::take(&mut scheduled.borrow_mut().callbacks));
    drop(callbacks);
}

pub fn poll_main(timeout_ms: i64) -> UvResult<bool> {
    handles::with_loop(|_| {
        let editor_loop = raw_main_loop();
        // SAFETY: the live main-loop registry guarantees access on this thread. Recursive poll
        // would abort in loop_state; return an error without polling in that context.
        unsafe {
            if editor_loop
                .byte_add(runtime::RECURSIVE)
                .cast::<i32>()
                .read()
                != 0
            {
                return Err(UvError::BUSY);
            }
            let interrupt = crate::startup::globals_retired::got_int
                .get()
                .cast::<bool>();
            let queue = editor_loop
                .byte_add(runtime::LOOP_FAST_EVENTS)
                .cast::<*mut multiqueue::Queue>()
                .read();
            if !*interrupt {
                if multiqueue::entry_multiqueue_empty(queue) {
                    loop_state::entry_loop_poll_events(editor_loop, timeout_ms);
                } else {
                    multiqueue::entry_multiqueue_process_events(queue);
                }
            }
            if *interrupt {
                *interrupt = false;
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_vgetc();
                return Ok(false);
            }
        }
        Ok(true)
    })
}

pub fn ensure_main_loop() -> UvResult<()> {
    handles::with_loop(|_| Ok(()))
}
