# v0.5.0.1 T1.3: terminal output leaves room for keys

`crates/base/src/terminal_throttle.rs`, a pure state machine with `#![forbid(unsafe_code)]`, keeps the editor
responsive while a `:terminal` writes without end, without threads, locks, or extra copies.

## Redraws are not collected for 16 ms

The plan asked for one redraw for all events of 16 ms. It was built, and taken out again before v0.5.1:

- nvim draws after each turn of its loop. So the next event, a request or a callback of a plugin, finds the
  screen, the status line and the cursor of the one before, and a window that says "working" is seen while the
  next callback works. With the frames all of this was up to 16 ms old. Nine tests of `make test` found it, each
  in another place, and what a mode does besides drawing (messages, 'statusline' functions) came late too.
- It gained little. With and without, medians of 6 pairs (Mac mini, 2026-12-31): 10 MiB in a `:terminal` 49.0 and
  47.5 MB/s, CPU of that 0.19 and 0.20 s; keys meanwhile 0.20 and 0.19 ms (99th percentile 0.57 and 1.09 ms);
  a file that another program writes to 1000 times in 2 s: 123 and 122 screens, the same CPU.
- What comes often is collected where it comes from: a terminal is refreshed every 10 ms at most, and what others
  write to a file is applied once for all that is there.

`tests/screen_after_event_parity.py` compares with nvim what the next event and the next key find.

## `:terminal` time-budget PTY backpressure

- `crates/base/src/terminal_throttle.rs` (`TerminalThrottle`, `TERM_TURN_TIME_BUDGET_NS = 4 ms`,
  `TERM_CLOCK_CHECK_STRIDE = 8 KiB`):
  - `crates/events/src/event/channel.rs` (`output`) feeds `:terminal` emulators in 8 KiB slices
    until either 4 ms of the current event-loop turn are used or keyboard/RPC input is waiting
    (`OS_INPUT_WAITING` updated by `crates/edit/src/input/os.rs` or non-empty typeahead). Every turn
    still guarantees at least one 8 KiB stride per paused terminal even while typeahead/input waits
    (e.g. during `jobwait()`, `vim.wait()`, `:sleep`, or macros) so waiting input shortens the turn
    without ever deadlocking a full PTY.
  - Unconsumed bytes stay untouched in `rstream::ReadBuffer` (never dropped), and EOF is deferred
    until all buffered bytes are consumed.
  - When the turn budget is spent or input waits, `rstream::StreamId::pause_throttle(true)` stops
    libuv reads (`uv_read_stop`) separately from `paused_by_owner` (scrollback refresh) and
    `paused_full`, governed by one `can_read_from_handle` invariant in `crates/core/src/event/rstream.rs`.
  - Duplicate queueing is guarded in O(1) by `Channel::throttle_paused`. Resumption is scheduled
    on the event loop itself (`loop_state::schedule_terminal_resume`) and runs in `poll_live`
    after a non-blocking libuv poll and `fast_events`, independent of `main_events`, so waits that
    do not serve the main queue (`jobwait`, `rpcrequest`, `system()`, `vim.wait(..., true)`,
    `:sleep`, hit-enter prompt) all keep draining paused PTYs without deadlocking or busy-spinning.
  - On child exit, `Process::flush` (`crates/core/src/event/proc.rs`) calls
    `StreamId::begin_exit_flush()` to drain all remaining buffered and kernel PTY bytes before
    `TermClose` and `on_exit`. Mid-burst `:bd!` / `:bw!` removes the closed channel cleanly.

## Verification

- Unit tests: `reovim-base` (`terminal_throttle`), `reovim-state` (`event::*` including `rstream` and
  `loop_state`), `reovim-ui` (`terminal::*`).
- `tests/terminal_throttle_parity.py`, alternating v0.5.0 (optional 2nd argument), `rvim`, and Neovim 0.12.6:
  MB/s of 10 MiB, key to echo when idle and meanwhile, the order of the output, the last screen, the exit, and
  `:bd!` / `:bw!` in the middle.
