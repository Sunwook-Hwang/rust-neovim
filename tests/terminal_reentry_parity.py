#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for editor code that runs in the middle of terminal output.

A query of the job makes the emulator answer through 'on_input', and a new title runs the watchers of
b:term_title. That code can write to the same terminal, resize its window, redraw it, set a title or
wipe the buffer, and it has to find the emulator as usable as at any other time (#703, #717, #718).

usage: terminal_reentry_parity.py <binary>
"""

import json
from pathlib import Path
import subprocess
import sys

from _editor_env import editor_env, oracle_path, same_directory

SCRIPT = r"""
local api, fn = vim.api, vim.fn
vim.o.lines, vim.o.columns, vim.o.termguicolors = 24, 80, false
local out = {}
-- How the code is reached: the answer to a query, or a title that a watcher sees.
local ways = {
  input = { '\27[c', '\27[5n', '\27P$qm\27\\' },
  title = { '\27]2;one\7', '\27]0;two\27\\', '\27]2;three\7' },
}
local actions = {
  write = function(t) api.nvim_chan_send(t.channel, '>') end,
  lines = function(t) api.nvim_chan_send(t.channel, 'a\r\nb\r\n') end,
  query = function(t) if t.count < 4 then api.nvim_chan_send(t.channel, '<\27[c>') end end,
  retitle = function(t) if t.count < 4 then api.nvim_chan_send(t.channel, '\27]2;again\7') end end,
  half = function(t) api.nvim_chan_send(t.channel, '\27[3') end,
  wider = function(t) api.nvim_win_set_width(t.window, 40) end,
  higher = function(t) api.nvim_win_set_height(t.window, 8) end,
  narrower = function(t) api.nvim_win_set_width(t.window, 7) end,
  redraw = function() vim.cmd('redraw!') end,
  wipe = function(t) if t.count == 1 then vim.cmd('bwipe! ' .. t.buffer) end end,
  close = function(t) if t.count == 1 then fn.chanclose(t.channel) end end,
}
for way, sequences in vim.spairs(ways) do
  for action, act in vim.spairs(actions) do
    local t = { count = 0, buffer = api.nvim_create_buf(false, true), seen = {} }
    local function run(what)
      t.count = t.count + 1
      t.seen[#t.seen + 1] = what
      local ok, err = pcall(act, t)
      if not ok then t.seen[#t.seen + 1] = err end
    end
    t.window = api.nvim_open_win(t.buffer, true, { relative = 'editor', row = 0, col = 0, width = 20, height = 5 })
    t.channel = api.nvim_open_term(t.buffer, { on_input = function(_, _, _, data)
      if way == 'input' then run(data) else t.seen[#t.seen + 1] = data end
    end })
    if way == 'title' then
      _G.watch = function(_, _, change) run(change.new) end
      vim.cmd([[
        function! Watch(d, k, v)
          call v:lua.watch(0, a:k, a:v)
        endfunction
        call dictwatcheradd(b:, 'term_title', 'Watch')]])
    end
    local function send(text)
      local ok, err = pcall(api.nvim_chan_send, t.channel, text)
      if not ok then t.seen[#t.seen + 1] = err end
      vim.wait(30)
      vim.cmd('redraw')
    end
    local function look()
      local cells = {}
      for row = 1, 8 do
        local line = {}
        for col = 1, 40 do line[col] = fn.screenstring(row, col) end
        local red = fn.screenattr(row, 1) ~= fn.screenattr(row, 6)
        cells[row] = table.concat(line) .. (red and ' coloured' or '')
      end
      return { cells, api.nvim_buf_is_valid(t.buffer) and api.nvim_buf_get_lines(t.buffer, 0, -1, true) or 'gone' }
    end
    send('\27[31mred\27[0m plain')
    local states = { look() }
    for _, sequence in ipairs(sequences) do
      send(sequence)
      send('x' .. sequence .. 'y' .. sequence .. ('z'):rep(18))
      states[#states + 1] = look()
    end
    out[way .. ', ' .. action] = { states = states, seen = t.seen }
    pcall(api.nvim_win_close, t.window, true)
    vim.cmd('silent! bwipe! ' .. t.buffer)
  end
end
fn.writefile({ vim.json.encode(out) }, 'out.json')
vim.cmd('qa!')
"""


def run(binary: Path) -> dict:
    with same_directory() as home:
        script = home / "script.lua"
        script.write_text(SCRIPT, encoding="utf-8")
        result = subprocess.run(
            [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-c", f"luafile {script}", "-c", "cquit"],
            env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, text=True,
            timeout=120,
        )
        out = home / "out.json"
        if not out.exists():
            raise SystemExit(f"{binary}: exit {result.returncode}\n{result.stderr[-3000:]}")
        if result.stderr:
            raise SystemExit(f"{binary}: messages:\n{result.stderr[-3000:]}")
        return json.loads(out.read_text(encoding="utf-8"))


def main() -> None:
    want, got = run(oracle_path()), run(Path(sys.argv[1]).resolve())
    assert want["input, write"]["seen"], "the emulator asked nothing"
    failed = [name for name in want if want[name] != got[name]]
    for name in failed[:4]:
        print(f"--- {name}\nnvim {json.dumps(want[name])}\nrvim {json.dumps(got[name])}")
    if failed:
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} differ: {'; '.join(failed)}")
    print(f"PASS: editor code in the middle of terminal output finds the terminal as in nvim ({len(want)} cases)")


if __name__ == "__main__":
    main()
