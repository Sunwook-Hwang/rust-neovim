# v0.5.1 T-BENCH: release comparison harness

Entry point: `tests/benchmarks/v051/bench.py` (Python 3 standard library only; helpers in `rpc.py`, `stats.py`, `rows.py`, `fake_lsp.py`, `onecpu.c`).

## Usage
- Measure: `python3 tests/benchmarks/v051/bench.py --ed new=PATH --ed v050=PATH --ed nvim=PATH --config clean|user [--rows a,b] [--pairs 7] [--one-cpu] --out FILE.json`
- Report: `python3 tests/benchmarks/v051/bench.py --report FILE.json` (exit 1 on any `FAIL`)
- Self-test (registered in `Makefile` `test:`): `python3 tests/benchmarks/v051/bench.py --self-test`
- README: `python3 tests/benchmarks/v051/readme.py` writes its chart and tables from `docs/benchmarks/v051.json`; `--check` is in `make test`
- Keys and colours while large files are parsed: `python3 tests/benchmarks/v051/parse.py ROUNDS new=PATH v050=PATH nvim=PATH`
- Two traps. The length of the environment alone can make a loop 30 % slower (it moves the stack), so change it from run to run. And after
  work on all CPUs the clock is lower for a while: compare cycles (`proc_pid_rusage`) before a slower time is called a slower program.

## Protocol & verdict
- Editors run one at a time in isolated `HOME`/`XDG_*` (including `XDG_CONFIG_DIRS`/`XDG_DATA_DIRS`)/`TMPDIR`/`__RVIM_TEST_CLIPBOARD`, `-i NONE`, no network; stderr goes to a per-trial log file; every child ends via `Popen` pid cleanup in `finally` (no process-group signals).
- Order alternates pair-to-pair (`[new, v050, nvim]` <-> `[nvim, v050, new]`); warmup pair 0 is discarded. In-process Lua rows run 1 untimed warmup probe so `< 5 ms` batched rows (`>= 20 ms`) and `>= 5 ms` single-rep rows are equally warm. Machine `load1` and free memory are recorded per pair (`load1 > 4` flagged and counted).
- `FAIL`: `new` is `> 3%` slower than `min(v050, nvim)` in median AND slower in `>= k/N` pairs (`6/7`, `11/15` at exact sign-test `alpha=0.0625`), OR a busy key row has `p99 > 16 ms`, OR `new` errors/times out/produces non-positive/NaN values, OR all provided baselines fail (printed as `FAIL` for that editor, never a missing line).
- `UNSURE`: only one of the two comparison rules holds -> auto-reruns that row once with 15 pairs. Key rows (including busy rows) print `p50`, `p99`, `min`, `max` for every editor (`new`, `v050`, `nvim`).

## `--one-cpu`
- macOS: compiles `onecpu.c` (`sysconf(_SC_NPROCESSORS_ONLN) -> 1`) into the run's temp dir via `clang -dynamiclib` and sets `DYLD_INSERT_LIBRARIES` for all editors. Caveat: other processors still exist for the kernel and external writers, so on macOS this measures the no-worker code path rather than a slow 1-CPU machine.
- Linux: runs all editors under `taskset -c 0`.

## Estimated 7-pair runtime (budget <= 25 min)
| Row group | Rows | Clean (7p) | User (7p) |
| --- | --- | ---: | ---: |
| Start (first screen w/ text) | `start_empty`, `start_2k`, `start_20k`, `start_worktrees` | 34 s | 94 s |
| Keys & scroll (40 keys/pair) | `key_normal`, `key_insert`, `scroll`, `scroll_ts` | 72 s | 124 s |
| Open large files | `open_1mb`, `open_10mb`, `open_50mb` | 62 s | 102 s |
| Bulk edit / LSP / term / qf | `undo_redo_1k`, `term_10mb`, `lsp_complete_3k`, `search_300k`, `sub_300k`, `quickfix_20k` | 136 s | 214 s |
| Memory & clipboard | `mem_100_cycles`, `yank_put` | 42 s | 78 s |
| Busy keys (2x10Hz + `:term`) | `busy_key_normal`, `busy_key_insert` (`p99 <= 16 ms`) | 72 s | 104 s |
| **Total (21 rows)** | **3 editors x (1 warmup + 7 pairs)** | **~7.0 min** | **~11.9 min** |
