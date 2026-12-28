//! Keep reading the ConPTY output while a worker closes its pseudoconsole.
use crate::os_win_conpty::ConPty;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

/// Drops `console` on a detached worker thread while pumping ConPTY output on the main thread.
/// Returns `Err(console)` if spawning the worker thread fails so the caller retains ownership.
pub(super) fn close_and_drain(
    console: ConPty,
    mut pump_output: impl FnMut() -> bool,
) -> Result<(), ConPty> {
    let slot = Arc::new(Mutex::new(Some(console)));
    let worker_slot = Arc::clone(&slot);
    let done = Arc::new(AtomicBool::new(false));
    let worker_done = Arc::clone(&done);
    match std::thread::Builder::new().spawn(move || {
        let conpty = worker_slot.lock().unwrap_or_else(|e| e.into_inner()).take();
        drop(conpty);
        worker_done.store(true, Ordering::Release);
    }) {
        Ok(_handle) => {
            while !done.load(Ordering::Acquire) && pump_output() {}
            Ok(())
        }
        Err(_) => Err(slot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .expect("worker thread never ran")),
    }
}
