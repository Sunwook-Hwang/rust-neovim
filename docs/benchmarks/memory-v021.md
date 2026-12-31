# Memory Benchmarks (`v0.2.1`, `c5f05e29`)

Measured on Apple M4 (macOS arm64) using the packaged `v0.2.1` release artifact (`c5f05e29`, `rust-neovim-macos-arm64`) with FLASH dotfiles, isolated `HOME`/`XDG_*` per process, and `FLASH_NO_GIT=1 FLASH_NO_CTAGS=1 FLASH_NO_LSP=1`.

Workload per process:
1. Open a 2,000-line UTF-8 Lua file (`normal.lua`), wait 0.5 s, sample RSS (`vim.uv.resident_set_memory()`).
2. Run 100 cycles of: `:split large.lua` (60,000 lines) → jump to line 30,000 → replace 1 char (`rx`) → `:silent undo` → `:close!` → `nvim_buf_delete(..., {force=true})`, sampling RSS after each cycle.
3. Wait 2.0 s idle, sample RSS, exit (`:qall!`), and record lifetime peak RSS from macOS `wait4` (`ru_maxrss`).

## 1. Steel vs Lua RSS (same `rvi` v0.2.1 binary, 16 interleaved pairs)

Steel runs used a pre-seeded warm startup image cache in each process's isolated `XDG_CACHE_HOME`. Alternating pair order (`lua → steel`, `steel → lua`), 0 errors.

| Checkpoint (MiB) | Lua median (range) | Steel median (range) | Median paired Δ | Median paired ratio |
| --- | ---: | ---: | ---: | ---: |
| 0.5 s after startup | 22.46 (14.81–22.59) | 89.80 (36.86–92.50) | +67.33 MiB | 3.999× |
| After cycles 11–20 (closed) | 26.19 (22.38–26.43) | 92.56 (40.84–95.37) | +66.48 MiB | 3.541× |
| After cycles 51–60 (closed) | 27.59 (24.14–28.03) | 93.28 (41.64–96.09) | +65.72 MiB | 3.382× |
| After cycles 91–100 (closed) | 28.01 (24.23–28.67) | 94.51 (42.95–97.33) | +66.61 MiB | 3.375× |
| After 100 cycles (closed) | 28.02 (24.27–28.67) | 94.55 (42.98–97.36) | +66.66 MiB | 3.378× |
| Same-process drift (11–20 → 91–100) | +1.82 (1.48–2.45) | **+1.73** (1.41–2.12) | — | — |
| 2 s idle after 100 cycles | 53.76 (34.80–55.00) | 127.51 (87.44–129.77) | +73.50 MiB | 2.367× |
| Lifetime peak RSS (`ru_maxrss`) | 54.27 (49.42–55.86) | 136.16 (89.50–138.42) | +81.43 MiB | 2.503× |

Note: the step between `after_100` and `idle_2s` in both Lua and Steel reflects deferred FLASH startup timers firing during the 2 s `vim.wait` window. Same-process drift across cycles 11–20 → 91–100 is flat and slightly lower in Steel (+1.73 MiB vs +1.82 MiB).

## 2. `rvi` v0.2.1 vs Neovim v0.12.6 RSS (FLASH Lua, 6 interleaved pairs)

Alternating pair order (`nvim → rvi`, `rvi → nvim`), Homebrew `NVIM v0.12.6` vs `rvi` v0.2.1 (`c5f05e29`), 0 errors.

| Checkpoint (MiB) | Neovim v0.12.6 median (range) | `rvi` v0.2.1 median (range) | Median paired Δ |
| --- | ---: | ---: | ---: |
| 0.5 s after startup | 12.32 (12.22–12.39) | 22.38 (22.28–22.52) | +10.07 MiB |
| After cycles 11–20 (closed) | 15.91 (15.78–16.23) | 26.06 (25.68–26.32) | +10.13 MiB |
| After cycles 51–60 (closed) | 17.96 (17.92–18.58) | 27.49 (27.44–28.02) | +9.54 MiB |
| After cycles 91–100 (closed) | 18.56 (18.45–18.72) | 27.96 (27.88–28.52) | +9.47 MiB |
| After 100 cycles (closed) | 18.70 (18.56–18.83) | 27.98 (27.88–28.52) | +9.35 MiB |
| Same-process drift (11–20 → 91–100) | +2.60 (2.45–2.81) | **+2.15** (1.59–2.35) | — |
| 2 s idle after 100 cycles | 46.02 (44.98–46.53) | 53.97 (53.55–54.25) | +7.86 MiB |
| Lifetime peak RSS (`ru_maxrss`) | 54.30 (53.08–54.77) | 54.60 (54.06–55.23) | +0.48 MiB |
