# v0.5.0.1 quickfix entry name resolution cache (`reovim_qf_add_entry`)

## Cause
In `crates/features/src/quickfix/flow.rs`, `reovim_qf_add_entry` called `fix_name_text(name)`
(`realpath`/`getcwd`) — and, on name mismatch, `try_shorten_fname(&full)` (`getcwd`) — for every
quickfix entry, even when consecutive entries shared the same filename. For 20,000 entries of one
file (`setqflist` + `:copen`), `realpath`/`getcwd` accounted for ~72% of the 259 ms main-thread
hold.

## Fix
- Added two monotonic `AtomicU64` generation counters in `reovim-base`:
  - `autocmd_event::{generation, bump_generation}` bumped before and after `run_lines` in
    `crates/events/src/autocmd/engine.rs` (covers Vimscript, Lua, and native autocmd callbacks).
  - `paths::{cwd_generation, bump_cwd_generation}` bumped on successful `os::chdir` in
    `crates/core/src/runtime_rs/uv/backend/libuv/os.rs` (covers `:cd`, `:lcd`, `:tcd`, `autochdir`,
    `nvim_set_current_dir`, and `vim.uv.chdir`).
- Added a single-slot pure Safe Rust (`#![forbid(unsafe_code)]`) `NameCache` in
  `crates/features/src/quickfix/name_cache.rs`, wired into `retired.rs`, `flow.rs`, `stacks.rs`,
  and `control.rs` (`vimgrep.rs` untouched; benefits via `stacks::enter`/`leave`):
  - Active strictly inside a quickfix batch (`depth > 0`); outermost `leave()` drops the cached
    entry so nothing persists between separate editor calls.
  - Stamped by `(autocmd_gen, cwd_gen, file_ignore_case)`: any directory change, option change, or
    autocommand execution (which can rename/delete files, retarget symlinks, or change directories)
    invalidates the cached entry immediately.
  - Keeps only the last resolved name (`fix_name_text` + lazy `try_shorten_fname` on mismatch),
    while always reading the live buffer's `buf::FULL_NAME` and checking `same_name(&full, &known)`
    fresh.

## Verification
- Unit tests: `crates/features/src/quickfix/name_cache.rs` (`cargo test -p reovim-features --lib quickfix::name_cache`).
- Editor parity + timing print test: `tests/quickfix_name_cache_parity.py` (registered in `Makefile`).
