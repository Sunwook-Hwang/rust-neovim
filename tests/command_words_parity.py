#!/usr/bin/env python3
"""The words that nvim_cmd() gives to a command one by one, as nvim 0.12.6.

They are not split again: a word may hold blanks. A count, a buffer name, a `+cmd`, a `++opt`, a file
name that is expanded and 'makeprg' each take or move some of them.

Usage: command_words_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
from pathlib import Path

import command_file_options_parity as harness
from _editor_env import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
CASES = r"""
vim.o.swapfile = false
vim.o.makeprg, vim.o.grepprg = 'echo M $* E', 'echo G'
local out = io.open('results', 'w')
for _, name in ipairs({'alphabet.txt', 'one two', '+1'}) do
  local file = io.open(name, 'w')
  file:write('l1\nl2\nl3\n')
  file:close()
end
local seen
local attributes = {
  Any = {nargs = '*'}, File = {nargs = '*', complete = 'file'}, FileBar = {nargs = '*', complete = 'file', bar = true},
  Count = {nargs = '*', count = true}, CountFile = {nargs = '*', count = 7, complete = 'file'}, One = {nargs = 1, complete = 'file'},
  Maybe = {nargs = '?'}, Register = {nargs = '*', register = true}, Lines = {nargs = '*', range = true}, BufferName = {nargs = '*', complete = 'buffer'},
}
for name, how in pairs(attributes) do
  vim.api.nvim_create_user_command('Lua' .. name, function(o)
    seen = {o.args, o.fargs, o.count, o.line1, o.line2, o.range, o.reg}
  end, how)
  how.force = true
  vim.api.nvim_create_user_command('Text' .. name, 'let g:seen = [[<f-args>], <q-args>, <count>, <line1>, <line2>, "<reg>"]', how)
end
local function try(name, args, more)
  vim.cmd('silent! %bwipeout!')
  vim.cmd('silent! only | edit alphabet.txt | badd one\\ two')
  vim.bo[vim.fn.bufadd('+1')].buflisted = true
  vim.fn.setqflist({})
  seen, vim.g.seen, vim.v.errmsg = vim.NIL, vim.NIL, ''
  local command = vim.tbl_extend('force', {cmd = name, args = args}, more or {})
  local ok, said = pcall(vim.api.nvim_cmd, command, {output = true})
  local quickfix = vim.tbl_map(function(item) return item.text end, vim.fn.getqflist())
  local plain = {name, args, more or vim.NIL, (tostring(said):gsub('%S*/nvim%.[^/]*/%w+/%d+', 'TEMP')), vim.v.errmsg, seen, vim.g.seen, quickfix, vim.fn.bufname('%'),
    vim.api.nvim_win_get_cursor(0), vim.fn.winnr('$'), vim.bo.fileencoding, vim.bo.fileformat,
    vim.tbl_map(function(b) return b.name:match('[^/]*$') end, vim.fn.getbufinfo({buflisted = 1}))}
  out:write(vim.json.encode(plain), '\n')
end
local lists = {
  {}, {'a'}, {'a b'}, {'a', 'b'}, {'a b', 'c'}, {' a', 'b ', ' c '}, {'3'}, {'3', 'a'}, {'3 a', 'b'}, {'3a', 'b'}, {'3', '4', 'b c'},
  {'12  x', 'y'}, {'0', 'a'}, {'x', '2'}, {'x', 'y'}, {'%'}, {'%', 'zz'}, {'a', '%', 'b c'}, {'%:e', '%:t:r', 'zz'}, {'a%', '#', 'b'},
  {'a\\ b', 'c\\\\'}, {'"q"', "it's"}, {'a|b', 'c'}, {'\\%', 'b'}, {'one two'}, {'one two', 'alpha'}, {'alpha', 'one two'}, {'alpha'},
  {'+1'}, {'+2', 'alphabet.txt'}, {'+2', 'one two'}, {'++ff=dos', 'one two'}, {'++enc=LATIN1', '+3', 'one two'}, {'++bogus', 'x'},
  {'+', 'alphabet.txt'}, {'+set\\ ff=mac', 'alphabet.txt'}, {'nothing', 'here'}, {'\u{e9}\u{301}', '\u{d55c} \u{ae00}'}, {true, 5, 'x'},
}
for name in vim.spairs(attributes) do
  for _, list in ipairs(lists) do
    try('Lua' .. name, list)
    -- Neovim keeps the length of a word whose text gets shorter, and <f-args> of that never ends.
    if list[1] ~= '\\%' then try('Text' .. name, list) end
  end
  try('Lua' .. name, {'a', 'b c'}, {magic = {file = false}})
  try('Lua' .. name, {'%', 'b c'}, {magic = {file = false, bar = true}})
end
try('LuaAny', {'x\0y', 'z'})
try('LuaCount', {'3', 'a b'}, {count = 9})
try('LuaRegister', {'a', 'b c'}, {reg = 'x'})
for _, name in ipairs({'buffer', 'sbuffer', 'bdelete', 'bunload', 'edit', 'split', 'badd', 'make', 'grep', 'echo', 'let', 'args', 'argadd', 'cd', 'normal', 'set'}) do
  for _, list in ipairs(lists) do
    -- :let and :set list everything then, with the paths of the installation.
    local lists_all = (name == 'let' or name == 'set') and (#list == 0 or list[1] == '"q"')
    if not lists_all and not (name == 'cd' and #list == 0) then
      try(name, list)
      if name:find('buffer') or name == 'edit' then try(name, list, {bang = true}) end
    end
  end
end
out:close()
"""


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    harness.CASES = CASES
    want, got = harness.run(Path(pinned_nvim())), harness.run(rvi)
    assert len(want) == len(got) > 1300, (len(want), len(got))
    bad = [(w[:3], g[3:], w[3:]) for g, w in zip(got, want) if g != w]
    for case, mine, theirs in bad[:8]:
        print(f"{case}\n  rvim {mine}\n  nvim {theirs}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} commands differ from nvim")
    print(f"PASS: {len(want)} commands equal nvim")


if __name__ == "__main__":
    main()
