//! An error that Lua code raised where nvim has no `pcall` of its own, as in the `__tostring` of an error value.
//!
//! nvim leaves all its frames at once, up to the `pcall` around the function of the editor that Lua called last.
//! Here the error waits until that function returns. What the function still has to do is of no use to anyone: a
//! script ends, no `:catch` gets the error, and the events that wait stay for the next one who asks.

use core::sync::atomic::{AtomicI32, Ordering};

/// The reference of the error in the Lua registry, or 0. Only the main thread has one.
static REFERENCE: AtomicI32 = AtomicI32::new(0);

#[inline]
pub fn waits() -> bool {
    REFERENCE.load(Ordering::Relaxed) != 0
}

pub fn set(reference: i32) {
    REFERENCE.store(reference, Ordering::Relaxed);
}

/// The reference, which waits no longer.
pub fn take() -> i32 {
    REFERENCE.swap(0, Ordering::Relaxed)
}
