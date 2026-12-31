#!/usr/bin/env python3
"""nvim_win_set_config() between floats and splits: 'width' and 'height' count for a float that
becomes a split too (it was made 0 columns wide, 1 line high, or failed with E36).

Compared with the nvim 0.12.6 oracle after every step: layout, sizes, positions, configs, current
windows and window events, for each way to turn a float into a split and for seeded random chains of
conversions (float to split, split to float, moves between windows and tab pages).

    win_config_split_size_parity.py <editor binary>
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local api, out, seed, events = vim.api, {}, 211, {}
local function random(k) seed = (seed * 1103515245 + 12345) % 2147483648 return math.floor(seed / 65536) % k end
local function pick(t) return t[random(#t) + 1] end
local function flat(v) return (vim.inspect(v):gsub('%s+', '')) end
local function state()
  local tabs = {}
  for nr, tab in ipairs(api.nvim_list_tabpages()) do
    local wins = {}
    for _, win in ipairs(api.nvim_tabpage_list_wins(tab)) do
      wins[#wins + 1] = win .. (win == api.nvim_tabpage_get_win(tab) and '*' or '')
        .. flat({ api.nvim_win_get_width(win), api.nvim_win_get_height(win), api.nvim_win_get_position(win) })
        .. flat(api.nvim_win_get_config(win))
    end
    tabs[#tabs + 1] = flat(vim.fn.winlayout(nr)) .. ' ' .. table.concat(wins, ' ')
  end
  return table.concat(tabs, ' || ') .. ' previous=' .. vim.fn.win_getid(vim.fn.winnr('#'))
end
for _, event in ipairs({ 'WinEnter', 'WinLeave', 'WinNew', 'WinResized', 'WinClosed', 'TabEnter' }) do
  api.nvim_create_autocmd(event, { callback = function() events[#events + 1] = event end })
end
local function step(name, f, ...)
  events = {}
  local ok, message = pcall(f, ...)
  local before = state()
  vim.cmd('redraw')
  out[#out + 1] = table.concat({ name, ok and 'ok' or message:gsub('\n.*', ''), before, state(), table.concat(events, ',') }, ' | ')
end
local function reset(layout)
  vim.o.winminwidth, vim.o.winminheight = 1, 1
  vim.o.winheight, vim.o.winwidth = 1, 20
  vim.cmd('silent! tabonly! | silent! only!')
  for _, win in ipairs(api.nvim_list_wins()) do
    if api.nvim_win_get_config(win).relative ~= '' then pcall(api.nvim_win_close, win, true) end
  end
  vim.o.cmdheight = 1 -- a height that does not fit makes the command line higher
  pcall(vim.cmd, layout)
end
local layouts = { '', 'vsplit', 'split', 'vsplit|split', 'vsplit|set winfixwidth', 'split|set winfixheight', 'tab split|vsplit' }
for _, layout in ipairs(layouts) do
  for _, split in ipairs({ 'left', 'right', 'above', 'below' }) do
    for _, target in ipairs({ 'none', 'current', 'first', 'top' }) do
      for _, size in ipairs({ {}, { width = 20 }, { height = 5 }, { width = 30, height = 6 }, { width = 200, height = 100 } }) do
        reset(layout)
        local float = api.nvim_open_win(0, #out % 2 == 0, { relative = 'editor', row = 2, col = 3, width = 10, height = 4 })
        local config = vim.tbl_extend('error', { split = split }, size)
        config.win = ({ current = api.nvim_get_current_win(), first = vim.fn.win_getid(1, 1), top = -1 })[target]
        step(layout .. ' ' .. flat(config), api.nvim_win_set_config, float, config)
      end
    end
  end
end
for _ = 1, 60 do
  vim.o.equalalways, vim.o.splitright, vim.o.splitbelow = random(3) > 0, random(2) == 0, random(2) == 0
  vim.o.laststatus, vim.o.winbar = random(4), pick({ '', '', 'BAR' })
  reset(pick(layouts))
  pcall(vim.cmd, 'set winwidth=' .. pick({ 20, 5, 40 }) .. ' winheight=' .. pick({ 3, 8 }))
  pcall(vim.cmd, 'set winminwidth=' .. pick({ 1, 0, 5 }) .. ' winminheight=' .. pick({ 1, 0, 3 }))
  for _ = 1, 4 do
    local wins, kind, config = api.nvim_list_wins(), random(8), {}
    local win = random(3) == 0 and 0 or pick(wins)
    if random(3) > 0 then config.width = pick({ 1 + random(79), 20, 1, 200 }) end
    if random(3) > 0 then config.height = pick({ 1 + random(20), 5, 1, 100 }) end
    if kind == 0 then
      step('enter ' .. win, api.nvim_set_current_win, win)
    elseif kind == 1 then
      local float = { relative = 'editor', row = random(20), col = random(60), width = 1 + random(40), height = 1 + random(12) }
      step('open ' .. flat(float), api.nvim_open_win, 0, random(2) == 0, float)
    else
      if kind == 2 then
        config.relative, config.row, config.col = pick({ 'editor', 'win', 'cursor' }), random(10), random(30)
      elseif kind == 3 then
        config.style = 'minimal'
      elseif kind == 4 then
        config.vertical = random(2) == 0
      else
        config.split = pick({ 'left', 'right', 'above', 'below' })
        if random(2) == 0 then config.win = pick({ pick(wins), 0, -1 }) end
      end
      step(win .. ' ' .. flat(config), api.nvim_win_set_config, win, config)
    end
  end
end
vim.fn.writefile(out, 'out.txt')
vim.cmd('qa!')
"""


def steps(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory).resolve()
        (home / "steps.lua").write_text(SCRIPT, encoding="utf-8")
        command = [binary, "--clean", "-n", "--headless", "-i", "NONE", "-l", "steps.lua"]
        done = subprocess.run(
            command, cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120, check=False,
        )
        result = home / "out.txt"
        if done.returncode != 0 or not result.exists():
            return [f"exit status {done.returncode}: {done.stdout.decode('utf-8', 'replace')[-600:]}"]
        return result.read_text(encoding="utf-8").splitlines()


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    got, want = steps(Path(sys.argv[1]).resolve()), steps(Path(oracle_path()))
    wrong = [(number, a, b) for number, (a, b) in enumerate(zip(want, got), 1) if a != b]
    for number, a, b in wrong[:5]:
        print(f"FAIL step {number}\n  oracle {a}\n  got    {b}")
    if len(got) != len(want) or len(want) < 700:
        print(f"FAIL {len(got)} steps, the oracle has {len(want)}: {got[-1]}")
        return 1
    print(f"{len(want)} steps, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    raise SystemExit(main())
