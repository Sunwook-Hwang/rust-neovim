#!/usr/bin/env python3
"""A call with a text of a megabyte takes no longer than in nvim 0.12.6, and an idle editor does not keep what it freed.

The counts of instructions do not see it: freed memory went back to the system at once, and the pages of the next text
were asked for and cleared again, which took four times as long as its copy. `setreg()`, `repeat()`, `join()`, `getreg()`,
`getline()` and a call of a Vimscript function took 1.3 to 2.3 times as long as in nvim, with fewer instructions.

Time is measured in both editors in turn, the best of many loops. A row fails when it is above its limit in every round,
so that a loaded machine does not decide. Then a big file and a big List are made and dropped: an editor that waits must
be back near the memory of its start.

Usage: long_text_time_parity.py [BINARY]; the time part needs an optimized binary.
"""
from __future__ import annotations

import json
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path
from _same_answers import _watched

ROOT = Path(__file__).resolve().parents[1]
ROUNDS = 5
LIMIT = 1.1  # of nvim's time
TIMES = r"""
local f, a, rows, out = vim.fn, vim.api, {}, {}
vim.cmd('func! Take(s)\nreturn 1\nendfunc')
vim.cmd('set noswapfile undolevels=-1')
local S = ('x'):rep(1000000)
local path = f.tempname()
local file = io.open(path, 'w') file:write(S) file:close()
f.setreg('a', { S })
f.setreg('l', { S, S, S })
a.nvim_buf_set_lines(0, 0, -1, true, { S })
vim.g.s = S
local function row(name, call) rows[#rows + 1] = { name, call } end
row('setreg() of a list', function() f.setreg('a', { S }) end)
row('setreg()', function() f.setreg('b', S) end)
row('getreg()', function() f.getreg('a') end)
row('getreg() of three lines', function() f.getreg('l') end)
row('getreg() as a list', function() f.getreg('a', 1, 1) end)
row('repeat()', function() f['repeat'](S, 2) end)
row('join()', function() f.join({ S, S }, ',') end)
row('a Vimscript function', function() f.Take(S) end)
row('getline()', function() f.getline(1) end)
row('getline() as a list', function() f.getline(1, 1) end)
row('strpart()', function() f.strpart(S, 1) end)
row('substitute()', function() f.substitute(S, '^x', 'y', '') end)
row('printf()', function() f.printf('%s!', S) end)
row('trim()', function() f.trim(S) end)
row('readfile()', function() f.readfile(path) end)
row('readblob()', function() f.readblob(path) end)
row('nvim_buf_set_lines()', function() a.nvim_buf_set_lines(0, 0, -1, true, { S }) end)
row('vim.g', function() vim.g.s = S end)
row('nvim_eval()', function() a.nvim_eval('g:s') end)
row('let', function() a.nvim_exec2('let g:t = g:s . "x"', {}) end)
for _, one in ipairs(rows) do
  local least = math.huge
  one[2]()
  for _ = 1, 25 do
    local start = vim.uv.hrtime()
    for _ = 1, 4 do one[2]() end
    least = math.min(least, vim.uv.hrtime() - start)
  end
  out[#out + 1] = { one[1], least / 4000 }
end
"""
MEMORY = r"""
local f, out = vim.fn, {}
local function used()
  collectgarbage() collectgarbage()
  vim.cmd('sleep 50m')
  local rollup = io.open('/proc/self/smaps_rollup')
  if rollup then return tonumber(rollup:read('*a'):match('Private_Dirty:%s+(%d+)')) / 1024 end
  local said = f.system({ '/usr/bin/footprint', '-p', tostring(f.getpid()), '-f', 'bytes' })
  return tonumber(said:match('Footprint: (%d+)')) / 1048576
end
used()
out.start = used()
vim.cmd('let g:l = map(range(300000), "v:val . \\"some text\\"")')
out.list = used()
vim.cmd('unlet g:l')
out.dropped = used()
local path = f.tempname()
f.writefile(f['repeat']({ ('some code line '):rep(4) }, 300000), path)
vim.cmd('silent edit ' .. path .. ' | silent %s/code/cod/ | silent bwipeout!')
for i = 1, 60 do f.setreg('a', { ('x'):rep(i * 50000) }) end
f.setreg('a', '')
out.wiped = used()
"""
WRITE = "local file = io.open('out', 'w') file:write(vim.json.encode(out)) file:close()\n"


def ask(binary: Path, script: str):
    with tempfile.TemporaryDirectory(prefix="long-text-") as temporary:
        work = Path(temporary).resolve()
        (work / "home").mkdir()
        (work / "s.lua").write_text(script + WRITE)
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-c", "luafile s.lua", "-c", "qa!"]
        _, said = _watched(command, 120, cwd=work, env=editor_env(binary, work / "home"))
        if not (work / "out").exists():
            raise RuntimeError(f"the script fails in {binary}: {said.decode(errors='replace')[-600:]}")
        return json.loads((work / "out").read_text())


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    failed = False
    memory = ask(binary, MEMORY)
    print("MB used: " + ", ".join(f"{name} {memory[name]:.1f}" for name in ("start", "list", "dropped", "wiped")))
    for name, most in (("dropped", 6), ("wiped", 10)):
        kept = memory[name] - memory["start"]
        if kept > most:
            print(f"FAIL {name}: an idle editor keeps {kept:.1f} MB that it freed, at most {most}")
            failed = True
    oracle = oracle_path()
    if oracle is None:
        print("SKIP the time part: nvim 0.12.6 is not available")
        return int(failed)
    best: dict[str, tuple[float, float, float]] = {}
    for _ in range(ROUNDS):
        for (name, theirs), (_, ours) in zip(ask(oracle, TIMES), ask(binary, TIMES), strict=True):
            best[name] = min(best.get(name, (float("inf"), 0, 0)), (ours / theirs, ours, theirs))
        if all(ratio <= LIMIT for ratio, _, _ in best.values()):
            break
    for name, (ratio, ours, theirs) in best.items():
        failed |= ratio > LIMIT
        print(f"{'FAIL' if ratio > LIMIT else 'ok'} {name}: {ours:.0f} us, nvim {theirs:.0f} us = {ratio:.2f}x")
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
