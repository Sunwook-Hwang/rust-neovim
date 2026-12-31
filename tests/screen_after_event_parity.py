#!/usr/bin/env python3
"""What an event changed is on the screen for the next event and for the next key, as in nvim.

For a time rvim collected the redraws of events for 16 ms. A request or a callback of a plugin that came before
that found the screen, the status line and the cursor of before; so did a command line, an <expr> mapping, the
rest of a mapping and a command that waits for a character, which do not draw the windows themselves. Each case
changes the text twice over RPC, goes on at once with a key or a request, and compares with nvim what the screen
holds then, without a `:redraw`.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

# Name, keys that are typed first, keys right behind the change, and keys that end the case.
CASES = [
    ["command line", "", ":", "<Esc>"],
    ["typed command", "", ":s/a/X", "<Esc>"],
    ["search", "", "/fo", "<Esc>"],
    ["expression mapping", "", "gx", ""],
    ["a part of a mapping", "", "g", "<Esc>"],
    ["a character to find", "", "f", "<Esc>"],
    ["a character to replace with", "", "r", "<Esc>"],
    ["a register", "", '"', "<Esc>"],
    ["an operator", "", "d", "<Esc>"],
    ["Insert mode, a register", "i", "<C-r>", "<Esc><Esc>"],
    ["Insert mode, an expression", "i", "<C-r>=", "<Esc><Esc>"],
    ["Insert mode, expression mapping", "i", "<F2>", "<Esc>"],
    ["Visual mode, the command line", "V", ":", "<Esc>"],
]
# When the key is there already, nvim leaves the text and the ruler of the change before on the screen in Insert
# mode. There the screen has to have the last text.
IS_STALE_IN_NVIM = {"Insert mode, an expression", "Insert mode, expression mapping"}
# Name, what the first event does, and what the next one does and finds.
EVENTS = [
    ["the screen", "_G.change('third', 3)", "return _G.rows()"],
    ["the status line after :redraw", "vim.api.nvim_win_set_cursor(0, { 3, 1 })", "vim.cmd('redraw') return _G.rows()"],
    ["the status line", "vim.api.nvim_win_set_cursor(0, { 3, 1 })", "return _G.rows()"],
    ["keys of a script", "vim.api.nvim_feedkeys('jA!' .. string.char(27) .. 'k', 'ntx', false)", "vim.cmd('redraw') return _G.rows()"],
    ["the line of the cursor", "vim.wo.cursorline = true", "return vim.api.nvim__buf_stats(0)"],
    ["a float", "vim.api.nvim_open_win(vim.api.nvim_create_buf(false, true), false, { relative = 'editor', row = 1, col = 9, width = 9, height = 2, border = 'single' })", "return _G.rows()"],
    ["a message", "vim.api.nvim_echo({ { 'said' } }, true, {})", "return _G.rows()"],
    ["a window more", "vim.cmd('vsplit')", "return { _G.rows(), vim.fn.winsaveview() }"],
    ["a function in the status line", "vim.o.statusline = '%{v:lua.count()} %l' _G.counted = 0", "return _G.rows()[9]"],
]
DRIVER = r"""
local arg = vim.json.decode(io.open('cases'):read('*a'))
local out = {}
local function start()
  local job = vim.fn.jobstart({ arg.binary, '--clean', '-n', '-i', 'NONE', '--embed' }, { rpc = true })
  vim.rpcrequest(job, 'nvim_ui_attach', 50, 12, { rgb = true })
  local lua = function(code, ...) return vim.rpcrequest(job, 'nvim_exec_lua', code, { ... }) end
  lua([[
    vim.o.shortmess, vim.o.more, vim.o.cmdheight, vim.o.laststatus = vim.o.shortmess .. 'I', false, 3, 2
    vim.o.timeoutlen, vim.o.showcmd, vim.o.incsearch, vim.o.inccommand = 60000, false, false, 'nosplit'
    function _G.rows()
      local rows = {}
      for r = 1, vim.o.lines do
        local row = {}
        for c = 1, vim.o.columns do row[c] = vim.fn.screenstring(r, c) end
        rows[r] = table.concat(row)
      end
      return rows
    end
    function _G.count() _G.counted = 1 return 'counted' end
    function _G.seen() _G.at_mapping = _G.rows() return '' end
    vim.keymap.set('n', 'gx', 'v:lua.seen()', { expr = true })
    vim.keymap.set('i', '<F2>', 'v:lua.seen()', { expr = true })
    function _G.change(text, column)
      vim.api.nvim_buf_set_lines(0, 0, -1, true, { text .. ' one a', text .. ' two a', 'the end' })
      vim.api.nvim_win_set_cursor(0, { 2, column })
    end
    _G.change('start', 0)
  ]])
  return job, lua
end
for _, case in ipairs(arg.cases) do
  local name, before, keys, after = unpack(case)
  local job, lua = start()
  if before ~= '' then vim.rpcrequest(job, 'nvim_input', before) end
  lua('return vim.api.nvim_get_mode().mode')
  vim.uv.sleep(60)
  lua([[_G.change('first', 1)]])
  lua([[_G.change('second', 5)]])
  vim.rpcrequest(job, 'nvim_input', keys)
  local mode = vim.rpcrequest(job, 'nvim_get_mode')
  -- A key that waits for another one holds back what is not fast.
  if mode.blocking then
    vim.rpcrequest(job, 'nvim_input', after)
    after = ''
  end
  local screen = lua('return { _G.at_mapping or false, _G.rows() }')
  if after ~= '' then vim.rpcrequest(job, 'nvim_input', after) end
  out[#out + 1] = { name, mode, screen, lua('return { _G.rows(), vim.api.nvim_get_mode().mode, vim.api.nvim_win_get_cursor(0) }') }
  vim.fn.jobstop(job)
end
for _, case in ipairs(arg.events) do
  local job, lua = start()
  lua([[_G.change('first', 1)]])
  lua([[_G.change('second', 5)]])
  lua(case[2])
  local found = lua(case[3])
  out[#out + 1] = { case[1], found }
  vim.fn.jobstop(job)
end
vim.fn.writefile({ vim.json.encode(out) }, 'out')
vim.cmd('qa!')
"""


def run(binary: str) -> list:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve() / "w"
        home.mkdir()
        (home / "driver.lua").write_text(DRIVER)
        (home / "cases").write_text(json.dumps({"binary": binary, "cases": CASES, "events": EVENTS}))
        # The driver is always nvim; the editor under test is its child.
        done = subprocess.run(
            [str(oracle_path()), "--clean", "-n", "-i", "NONE", "--headless", "-S", "driver.lua", "-c", "cquit 9"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return json.loads(out.read_text(errors="replace").replace(str(home), "<home>"))


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    bad = 0
    for want, got in zip(run(str(oracle_path())), run(rvim), strict=True):
        if want[0] in IS_STALE_IN_NVIM:
            screens = [rows for rows in got[2] if rows]
            if all(rows[0].startswith("second one a") and rows[1].startswith("second two a") for rows in screens):
                want[2] = got[2]
        if want != got:
            bad += 1
            print(f"FAIL {want[0]}")
            for part, a, b in zip(("found", "screen", "after"), got[1:], want[1:]):
                if a != b:
                    print(f"  {part}\n    rvim {a}\n    nvim {b}"[:1600])
    print(f"a key or a request right behind an event: {len(CASES) + len(EVENTS)} cases, {bad} differ")
    return bad != 0


if __name__ == "__main__":
    sys.exit(main())
