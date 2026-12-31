# v0.5.1 Word Completion Poll Throttling (`p-words`)

## Cause found in profile and code
In `prof-words-rvim.sample.txt` (6,001 samples: 5,326 `kevent`, 675 busy), 93.8% of `ins_compl_get_exp`
(1,220/1,300 samples: 1,008 `kevent` + 212 busy = 31.4% of all busy samples) was event-loop polling, while
`host::word_search` (`searchit` on the current buffer) was 40/675 (5.9% of busy):

- `ins_compl_add` (`crates/edit/src/input/complete.rs`) called unthrottled `reovim_os_breakcheck()` on every
  word occurrence (before duplicate filtering) because `ins_compl_add_infercase_bytes` does not set `CP_FAST`.
- `ins_compl_get_exp` called `reovim_ins_compl_check_keys(0, false)` after every unique match, invoking
  `reovim_vpeekc_any()` (`breakcheck_due()` + `reovim_inbuf_poll(0)` with `may_know = false`).

## Change (Part A)
- Added a pure-Rust time-bounded `CompletionPollGate` to `CompleteRuntimeState` (`crates/edit/src/input/complete.rs`).
- `ins_compl_add` (non-`CP_FAST`) polls `reovim_os_breakcheck()` at most once per **2 ms** (`COMPLETION_POLL_INTERVAL_NS`),
  while still checking `got_int` (`host::ComplGlobals::read().interrupted`) on every single call.
- `ins_compl_get_exp` still calls `reovim_ins_compl_check_keys(0, false)` immediately whenever:
  - `compl_pending != 0` (the first match is still inserted/shown at once),
  - `kind != 0` or `special` (non-default sources),
  - any key is already buffered in memory (`reovim_input_available() != 0`, stuffed keys, or non-empty typeahead), or
  - **2 ms** (`0.5 ms` when `'completetimeout'` is 1..3 ms) have elapsed since the last check.
  After a check runs, both poll gates record the post-check timestamp so `ins_compl_add` does not repeat the poll immediately.

## Responsiveness bound
- **Longest stretch without an event-loop poll**: at most **2 ms** (`0.5 ms` when `'completetimeout' < 4`),
  strictly below the 5 ms cap (in addition to `searchit`'s own `os_breakcheck` every 4,096 skipped lines).
- **First match latency**: unchanged (`compl_pending != 0` triggers `reovim_ins_compl_check_keys(0, false)` on match #1).
- **Interrupt & typed-key latency**: `<C-c>` sets `got_int` on the next poll (<= 2 ms) and aborts immediately;
  a typed key received via RPC/TTY during a scan is enqueued into `OS_INPUT_BUF` on the next poll (<= 2 ms) and
  seen immediately by `has_buffered_input()`.

## Change (Part B)
- In `crates/edit/src/input/word_index.rs` and `crates/edit/src/input/complete.rs`, non-current buffers (`!current`)
  now emit only the first occurrence in scan order per matching `WordEntry` (`occurrences.first()` forward,
  `occurrences.last()` backward) when `unique_words` is set.
- `unique_words` is disabled (every occurrence is kept) whenever a later occurrence could affect a match, score,
  or early termination:
  - backward fuzzy scans (`fuzzy && backward`, where Neovim stops early on repeated matches within a line),
  - `'infercase'` (`infers_case()`, where multibyte case folding can read trailing line bytes),
  - `completeopt` `preinsert` (where an end-of-line match equal to the leader is skipped while a mid-line one is kept).
- `CachedQuery` keys on `unique_words`, so toggling `'infercase'` or `preinsert` never reuses a deduplicated hit list.
- Current-buffer scanning is untouched (its regex search was 3.1% of `ins_compl_get_exp` / 5.9% of busy samples).
