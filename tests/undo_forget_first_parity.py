#!/usr/bin/env python3
"""`:undo!` that forgets the first step of a buffer while another step from the same text stays.

The buffer has no first step then, and the change after that begins the tree in the middle. When
'undolevels' then drops steps, nvim 0.12.6 frees the first step and goes on with it (it ends with
signal 11), so there is no answer to compare with. The editor made a step the next and the alternate
of itself and ended with signal 10 in undotree(). Now a pseudo-random walk makes changes, forgets,
goes back and lowers 'undolevels'. It has to end; each change can be undone and redone, and with one
undo level it is in the tree (with more levels nvim can show a part of the tree only, and so do we).
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = r"""
local out, seed = {}, 1
local function random(n)
  seed = (seed * 1103515245 + 12345) % 2147483648
  return math.floor(seed / 65536) % n + 1
end
local function text() return table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\n') end
local function steps(entries)
  local n = 0
  for _, e in ipairs(entries) do n = n + 1 + (e.alt and steps(e.alt) or 0) end
  return n
end
local function has(entries, seq)
  for _, e in ipairs(entries) do if e.seq == seq or (e.alt and has(e.alt, seq)) then return true end end
  return false
end
local count, log = 0, {}
local function change()
  count = count + 1
  local before, levels = text(), vim.bo.undolevels
  vim.cmd('normal! ' .. ({ 'A', 'o', 'O' })[random(3)] .. count)
  local after, tree = text(), vim.fn.undotree()
  if levels == 1 and not has(tree.entries, tree.seq_cur) then out[#out + 1] = 'the tree lost the change: ' .. table.concat(log, ', ') end
  if levels < 1 then return 'change' end
  vim.cmd('silent undo')
  if text() ~= before then out[#out + 1] = 'undo gives another text: ' .. table.concat(log, ', ') end
  vim.cmd('silent redo')
  if text() ~= after then out[#out + 1] = 'redo gives another text: ' .. table.concat(log, ', ') end
  if random(2) == 1 then vim.cmd('silent undo') end
  return 'change'
end
local function run(command) return function() pcall(vim.cmd, 'silent ' .. command) return command end end
local actions = { change, change, change, run('undo'), run('undo'), run('redo'), run('undo! 0'), run('undo! 0'), run('undo!'),
  run('earlier 2'), run('later 3'), run('undo 0'), run('undo 1'), run('earlier 9'), run('later 9') }
for round = 1, 400 do
  vim.cmd('enew!')
  log = { 'round ' .. round }
  for _ = 1, 40 do
    if random(8) == 1 then
      vim.bo.undolevels = ({ 0, 1, 2, 1000, -1 })[random(5)]
      log[#log + 1] = 'levels ' .. vim.bo.undolevels
    end
    log[#log + 1] = actions[random(#actions)]()
    local n = steps(vim.fn.undotree().entries)
    if n > count then out[#out + 1] = n .. ' steps: ' .. table.concat(log, ', ') end
  end
end
out[#out + 1] = 'end, ' .. count .. ' changes'
vim.fn.writefile(out, 'out')
vim.cmd('qa!')
"""


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    with tempfile.TemporaryDirectory(prefix="undo-forget-") as temporary:
        work = Path(temporary).resolve()
        (work / "home").mkdir()
        (work / "s.lua").write_text(SCRIPT)
        command = [str(binary), "--clean", "-n", "--headless", "-i", "NONE", "-S", "s.lua"]
        done = subprocess.run(command, cwd=work, env=editor_env(binary, work / "home"), stdin=subprocess.DEVNULL, capture_output=True, timeout=120, check=False)
        lines = (work / "out").read_text().splitlines() if (work / "out").exists() else []
    if done.returncode != 0 or len(lines) != 1:
        print(f"FAIL: exit {done.returncode}, {len(lines)} lines; {done.stderr.decode(errors='replace')[-300:]}")
        for line in lines[:4]:
            print(f"  {line[:600]}")
        return 1
    print(f"ok: {lines[0]}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
