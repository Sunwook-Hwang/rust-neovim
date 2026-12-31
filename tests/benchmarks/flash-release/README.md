# FLASH release E2E protocols

These scripts compare **the same current FLASH configuration** on original C
Neovim 0.12.5 and an extracted rust-neovim portable release. They do not build or
modify either editor, install plugins, alter dotfiles, or publish a binary.

`editor_performance.py`, `editor_lsp_performance.py`, and
`editor_ctags_performance.py` are preserved copies of the owner's dotfiles
harnesses at `817d43b10298576d0eeaefbf36ed43a21c2a0526`.
The release adapters freeze the supplied FLASH tree, select explicit executables,
change forced PTY redraw to incremental redraw as in `rvi-vi/measure.py`, and
record package metadata, binary/configuration/harness hashes and fresh raw results.

Run **sequentially**, on macOS with Python 3.14, `ty`, Universal Ctags, Git and
Neovim 0.12.5 already installed. Replace paths below with local absolute paths.
The PATH determines `ty` and the Python interpreter used by the LSP harness.

```sh
export PATH=/opt/homebrew/bin:$PATH
python3 tests/benchmarks/flash-release/measure.py \
  --config /path/to/dotfiles/nvim/.config/nvim \
  --neovim /path/to/original/nvim \
  --ruvi /path/to/rust-neovim-macos-arm64/rvim \
  --binary /path/to/rust-neovim-macos-arm64/usr/bin/nvim \
  --output /tmp/core.json
python3 tests/benchmarks/flash-release/extended.py \
  --core-result /tmp/core.json \
  --config /path/to/dotfiles/nvim/.config/nvim \
  --output /tmp/extended.json
python3 tests/benchmarks/flash-release/virtual-ui.py \
  --core-result /tmp/core.json \
  --config /path/to/dotfiles/nvim/.config/nvim \
  --output /tmp/virtual.json
```

Core: 56 measured launches, with 7 alternating fresh pairs per fixture; actual
matched ty LSP, definitions, completion and diagnostic update/clear checks.
Extended: 126 launches, covering Git-tracked Lua, ctags, answered terminal-query
startup and six rendering variants. Virtual UI: 42 measured child launches,
with a fixed original-Neovim controller, RGB UI attachment, RPC cursor requests,
settled/post-workload RSS and one-second editor idle CPU. The controller process
is excluded from child memory and idle CPU. Each child validates edits, cursor,
window count, error state and expected protective policy.

Temporary run directories retain isolated state and results for inspection.
No sample is shared across engines. Medians/ranges are per-process summaries;
20 warm requests in one process are not 20 independent launches. Rendering
variants are separate exploratory conditions, not additive optimization gains.
Default FLASH already disables cursorcolumn, so the explicit column-off variant
is also a repeat/control. Terminal replies cover OSC 10/11, primary device
attributes, synchronized-output status and cursor-position requests as implemented
in `extended.py`; startup remains automation readiness, not first visible frame.

The historical FLASH/pvi protocol inventory is at dotfiles
`performance-comparison` commit `6630eb9169d8438bd4f8d97a1f44e1f52cae4481`.
Historical GUI/VS Code comparisons are outside this matched terminal-engine study.

## Actual Neovide terminal (macOS)

`neovide-terminal.py` runs the core/extended workloads through the real installed
Neovide GUI and the supplied unchanged `neovide-terminal` profile. It replaces
only the outer shell command with `neovide_inner_supervisor.py`. The child editor
still gets isolated FLASH state. Every trial validates a real RGB/multigrid UI
and a 120×40 terminal. The existing user window is not reused or closed.

Pin the original C editor to 0.12.5 and select the current extracted release.
For a build-tree C executable, supply an executable launcher that exports its
matching `VIMRUNTIME` before executing the binary. Record the actual binary with
`--original-binary`; the launcher and executable have separate hashes. Keep the
outer Neovim and Neovide fixed. Use a detached copy of the same published dotfiles
for `--config` and `--terminal-profile`. Ensure PATH selects the intended Python,
ty and ctags; the benchmark does not install dependencies.

```sh
export PATH=/opt/homebrew/bin:$PATH
python3 tests/benchmarks/flash-release/neovide-terminal.py \
  --phase core \
  --config /path/to/frozen/dotfiles/nvim/.config/nvim \
  --terminal-profile /path/to/frozen/dotfiles/neovide-terminal/.config/neovide-terminal/init.lua \
  --neovim /path/to/original-c-launcher \
  --original-binary /path/to/original-c-0.12.5/bin/nvim \
  --ruvi /path/to/release/rvim --binary /path/to/release/usr/bin/nvim \
  --neovide /opt/homebrew/bin/neovide --outer-neovim /opt/homebrew/bin/nvim \
  --output /tmp/gui-core.json
```

Run the same arguments with `--phase extended --core-result /tmp/gui-core.json`
and a new `--output /tmp/gui-extended.json` for Git/ctags/native startup and six
rendering controls. For fresh direct-PTY controls, use `--phase core --mode pty`
and a distinct output. GUI extended startup uses real libvterm query handling;
response counts are not claimed. `--resume` is limited to an incomplete extended
report after a collection failure; it retains valid rows and reruns missing
pairs, recording the resumed project boundary. Do not combine changed configs,
editor binaries or protocols by editing an old output file.

Timings end inside the child editor, rather than at a presented GPU frame.
GUI startup includes creating a new outer host; it is not shell-command startup
in an already-open window. Core, TUI, outer terminal, renderer, sampled sums and
OS wait4 peak/CPU retain separate boundaries. Complete capture adapter hashes and
per-launch observations are retained in each dataset.
