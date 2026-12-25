//! Whether this process did something since it last asked the kernel that can make an event for its own event loop.
//!
//! An event that is due comes from one of four sides:
//! - a timer, an idle, closing or new handle: the loop knows them itself, and is asked before each key;
//! - Vimscript, an Ex command or Lua, which can write to a pipe that the loop reads, start a process or a thread, or
//!   send a signal. Each such run is a [`Script`]: while it lasts every look goes to the kernel, since the script may have
//!   made an event between two of them, and so does the first look after it;
//! - the editor's own system calls: a write to a channel or to the swap file, and what an event handler did, call [`done`].
//!   A key that is not on the short list of keys that only change text or move the cursor counts as a script;
//! - another process, or a thread. It has no order with the keys that wait, but it must be heard soon: what the kernel said
//!   counts for the millisecond of the loop's clock in which it was asked, and not for the next.
//!
//! So the clock never says that nothing is due. It only makes an answer too old.

use core::sync::atomic::{AtomicU64, Ordering};

/// A script runs, or anything else of which nobody knows what it does.
const SCRIPT: u64 = u64::MAX;
/// Something was done since the kernel was asked, or it was not asked yet.
const DONE: u64 = u64::MAX - 1;

/// `SCRIPT`, `DONE`, or the time of the loop at which the kernel had no event, with nothing done since.
/// Another thread may only call [`done`].
static STATE: AtomicU64 = AtomicU64::new(DONE);

fn state() -> u64 {
    STATE.load(Ordering::Relaxed)
}

fn set(state: u64) {
    STATE.store(state, Ordering::Relaxed);
}

/// The process did something that can make an event.
#[inline]
pub fn done() {
    STATE.fetch_max(DONE, Ordering::Relaxed);
}

/// The kernel had no event at `now`, the time of the loop.
pub fn kernel_had_none(now: u64) {
    if state() != SCRIPT {
        set(now);
    }
}

/// Whether the kernel can be left out at `now`.
pub fn none_since(now: u64) -> bool {
    state() == now
}

/// Whether [`none_since`] can be true at any time.
pub fn is_known() -> bool {
    state() < DONE
}

/// Lasts while a script runs that the editor started.
#[must_use]
pub struct Script {
    /// It is not inside of another one.
    outermost: bool,
}

impl Script {
    #[inline]
    pub fn runs() -> Self {
        let outermost = state() != SCRIPT;
        if outermost {
            set(SCRIPT);
        }
        Self { outermost }
    }
}

impl Drop for Script {
    #[inline]
    fn drop(&mut self) {
        if self.outermost {
            set(DONE);
        }
    }
}

/// Lasts while the editor itself reads keys and does what they say, also when a script asked for that.
#[must_use]
pub struct Keys {
    for_script: bool,
}

impl Keys {
    pub fn are_read() -> Self {
        let for_script = state() == SCRIPT;
        if for_script {
            set(DONE);
        }
        Self { for_script }
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        if self.for_script {
            set(SCRIPT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_of_the_kernel_counts_until_something_is_done() {
        kernel_had_none(7);
        assert!(is_known() && none_since(7) && !none_since(8));
        done();
        assert!(!is_known() && !none_since(7));

        kernel_had_none(7);
        {
            let _script = Script::runs();
            assert!(!none_since(7));
            kernel_had_none(7);
            assert!(!none_since(7), "a script may do anything after a look");
            {
                let _keys = Keys::are_read();
                assert!(!none_since(7));
                kernel_had_none(7);
                assert!(none_since(7));
                drop(Script::runs());
                assert!(!none_since(7));
                kernel_had_none(7);
                let _same_keys = Keys::are_read();
                assert!(none_since(7));
            }
            assert!(!none_since(7));
            done();
            kernel_had_none(7);
            assert!(!none_since(7));
        }
        assert!(!none_since(7));
        kernel_had_none(9);
        assert!(none_since(9));
        done();
    }
}
