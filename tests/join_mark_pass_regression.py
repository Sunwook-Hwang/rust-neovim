#!/usr/bin/env python3
"""RS-041: a join moves the marks of all joined lines in one pass over the mark tables.

Part 1 (parity): `:%j`, `{count}J`, `gJ`, `'fo'+=j` comment joins and 'joinspaces' on a buffer
with named, file, jumplist, changelist and other-window marks; every mark, the jumplist, the
changelist and the text must match official nvim.

Part 1 reads the oracle from ORACLE_NVIM (or NVIM_0126, OFFICIAL_NVIM, then `nvim` in PATH) and
fails unless it is Neovim v0.12.6.

Part 2 (cost): rvim alone, so the bound does not depend on the oracle's build. `:%j` on 40k lines
with full jumplists in seven windows and a full changelist, against the same join with empty mark
tables. Before RS-041 every joined line walked all those tables; now the walk runs once, so the
full/empty ratio of retired instructions (macOS) must stay at most MAX_FULL_EMPTY (now 1.00, 1.5 with a walk per line).

usage: join_mark_pass_regression.py [--bin BIN | BIN]
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from _editor_env import editor_env, oracle_path
from _work_meter import available, lua_work

# mode: Lua startup (NVIM_APPNAME=nvim); the probes use `lua` in both engines.
SETUP = r"""
local function fill(n, f) local t = {} for i = 1, n do t[i] = f(i) end return t end
vim.api.nvim_buf_set_lines(0, 0, -1, false, fill(400, function(i)
  if i % 7 == 0 then return '-- note ' .. i .. '.' end
  if i % 5 == 0 then return '   word ' .. i .. '!' end
  return 'line ' .. i .. ' text'
end))
for i = 1, 26 do vim.api.nvim_buf_set_mark(0, string.char(96 + i), i * 13, (i * 3) % 9, {}) end
vim.cmd('normal! 30GmA') vim.cmd('normal! 211G4|mB')
for i = 1, 60 do vim.cmd('normal! ' .. (i * 6) .. 'G') vim.cmd("normal! m'") end
for i = 1, 40 do vim.api.nvim_buf_set_text(0, i * 9, 0, i * 9, 0, {'x'}) end
vim.cmd('split') vim.api.nvim_win_set_cursor(0, {150, 3}) vim.cmd('wincmd p')
"""

DUMP = r"""
local r = {text = vim.api.nvim_buf_get_lines(0, 0, -1, false), marks = {}}
for i = 1, 26 do r.marks[i] = vim.api.nvim_buf_get_mark(0, string.char(96 + i)) end
r.A = vim.api.nvim_buf_get_mark(0, 'A') r.B = vim.api.nvim_buf_get_mark(0, 'B')
r.jumps = vim.tbl_map(function(j) return {j.lnum, j.col} end, vim.fn.getjumplist()[1])
r.changes = vim.tbl_map(function(j) return {j.lnum, j.col} end, vim.fn.getchangelist()[1])
r.other = vim.api.nvim_win_get_cursor(vim.fn.win_getid(2))
r.cursor = vim.api.nvim_win_get_cursor(0)
local f = assert(io.open(os.getenv('OUT'), 'w')) f:write(vim.json.encode(r)) f:close()
"""

CASES = {
    "all": "%join",
    "count": "normal! 20G40J",
    "gJ": "normal! 100G25gJ",
    "comments": "set formatoptions+=j | normal! 1G300J",
    "joinspaces": "set joinspaces | normal! 50G60J",
}

COST_LINES = r"""
local n = 40000
local t = {} for i = 1, n do t[i] = 'w' .. i end
vim.api.nvim_buf_set_lines(0, 0, -1, false, t)
"""

COST_MARKS = r"""
for i = 1, 100 do vim.api.nvim_win_set_cursor(0, {i * 350, 0}) vim.cmd("normal! m'") end
for i = 1, 100 do vim.api.nvim_buf_set_text(0, i * 390, 0, i * 390, 0, {'y'}) end
"""

COST_WINDOWS = r"""
for _ = 1, 6 do vim.cmd('split') end
vim.cmd('wincmd t')
"""
JOIN = "vim.cmd('%join') return vim.api.nvim_buf_line_count(0)"

COST_FULL = COST_LINES + COST_MARKS + COST_WINDOWS
COST_EMPTY = COST_LINES + COST_WINDOWS
MAX_FULL_EMPTY = 1.25


def run(binary: str, td: Path, tag: str, lua: str) -> str:
    out = td / f"{tag}.out"
    probe = td / f"{tag}.lua"
    probe.write_text(lua)
    env = editor_env(binary, NVIM_APPNAME="nvim", OUT=str(out), XDG_STATE_HOME=str(td / "state"))
    proc = subprocess.run(
        [binary, "--clean", "--headless", "-i", "NONE", "-c", f"luafile {probe}", "-c", "qa!"],
        env=env, cwd=td, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120,
    )
    if not out.is_file():
        raise SystemExit(f"FAIL: {tag} wrote no result (rc={proc.returncode})\n{proc.stderr[-2000:]}")
    return out.read_text()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("binary", nargs="?")
    ap.add_argument("--bin")
    a = ap.parse_args()
    rvi = str(Path(a.bin or a.binary or os.environ.get("RVIM_BIN") or "build/reovim/bin/nvim").resolve())
    ref = (os.environ.get("ORACLE_NVIM") or os.environ.get("NVIM_0126")
           or os.environ.get("OFFICIAL_NVIM") or oracle_path())
    if not ref:
        print("FAIL: Neovim v0.12.6 oracle not found (set ORACLE_NVIM)", file=sys.stderr)
        return 1
    version = subprocess.check_output([ref, "--version"], text=True).splitlines()[0]
    if version != "NVIM v0.12.6":
        print(f"FAIL: set ORACLE_NVIM to Neovim v0.12.6 (got {version} from {ref})", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="rs041-") as d:
        td = Path(d)
        for name, cmd in CASES.items():
            lua = SETUP + f"\nvim.cmd({json.dumps(cmd)})\n" + DUMP
            got = json.loads(run(rvi, td, f"rvi-{name}", lua))
            want = json.loads(run(ref, td, f"nvim-{name}", lua))
            for key in want:
                if got.get(key) != want[key]:
                    print(f"FAIL: {name}: {key} differs from nvim\n rvi:  {got.get(key)}\n nvim: {want[key]}",
                          file=sys.stderr)
                    return 1
    if not available():
        print(f"join_mark_pass_regression: parity {len(CASES)} cases ok; SKIP cost: no instruction counter here")
        return 0
    (full, left), (empty, _) = (lua_work(rvi, editor_env(rvi), setup, JOIN) for setup in (COST_FULL, COST_EMPTY))
    assert left == 1, f"{left} lines after :%j"
    ratio = full / empty
    print(f"join_mark_pass_regression: parity {len(CASES)} cases ok vs nvim 0.12.6; :%j 40k rvim "
          f"full marks {full / 1e6:.0f}M, empty {empty / 1e6:.0f}M instructions, full/empty {ratio:.2f}")
    if ratio > MAX_FULL_EMPTY:
        print(f"FAIL: :%j with full mark tables costs {ratio:.2f}x of empty tables "
              f"(want <= {MAX_FULL_EMPTY}x; a per-line mark walk is back?)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
