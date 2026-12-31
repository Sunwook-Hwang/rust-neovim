#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for the cursor and the screen around lines hidden by 'conceal_lines'.

With 'concealcursor' the cursor can sit on a line that takes no screen row. The row where a UI shows
the cursor, and the text of the whole screen, are compared after every key: edits on and around the
hidden lines, moves, scrolls, undo, folds, 'number' and a seeded mix, for several layouts and options.
The oracle starts each editor with a UI attached, because only a waiting editor draws the cursor.

usage: conceal_lines_cursor_row_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path

DRIVER = r"""
local fn = vim.fn
-- The pty answers no terminal query, so 'background' is set: asking for it ends in an E1568 prompt.
local job = fn.jobstart({ vim.env.EDITOR_UNDER_TEST, '--clean', '-n', '-i', 'NONE', '--cmd',
                          'set background=dark', '--listen', './child.sock' },
  { pty = true, width = 40, height = 12, env = { TERM = 'xterm-256color' } })
local chan
assert(vim.wait(60000, function()
  local ok, id = pcall(fn.sockconnect, 'pipe', './child.sock', { rpc = true })
  chan = ok and id > 0 and id
  return chan and #vim.rpcrequest(chan, 'nvim_list_uis') > 0
end, 50), 'the editor did not start')
local function call(method, ...)
  local ok, result = pcall(vim.rpcrequest, chan, method, ...)
  return ok and result or error(method .. ': ' .. vim.inspect(result))
end
local START = [[
local lines, marks, options, width = ...
vim.cmd('enew! | set conceallevel=2 concealcursor=n noshowcmd noruler nowrap nonumber norelativenumber')
vim.cmd('set nocursorline scrolloff=0 foldmethod=manual | silent! normal! zE')
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.cmd('set ' .. options)
for _, m in ipairs(marks) do
  local opts = { end_row = m[2], conceal_lines = '' }
  if m[3] then opts.virt_lines = { { { 'virtual' } } } end
  vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('t'), m[1], 0, opts)
end
vim.cmd('silent! normal! gg')
vim.g.keys_done = 0
vim.keymap.set({ 'n', 'x', 'i', 'o' }, '<F12>', '<Cmd>let g:keys_done += 1<CR>')
]]
local STATE = [[
local rows = { vim.fn.screenrow(), vim.fn.screencol(), vim.api.nvim_win_get_cursor(0) }
for row = 1, 11 do
  local cells = {}
  for col = 1, 20 do cells[col] = vim.fn.screenstring(row, col) end
  rows[row + 3] = table.concat(cells)
end
return rows
]]
local lines, long = {}, {}
for i = 1, 30 do
  lines[i] = 'L' .. i .. ' text'
  long[i] = i % 4 == 0 and ('L%d '):format(i):rep(20) or 'L' .. i
end
local layouts = {
  middle = { { { 1, 2 } }, lines }, one = { { { 1, 1 } }, lines }, first = { { { 0, 1 } }, lines },
  many = { { { 1, 1 }, { 3, 5 }, { 7, 7 }, { 9, 12 } }, long }, filler = { { { 2, 3, true } }, lines },
  last = { { { 27, 29 } }, lines },
}
local options = { 'nowrap', 'wrap', 'wrap scrolloff=3', 'cursorline number', 'relativenumber', 'concealcursor=',
                  'concealcursor=nvic wrap', 'conceallevel=0', 'foldcolumn=2 scrolloff=99' }
local keys = {
  'j', 'x', 'rx', '~', 'k', 'x', 'u', '<C-r>', 'j', 'j', 'ia', '<Esc>', 'yyp', 'k', 'x', 'dd', 'P', 'J', 'u', 'o',
  '<Esc>', 'G', 'x', 'kx', 'gg', 'jdw', '>>', 'A z', '<Esc>', 'V', 'j', '<Esc>', '<C-e>', 'x', '<C-y>', 'x', 'zt',
  'zb', 'x', 'jzfj', 'x', 'zd', '5G', 'rq', 'D', '0iab<CR>c', '<Esc>', '<C-d>', 'x', '<C-u>', 'x', '2jx', '3kx',
}
local seed = 11
local function random(n)
  seed = (seed * 16807) % 2147483647
  return seed % n + 1
end
local mix = {}
for i = 1, 60 do
  -- Each key starts in Normal mode: a command left waiting for a character (CTRL-R in Insert mode,
  -- z after an operator) would make the request below wait too.
  mix[i] = '<C-\\><C-n>' .. keys[random(#keys)]
end

local out = {}
local names = vim.tbl_keys(layouts)
table.sort(names)
for _, layout in ipairs(names) do
  local spec = layouts[layout]
  for _, option in ipairs(options) do
    for name, sequence in pairs({ keys = keys, mix = mix }) do
      call('nvim_exec_lua', START, { spec[2], spec[1], option })
      local seen = {}
      for i, key in ipairs(sequence) do
        -- <F12> counts the keys the editor has worked off; it draws the screen before it answers.
        call('nvim_input', key .. '<F12>')
        assert(vim.wait(30000, function() return call('nvim_get_var', 'keys_done') == i end, 1), key)
        seen[i] = call('nvim_exec_lua', STATE, {})
      end
      call('nvim_input', '<Esc><Esc>')
      call('nvim_exec_lua', 'vim.cmd("bwipe!")', {})
      out[('%s, %s, %s'):format(layout, option, name)] = seen
    end
  end
end
fn.writefile({ vim.json.encode({ out = out, sequences = { keys = keys, mix = mix } }) }, 'out.json')
fn.jobstop(job)
vim.cmd('qa!')
"""


def run(binary: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="conceal-row-") as home:
        driver = Path(home) / "driver.lua"
        driver.write_text(DRIVER, encoding="utf-8")
        env = editor_env(binary, home, EDITOR_UNDER_TEST=str(binary))
        result = subprocess.run(
            [str(oracle_path()), "--clean", "--headless", "-n", "-c", f"luafile {driver}", "-c", "cquit"],
            env=env, cwd=home, capture_output=True, text=True, timeout=300,
        )
        out = Path(home) / "out.json"
        if not out.exists():
            raise SystemExit(f"{binary}: exit {result.returncode}\n{result.stderr[-3000:]}")
        return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    result, got = run(oracle_path()), run(binary)["out"]
    want, sequences = result["out"], result["sequences"]
    hidden = want["middle, nowrap, keys"][1]
    assert hidden[0] == 1 and hidden[2][0] == 2, f"the cursor is not on a hidden line: {hidden}"
    failed = []
    for name, states in want.items():
        keys = sequences[name.rsplit(", ", 1)[1]]
        for i, (a, b) in enumerate(zip(states, got[name], strict=True)):
            if a != b:
                failed.append(name)
                if len(failed) <= 3:
                    print(f"--- {name}, after {' '.join(keys[:i + 1])}\nnvim {a}\nrvim {b}")
                break
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} differ: {'; '.join(failed[:40])}")
    print(f"PASS: the cursor row and the screen match around concealed lines ({len(want)} runs)")


if __name__ == "__main__":
    main()
