#!/usr/bin/env python3
"""The undo numbers of a buffer that is emptied and used again are those of nvim (#600).

nvim takes an undo header for every deletion of text, also when nothing is noted in it. Emptying a
buffer without a file ('buftype' nofile or acwrite) is such a deletion, so the first change after it
has the number 2 and `:undo 1` is E830. rvim took no header when the buffer had no extmarks.

Every kind of buffer is emptied in every way, with and without changes, marks and undo levels.
After each step the numbers, the entries, the text and the message must be those of nvim 0.12.6.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path, without_time

SCRIPT = r"""
local out = {}
vim.cmd('set nofsync noswapfile hidden')
vim.fn.writefile({ 'one', 'two' }, 'f2')
vim.fn.writefile({ 'one', 'two', 'three' }, 'f3')
local ns = vim.api.nvim_create_namespace('reuse')
local function run(command) return (select(2, pcall(vim.api.nvim_exec2, command, { output = true }))) end
local function state(...)
  local tree = vim.fn.undotree()
  local entries = {}
  for _, entry in ipairs(tree.entries) do entries[#entries + 1] = { entry.seq, entry.save or 0, entry.newhead or 0, entry.curhead or 0 } end
  out[#out + 1] = vim.json.encode({ select('#', ...), { ... }, tree.seq_last, tree.seq_cur, tree.save_last, tree.save_cur, tree.synced,
    entries, vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.bo.buftype, vim.bo.modified })
end

local kinds = { '', 'setl bt=nofile', 'setl bt=nofile bh=wipe', 'setl bt=acwrite', 'setl bt=nowrite', 'setl bt=nofile bh=unload', 'setl bt=prompt',
  'setl bt=nofile | setl bt=' }
local before = { '', 'call setline(1, "x") | undo', 'call setline(1, "x") | setl nomodified', 'call setline(1, "") | setl nomodified', 'MARK',
  'setl ul=-1', 'setl ul=-1 | call setline(1, "x") | setl ul=1000 | setl nomodified', 'setl ul=0' }
local reuse = { 'edit f2', 'edit nosuch', 'enew', 'edit', 'edit!', 'edit f2 | edit', 'edit f2 | edit f3 | bprev', 'enew | edit f2 | bdelete | edit f2',
  'edit f2 | bwipe | edit f2', 'file named | edit', 'file named | edit! f3', 'bunload!', 'new | wincmd p | bunload! | edit #', 'read f2 | %delete',
  'setf vim | view f3', 'find f2', '0read f3 | undo | edit! f2' }
for _, kind in ipairs(kinds) do
  for _, first in ipairs(before) do
    for _, use in ipairs(reuse) do
      vim.cmd('silent! %bwipe!')
      vim.cmd('new')
      run(kind)
      if first == 'MARK' then vim.api.nvim_buf_set_extmark(0, ns, 0, 0, {}) else run(first) end
      state(kind, first, use, 0)
      local said = run('silent ' .. use)
      state(kind, first, use, 1, type(said) == 'string' and said:gsub('^.*E(%d+).*$', 'E%1') or '')
      run('normal! x')
      state(kind, first, use, 2)
      state(kind, first, use, 3, run('undo 0'), run('undo 1'))
      state(kind, first, use, 4, run('undo 2'), run('earlier 9'), run('later 1'))
      vim.cmd('silent! only!')
    end
  end
end

-- Buffers whose text the editor replaces by itself, and undo files.
vim.cmd('silent! %bwipe!')
for round = 1, 3 do
  vim.fn.setqflist({}, ' ', { lines = { 'f2:1:a', 'f3:2:b' }, efm = '%f:%l:%m' })
  vim.cmd('copen'); state('quickfix', round, 0)
  vim.fn.setqflist({}, 'a', { lines = { 'f2:2:c' }, efm = '%f:%l:%m' }); state('quickfix', round, 1)
  vim.fn.setqflist({}, 'r', { lines = { 'f2:2:c' }, efm = '%f:%l:%m' }); state('quickfix', round, 2)
  vim.fn.setqflist({}, 'f'); state('quickfix', round, 3)
  vim.cmd('cclose')
end
vim.cmd('new | setl bt=prompt'); state('prompt', 0)
for round = 1, 3 do vim.fn.prompt_setprompt(vim.fn.bufnr(), ('p'):rep(4 - round) .. '> '); state('prompt', round) end
vim.cmd('silent! %bwipe!')
for _, kind in ipairs({ '', 'setl bt=nofile', 'setl bt=acwrite' }) do
  vim.cmd('new'); run(kind); run('edit f2')
  vim.cmd('setl udf'); run('normal! x'); run('silent write'); state('undofile', kind, 0)
  vim.cmd('silent! bwipe! | set udf | silent edit f2 | set noudf'); state('undofile', kind, 1)
  run('silent edit!'); state('undofile', kind, 2)
  run('undo 1'); state('undofile', kind, 3)
  vim.cmd('silent! %bwipe!')
end
vim.fn.writefile(out, 'out')
vim.cmd('qa!')
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory(prefix="undo-number-") as tmp:
        home = str(Path(tmp).resolve())
        script = Path(home) / "t.lua"
        script.write_text(SCRIPT)
        done = subprocess.run(
            [str(binary), "--clean", "--headless", "-S", str(script)],
            cwd=home, env=editor_env(binary, home), capture_output=True, text=True, timeout=240, stdin=subprocess.DEVNULL,
        )
        out = Path(home) / "out"
        if not out.exists():
            raise SystemExit(f"FAIL: {binary} wrote no result (rc={done.returncode}): {done.stderr[-600:]}")
        return without_time(out.read_text().replace(home, "HOME")).splitlines()


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve()
    nvim, rvim = run(Path(oracle_path())), run(binary)
    wrong = [(a, b) for a, b in zip(nvim, rvim) if a != b]
    for a, b in wrong[:8]:
        print(f"nvim: {a}\nrvim: {b}")
    if wrong or len(nvim) != len(rvim):
        print(f"FAIL: {len(wrong)} of {len(nvim)} states differ ({len(rvim)} from rvim)")
        return 1
    print(f"PASS: {len(nvim)} states are those of nvim")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
