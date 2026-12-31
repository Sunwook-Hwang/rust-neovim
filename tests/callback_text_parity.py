#!/usr/bin/env python3
"""Where the editor shows a callback as text, the text equals nvim 0.12.6.

A Lua function is "<Lua 5: ~/defs.lua:3>" or "<Lua 5>", a Vim function "<vim function: name>", cut after 99
bytes. Shown by :map, maparg(), :command, :autocmd, nvim_get_autocmds() and 'verbose' 9.
usage: callback_text_parity.py [editor]
"""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
DEFS = r"""
local M = {}
function M.first() end
M.second = function()
  return 1
end
M.chunk = load('return 1', '=named')
M.text = load('return 1')
M.c = print
M.odd = load('return function() end', '@/tmp/b\xffd \x01 file.lua')()
M.call = setmetatable({}, { __call = function() end })
return M
"""
PROBE = r"""
local defs = dofile(vim.env.HOME .. '/defs.lua')
local out = {}
local function show(...)
  for _, text in ipairs({ ... }) do out[#out + 1] = text end
end
local names = { 'first', 'second', 'chunk', 'text', 'c', 'odd' }
for _, name in ipairs(names) do
  vim.keymap.set('n', '<F2>' .. name, defs[name])
  vim.keymap.set('n', '<F3>' .. name, defs[name], { desc = 'about ' .. name, buffer = true })
  show(vim.api.nvim_exec2('map <F2>' .. name, { output = true }).output)
  show(vim.api.nvim_exec2('map <F3>' .. name, { output = true }).output)
  show(vim.fn.maparg('<F2>' .. name, 'n'), vim.fn.mapcheck('<F3>' .. name, 'n'))
  local command = 'T' .. name
  vim.api.nvim_create_user_command(command, defs[name], { desc = name == 'text' and 'words' or nil })
  show(vim.api.nvim_exec2('command ' .. command, { output = true }).output)
end
local group = vim.api.nvim_create_augroup('t', {})
vim.cmd('function Short()\nendfunction')
for _, size in ipairs({ 82, 83, 84, 85, 120 }) do
  vim.cmd(('function %s()\nendfunction'):format('F' .. ('x'):rep(size - 1)))
end
local callbacks = { defs.first, defs.second, defs.chunk, defs.c, defs.odd, 'Short', 'g:NoSuchFunction' }
for _, size in ipairs({ 82, 83, 84, 85, 120 }) do callbacks[#callbacks + 1] = 'F' .. ('x'):rep(size - 1) end
for i, callback in ipairs(callbacks) do
  for _, desc in ipairs({ '', 'the description' }) do
    local ok, err = pcall(vim.api.nvim_create_autocmd, 'User', {
      group = group, pattern = 'P' .. i, callback = callback, desc = desc ~= '' and desc or nil })
    if not ok then show('create ' .. i .. ' ' .. err) end
  end
  show(vim.api.nvim_exec2('autocmd t User P' .. i, { output = true }).output)
  for _, au in ipairs(vim.api.nvim_get_autocmds({ group = group, event = 'User', pattern = 'P' .. i })) do
    show(i .. ' ' .. type(au.callback) .. ' ' .. (type(au.callback) == 'string' and au.callback or '-') .. ' [' .. au.command .. ']')
  end
  local _, result = pcall(function()
    return vim.api.nvim_exec2('9verbose silent doautocmd User P' .. i, { output = true }).output
  end)
  for line in result:gmatch('[^\n]+') do
    if line:find('autocommand') or line:find('<') then show(line) end
  end
end
show(vim.api.nvim_exec2('command Print', { output = true }).output)
vim.fn.writefile(vim.split(table.concat(out, '\n--\n'), '\n'), vim.env.OUT, 'b')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="callback_text_") as tmp:
        home = Path(tmp).resolve()
        (home / "defs.lua").write_text(DEFS)
        (home / "probe.lua").write_text(PROBE)
        out = home / "out.txt"
        proc = subprocess.run(
            [str(Path(binary).absolute()), "--clean", "--headless", "-n", "-S", str(home / "probe.lua"), "+qa!"],
            cwd=home, env=editor_env(binary, home, OUT=str(out)), capture_output=True, text=True,
            errors="replace", timeout=60,
        )
        if not out.exists():
            raise SystemExit(f"FAIL: {binary}: no result\n{proc.stderr[-2000:]}")
        text = out.read_bytes().decode("latin-1").replace(str(home), "HOME")
        # The numbers of the references depend on what the editor's own scripts hold.
        return re.sub(r"<Lua \d+", "<Lua N", text).split("\n")


def main() -> int:
    binary = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi")
    want, got = run(str(oracle_path())), run(binary)
    differ = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in differ[:15]:
        print(f"  nvim {a[:300]!r}\n  rvim {b[:300]!r}", file=sys.stderr)
    shown = "\n".join(want)
    covered = all(text in shown for text in ("<Lua N: ~/defs.lua:3>", "<Lua N>", "<vim function: Short>"))
    if differ or len(want) != len(got) or not covered:
        print(f"FAIL: callback_text_parity ({len(differ)} of {len(want)} lines differ, rvim has {len(got)}, "
              f"covered {covered})", file=sys.stderr)
        return 1
    print(f"PASS: callback_text_parity ({len(want)} lines)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
