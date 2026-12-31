# v0.5.1: Off-Main-Thread Disk Flushes and Cached User Lookup

Removes four unnecessary main-thread waits identified by the v0.5.1 waits audit (rows 2, 4, 9, 21) while preserving `:w` target-file durability (`crates/core/src/value/window/write.rs:1717` is untouched).

## Changes

1. **Coalesced background flush coordinator (`crates/base/src/async_flush.rs`)**
   - `#![forbid(unsafe_code)]`, zero new threads: dispatches onto `reovim_base::worker_pool::pool()` (`Lane::Background`).
   - Serializes and coalesces by `FlushKey::{Swap(MemFileId), Undo(path)}`: at most one flush in flight and one latest pending descriptor per key. Newer submissions replace the pending slot and close the superseded descriptor immediately outside the mutex.
   - Resubmits any coalesced follow-up on completion so `Lane::Interactive` is never starved on 1 CPU.
   - `drain(1s)` runs in `exit_process` (`crates/core/src/startup/main_retired.rs`) before `worker_pool::shut_down(50ms)` so in-flight flushes finish cleanly on quit without hanging past 1 s. When no flush is active (`active == 0`), `drain` returns immediately with a single atomic load and zero locks.
   - Errors schedule onto the main loop one tick later via `loop_state::defer` (installed once in `event_init`, skipped once `exiting()` is true). `os_fsync` updates `g_stats.fsync` atomically with `fetch_add`.

2. **Undo file flush (`crates/storage/src/undo/file.rs`)**
   - Main thread writes the undo tree and flushes `BufWriter` to the kernel page cache synchronously (write errors report `E829` inline as before).
   - When `'fsync'` applies (Unix), `file.try_clone()` (which uses `F_DUPFD_CLOEXEC`) hands `os_fsync` to `async_flush::submit(FlushKey::Undo(path), ...)`. On `try_clone()` error or exit drain, it falls back to synchronous `os_fsync`. Failed flushes defer `E829: Write error in undo file`.

3. **Typing/idle swap flush (`crates/base/src/memfile.rs`, `crates/storage/src/memfile.rs`, `crates/core/src/storage/memline/lifecycle.rs`)**
   - `MFS_ASYNC = 0x40` is set by `sync_all_flags` only for typing/idle syncs (`check_char && fsync && changed`).
   - `:preserve`, `:w` (`MFS_BARRIER`), and crash/signal `preserve_exit` / `SIGPWR` (`check_char == 0`) remain synchronous and clear any pending async flush for that swap file.
   - `close_descriptor` (`:bwipeout`, `:bd`, rename) cancels any pending flush and suppresses stale errors; on Unix `unlink` succeeds immediately while the worker closes the unlinked inode.

4. **ShaDa exit barrier (`crates/storage/src/filesystem_buffered.rs`, `crates/runtime/src/shada.rs`, `crates/runtime/src/shada/write_file.rs`)**
   - `BufferedFile::close_barrier(do_fsync)` uses `F_BARRIERFSYNC` (`DescriptorCommand::WriteBarrier` on macOS) with fallback to `os_fsync`, and closes the temporary file before `rename(temp, file)` so data lands before the directory entry. Only ShaDa uses `close_barrier`; `:w` and `writefile()` remain on full `os_fsync`.

The lookup of the user is NOT cached: after the first one it takes 0.3 us, and a new swap file has to show a changed name (`tests/swap_username_refresh_parity.py`).

## Tests

- Unit tests: `crates/base/src/async_flush.rs` (coalescing, single in-flight, drop on supersede, cancel, `clear_pending`, `drain` success and timeout, error callback, `FD_CLOEXEC`), `crates/base/src/uv_native/os.rs`, `crates/core/src/storage/memline/lifecycle.rs`.
- Editor test: `tests/async_flush_parity.py` (registered in `Makefile`).
