//! What `execute()` and `nvim_exec2()` catch of the messages.
use core::cell::RefCell;

thread_local! {
    /// The texts being caught, the innermost one last: it gets the messages.
    static CAPTURES: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

/// Catches the messages from `start` to `finish`, or until it is dropped.
pub struct Capture {
    /// Its place among the captures.
    place: usize,
}

impl Capture {
    pub fn start() -> Self {
        CAPTURES.with_borrow_mut(|captures| {
            captures.push(Vec::with_capacity(80));
            Self {
                place: captures.len() - 1,
            }
        })
    }

    /// The text that was caught.
    pub fn finish(self) -> Vec<u8> {
        self.take()
    }

    fn take(&self) -> Vec<u8> {
        CAPTURES.with_borrow_mut(|captures| {
            captures.truncate(self.place + 1);
            if captures.len() > self.place {
                captures.pop().unwrap_or_default()
            } else {
                Vec::new()
            }
        })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.take();
    }
}

/// Whether messages are being caught.
pub(super) fn is_active() -> bool {
    CAPTURES.with_borrow(|captures| !captures.is_empty())
}

/// Adds `text` to what the innermost capture has. Nothing without a capture.
pub(super) fn write(text: &[u8]) {
    CAPTURES.with_borrow_mut(|captures| {
        if let Some(capture) = captures.last_mut() {
            capture.extend_from_slice(text);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{Capture, is_active, write};

    #[test]
    fn the_innermost_capture_gets_the_text() {
        assert!(!is_active());
        write(b"lost");
        let outer = Capture::start();
        write(b"a");
        let inner = Capture::start();
        write(b"b");
        assert_eq!(inner.finish(), b"b");
        write(b"c");
        assert_eq!(outer.finish(), b"ac");
        assert!(!is_active());
    }

    #[test]
    fn a_dropped_capture_takes_the_inner_ones_with_it() {
        let outer = Capture::start();
        let inner = Capture::start();
        drop(outer);
        assert!(!is_active());
        assert_eq!(inner.finish(), b"");
    }
}
