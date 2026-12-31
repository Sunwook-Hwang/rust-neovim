#!/usr/bin/env python3
"""Which command a name stands for: exists(), fullcommand(), nvim_parse_cmd(), nvim_cmd() and completion, as nvim 0.12.6.

Every start of every command name, with ranges, counts, digits, marks and user commands that share a start.

Usage: command_name_lookup_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, pinned_nvim, same_directory

ROOT = Path(__file__).resolve().parents[1]
CASES = r"""
local out = io.open('results', 'w')
for _, name in ipairs({'Foo', 'Foobar', 'Fob', 'Del', 'Print2'}) do
  vim.cmd('command! -nargs=* -range -addr=' .. (name == 'Fob' and 'buffers' or 'lines') .. ' ' .. name .. ' let g:ran = [' .. vim.fn.string(name) .. ', <q-args>, <line1>, <line2>, <count>]')
end
vim.cmd('command! -buffer -nargs=* -bang Foolocal let g:ran = ["local", <q-args>]')
vim.cmd('command! -buffer -nargs=* Fob let g:ran = ["local fob", <q-args>]')
vim.api.nvim_buf_set_lines(0, 0, -1, true, {'one', 'two', 'three', 'four', 'five'})
local names, known = {}, {}
local function add(name)
  if not known[name] then known[name] = true; names[#names + 1] = name end
end
for _, name in ipairs(vim.fn.getcompletion('', 'command')) do
  for length = 1, #name do add(name:sub(1, length)) end
  add(name .. 'x')
end
for _, name in ipairs({'', ' ', '2', '3', '2match', '3match', '2mat', '4match', '2delete', 'dl', 'dp', 'dell', 'delp', 'delel', 'dep', 'def', 'k', 'ka', 'ke', 'kee', 's', 'sr', 'sre', 'si', 'scr', 'sno', 'sip', 'py3', 'py33', 'python3x',
    '@', '!', '=', '>', '>>', '<', '&', '&&', '~', '#', '*', '|', '"', 'Foo2', 'Foob', 'Fool', 'F', 'Fo', 'Foobar3x', 'Print', 'Print2', 'Print23', 'N', 'Ne', 'X', 'Del5', 'silent', 'sil', 'verb', 'tab', 'vert', 'noa', 'bel'}) do add(name) end
local function said(call, ...)
  vim.v.errmsg = ''
  local ok, got = pcall(call, ...)
  return {ok, ok and got or tostring(got), vim.v.errmsg}
end
-- The first match for the argument of `name`; not where that depends on the files of the installation.
local function completed(name)
  if name:find('^[lps]?t') or name:find('^h') or name:find('^Ed') or name:find('^scr') then return '' end
  return vim.fn.getcompletion(name .. ' ', 'cmdline')[1] or ''
end
for _, name in ipairs(names) do
  out:write(vim.json.encode({name, vim.fn.exists(':' .. name), vim.fn.exists(':' .. name .. '  '), vim.fn.exists(':' .. name .. ' x'), vim.fn.fullcommand(name), vim.fn.fullcommand('::' .. name .. '!'),
    vim.fn.fullcommand(":'a,/x y/;+3" .. name), vim.fn.fullcommand(' ' .. name .. '12'), said(vim.api.nvim_parse_cmd, name, {}), said(vim.api.nvim_parse_cmd, '2,3' .. name .. ' 4 x', {}), said(vim.api.nvim_parse_cmd, '%' .. name .. '!7', {}),
    completed(name)}), '\n')
end
for _, name in ipairs({'Foo', 'Foob', 'Fob', 'Fool', 'Fo', 'Del', 'Print2', 'delete', 'dl', '>', 'wincmd', 'buffer', 'yank', 'Nope', 'nope', 'print', 'join', 'copy'}) do
  for _, more in ipairs({{}, {args = {'2'}}, {args = {'3x'}}, {args = {'0'}}, {args = {'a', 'b'}}, {count = 2}, {range = {2, 3}}, {args = {'2', 'x'}}, {args = {'x', '2'}}, {args = {'w'}}, {args = {'99999999999'}}}) do
    vim.cmd('enew!')
    vim.api.nvim_buf_set_lines(0, 0, -1, true, {'one', 'two', 'three', 'four', 'five'})
    vim.g.ran = vim.NIL
    more.cmd = name
    local got = said(vim.api.nvim_cmd, more, {output = true})
    out:write(vim.json.encode({{name, more}, got, vim.g.ran, vim.api.nvim_buf_get_lines(0, 0, -1, true), vim.fn.getreg('"')}), '\n')
    more.cmd = nil
    vim.cmd('enew!')
    vim.api.nvim_buf_set_lines(0, 0, -1, true, {'one', 'two', 'three', 'four', 'five'})
    vim.g.ran = vim.NIL
    local line = '2' .. name .. ' ' .. table.concat(more.args or {}, ' ')
    out:write(vim.json.encode({line, said(vim.api.nvim_exec2, line, {output = true}), vim.g.ran, vim.api.nvim_buf_get_lines(0, 0, -1, true)}), '\n')
  end
end
out:close()
"""


def run(binary: Path) -> list:
    with same_directory() as home:
        (home / "cases.lua").write_text(CASES, encoding="utf-8")
        command = [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-c", "luafile cases.lua", "-c", "qa!"]
        done = subprocess.run(command, cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=300)
        results = home / "results"
        assert done.returncode == 0 and results.exists(), (binary, done.returncode, done.stderr[-600:])
        return [json.loads(line) for line in results.read_text(encoding="utf-8").splitlines()]


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    want, got = run(Path(pinned_nvim())), run(rvi)
    assert len(want) == len(got) > 1500, (len(want), len(got))
    if sys.platform == "linux":
        print("command_name_lookup_parity: in 1 answer rvim is compared with nvim on macOS: nvim takes a number that does not "
              "fit as the count of :wincmd and then reads behind the empty argument")
        for row in want:
            if row[0] == ["wincmd", {"args": ["99999999999"], "cmd": "wincmd"}]:
                row[1] = [True, "", ""]
    bad = [(w[0], g[1:], w[1:]) for g, w in zip(got, want) if g != w]
    for case, mine, theirs in bad[:8]:
        print(f"{case}\n  rvim {mine}\n  nvim {theirs}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} names and commands differ from nvim")
    print(f"PASS: {len(want)} names and commands equal nvim")


if __name__ == "__main__":
    main()
