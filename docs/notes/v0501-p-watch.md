# v0.5.0.1 Row 8: Async `uv.fs_stat` in `vim._watch.watch`

Eliminates synchronous `uv.fs_stat(fullpath)` stalls on the main thread during `uv_fs_event_t` rename bursts (e.g. LSP workspace watches under active agent/build rewrites) in `runtime/lua/vim/_watch.lua:88`, while keeping Neovim 0.12.6 `Created`/`Changed`/`Deleted` semantics.

**Changes (`runtime/lua/vim/_watch.lua`, recorded in `third_party/neovim/UPSTREAM.toml`).**
- Root directory check (`watching_dir = (uv.fs_stat(path) or {}).type == 'directory'`) stays once per watch before `handle:start`, unchanged from Neovim 0.12.6.
- Rename events now call `uv.fs_stat(fullpath, on_stat)` asynchronously on libuv's threadpool with per-path tracking (`in_flight`, `again`, `changed`):
  - At most one `uv.fs_stat` is in flight per path at any time.
  - Rename events arriving while a stat is in flight coalesce into `again[fullpath] = true` (clearing any earlier `changed`) and trigger a single follow-up `uv.fs_stat` after the current answer returns.
  - Change events arriving while a stat is in flight set `changed[fullpath] = true` so `Changed` is delivered in order after `Created` (or confirmed via a follow-up stat if the in-flight stat saw `Deleted`), preventing `Changed` from overtaking an earlier `Created` or marking a deleted file as `Changed`.
  - Per-path flags are read and cleared before `assert` or `callback` runs (no `pcall`), so user callback errors leave no stale state behind.
- `cancel()` is idempotent, sets `cancelled = true`, clears per-path tables, and stops/closes the handle. Both `on_stat` (before and after `callback`) and the `fs_event` callback exit immediately when `cancelled`, guaranteeing zero callbacks and zero new stats after cancellation even with stats in flight.

**Tests:** `tests/watch_stat_async_parity.py` (registered in `Makefile`) checks Neovim 0.12.6 parity (enum, `ENOENT`, `include_pattern`/`exclude_pattern`, single-file watch, create/write/atomic-rename/delete), deterministic async state-machine and cancel invariants (including 200 concurrent paths, bursts, and inner/outer cancel), and live `uv_fs_event` / FSEvents end-state parity with a 60 s macOS `fseventsd` wait budget.
