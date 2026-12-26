//! Calls into the editor's existing deferred queue and loop poller.

use super::handles;
use crate::{
    event::loop_state,
    runtime_rs::uv::error::{UvError, UvResult},
};
use core::cell::RefCell;

#[derive(Default)]
struct Scheduled {
    next: usize,
    callbacks: std::collections::HashMap<usize, Box<dyn FnOnce()>>,
}

thread_local! {
    static SCHEDULED: RefCell<Scheduled> = RefCell::new(Scheduled::default());
}

fn run_scheduled(id: usize) {
    handles::callback_boundary(|| {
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
        loop_state::queue(move || run_scheduled(id));
        Ok(())
    })
}

pub fn discard_scheduled() {
    let callbacks =
        SCHEDULED.with(|scheduled| std::mem::take(&mut scheduled.borrow_mut().callbacks));
    drop(callbacks);
}
