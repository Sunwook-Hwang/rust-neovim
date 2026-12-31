#!/usr/bin/env python3
"""Abbreviations after a command that stuffs its keys (`x`, `D`, `.`, `@:`, …), as in nvim 0.12.6.

Stuffed keys keep abbreviations off until the editor looks for a key and finds none. With
'lazyredraw' nvim always looks, before it asks whether the last key was typed; rvim asked first and
did not look, so after a typed `x` the next `feedkeys()` of insert text was not abbreviated.

Two parts: every stuffing command x every way to feed keys x every kind of abbreviation inside a
script, and the same commands as real input (`nvim_input()`, `nvim_feedkeys()`) over RPC.

argv: rvim [nvim]
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

# What both parts share: the commands, the inserted texts and the state before a case.
COMMON = r"""
local commands = {
  'x', 'X', 'D', '3x', '"ax', 'dl', 'dd', 'dw', 'd$', 'C\27', 's\27', 'S\27', 'Y', 'yy', '&', 'g&', '~', '.',
  '2.', '@:', '@a', '@@', 'J', 'p', 'P', 'u', 'r1', 'gUU', '>>', 'vx', 'vD', 'Vd', 'vlc1\27', '*', 'n', 'gv\27',
  'xx', 'xj', 'xu', 'q', 'ix\27', 'ddp', 'j',
}
local texts = { 'Oteh \27', 'ateh.b\27', 'cwteh\27', ':teh x\r', 'Oteh\22 \27' }
local function prepare(kind, options)
  vim.cmd('silent! abclear | silent! abclear <buffer> | mapclear | mapclear!')
  vim.cmd('silent! %bwipeout! | set ' .. options)
  vim.fn.setline(1, { 'abcd efgh', 'xx yy', 'zz', 'last' })
  vim.cmd('normal! 3l')
  vim.fn.setreg('a', 'x')
  vim.cmd('silent! 1s/[xb]/&/')
  vim.cmd('nnoremap gz x| nmap gl gz')
  vim.cmd(({
    plain = 'iabbrev teh the',
    expr = 'iabbrev <expr> teh "<" .. mode() .. ">"',
    buffer = 'iabbrev <buffer> teh the',
    noremap = 'inoreabbrev teh teh teh',
  })[kind])
  vim.cmd('cabbrev teh let g:hit = 1 <Bar> let g:arg = 1 "')
  vim.g.hit = 0
end
local function state()
  return table.concat(vim.fn.getline(1, '$'), '|') .. ' ' .. vim.g.hit .. ' ' .. vim.fn.mode(1)
end
"""

SCRIPT = (
    COMMON
    + r"""
local function normal(bang)
  return function(keys) vim.cmd.normal({ keys, bang = bang }) end
end
local function fed(flags)
  return function(keys) vim.fn.feedkeys(keys, flags) end
end
local ways = {
  tx = fed('tx'), nx = fed('nx'), x = fed('x'), ntx = fed('ntx'), itx = fed('itx'),
  normal = normal(false), ['normal!'] = normal(true),
  api = function(keys) vim.api.nvim_feedkeys(keys, 'ntx', false) end,
  -- The keys come from a mapping.
  mapped = function(keys)
    vim.keymap.set('n', '<F2>', (keys:gsub('<', '<lt>')), { remap = true })
    vim.fn.feedkeys(vim.keycode('<F2>'), 'tx')
  end,
  before = function(keys)
    vim.fn.feedkeys(keys:sub(-1), 'nt')
    vim.fn.feedkeys(keys:sub(1, -2), 'nixt')
  end,
}
local names = vim.tbl_keys(ways)
table.sort(names)
local out = {}
local turn = 0
for _, options in ipairs({ 'nolazyredraw showcmd', 'lazyredraw showcmd', 'lazyredraw noshowcmd', 'lazyredraw report=0' }) do
  for _, command in ipairs(vim.list_extend({ 'gz', 'gl' }, commands)) do
    for _, first in ipairs(names) do
      for _, second in ipairs(names) do
        -- A third of the pairs of ways, with the texts and the kinds taken in turn.
        turn = turn + 1
        if turn % 3 ~= 0 then goto next end
        local text = texts[turn % #texts + 1]
        local kind = ({ 'plain', 'expr', 'buffer', 'noremap' })[math.floor(turn / 5) % 4 + 1]
        prepare(kind, 'report& ' .. options)
        local ok, first_error = pcall(ways[first], command)
        local ok2, second_error = pcall(ways[second], text)
        local name = table.concat({ options, first, command, second, text, kind }, ' ')
        local errors = (ok and '' or first_error) .. (ok2 and '' or second_error)
        out[#out + 1] = vim.inspect(name) .. ': ' .. state() .. ' ' .. vim.inspect(errors)
        vim.cmd('silent! normal! \27')
        if vim.fn.reg_recording() ~= '' then vim.cmd('normal! q') end
        ::next::
      end
    end
  end
end
local f = assert(io.open(vim.env.OUT, 'wb'))
f:write(table.concat(out, '\n'))
f:close()
vim.cmd('qa!')
"""
)

# The oracle drives the editor under test.
DRIVER = (
    r"""
local editor = vim.fn.jobstart({ vim.env.EDITOR_UNDER_TEST, '--clean', '-n', '-i', 'NONE', '--embed', '--headless' },
  { rpc = true, env = { VIMRUNTIME = vim.env.EDITOR_RUNTIME ~= '' and vim.env.EDITOR_RUNTIME or nil } })
local function request(...) return vim.rpcrequest(editor, ...) end
local COMMON = [==["""
    + COMMON
    + r"""
_G.prepare, _G.state = prepare, state
]==]
request('nvim_exec_lua', COMMON, {})
local commands, texts = unpack(assert(loadstring(COMMON .. ' return { commands, texts }'))())
local function settle()
  -- A request that is not "fast" is answered when the keys before it are used up.
  -- A key that waits for another one, or a message that waits for Enter, holds it back.
  if request('nvim_get_mode').blocking then request('nvim_input', '\27') end
  request('nvim_exec_lua', 'return 1', {})
end
local function input(keys)
  local rest = (keys:gsub('<', '<LT>'))
  while #rest > 0 do rest = rest:sub(request('nvim_input', rest) + 1) end
  settle()
end
local function api(flags)
  return function(keys) request('nvim_feedkeys', keys, flags, false) settle() end
end
local function scripted(keys)
  request('nvim_exec_lua', "pcall(vim.fn.feedkeys, ..., 'tx')", { keys })
end
local ways = { { 'input', input }, { 'api t', api('t') }, { 'api n', api('n') }, { 'tx', scripted } }
local out = {}
local turn = 0
for _, options in ipairs({ 'nolazyredraw', 'lazyredraw' }) do
  for _, command in ipairs(vim.list_extend({ 'gz' }, commands)) do
    for _, first in ipairs(ways) do
      for _, second in ipairs(ways) do
        turn = turn + 1
        local text = texts[turn % #texts + 1]
        request('nvim_exec_lua', '_G.prepare(...)', { 'plain', options })
        first[2](command)
        second[2](text)
        out[#out + 1] = vim.inspect(table.concat({ 'rpc', options, first[1], command, second[1], text }, ' '))
          .. ': ' .. request('nvim_exec_lua', 'return _G.state()', {})
        request('nvim_exec_lua', [[vim.cmd('silent! normal! \27') vim.cmd('stopinsert')
          if vim.fn.reg_recording() ~= '' then vim.cmd('normal! q') end]], {})
        input('\27\27')
      end
    end
  end
end
local f = assert(io.open(vim.env.OUT, 'wb'))
f:write(table.concat(out, '\n'))
f:close()
vim.cmd('qa!')
"""
)


def run(binary: str, script: str, driver: str = "") -> list[str]:
    with same_directory() as home:
        (home / "t.lua").write_text(script, encoding="utf-8")
        program = driver or binary
        env = editor_env(program, home, OUT=str(home / "out"), EDITOR_UNDER_TEST=binary)
        env["EDITOR_RUNTIME"] = editor_env(binary, home).get("VIMRUNTIME", "")
        done = subprocess.run(
            [program, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua", "+cquit"],
            cwd=home, env=env, stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=240,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-1500:]}"
        return out.read_text(encoding="utf-8", errors="backslashreplace").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    oracle = str(oracle_path())
    got = run(rvim, SCRIPT) + run(rvim, DRIVER, oracle)
    want = run(oracle, SCRIPT) + run(oracle, DRIVER, oracle)
    assert len(got) == len(want) > 7000, (len(got), len(want))
    wrong = [(a, b) for a, b in zip(got, want) if a != b]
    for ours, theirs in wrong[:10]:
        print(f"FAIL rvim {ours!r}\n     nvim {theirs!r}")
    print(f"abbreviations after stuffed keys: {len(want)} results, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
