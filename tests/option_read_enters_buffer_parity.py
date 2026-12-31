#!/usr/bin/env python3
"""Reading an option of another buffer leaves the same values and the same view as in nvim (#596).

nvim reads the option from inside the buffer. When no window shows it, an autocommand window enters it:
that fills in the options of a buffer that lost them with `:bdelete`, copies the global values when
'cpoptions' has "S", and scrolls the current window to its cursor when 'splitkeep' is "cursor". Each
buffer option is read here from a new buffer, since the first read can hide what the next would show.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
vim.cmd('set nomore hidden noswapfile belloff=all')
local out = io.open('out', 'wb')
local names = {}
for name, info in pairs(vim.api.nvim_get_all_options_info()) do
  if info.scope == 'buf' or info.global_local then
    names[#names + 1] = name
  end
end
table.sort(names)
local function read(name, buf)
  local ok, value = pcall(vim.api.nvim_get_option_value, name, { buf = buf })
  return vim.inspect(ok and value or { value })
end
local home = vim.api.nvim_get_current_buf()
local text = {}
for i = 1, 300 do
  text[i] = 'line ' .. i
end
vim.api.nvim_buf_set_lines(home, 0, -1, true, text)
local make = {}
function make.hidden(buf)
  vim.fn.bufload(buf)
end
function make.edited(buf)
  vim.cmd('buffer ' .. buf)
  vim.cmd('setlocal ts=3 tw=33 isk=a-z cink=0{ ff=dos ft=text com=:x')
  vim.cmd('buffer ' .. home)
end
function make.deleted(buf)
  make.edited(buf)
  vim.cmd('bdelete! ' .. buf)
end
function make.unloaded(buf)
  make.edited(buf)
  vim.cmd('bunload! ' .. buf)
end
function make.added() end
function make.help(buf)
  make.edited(buf)
  vim.bo[buf].buftype = 'help'
end
-- The autocommand window is made on its first use: that read always takes the long way.
vim.api.nvim_buf_call(vim.fn.bufadd('first'), function() end)
vim.cmd('setglobal ts=5 tw=44 isk=@,_ ff=unix com=:y')
local count = 0
for _, cpo in ipairs({ 'aABceFs', 'aABceF', 'aABceFS', 'aABceFsS' }) do
  for _, state in ipairs({ 'hidden', 'edited', 'deleted', 'unloaded', 'added', 'help' }) do
    for i, name in ipairs(names) do
      count = count + 1
      vim.o.cpo = 'aABceFs'
      local buf = vim.fn.bufadd('buffer' .. count)
      make[state](buf)
      vim.o.splitkeep = ({ 'cursor', 'screen', 'topline' })[i % 3 + 1]
      vim.fn.winrestview({ topline = 1, lnum = 1 })
      vim.cmd('redraw')
      vim.fn.cursor(200, 3)
      vim.o.cpo = cpo
      local values = { read(name, buf) }
      local view = vim.fn.winsaveview()
      values[#values + 1] = view.topline .. ',' .. view.lnum .. ',' .. view.col
      for _, other in ipairs({ 'tabstop', 'iskeyword', 'fileformat', 'comments', name }) do
        values[#values + 1] = read(other, buf)
      end
      values[#values + 1] = vim.inspect({ vim.fn.getbufvar(buf, '&tw'), vim.fn.getbufvar(buf, '&isk') })
      out:write(('%s %s %s: %s\n'):format(cpo, state, name, table.concat(values, ' ')))
      vim.cmd('silent! bwipeout! ' .. buf)
    end
  end
end
out:close()
vim.cmd('qall!')
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as home:
        script = Path(home, "script.lua")
        script.write_text(SCRIPT)
        command = [str(binary), "--clean", "--headless", "-i", "NONE", "-S", str(script)]
        done = subprocess.run(
            command, cwd=home, env=editor_env(binary, home), capture_output=True, timeout=300, check=False
        )
        out = Path(home, "out")
        assert done.returncode == 0 and out.exists(), (binary, done.returncode, done.stderr[-1500:])
        return out.read_text(errors="surrogateescape").replace(home, "HOME").splitlines()


def main() -> None:
    got, want = run(Path(sys.argv[1]).resolve()), run(oracle_path())
    assert len(got) == len(want) > 1000, (len(got), len(want))
    wrong = [(a, b) for a, b in zip(got, want) if a != b]
    for a, b in wrong[:6]:
        print(f"rvim {ascii(a)[:400]}\nnvim {ascii(b)[:400]}")
    assert not wrong, f"{len(wrong)} of {len(want)} option reads differ from nvim"
    print(f"option_read_enters_buffer_parity: ok ({len(want)} reads as nvim)")


if __name__ == "__main__":
    main()
