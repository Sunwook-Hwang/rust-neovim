#![forbid(unsafe_code)]
//! Time-budgeted per-turn PTY output throttling and round-robin pause/resume for `:terminal`.
//!
//! Feeds `:terminal` emulators in [`TERM_CLOCK_CHECK_STRIDE`] slices until either
//! [`TERM_TURN_TIME_BUDGET_NS`] (4 ms) of the current event-loop turn has elapsed or keyboard/RPC
//! input is waiting. Every turn guarantees forward progress (at least one stride per channel even
//! while input/typeahead is waiting, e.g. during `jobwait()`, `vim.wait()`, `:sleep`, or macros)
//! so waiting keys only shorten the turn and can never deadlock a full PTY. Backpressure is applied
//! strictly by pausing PTY reads (`uv_read_stop`) and resuming on the next loop turn without
//! artificial sleep.

use core::cell::Cell;
use std::collections::VecDeque;

/// Maximum time spent feeding `:terminal` emulators in one event-loop turn before yielding to poll
/// input (4 ms).
pub const TERM_TURN_TIME_BUDGET_NS: u64 = 4_000_000;

/// Byte slice granularity between clock and pending-input checks (8 KiB).
pub const TERM_CLOCK_CHECK_STRIDE: usize = 8 * 1024;

thread_local! {
    /// Monotonic generation incremented at the start of every `uv_run` poll and resume turn.
    static LOOP_TURN_GEN: Cell<u64> = const { Cell::new(1) };
    /// Whether raw bytes are queued in `OS_INPUT_BUF` (stdin or RPC `nvim_input`).
    static OS_INPUT_WAITING: Cell<bool> = const { Cell::new(false) };
    /// Set when a resume turn re-pauses so `reovim_state_handle_k_event` yields back to
    /// `reovim_state_enter` to poll input and run coalesced redraws before continuing.
    static YIELD_TO_LOOP: Cell<bool> = const { Cell::new(false) };
}

/// Starts a new event-loop turn, giving `:terminal` reads a fresh 4 ms time budget.
#[inline]
pub fn begin_loop_turn() {
    LOOP_TURN_GEN.with(|g| g.set(g.get().wrapping_add(1)));
}

#[inline]
pub fn loop_turn_gen() -> u64 {
    LOOP_TURN_GEN.get()
}

/// Updates whether raw keyboard/RPC input is waiting in `OS_INPUT_BUF`.
#[inline]
pub fn set_os_input_waiting(waiting: bool) {
    OS_INPUT_WAITING.set(waiting);
}

/// Returns `true` when keyboard or RPC input is already waiting to be handled.
#[inline]
pub fn input_waiting() -> bool {
    OS_INPUT_WAITING.get() || crate::key_input::with(|keys| !keys.typeahead.is_empty())
}

#[inline]
pub fn request_yield_to_loop() {
    YIELD_TO_LOOP.set(true);
}

#[inline]
pub fn take_yield_to_loop() -> bool {
    YIELD_TO_LOOP.replace(false)
}

/// Pure scheduler tracking the current turn's elapsed time budget and FIFO paused terminal queue.
///
/// Duplicate suppression is owned in O(1) by a per-channel `throttle_paused` flag; this queue
/// never linearly scans on reads.
#[derive(Debug)]
pub struct TerminalThrottle {
    turn_gen: u64,
    turn_start_ns: u64,
    resumed_in_turn: usize,
    paused_order: VecDeque<u64>,
    resume_scheduled: bool,
}

impl Default for TerminalThrottle {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalThrottle {
    pub const fn new() -> Self {
        Self {
            turn_gen: 0,
            turn_start_ns: 0,
            resumed_in_turn: 0,
            paused_order: VecDeque::new(),
            resume_scheduled: false,
        }
    }

    /// Computes `(step, pause_after)` for the next slice of `remaining` bytes on one channel.
    ///
    /// - `channel_fed`: `true` if this call has already fed at least one stride for this channel.
    /// - When `channel_fed` is `false`, at least one stride (`remaining.min(8 KiB)`) is always
    ///   granted so every turn makes forward progress even while input/typeahead is waiting.
    ///   If `input_waits` or the 4 ms budget is already spent, `pause_after` is `true` so the
    ///   channel yields immediately after that single stride.
    /// - When `channel_fed` is `true`, `input_waits` or an expired 4 ms budget returns `(0, true)`
    ///   immediately to yield the turn.
    pub fn next_slice(
        &mut self,
        turn_gen: u64,
        now_ns: u64,
        remaining: usize,
        input_waits: bool,
        channel_fed: bool,
    ) -> (usize, bool) {
        if remaining == 0 {
            return (0, false);
        }
        if self.turn_gen != turn_gen {
            self.turn_gen = turn_gen;
            self.turn_start_ns = now_ns;
        }
        let budget_spent = now_ns.saturating_sub(self.turn_start_ns) >= TERM_TURN_TIME_BUDGET_NS;
        if input_waits || budget_spent {
            if !channel_fed {
                // Guarantee forward progress (one stride) even when typeahead/keys wait
                // unconsumed during `jobwait()`, `vim.wait()`, `:sleep`, or macros, then yield.
                return (remaining.min(TERM_CLOCK_CHECK_STRIDE), true);
            }
            return (0, true);
        }
        (remaining.min(TERM_CLOCK_CHECK_STRIDE), false)
    }

    /// Checked after finishing a chunk so libuv's multi-read `uv__read` loop stops before pulling
    /// another buffer once the 4 ms budget is spent or a key is waiting.
    pub fn should_yield_after_chunk(&self, turn_gen: u64, now_ns: u64, input_waits: bool) -> bool {
        if input_waits {
            return true;
        }
        self.turn_gen == turn_gen
            && now_ns.saturating_sub(self.turn_start_ns) >= TERM_TURN_TIME_BUDGET_NS
    }

    /// Enqueues a newly paused channel in O(1). Caller guarantees `channel_id` is not already
    /// paused (via its per-channel flag). Returns `true` when the caller must queue a resume event
    /// on the main loop.
    pub fn enqueue_paused(&mut self, channel_id: u64) -> bool {
        self.paused_order.push_back(channel_id);
        self.schedule_if_needed()
    }

    /// Removes a paused channel on close/teardown. Called only when the channel's paused flag was
    /// set. Returns `true` when the paused queue became empty (clearing `resume_scheduled` so the
    /// caller can cancel any pending loop hook).
    pub fn remove(&mut self, channel_id: u64) -> bool {
        self.paused_order.retain(|&id| id != channel_id);
        if self.paused_order.is_empty() {
            self.resume_scheduled = false;
            true
        } else {
            false
        }
    }

    /// Starts a resume turn with a fresh time budget and returns how many paused channels to visit
    /// in round-robin order (every paused channel gets at least one stride when input waits).
    pub fn begin_resume_turn(&mut self, turn_gen: u64, now_ns: u64) -> usize {
        self.resume_scheduled = false;
        self.turn_gen = turn_gen;
        self.turn_start_ns = now_ns;
        self.resumed_in_turn = 0;
        self.paused_order.len()
    }

    /// Pops the next paused channel for this resume turn.
    ///
    /// - When `input_waits` is `true`, each channel queued at `begin_resume_turn` is still popped
    ///   (bounded by the caller's `0..limit` loop) so every paused terminal gets one shortened
    ///   stride per turn and cannot deadlock behind waiting typeahead.
    /// - When `input_waits` is `false`, stops once the 4 ms budget is spent (after at least one
    ///   channel has run to guarantee forward progress).
    pub fn pop_next_to_resume(&mut self, now_ns: u64, input_waits: bool) -> Option<u64> {
        let budget_spent = now_ns.saturating_sub(self.turn_start_ns) >= TERM_TURN_TIME_BUDGET_NS;
        if !input_waits && budget_spent && self.resumed_in_turn > 0 {
            return None;
        }
        let id = self.paused_order.pop_front()?;
        self.resumed_in_turn += 1;
        Some(id)
    }

    /// Returns `true` when paused channels remain and no resume event is queued yet.
    pub fn schedule_if_needed(&mut self) -> bool {
        if !self.paused_order.is_empty() && !self.resume_scheduled {
            self.resume_scheduled = true;
            true
        } else {
            false
        }
    }

    pub fn is_empty(&self) -> bool {
        self.paused_order.is_empty()
    }

    pub fn reset(&mut self) {
        self.turn_gen = 0;
        self.turn_start_ns = 0;
        self.resumed_in_turn = 0;
        self.paused_order.clear();
        self.resume_scheduled = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_until_time_budget_spent_without_artificial_byte_ceiling() {
        let mut t = TerminalThrottle::new();

        // Within 4 ms, arbitrary throughput (e.g. 64 KiB across 8 strides) flows without pausing.
        let mut now = 1_000_000u64;
        for step in 0..8 {
            assert_eq!(
                t.next_slice(1, now, 65_536, false, step > 0),
                (TERM_CLOCK_CHECK_STRIDE, false)
            );
            now += 200_000; // +0.2 ms per 8 KiB
        }
        assert!(!t.should_yield_after_chunk(1, now, false));

        // Once 4 ms of this turn is used and the channel already made progress, stop feeding.
        let expired = 1_000_000 + TERM_TURN_TIME_BUDGET_NS;
        assert_eq!(t.next_slice(1, expired, 16_384, false, true), (0, true));
        assert!(t.should_yield_after_chunk(1, expired, false));
        assert!(t.enqueue_paused(10));
        // Second paused channel reuses the already-queued resume event.
        assert!(!t.enqueue_paused(11));

        // A new loop turn resets the 4 ms budget immediately with zero sleep.
        assert_eq!(
            t.next_slice(2, expired + 10_000, 4096, false, false),
            (4096, false)
        );
    }

    #[test]
    fn waiting_key_shortens_turn_but_never_starves_progress() {
        let mut t = TerminalThrottle::new();

        // Mid-chunk when a key arrives (channel_fed = true): yields immediately.
        assert_eq!(t.next_slice(1, 500_000, 4096, false, false), (4096, false));
        assert_eq!(t.next_slice(1, 550_000, 4096, true, true), (0, true));
        assert!(t.should_yield_after_chunk(1, 550_000, true));

        // Fresh read while typeahead/key waits unconsumed (e.g. `jobwait`/`vim.wait`):
        // grants exactly one 8 KiB stride and immediately requests pause so the turn yields.
        assert_eq!(
            t.next_slice(2, 600_000, 32_768, true, false),
            (TERM_CLOCK_CHECK_STRIDE, true)
        );
        // Second stride on the same channel stops immediately.
        assert_eq!(t.next_slice(2, 610_000, 24_576, true, true), (0, true));
    }

    #[test]
    fn paused_terminals_each_make_progress_per_turn_while_input_waits() {
        let mut t = TerminalThrottle::new();
        assert!(t.enqueue_paused(1));
        assert!(!t.enqueue_paused(2));

        // Even with `input_waits = true` throughout the entire resume turn (leftover typeahead
        // during `jobwait`/`vim.wait`), BOTH paused channels are visited for one shortened stride.
        let t0 = 2_000_000;
        let limit = t.begin_resume_turn(2, t0);
        assert_eq!(limit, 2);
        let mut visited = Vec::new();
        for i in 0..limit {
            let now = t0 + (i as u64) * 100_000;
            let id = t.pop_next_to_resume(now, true).expect("must make progress");
            visited.push(id);
            let (step, pause) = t.next_slice(2, now, 32_768, true, false);
            assert_eq!((step, pause), (TERM_CLOCK_CHECK_STRIDE, true));
            t.enqueue_paused(id);
        }
        assert_eq!(visited, [1, 2]);
        assert!(!t.is_empty());
    }

    #[test]
    fn round_robin_fairness_across_two_noisy_terminals() {
        let mut t = TerminalThrottle::new();
        assert!(t.enqueue_paused(1));
        assert!(!t.enqueue_paused(2));

        // Resume turn 2 serves channel 1 first; it spends the 4 ms budget and moves to the tail.
        let t0 = 10_000_000;
        assert_eq!(t.begin_resume_turn(2, t0), 2);
        assert_eq!(t.pop_next_to_resume(t0, false), Some(1));
        let t1 = t0 + TERM_TURN_TIME_BUDGET_NS;
        assert_eq!(t.next_slice(2, t1, 8192, false, true), (0, true));
        assert!(t.enqueue_paused(1));
        // Budget is spent after channel 1 ran, so channel 2 stays at the head for turn 3.
        assert_eq!(t.pop_next_to_resume(t1, false), None);

        // Resume turn 3 serves channel 2 first (no starvation), then channel 1 if time remains.
        let t2 = t1 + 50_000;
        assert_eq!(t.begin_resume_turn(3, t2), 2);
        assert_eq!(t.pop_next_to_resume(t2, false), Some(2));
        assert_eq!(t.pop_next_to_resume(t2 + 500_000, false), Some(1));
        assert_eq!(t.pop_next_to_resume(t2 + 1_000_000, false), None);
        assert!(!t.schedule_if_needed());
        assert!(t.is_empty());
    }

    #[test]
    fn remove_drops_closed_channel_cleanly() {
        let mut t = TerminalThrottle::new();
        assert!(t.enqueue_paused(7));
        assert!(!t.enqueue_paused(8));
        assert!(!t.remove(7));
        assert_eq!(t.begin_resume_turn(5, 1_000), 1);
        assert_eq!(t.pop_next_to_resume(1_000, false), Some(8));
        assert_eq!(t.pop_next_to_resume(1_000, false), None);

        // Removing the last paused channel clears `resume_scheduled` so a later pause reschedules.
        assert!(t.enqueue_paused(9));
        assert!(t.remove(9));
        assert!(t.is_empty());
        assert!(t.enqueue_paused(10));
    }
}
