#!/usr/bin/env python3
"""gg and G in a treesitter buffer with many embedded regions cost the same at every size after an edit (#562).

After an edit only the regions on screen are parsed again. Every jump then tells the highlighter that
almost the whole buffer changed, and dropping the cached rows must cost what is cached, not one step per
line of the buffer. Counted in retired instructions, so the load of the machine does not matter; the
highlights after the jumps are compared with nvim.

usage: treesitter_jump_after_edit_cost.py <binary>
"""

import os
import sys
import tempfile
from pathlib import Path

import _work_meter
from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SMALL, LARGE = 8000, 128000

SETUP = """
vim.o.lines = 24
vim.g._ts_force_sync_parsing = true
vim.opt.runtimepath:append(vim.env.PARSER_RTP)
local lines = {}
-- as many regions on the first screen as on the last one: each new tree then has an old one to compare with
for i = 1, %d, 8 do
  vim.list_extend(lines, {
    'local function f' .. i .. '(a, b)', '  if a == ' .. i .. ' then', '    vim.cmd([[ echo "x" | let g:a = ' .. i .. ' ]])',
    '    return { a = 1 }', '  end', '', '  for k, v in pairs(b) do print(k .. v, #b) end', 'end',
  })
end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.treesitter.start(0, 'lua')
vim.treesitter.get_parser():parse(true)
vim.cmd('redraw')
vim.api.nvim_buf_set_text(0, 0, 0, 0, 0, { ' ' })
vim.treesitter.get_parser():parse()
function _G.jumps(n)
  for i = 1, n do
    vim.cmd(i %% 2 == 1 and 'normal! gg' or 'normal! G')
    vim.cmd('redraw')
  end
end
_G.jumps(4)
"""
STEP = """
_G.jumps(20)
local seen, order, count = {}, {}, 0 -- attributes are numbered in the order they appear
for _, key in ipairs({ 'gg', 'G' }) do
  vim.cmd('normal! ' .. key)
  vim.cmd('redraw')
  for row = 1, vim.o.lines - 2 do
    for col = 1, 40, 3 do
      local attr = vim.fn.screenattr(row, col)
      if not order[attr] then
        count = count + 1
        order[attr] = count
      end
      seen[#seen + 1] = order[attr] .. vim.fn.screenstring(row, col)
    end
  end
  local top = vim.fn.line('w0') - 1
  for _, c in ipairs(vim.treesitter.get_captures_at_pos(0, top + 1, 14)) do seen[#seen + 1] = c.lang .. c.capture end
end
return table.concat(seen, ' ')
"""


def work(binary: Path, size: int) -> tuple[int, str]:
    with tempfile.TemporaryDirectory(prefix="ts-jump-") as home:
        env = editor_env(binary, home, PARSER_RTP=str(ORACLE.parent.parent / "lib/nvim"))
        return _work_meter.lua_work(binary, env, SETUP % size, STEP, ui=80)


def main() -> None:
    if not _work_meter.available():
        print("SKIP: retired instructions are only counted on macOS")
        return
    binary = Path(sys.argv[1]).resolve()
    small, _ = work(binary, SMALL)
    large, shown = work(binary, LARGE)
    _, expected = work(ORACLE, LARGE)
    if shown != expected:
        raise SystemExit(f"FAIL: other screen than nvim\n nvim {expected[:300]}\n rvim {shown[:300]}")
    ratio = large / small
    if ratio > 1.5:
        raise SystemExit(f"FAIL: jumps after an edit cost {ratio:.1f}x at {LARGE} lines compared with {SMALL}")
    print(f"PASS: jumps after an edit cost {ratio:.2f}x at {LARGE} lines compared with {SMALL}")


if __name__ == "__main__":
    main()
