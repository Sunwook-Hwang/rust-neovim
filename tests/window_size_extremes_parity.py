#!/usr/bin/env python3
"""A window size of 2147483647 means "all the room there is", like any other size beyond the screen.

Adding a separator or status line to the wanted size overflowed: `:set winheight=2147483647` with two
windows gave a window 2147483647 lines high, and the next redraw ran out of time or memory (nvim 0.12.6
does the same; a debug build stopped at the addition). So nvim's answer for 2147483000, which it cuts to
the screen, is the expected answer for 2147483647 and 2147483646 here; nvim itself is only asked for
2147483000. Ordinary and other large sizes are compared as they are.
"""
from __future__ import annotations

import difflib
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env  # noqa: E402
from defaults_harness import resolve_binary  # noqa: E402

ORACLE = os.environ.get("ORACLE_NVIM") or os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
CUT_BY_NVIM = 2147483000

PROBE = r"""
local out = assert(io.open(vim.env.OUT, 'w'))
local layouts = {
  { 'columns', 'vsplit', 'vsplit' },
  { 'mixed', 'split', 'vsplit' },
  { 'rows', 'split' },
}
local settings = {
  'laststatus=2',
  'laststatus=3 cmdheight=0',
  'winbar=x noequalalways',
  'winminheight=0 winminwidth=0',
  'showtabline=2 winfixheight winfixwidth',
}
local function keys(count, key) vim.cmd('normal! ' .. count .. vim.keycode(key)) end
local last = function() return vim.fn.win_getid(vim.fn.winnr('$')) end
local actions = {
  { 'winheight', function(n) vim.cmd('set winheight=' .. n) end },
  { 'winwidth', function(n) vim.cmd('set winwidth=' .. n) end },
  { 'winheight, next window', function(n) vim.cmd('set winheight=' .. n .. ' | wincmd w') end },
  { 'winwidth, next window', function(n) vim.cmd('set winwidth=' .. n .. ' | wincmd w') end },
  { 'winheight, split', function(n) vim.cmd('set winheight=' .. n .. ' | split') end },
  { 'winwidth, vsplit', function(n) vim.cmd('set winwidth=' .. n .. ' | vsplit') end },
  { 'winheight, close', function(n) vim.cmd('set winheight=' .. n .. ' | new | close') end },
  { 'winheight, equal', function(n) vim.cmd('set splitkeep=screen winheight=' .. n .. ' | split | wincmd =') end },
  { 'winheight, tab', function(n) vim.cmd('tabnew | set winheight=' .. n .. ' | tabprevious | split | tabnext') end },
  { 'winminheight', function(n) vim.cmd('set winminheight=' .. n) end },
  { 'winminwidth', function(n) vim.cmd('set winminwidth=' .. n) end },
  { 'cmdheight', function(n) vim.cmd('set cmdheight=' .. n) end },
  { 'resize', function(n) vim.cmd('resize ' .. n) end },
  { 'vertical resize', function(n) vim.cmd('vertical resize ' .. n) end },
  { '2resize', function(n) vim.cmd('2resize ' .. n) end },
  { 'CTRL-W _', function(n) keys(n, '<C-w>_') end },
  { 'CTRL-W |', function(n) keys(n, '<C-w>|') end },
  { 'nvim_win_set_height', function(n) vim.api.nvim_win_set_height(0, n) end },
  { 'nvim_win_set_width', function(n) vim.api.nvim_win_set_width(0, n) end },
  { 'nvim_win_set_height last', function(n) vim.api.nvim_win_set_height(last(), n) end },
  { 'nvim_win_set_width last', function(n) vim.api.nvim_win_set_width(last(), n) end },
  { 'split below', function(n) vim.api.nvim_open_win(0, true, { split = 'below', height = n }) end },
  { 'split right', function(n) vim.api.nvim_open_win(0, true, { split = 'right', width = n }) end },
  { 'float height', function(n)
    vim.api.nvim_open_win(0, true, { relative = 'editor', row = 1, col = 1, height = n, width = 5 })
  end },
  { 'separator', function(n) vim.fn.win_move_separator(vim.fn.winnr(), n) end },
  { 'statusline', function(n) vim.fn.win_move_statusline(vim.fn.winnr(), n) end },
  { 'helpheight, previewheight', function(n) vim.cmd('set helpheight=' .. n .. ' previewheight=' .. n .. ' | pedit x') end },
  { 'copen', function(n) vim.cmd('copen ' .. n) end },
}
local function run(label, n, action, layout, setting)
  vim.cmd('silent! tabnew | silent! tabonly! | set all& cmdheight=1 | silent! only! | %bwipe!')
  vim.cmd('set nomore noswapfile hidden lines=24 columns=80 winheight=1 winwidth=1 ' .. setting)
  for i = 2, #layout do pcall(vim.cmd, layout[i]) end
  local ok, err = pcall(action[2], n)
  pcall(vim.cmd, 'redraw')
  local wins = {}
  for _, w in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    local p = vim.fn.win_screenpos(w)
    wins[#wins + 1] = ('%d,%d %dx%d'):format(p[1], p[2], vim.fn.winheight(w), vim.fn.winwidth(w))
  end
  local message = ok and 'ok' or tostring(err):gsub('\n.*', ''):gsub('%d%d%d%d%d%d%d%d%d%d', '<n>')
  out:write(table.concat({ label, action[1], layout[1], setting, table.concat(wins, ' | '),
    vim.o.winminheight, vim.o.winminwidth, vim.o.cmdheight, message }, ' ; ') .. '\n')
  out:flush()
end
for _, n in ipairs({ 'largest', 'largest - 1', 1073741824, 65536, 100, 5, 1, 0 }) do
  local value = n == 'largest' and tonumber(vim.env.LARGEST) or n == 'largest - 1' and tonumber(vim.env.LARGEST) - 1 or n
  for _, action in ipairs(actions) do
    for _, layout in ipairs(layouts) do
      for _, setting in ipairs(settings) do run(n, value, action, layout, setting) end
    end
  end
end
out:write('done\n')
out:close()
vim.cmd('qa!')
"""


def answers(binary: str, scratch: Path, name: str, largest: int) -> list[str]:
    script, out = scratch / "probe.lua", scratch / name
    script.write_text(PROBE)
    env = editor_env(binary, OUT=str(out), LARGEST=str(largest))
    try:
        run = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-i", "NONE", "-S", str(script)],
            env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=300,
        )
        end = f"exit code {run.returncode}: {run.stderr[-600:]}"
    except subprocess.TimeoutExpired:
        end = "no end after 300 s"
    lines = out.read_text().splitlines() if out.exists() else []
    if not lines or lines[-1] != "done":
        lines.append(f"stopped here, {end}")
    return lines


def main() -> int:
    binary = str(resolve_binary(sys.argv))
    if not Path(ORACLE).exists():
        print("SKIP: official nvim not found")
        return 0
    largest = CUT_BY_NVIM if os.path.samefile(binary, ORACLE) else 2147483647
    with tempfile.TemporaryDirectory(prefix="winsize-") as tmp:
        got = answers(binary, Path(tmp), "got", largest)
        want = answers(ORACLE, Path(tmp), "want", CUT_BY_NVIM)
    if got != want:
        diff = [l for l in difflib.unified_diff(want, got, "nvim", "rvim", n=0, lineterm="") if l[0] in "+-"]
        print("\n".join(line[:300] for line in diff[:24]))
        print(f"FAIL: {len(diff)} differing lines")
        return 1
    print(f"window sizes up to 2147483647: {len(got) - 1} layouts identical to nvim")
    return 0


if __name__ == "__main__":
    sys.exit(main())
