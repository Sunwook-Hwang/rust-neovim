#!/usr/bin/env python3
"""A failing decoration provider logs exactly as often as nvim 0.12.6 (Finding 21).

nvim 0.12.6 (`decor_provider_invoke`, decoration_provider.c) logs a provider error only while
`error_count < CB_MAX_ERROR` (3) and disables the provider at 3. Any successful callback of the same
provider resets `error_count` to 0, so the limit counts *consecutive* failures. Re-registering a
provider keeps its `error_count`.

Part 1 pins that contract against the pinned 0.12.6 oracle, in rvim's Lua mode. Each case
runs 20 `redraw!` (and 20 more after re-registering), then compares the provider call count and the
number of "Error in decoration provider" log lines:
- `win`: only `on_win`, always errors -> 3 log lines, no more after re-register.
- `start_ok`: `on_start` succeeds, `on_win` errors -> the count resets every redraw (one line per
  redraw, as in nvim).
- `line`: `on_win` succeeds, `on_line` errors -> same reset.

Part 2 is the 2026-11-30 log storm (109k lines in one hour): `vim.treesitter.start` on a
3000-line Lua file, `highlighter.active[buf]` read, 50 `redraw!`. The stock provider must log
nothing, in rvim and in the oracle.

Usage: decoration_provider_error_limit_parity.py [RVIM_BINARY] (or --bin BINARY). The oracle is
`$OFFICIAL_NVIM` / `$NVIM_0126` / `$ORACLE_NVIM` (else ~/.local/opt/nvim-0.12.6/bin/nvim).
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from _mode_harness import lua_env  # noqa: E402

NAME = "decoration_provider_error_limit_parity"
MARK = "Error in decoration provider"

LIMIT_PROBE = r"""
local case, out = os.getenv('F21_CASE'), os.getenv('F21_OUT')
vim.o.columns, vim.o.lines = 80, 24
vim.api.nvim_buf_set_lines(0, 0, -1, false, { 'a', 'b', 'c' })
local ns = vim.api.nvim_create_namespace('f21.limit')
local calls = 0
local function fail() calls = calls + 1; error('f21 boom') end
local function register()
  if case == 'win' then
    vim.api.nvim_set_decoration_provider(ns, { on_win = fail })
  elseif case == 'start_ok' then
    vim.api.nvim_set_decoration_provider(ns, { on_start = function() return true end, on_win = fail })
  elseif case == 'line' then
    vim.api.nvim_set_decoration_provider(ns, { on_win = function() return true end, on_line = fail })
  end
end
register()
for _ = 1, 20 do vim.cmd('redraw!') end
local first = calls
register()
for _ = 1, 20 do vim.cmd('redraw!') end
local f = assert(io.open(out, 'w'))
f:write(vim.json.encode({ first = first, total = calls }))
f:close()
vim.cmd('qa!')
"""

STORM_PROBE = r"""
local file, out = os.getenv('F21_FILE'), os.getenv('F21_OUT')
vim.o.columns, vim.o.lines = 120, 60
vim.cmd('edit ' .. vim.fn.fnameescape(file))
vim.treesitter.start(0, 'lua')
local M = require('vim.treesitter.highlighter')
local h = M.active[vim.api.nvim_get_current_buf()]
vim.cmd('normal! 200G')
for _ = 1, 50 do vim.cmd('redraw!') end
local f = assert(io.open(out, 'w'))
f:write(vim.json.encode({ active = h ~= nil }))
f:close()
vim.cmd('qa!')
"""


def oracle() -> Path:
    for var in ("OFFICIAL_NVIM", "NVIM_0126", "ORACLE_NVIM"):
        if os.environ.get(var):
            return Path(os.environ[var])
    return Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"


def run(binary: Path, env: dict[str, str], probe: str, td: Path, label: str,
        extra: dict[str, str]) -> tuple[dict, int, str]:
    work = td / label
    work.mkdir()
    script = work / "probe.lua"
    script.write_text(probe)
    out, log = work / "out.json", work / "nvim.log"
    env = dict(env, **extra, F21_OUT=str(out), NVIM_LOG_FILE=str(log),
               XDG_STATE_HOME=str(work / "state"))
    proc = subprocess.run([str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S",
                           str(script)], env=env, capture_output=True, timeout=60,
                          stdin=subprocess.DEVNULL)
    if not out.exists():
        raise SystemExit(f"{NAME}: FAIL {label}: probe wrote no result: "
                         f"{proc.stderr.decode(errors='replace')[-400:]}")
    text = "".join(p.read_text(errors="replace") for p in work.rglob("*.log"))
    return json.loads(out.read_text()), text.count(MARK), text


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("bin_pos", nargs="?")
    ap.add_argument("--bin", dest="bin_opt")
    args = ap.parse_args()
    rvim = Path(args.bin_opt or args.bin_pos or ROOT / "build/reovim/bin/nvim").resolve()
    ref = oracle()
    version = ""
    if ref.is_file():
        version = subprocess.run([str(ref), "--version"], env=lua_env(), capture_output=True,
                                 text=True, timeout=30).stdout
    if not version.startswith("NVIM v0.12.6"):
        print(f"{NAME}: FAIL: oracle {ref} is not NVIM v0.12.6 (set OFFICIAL_NVIM to the pinned "
              f"0.12.6 build); got {version.splitlines()[0] if version else 'nothing'}",
              file=sys.stderr)
        return 1
    base = dict(os.environ)
    base.setdefault("VIMRUNTIME", str(ROOT / "runtime"))
    ref_env = lua_env({k: v for k, v in os.environ.items() if k != "VIMRUNTIME"})
    failures: list[str] = []
    with tempfile.TemporaryDirectory() as d:
        td = Path(d)
        for case in ("win", "start_ok", "line"):
            want = run(ref, ref_env, LIMIT_PROBE, td, f"nvim-{case}", {"F21_CASE": case})[:2]
            got = run(rvim, lua_env(base), LIMIT_PROBE, td, f"lua-{case}", {"F21_CASE": case})[:2]
            if got != want:
                failures.append(f"{case}: rvim (calls, logs) {got} != nvim 0.12.6 {want}")
        src = td / "big.lua"
        src.write_text("".join(f"local function f{i}(x)\n  return x + {i}\nend\n" for i in range(1000)))
        storm = {"F21_FILE": str(src)}
        res, errors, _ = run(rvim, lua_env(base), STORM_PROBE, td, "storm", storm)
        if not res["active"]:
            failures.append(f"storm: vim.treesitter.start left highlighter.active[buf] empty: {res}")
        if errors:
            failures.append(f"storm: rvim logged {errors} provider errors in 50 redraws")
        _, ref_errors, _ = run(ref, ref_env, STORM_PROBE, td, "nvim-storm", storm)
        if ref_errors:
            failures.append(f"storm: oracle nvim 0.12.6 logged {ref_errors} provider errors")
    if failures:
        for f in failures:
            print(f"{NAME}: FAIL {f}", file=sys.stderr)
        return 1
    print(f"{NAME}: OK (error limit matches nvim 0.12.6 in 3 cases; storm 0 errors)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
