"""`:uniq` with every flag gives nvim 0.12.6's lines, marks and undo, for not more than 1.3 times its work.

Deleting a line from a block moved the slots of the lines below it one at a time, and every key was
copied twice: 3.2 times nvim on 200000 equal lines (#250).

Usage: uniq_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim
from _work_meter import available, lua_work

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
LIMIT = 1.3
PROBE = r"""
math.randomseed(250)
local function rnd(n) return math.random(0, n - 1) end
local pieces = { '', 'a', 'A', 'a', 'b', 'a b', 'a c', 'b b', 'B b', '\xc3\xa9', '\xc3\x89', 'e', 'a1x', 'a1y', 'a2x', ('w '):rep(300), ('w '):rep(300) .. 'x' }
local commands = {
  'uniq', 'uniq!', 'uniq u', 'uniq i', 'uniq! i', 'uniq i u', 'uniq l', 'uniq /a/', 'uniq! /a/', 'uniq /[0-9]/ r', 'uniq! r /[a-z]/',
  'uniq u r /b/', 'uniq i /a/', '2,$uniq', '2,5uniq!', '3uniq', 'uniq x', 'uniq /a', 'uniq //', 'uniq! u',
}
local out = {}
for case = 1, 6000 do
  vim.cmd('silent! enew! | set noswapfile undolevels=100')
  local lines, kinds = {}, 1 + rnd(#pieces)
  for i = 1, 1 + rnd(14) do lines[i] = pieces[1 + rnd(kinds)] end
  if case % 50 == 0 then for i = 1, 900 do lines[i] = pieces[1 + rnd(kinds)] end end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.cmd('let &undolevels = &undolevels')
  vim.fn.cursor(1 + rnd(#lines), 1)
  vim.fn.setpos("'m", { 0, 1 + rnd(#lines), 1, 0 })
  vim.fn.setreg('/', 'a')
  local command = commands[1 + rnd(#commands)]
  local _, message = pcall(vim.fn.execute, command, 'silent')
  local after = vim.api.nvim_buf_get_lines(0, 0, -1, false)
  local state = { command, message, vim.fn.getpos('.'), vim.fn.getpos("'m"), #after, vim.fn.line2byte('$'), vim.bo.modified }
  vim.cmd('silent! undo')
  state[#state + 1] = vim.deep_equal(vim.api.nvim_buf_get_lines(0, 0, -1, false), lines)
  out[case] = vim.inspect(state, { newline = ' ', indent = '' }) .. vim.fn.sha256(table.concat(after, '\n'))
end
vim.fn.writefile(vim.tbl_map(function(l) return (l:gsub('\n', '~')) end, out), vim.env.PARITY_OUT)
vim.cmd('qa!')
"""
SETUP = """
local t = {} for i = 1, 60000 do t[i] = %s end
vim.api.nvim_buf_set_lines(0, 0, -1, false, t)
"""
COSTS = {
    "equal lines": ("'a'", "uniq"),
    "runs of three": ("'a' .. math.floor(i / 3)", "uniq"),
    "runs of three, duplicates only": ("'a' .. math.floor(i / 3)", "uniq!"),
    "runs of three, unique only": ("'a' .. math.floor(i / 3)", "uniq u"),
    "long lines": ("('word '):rep(20) .. math.floor(i / 3)", "uniq"),
    "no equal lines": ("'a' .. i", "uniq"),
    ":g/pattern/d": ("'a' .. i", "g/[02468]$/d _"),
}


def run(binary: Path, tmp: Path, tag: str) -> list[str]:
    probe = tmp / "probe.lua"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-l", str(probe)],
        env=editor_env(binary, tmp, PARITY_OUT=str(out)),
        cwd=tmp, timeout=200, check=False, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    failed = False
    with tempfile.TemporaryDirectory(prefix="parity-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim")
        bad = [(g, w) for g, w in zip(got, want) if g != w]
        for g, w in bad[:5]:
            print(f"FAIL\n  rvi:  {g[:400]}\n  nvim: {w[:400]}")
        print(f"uniq_parity: {len(want) - len(bad)}/{len(want)} answers match")
        if not available():
            print("uniq_parity: the work is not compared, this machine counts no instructions for a process")
        failed = bool(bad) or len(got) != len(want)
        for name, (line, command) in (COSTS if available() else {}).items():
            nvim, ours = (
                min(lua_work(b, editor_env(b, tmp), SETUP % line, f"vim.cmd('silent! {command}') return 1")[0] for _ in range(2))
                for b in (ORACLE, rvi)
            )
            print(f"{name}: {ours / nvim:.2f}x")
            failed |= ours > nvim * LIMIT
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
