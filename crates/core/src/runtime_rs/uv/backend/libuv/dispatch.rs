//! Calls into the editor's existing deferred queue and loop poller.

use super::{handles, raw_main_loop};
use crate::{
    event::{multiqueue, runtime},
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
