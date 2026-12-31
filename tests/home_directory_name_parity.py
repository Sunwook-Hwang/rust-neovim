#!/usr/bin/env python3
"""The home directory is shown as `~` in the same places as in nvim 0.12.6.

$HOME may be a full name, have a separator at its end, start with `~`, hold `..` or be empty; the names are
shown by fnamemodify(), the listings, the status line, the tab line, sessions, views, the options that hold
paths and the header of a swap file.

argv: rvim [nvim]
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

SCRIPT = r"""
local out = {}
local function add(label, value) out[#out + 1] = label .. '\t' .. vim.inspect(value, { newline = '', indent = '' }) end
local root = vim.fn.getcwd()
vim.o.more = false
vim.o.columns = 200
vim.o.directory = root
vim.o.viewdir = root .. '/views'
-- The runtime of a build tree has no doc/tags.
vim.fn.mkdir(root .. '/home/rt/doc', 'p')
vim.fn.writefile({ '*help.txt* the help' }, root .. '/home/rt/doc/help.txt')
vim.cmd('helptags ' .. root .. '/home/rt/doc')
vim.o.helpfile = root .. '/home/rt/doc/help.txt'
local names = { 'home', 'home/', 'home/a.txt', 'home2/b.txt', 'home/tab\tname', 'home/x,y', 'home/deep/../c.txt', 'other/home/d.txt', 'home/long' .. ('/part'):rep(60) }
local homes = { root .. '/home', root .. '/home/', root .. '/other/../home', '~', '~/deep', '', 'home', '/' }
for _, home in ipairs(homes) do
  vim.env.HOME = home
  for _, name in ipairs(names) do
    local full = root .. '/' .. name
    for _, mods in ipairs({ ':~', ':p:~', ':~:.', ':.:~', ':~:h', ':~:t', ':~:h:h' }) do
      add(home .. ' modify ' .. mods .. ' ' .. name, vim.fn.fnamemodify(full, mods))
    end
    vim.o.path = full .. ',' .. full .. ' ,,' .. root .. '/home'
    vim.o.backupdir = full:gsub(',', '\\,')
    add(home .. ' set ' .. name, vim.fn.execute('set path? backupdir?'))
  end
  vim.cmd('silent! %bwipeout!')
  for _, name in ipairs({ 'home/a.txt', 'home2/b.txt', 'home/tab\tname' }) do
    vim.cmd('silent edit ' .. vim.fn.fnameescape(root .. '/' .. name))
    vim.fn.setline(1, 'x')
    add(home .. ' file ' .. name, { vim.fn.execute('file'), vim.fn.execute('file!') })
    for _, format in ipairs({ '%f', '%F', '%t', '%f|%t|%F|%f', '%.9f', '%-60f|', '%{%"%t"%}%f' }) do
      add(home .. ' line ' .. format .. ' ' .. name, vim.api.nvim_eval_statusline(format, {}).str)
    end
    add(home .. ' swap ' .. name, vim.fn.swapinfo(vim.fn.swapname('%')).fname)
    vim.cmd('silent write!')
    vim.cmd('silent mkview!')
    vim.fn.setline(1, 'y')
  end
  add(home .. ' ls', vim.fn.execute('ls'))
  vim.cmd('tabnew')
  add(home .. ' tabs', vim.fn.execute('tabs'))
  vim.o.showtabline = 2
  vim.cmd('redraw!')
  local line = ''
  for column = 1, 200 do line = line .. vim.fn.screenstring(1, column) end
  add(home .. ' tab line', line)
  local runtimepath = vim.o.runtimepath
  vim.o.runtimepath = root .. '/home/rt'
  vim.cmd('help')
  vim.o.runtimepath = runtimepath
  add(home .. ' help', { vim.api.nvim_eval_statusline('%f %t', {}).str, vim.fn.execute('file') })
  vim.cmd('silent! tabonly! | silent! only!')
  vim.o.sessionoptions = 'curdir,buffers'
  vim.cmd('silent mksession! ' .. vim.fn.fnameescape(root .. '/session.vim'))
  add(home .. ' session', vim.fn.readfile(root .. '/session.vim'))
  add(home .. ' views', vim.fn.readdir(root .. '/views'))
  vim.fn.delete(root .. '/views', 'rf')
  vim.o.sessionoptions = 'options'
end
local f = assert(io.open(vim.env.OUT, 'wb'))
f:write(table.concat(out, '\n'))
f:close()
vim.cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with same_directory() as home:
        for name in ("home/deep", "home2", "other/home"):
            (home / name).mkdir(parents=True)
        (home / "t.lua").write_text(SCRIPT, encoding="utf-8")
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua", "+cquit"],
            cwd=home, env=editor_env(binary, home, OUT=str(home / "out")), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=60,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-1500:]}"
        return out.read_text(encoding="utf-8", errors="backslashreplace").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    got, want = run(rvim), run(str(oracle_path()))
    assert len(got) == len(want) > 600, (len(got), len(want))
    wrong = [(a, b) for a, b in zip(got, want) if a != b]
    for ours, theirs in wrong[:10]:
        print(f"FAIL rvim {ours!r}\n     nvim {theirs!r}")
    print(f"home directory names: {len(want)} results, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
