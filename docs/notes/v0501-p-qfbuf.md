# v0.5.0.1 Quickfix Buffer Byte-Count (`O(log n)`) & Post-Free RSS Audit

## Measured Scaling (`v051-int` vs Neovim 0.12.6, 60k / 300k / 600k entries, us/entry)
- `:vimgrep` (regex): `0.68 / 0.44 / 1.20` vs `26 / 23 / 21`
- `:vimgrep` (literal): `0.19 / 0.23 / 0.39` vs `16 / 16 / 14`
- `setqflist(..., 'a')` (1k chunks, no qfbuf): `0.60 / 0.69 / 0.61` vs `9.0 / 8.6 / 8.5`
- `:cgetfile`: `10.4 / 10.7 / 10.8` vs `35 / 32 / 26`
- `setqflist(..., 'a')` (1k chunks, qfbuf open): `1.6 / 2.2 / 4.5` vs `12 / 20 / 26`

The original 7 -> 45 us/entry growth in `v0501-parallel-regex.md` was measured on T2.3 (`83e243d2`) before `NameCache` (`8bb5d621`); on `v051-int`, only `setqflist 'a'` with the quickfix buffer open still grew linearly per chunk.

## Remedy 1: Eliminate `O(n)` `get_region_bytecount` Walks in `quickfix/buffer.rs`
- `crates/base/src/chunk_index.rs`: added `ChunkIndex::total()` (Fenwick tree sum in `O(log chunks)`).
- `crates/storage/src/memline.rs`: added `region_line_bytes(buf, start_lnum, end_lnum, end_col)` using `ChunkIndex::total()` and `bytes_before_line()`, with exact fallback (`None`) when chunks are absent/disabled, `LargeFileStore` is active, or `has_dropped_tail()` is set.
- `crates/features/src/quickfix/buffer.rs`: `reovim_qf_buffer_update` now skips `old_bytes` completely when `old.is_some()` (incremental append) and uses `region_line_bytes` (falling back to `get_region_bytecount`) for `old_bytes` on replace and `new_bytes` on replace/append. `extmark_splice` / `on_bytes` arguments stay byte-exact for multibyte UTF-8, replace, chunked append, `:colder`/`:cnewer`, and empty lists.
- Tests: `ChunkIndex::total` + `memline::region_bytes_from_offsets` unit tests, plus `on_bytes` listener parity cases in `tests/quickfix_name_cache_parity.py`.

## Why 188 MB Stay Resident After Freeing 600k Entries (Reading Audit)
- Quickfix frees all entry memory on `setqflist({}, 'f')`: `clear_stack` (`quickfix/lifecycle.rs:54`) -> `s.clear_lists()` -> `ListContents::free_items()` (`quickfix.rs:176-177`) replaces `self.entries = Vec::new()` (zero retained `Vec` capacity), dropping the 112 MiB `Vec<Entry>` (`1,048,576 * 112 B`) and 600k `CString`s (~37 MiB), and clears qf buffer blocks (~32 MiB) via `ml_delete_range_live`; `NameCache` clears on `stacks::leave()`.
- The 600k-line loaded file (27.5 MiB) uses `LargeFileStore` (`large_file.rs:47`, >=16 MiB), holding only ~0.4 MiB in RAM (`checkpoints` + 16-slot LRU cache).
- **Root cause: `mimalloc` v2 delayed purging (`crates/core/src/lib.rs:10`, `crates/base/src/allocation.rs:597-613`)**. `configure_startup_allocator()` sets `MiOption::PURGE_DELAY = 10` ms; mimalloc holds freed segments for `10 ms` (`segment.c:509`) and freed arena blocks for `purge_delay * arena_purge_mult = 100 ms` (`arena.c:469`, `options.c:135,144`) until a later allocation/free or `mi_collect(true)` runs `_mi_prim_decommit` (`MADV_FREE_REUSABLE`, `prim/unix/prim.c:444`). `give_memory_back()` (`crates/core/src/event/loop_state.rs:281-285,330`) calls `give_back()` (`mi_collect`) only before a blocking `poll_uv(lp, ms != 0)` wait — which never executes between `setqflist({}, 'f')` and an immediate RSS read in headless/script execution.
