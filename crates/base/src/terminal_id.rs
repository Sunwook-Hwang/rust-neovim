//! The name of a `:terminal`.
//!
//! A buffer and a channel each say which terminal is theirs. They hold a [`TerminalId`], which is a
//! number and no address: the terminal module looks it up, and finds nothing once that terminal is
//! destroyed. A number is given out once, so an old one never names a later terminal.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Names one terminal, as long as the editor runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct TerminalId(NonZeroUsize);

impl TerminalId {
    /// A name that no terminal had before.
    #[must_use]
    pub fn fresh() -> Self {
        static LAST: AtomicUsize = AtomicUsize::new(0);
        let number = LAST.fetch_add(1, Relaxed) + 1;
        Self(NonZeroUsize::new(number).expect("fewer terminals than addresses"))
    }
}

#[cfg(test)]
mod tests {
    use super::TerminalId;

    #[test]
    fn no_two_terminals_share_a_name() {
        let first = TerminalId::fresh();
        assert_eq!(first, first);
        assert_ne!(first, TerminalId::fresh());
    }

    #[test]
    fn a_blank_field_names_no_terminal() {
        assert_eq!(size_of::<Option<TerminalId>>(), size_of::<usize>());
    }
}
