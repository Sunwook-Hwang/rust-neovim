#![forbid(unsafe_code)]
//! Frame-level (16 ms) coalescing for non-key redraws.
//!
//! Background events (timers, jobs, LSP, `:terminal` bursts, future live-sync) share one 16 ms
//! frame budget so rapid bursts merge into a single screen update and UI flush. Real user keys
//! bypass and cancel any pending deferral so interactive input never waits for the 16 ms window.

use core::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;

/// Minimum interval between coalesced non-key screen redraws (60 Hz frame budget).
pub const FRAME_INTERVAL_MS: u64 = 16;

/// Pure state machine deciding whether an event-driven redraw runs now or waits for the frame
/// boundary.
#[derive(Debug, Default)]
pub struct FrameCoalescer {
    /// 1-based monotonic millisecond timestamp of the last actual screen/cursor flush.
    /// `0` means no flush yet (or reset by a user key) so the next redraw runs immediately.
    last_flush_ms: u64,
    /// At least one non-key redraw was deferred inside the current 16 ms window.
    deferred: bool,
    /// The one-shot libuv wake timer is currently armed.
    timer_armed: bool,
    /// The wake timer just fired; the upcoming check flushes unconditionally.
    timer_due: bool,
    /// Active only during the `mode.check()` + pre-wait phase of a deferred `EVENT_KEY` turn.
    defer_turn: bool,
    /// `update_screen` (or equivalent real draw) ran since the previous `ui_flush`.
    drew_since_flush: bool,
}

impl FrameCoalescer {
    pub const fn new() -> Self {
        Self {
            last_flush_ms: 0,
            deferred: false,
            timer_armed: false,
            timer_due: false,
            defer_turn: false,
            drew_since_flush: false,
        }
    }

    /// Starts the post-execute redraw phase of an `EVENT_KEY` turn.
    /// Returns `true` when screen painting and `ui_flush` should defer to the 16 ms boundary.
    pub fn begin_event_turn(&mut self, now_ms: u64, can_defer: bool) -> bool {
        if !can_defer
            || self.timer_due
            || self.last_flush_ms == 0
            || now_ms.saturating_sub(self.last_flush_ms) >= FRAME_INTERVAL_MS
        {
            self.defer_turn = false;
            return false;
        }
        self.defer_turn = true;
        true
    }

    /// Ends the current turn's deferral scope (always called before blocking for input or leaving
    /// a state loop).
    pub fn end_turn(&mut self) {
        self.defer_turn = false;
    }

    pub const fn is_deferred_turn(&self) -> bool {
        self.defer_turn
    }

    pub const fn has_deferred(&self) -> bool {
        self.deferred
    }

    /// Records that a redraw was skipped in the current frame window.
    /// Returns `Some(delay_ms)` when the caller must arm the wake timer, or `None` if already
    /// armed.
    pub fn mark_deferred(&mut self, now_ms: u64) -> Option<u64> {
        self.deferred = true;
        if self.timer_armed {
            return None;
        }
        self.timer_armed = true;
        let elapsed = now_ms.saturating_sub(self.last_flush_ms);
        Some(FRAME_INTERVAL_MS.saturating_sub(elapsed).max(1))
    }

    /// Called from the wake timer callback once the 16 ms frame boundary arrives.
    pub fn on_timer_fired(&mut self) {
        self.timer_armed = false;
        self.timer_due = true;
    }

    /// Called when a real user key (`key != EVENT_KEY`) is about to execute.
    /// Cancels any pending deferral and resets the frame clock so the key (and any immediate
    /// terminal echo) answers with 0 ms wait. Returns `true` if a wake timer must be stopped.
    pub fn on_user_key(&mut self) -> bool {
        self.defer_turn = false;
        self.timer_due = false;
        self.deferred = false;
        self.last_flush_ms = 0;
        let was_armed = self.timer_armed;
        self.timer_armed = false;
        was_armed
    }

    /// Notes that `update_screen` (or another real paint) updated screen state.
    pub fn note_screen_drawn(&mut self) {
        self.drew_since_flush = true;
    }

    /// Called when `ui_flush` completes. Only advances the 16 ms frame clock when an actual draw,
    /// deferred flush, or cursor/UI update occurred. Returns `true` if an armed wake timer should
    /// be stopped.
    pub fn finish_flush(&mut self, now_ms: u64, extra_dirty: bool) -> bool {
        let had_work = self.drew_since_flush || self.deferred || extra_dirty;
        self.drew_since_flush = false;
        if !had_work {
            return false;
        }
        self.last_flush_ms = now_ms;
        self.deferred = false;
        self.timer_due = false;
        self.defer_turn = false;
        let was_armed = self.timer_armed;
        self.timer_armed = false;
        was_armed
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

thread_local! {
    static COALESCER: RefCell<FrameCoalescer> = const { RefCell::new(FrameCoalescer::new()) };
}

/// 1-based monotonic millisecond clock (`0` stays reserved as "never flushed").
pub fn monotonic_ms() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let base = *EPOCH.get_or_init(Instant::now);
    base.elapsed().as_millis().min(u128::from(u64::MAX - 1)) as u64 + 1
}

pub fn begin_event_turn(can_defer: bool) -> bool {
    COALESCER.with_borrow_mut(|c| c.begin_event_turn(monotonic_ms(), can_defer))
}

pub fn end_turn() {
    COALESCER.with_borrow_mut(FrameCoalescer::end_turn);
}

pub fn is_deferred_turn() -> bool {
    COALESCER.with_borrow(FrameCoalescer::is_deferred_turn)
}

pub fn has_deferred() -> bool {
    COALESCER.with_borrow(FrameCoalescer::has_deferred)
}

pub fn mark_deferred() -> Option<u64> {
    COALESCER.with_borrow_mut(|c| c.mark_deferred(monotonic_ms()))
}

pub fn on_timer_fired() {
    COALESCER.with_borrow_mut(FrameCoalescer::on_timer_fired);
}

pub fn on_user_key() -> bool {
    COALESCER.with_borrow_mut(FrameCoalescer::on_user_key)
}

pub fn note_screen_drawn() {
    COALESCER.with_borrow_mut(FrameCoalescer::note_screen_drawn);
}

pub fn finish_flush(extra_dirty: bool) -> bool {
    COALESCER.with_borrow_mut(|c| c.finish_flush(monotonic_ms(), extra_dirty))
}

pub fn reset() {
    COALESCER.with_borrow_mut(FrameCoalescer::reset);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leading_edge_draws_immediately_then_coalesces_within_16ms() {
        let mut c = FrameCoalescer::new();

        // First event after idle draws immediately.
        assert!(!c.begin_event_turn(100, true));
        c.note_screen_drawn();
        assert!(!c.finish_flush(100, false));

        // Events within 16 ms defer and arm the timer once.
        assert!(c.begin_event_turn(102, true));
        assert!(c.is_deferred_turn());
        assert_eq!(c.mark_deferred(102), Some(14));
        assert!(c.has_deferred());
        c.end_turn();
        assert!(!c.is_deferred_turn());

        // Second event in same window stays deferred without re-arming timer.
        assert!(c.begin_event_turn(109, true));
        assert_eq!(c.mark_deferred(109), None);
        c.end_turn();

        // Timer fires (even 1 ms early due to jitter) -> next turn flushes unconditionally.
        c.on_timer_fired();
        assert!(!c.begin_event_turn(115, true));
        c.note_screen_drawn();
        assert!(!c.finish_flush(115, false));
        assert!(!c.has_deferred());

        // After >= 16 ms idle, next event is leading-edge again.
        assert!(!c.begin_event_turn(131, true));
    }

    #[test]
    fn user_key_cancels_deferral_and_answers_immediately() {
        let mut c = FrameCoalescer::new();
        c.note_screen_drawn();
        c.finish_flush(100, false);

        // Background event defers and arms the timer.
        assert!(c.begin_event_turn(103, true));
        assert_eq!(c.mark_deferred(103), Some(13));
        c.end_turn();

        // User presses a key: timer must be stopped, deferral cleared, and immediate echo allowed.
        assert!(c.on_user_key());
        assert!(!c.has_deferred());
        assert!(!c.is_deferred_turn());
        // No-op ui_flush (e.g. key forwarded to PTY before echo) does not consume frame budget.
        assert!(!c.finish_flush(104, false));
        // Immediate terminal echo 1 ms later still draws at 0 ms.
        assert!(!c.begin_event_turn(105, true));
    }

    #[test]
    fn explicit_redraw_during_deferral_flushes_and_cancels_timer() {
        let mut c = FrameCoalescer::new();
        c.note_screen_drawn();
        c.finish_flush(200, false);

        assert!(c.begin_event_turn(201, true));
        assert_eq!(c.mark_deferred(201), Some(15));
        c.end_turn();

        // Explicit `:redraw` runs `update_screen` + `ui_flush` outside `mode.check()`.
        c.note_screen_drawn();
        assert!(c.finish_flush(204, false));
        assert!(!c.has_deferred());

        // Next event within 16 ms of the explicit redraw coalesces from `204`.
        assert!(c.begin_event_turn(210, true));
        assert_eq!(c.mark_deferred(210), Some(10));
    }

    #[test]
    fn non_deferrable_turn_always_draws_immediately() {
        let mut c = FrameCoalescer::new();
        c.note_screen_drawn();
        c.finish_flush(50, false);

        assert!(!c.begin_event_turn(52, false));
        assert!(!c.is_deferred_turn());
    }
}
