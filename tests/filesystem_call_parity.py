#!/usr/bin/env python3
"""readdir() with an expression, directories made with their parents, and what vim.uv calls return, as nvim 0.12.6.

readdir() hands the names to its expression sorted, after it has read them all. `mkdir -p` through a
name that is not there yet and ".." fails. The vim.uv calls that only report success return 0 or true.

Usage: filesystem_call_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, pinned_nvim, same_directory

ROOT = Path(__file__).resolve().parents[1]
CASES = r"""
vim.o.swapfile = false
vim.opt.cpoptions:remove({'F', 'A'})
local out = io.open('results', 'w')
local function note(name, ...) out:write(vim.json.encode({name, ...}), '\n') end
local function said(f, ...)
  local result = {pcall(f, ...)}
  for i = 1, table.maxn(result) do
    result[i] = result[i] == nil and 'nil' or type(result[i]) == 'userdata' and 'userdata' or result[i]
  end
  return result
end
local function tree(dir)
  local names = {}
  for name, kind in vim.fs.dir(dir, {depth = 9}) do names[#names + 1] = name .. ':' .. kind end
  table.sort(names)
  return names
end

vim.fn.mkdir('d')
for _, name in ipairs({'g', 'a', 'Z', 'f', '.h', 'é', 'c', 'a b', 'd', 'e', 'b', '10', '9', 'a.b', '_', '~'}) do
  vim.fn.writefile({}, 'd/' .. name)
end
vim.cmd([[
  function! Keep(n) abort
    call add(g:seen, a:n)
    return eval(g:expression)
  endfunction
  function! Read(call) abort
    let g:seen = []
    try
      return [eval(a:call), g:seen]
    catch
      return [v:exception, g:seen]
    endtry
  endfunction
]])
for _, call in ipairs({'readdir("d", {n -> Keep(n)})', 'readdir("d", "Keep(v:val)")', 'readdir("d", function("Keep"))', 'readdir("d")',
                       'readdir("none", {n -> Keep(n)})', 'readdir("d/a", {n -> Keep(n)})'}) do
  for _, expression in ipairs({'1', '0', '-1', 'a:n ==# "c" ? -1 : 1', 'len(g:seen) > 4 ? -1 : 1', 'a:n =~# "^[a-d]"', 'a:n ==# "b" ? [] : 1',
                               'a:n ==# "b" ? "x" : 1', 'a:n ==# "b" ? nosuch : 1', 'delete("d/" .. "zz") + writefile([], "d/new") + 2'}) do
    vim.g.expression = expression
    note(call .. ' ' .. expression, vim.fn.Read(call), tree('d'))
    vim.fn.delete('d/new')
  end
end

vim.fn.mkdir('there/sub', 'p')
vim.fn.writefile({}, 'file')
vim.uv.fs_symlink('there', 'link')
vim.uv.fs_symlink('gone', 'dangling')
local number = 0
for _, path in ipairs({'p/../q', 'p/./q', 'p/..', 'p/.', './p/q', 'p//q', 'p/q/', 'p/q//', 'p/../p/q', 'there/../q', 'there/./q', 'there/new/../q', 'there',
                       'there/', 'there/..', 'file', 'file/q', 'link/q', 'link/../q', 'dangling', 'dangling/q', '...', 'p/.../q', '..p/q', 'p/..q/r', ''}) do
  for _, how in ipairs({'mkdir', 'mkdir p', 'mkdir pR', 'writefile', 'write', 'write!', 'api'}) do
    number = number + 1
    local base = 'case' .. number
    vim.fn.mkdir(base .. '/there/sub', 'p')
    vim.fn.writefile({}, base .. '/file')
    vim.uv.fs_symlink('there', base .. '/link')
    vim.uv.fs_symlink('gone', base .. '/dangling')
    vim.fn.chdir(base)
    vim.v.errmsg = ''
    local result
    if how == 'mkdir' then result = said(vim.fn.mkdir, path)
    elseif how == 'mkdir p' then result = said(vim.fn.mkdir, path, 'p')
    elseif how == 'mkdir pR' then result = said(function() vim.cmd(('function! Made() abort\nreturn mkdir(%s, "pR")\nendfunction'):format(vim.fn.string(path))) return vim.fn.Made() end)
    elseif how == 'writefile' then result = said(vim.fn.writefile, {'x'}, path .. '/f', 'p')
    elseif how == 'api' then result = said(vim.api.nvim_cmd, {cmd = 'write', args = {'++p', path .. '/f'}, magic = {file = false}}, {output = true})
    else result = said(vim.api.nvim_exec2, how .. ' ++p ' .. path .. '/f', {output = true}) end
    note(how .. ' ' .. path, result, vim.v.errmsg, tree('.'))
    vim.fn.chdir('..')
  end
end

local uv = vim.uv
local function call(name, ...) note(name, said(uv[name], ...)) end
vim.fn.mkdir('u')
call('chdir', 'u') call('chdir', '..') call('chdir', 'none') call('chdir', 'file') call('chdir', '') call('chdir') call('chdir', '.\0x') call('chdir', 7)
call('os_setenv', 'ZZ', '1') call('os_unsetenv', 'ZZ') call('os_setpriority', 0, uv.os_getpriority(0)) call('kill', uv.os_getpid(), 0)
call('set_process_title', 'x') call('disable_stdio_inheritance') call('sleep', 1) call('update_time') call('loop_configure', 'metrics_idle_time') call('loop_alive')
call('setuid', uv.getuid()) call('setgid', uv.getgid()) call('fs_mkdir', 'v', 448) call('fs_mkdir', 'v', 448) call('fs_chmod', 'v', 448)
call('fs_utime', 'v', 1, 1) call('fs_access', 'v', 'r') call('fs_access', 'none', 'r') call('fs_rename', 'v', 'w') call('fs_rmdir', 'w') call('fs_rmdir', 'w')
call('fs_symlink', 'a', 'l') call('fs_unlink', 'l') call('fs_unlink', 'l')
for _, kind in ipairs({'timer', 'idle', 'check', 'prepare', 'signal', 'fs_event', 'fs_poll', 'tcp', 'pipe', 'udp'}) do
  local handle = uv['new_' .. kind]()
  local none = function() end
  local starts = {timer = {9999, 0, none}, signal = {'sigusr2', none}, fs_event = {'.', {}, none}, fs_poll = {'.', 9999, none}}
  if handle.start then note(kind .. ' start', said(handle.start, handle, unpack(starts[kind] or {none}))) end
  for _, name in ipairs({'is_active', 'has_ref', 'unref', 'ref', 'stop', 'is_closing', 'close', 'is_closing'}) do
    if handle[name] then note(kind .. ' ' .. name, said(handle[name], handle)) end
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
        assert done.returncode == 0 and results.exists(), (binary, done.returncode, done.stderr[-900:])
        return [json.loads(line) for line in results.read_text(encoding="utf-8").splitlines()]


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    want, got = run(Path(pinned_nvim())), run(rvi)
    assert len(want) == len(got) > 300, (len(want), len(got))
    bad = [(w[0], g[1:], w[1:]) for g, w in zip(got, want) if g != w]
    for case, mine, theirs in bad[:8]:
        print(f"{case}\n  rvim {mine}\n  nvim {theirs}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {len(want)} calls differ from nvim")
    print(f"PASS: {len(want)} calls equal nvim")


if __name__ == "__main__":
    main()
