#!/usr/bin/env python3
"""A name with a NUL ends there, as in nvim 0.12.6; Lua tables that can not be called given to call() (#728).

nvim takes these names as C strings: highlight groups, languages and parser files of tree-sitter, the scope of
a variable, the group of a back reference of lpeg in its error. The error of a tree-sitter query looks for its line in a
C string too, and the text of it has at most 1024 bytes.

usage: c_string_names_parity.py <binary>
"""

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env

ORACLE = Path(os.environ.get("ORACLE_NVIM", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
SCRIPT = r"""
local f, api, fn, L = io.open(vim.env.OUT, 'w'), vim.api, vim.fn, vim.lpeg
local function P(name, func, ...)
  local ok, r = pcall(func, ...)
  f:write(vim.inspect(name):sub(1, 60), ' ', tostring(ok), ' ', (vim.inspect(r, { newline = ' ', indent = '' }):gsub('0x%x+', 'PTR')), '\n')
end
for _, name in ipairs({ 'a\0b', 'abc', '\0', 12.5, true, {} }) do
  P({ 'Cb', name }, function() return L.match(L.Cb(name), 'x') end)
  P({ 'Cmt', name }, function() return L.match(L.Cmt(L.Cb(name), function() end), 'x') end)
end
for _, name in ipairs({ 'Normal\0x', 'Comment\0', '\0', '', 'Nope\0x', '@foo\0x', '@foo.bar\0x', '@lua.x\0.y', 'Comment\0' .. ('x'):rep(300), ('c'):rep(201), 'normal\0' }) do
  P({ 'get', name }, api.nvim_get_hl, 0, { name = name })
  P({ 'look', name }, api.nvim_get_hl, 0, { name = name, create = false })
  P({ 'id', name }, function() local id = api.nvim_get_hl_id_by_name(name) return id == 0 or fn.synIDattr(id, 'name') end)
  P({ 'set', name }, function() api.nvim_set_hl(0, name, { bold = true }) return fn.synIDattr(fn.hlID('Comment'), 'bold') end)
  P({ 'link', name }, function() api.nvim_set_hl(0, 'ZZ', { link = name }) return api.nvim_get_hl(0, { name = 'ZZ' }).link end)
  P({ 'mark', name }, function() api.nvim_buf_set_extmark(0, 1, 0, 0, { id = 9, hl_group = name, virt_text = { { 'x', name } } }) return api.nvim_buf_get_extmark_by_id(0, 1, 9, { details = true }) end)
  P({ 'hlID', name }, fn.hlID, name)
end
-- the look-up of a name with an @ adds the group, with the attributes of its parent
api.nvim_set_hl(0, '@seen', { fg = 0x123456, italic = true })
for number, look in ipairs({ function(name) return api.nvim_get_hl_by_name(name, true) end, fn.hlexists, fn.hlID, function(name) return api.nvim_get_hl(0, { name = name, create = false }) end,
  function(name) vim.cmd('syn sync match SyncZ grouphere ' .. name .. ' /x/') end, function(name) vim.cmd('syn list ' .. name) end, function(name) vim.cmd('hi ' .. name) end,
  function(name) return fn.synIDattr(fn.hlID(name), 'fg#') end, function(name) vim.cmd('echohl ' .. name) end }) do
  for _, name in ipairs({ '@seen.new' .. number, '@new' .. number, 'New' .. number, '@', '@seen.new' .. number .. '.x' }) do
    P({ number, name }, look, name)
    P({ 'exists', name }, function() return { api.nvim_get_hl_id_by_name('Next' .. number .. name) - fn.hlID('@seen'), vim.tbl_contains(fn.getcompletion('@', 'highlight'), name) } end)
  end
end
vim.g.a = 1
P('getvar', vim._getvar, 'g\0x', 0, 'a')
P('setvar', function() vim._setvar('g\0x', 0, 'a', 7) return vim.g.a end)
local function language(name)
  P({ 'has', name }, vim._ts_has_language, name)
  P({ 'inspect', name }, function() return type(vim._ts_inspect_language(name)) end)
  P({ 'parser', name }, function() return type(vim._create_ts_parser(name)) end)
  P({ 'query', name }, function() return type(vim._ts_parse_query(name, '(chunk) @a')) end)
  P({ 'add', name }, vim._ts_add_language_from_object, '/nope\0x.so', name)
  P({ 'add symbol', name }, vim._ts_add_language_from_object, '/nope.so', name, 'x\0y')
  P({ 'remove', name }, vim._ts_remove_language, name)
end
for _, name in ipairs({ 'lua\0', 'lua\0x', '', '\0', 'nope\0', 'LUA' }) do language(name) end
for _, name in ipairs({ 'lua\0', 'lua\0x', 'lua', 'nope\0a' }) do
  vim.treesitter.language.add('lua') language(name)
end
vim.treesitter.language.add('lua')
for _, query in ipairs({ '(chunk\0) @a', '(chunk) @a\0(nope) @b', '(nope\0) @a', '(chunk) @a\n(x\0', '\n\n(x"\0",', ('(chunk) '):rep(300) .. '(nope) @a', (' '):rep(3000) .. '"x',
  '(chunk (nope))' .. (';'):rep(3000), '(chunk ' .. ('q'):rep(3000) .. ': (x))', '"' .. ('q'):rep(1100) .. '"', '(nope\0' .. ('q'):rep(1100) }) do
  P(query:sub(1, 20), function() return type(vim._ts_parse_query('lua', query)) end)
end
for _, value in ipairs({ 'vim.empty_dict()', 'setmetatable({1}, {})', 'setmetatable({a = 1}, {})', 'setmetatable({}, {__call = 1})', 'setmetatable({2}, {__call = function(_, x) return {x} end})', '{}', '{1}', '{a = 1}' }) do
  P(value, function() return api.nvim_exec2(("echo call(luaeval('%s'), [3])"):format(value), { output = true }).output end)
  P(value, function() return api.nvim_exec2(("echo call(luaeval('%s'), [3], 4)"):format(value), { output = true }).output end)
  P(value, function() return api.nvim_exec2(("let t = timer_start(9999, luaeval('%s')) | echo t > 0"):format(value), { output = true }).output end)
end
f:write('done\n') f:close() vim.cmd('qa!')
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        script, out = Path(directory, "t.lua"), Path(directory, "out")
        script.write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--headless", "-n", "-i", "NONE", "--clean", "-S", str(script)],
            env=editor_env(binary, directory, OUT=str(out)), cwd=directory, stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
        )
        lines = re.sub(r"\S*/t\.lua", "t.lua", out.read_text(errors="replace") if out.exists() else "").splitlines()
        if lines[-1:] != ["done"]:
            sys.exit(f"FAIL: {binary} stopped after {lines[-2:]} {done.stderr[-300:]}")
        return lines


def main() -> int:
    ours, nvim = run(Path(sys.argv[1]).resolve()), run(ORACLE)
    different = [(a, b) for a, b in zip(ours, nvim) if a != b]
    for a, b in different[:20]:
        print(f"rvim: {a[:300]}\nnvim: {b[:300]}")
    failed = bool(different) or len(ours) != len(nvim)
    print(f"FAIL: {len(different)} lines differ" if failed else f"PASS: {len(ours)} lines")
    return failed


if __name__ == "__main__":
    sys.exit(main())
