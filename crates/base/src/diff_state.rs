//! What 'diffopt' and a running diff update leave for the whole editor.

use core::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use crate::diff_options::{CLOSE_OFF, FILLER, INLINE_CHAR, INTERNAL, LINEMATCH};

/// xdiff's `XDF_INDENT_HEURISTIC`.
const XDF_INDENT_HEURISTIC: i32 = 1 << 23;

static DIFF_BUSY: AtomicBool = AtomicBool::new(false);
static DIFF_NEED_UPDATE: AtomicBool = AtomicBool::new(false);
static DIFF_FLAGS: AtomicI32 =
    AtomicI32::new(INTERNAL | FILLER | CLOSE_OFF | LINEMATCH | INLINE_CHAR);
static DIFF_ALGORITHM: AtomicI32 = AtomicI32::new(XDF_INDENT_HEURISTIC);
static LINEMATCH_LINES: AtomicI32 = AtomicI32::new(40);
static DIFF_A_WORKS: AtomicI32 = AtomicI32::new(-1);

#[inline]
pub fn diff_flags() -> i32 {
    DIFF_FLAGS.load(Ordering::Relaxed)
}

#[inline]
pub fn set_diff_flags(v: i32) {
    DIFF_FLAGS.store(v, Ordering::Relaxed);
}

#[inline]
pub fn diff_busy() -> bool {
    DIFF_BUSY.load(Ordering::Relaxed)
}

#[inline]
pub fn set_diff_busy(v: bool) {
    DIFF_BUSY.store(v, Ordering::Relaxed);
}

#[inline]
pub fn diff_pending() -> bool {
    DIFF_NEED_UPDATE.load(Ordering::Relaxed)
}

#[inline]
pub fn set_diff_pending(v: bool) {
    DIFF_NEED_UPDATE.store(v, Ordering::Relaxed);
}

#[inline]
pub fn diff_algorithm() -> i32 {
    DIFF_ALGORITHM.load(Ordering::Relaxed)
}

#[inline]
pub fn set_diff_algorithm(v: i32) {
    DIFF_ALGORITHM.store(v, Ordering::Relaxed);
}

#[inline]
pub fn linematch_lines() -> i32 {
    LINEMATCH_LINES.load(Ordering::Relaxed)
}

#[inline]
pub fn set_linematch_lines(v: i32) {
    LINEMATCH_LINES.store(v, Ordering::Relaxed);
}

#[inline]
pub fn diff_a_works() -> i32 {
    DIFF_A_WORKS.load(Ordering::Relaxed)
}

#[inline]
pub fn set_diff_a_works(v: i32) {
    DIFF_A_WORKS.store(v, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_set_is_read_back() {
        let saved_flags = diff_flags();
        let saved_alg = diff_algorithm();
        let saved_lm = linematch_lines();
        let saved_busy = diff_busy();
        let saved_pending = diff_pending();
        let saved_ascii = diff_a_works();

        set_diff_flags(INTERNAL | FILLER);
        assert_eq!(diff_flags(), INTERNAL | FILLER);
        set_diff_algorithm(1 << 14);
        assert_eq!(diff_algorithm(), 1 << 14);
        set_linematch_lines(80);
        assert_eq!(linematch_lines(), 80);
        set_diff_busy(true);
        assert!(diff_busy());
        set_diff_pending(true);
        assert!(diff_pending());
        set_diff_a_works(1);
        assert_eq!(diff_a_works(), 1);

        set_diff_flags(saved_flags);
        set_diff_algorithm(saved_alg);
        set_linematch_lines(saved_lm);
        set_diff_busy(saved_busy);
        set_diff_pending(saved_pending);
        set_diff_a_works(saved_ascii);
    }
}
