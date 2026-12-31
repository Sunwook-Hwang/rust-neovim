#!/usr/bin/env python3
"""Undo and redo treat the lines they put back like nvim: as new lines.

nvim deletes the lines of an undo step and adds the saved ones. rvim replaces them in place when
their number stays the same, and two things of the old lines stayed behind: the mark of a running
:global, so `:g/./undo` ran again on lines that nvim no longer visits and undid more than it (#590),
and the state of the byte offsets, so line2byte() differed after an undo in an empty file (#591).

The first part runs undo and redo under :global and :vglobal after many kinds of changes, the second
asks line2byte() after edits and undos of small buffers. Text, change numbers, marks, cursor and
offsets must be those of nvim 0.12.6.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local out = {}
local function split() vim.cmd('let &undolevels = &undolevels') end
local function run(command) pcall(vim.cmd, 'silent! ' .. command); end
vim.cmd('set nofsync noswapfile hidden')

local texts = { { 'a' }, { 'a', 'b' }, { 'a', 'b', 'c', 'd' }, { 'a', '', 'c', '', 'e', 'f' }, {} }
for i = 1, 300 do texts[5][i] = 'line ' .. i end
local changes = {
  { '%s/$/1/', '%s/$/2/', '%s/$/3/', '%s/$/4/', '%s/$/5/' },
  { '1s/^/A/', '2s/^/B/', '3s/^/C/', '$s/^/D/' },
  { 'g/./normal! Ax' },
  { 'g/./normal! Ax', '%s/^/y/' },
  { '2,3s/$/1/', '1,2s/$/2/', '2,$s/$/3/' },
  { '%d', "call setline(1, ['p', 'q', 'r'])", '%s/$/!/' },
  { '1d', '$d', '%s/$/z/' },
  { "call append(0, ['n1', 'n2'])", '%s/$/z/', '1,2join' },
  { '2move 0', '%s/$/z/', '1copy $' },
  { '%s/./&\\r/', '%s/$/z/' },
}
local globals = { 'g/./undo', 'g/./normal! u', 'g/^/undo', 'v/a/undo', 'g/a/undo', 'g/./undo | s/$/+/', 'g/./undo | redo',
  'g/./undo | undo', 'g/./earlier 2', 'g/2/undo', '2,3g/^/undo', 'g!/zz/undo | d' }
for t, text in ipairs(texts) do
  for c, list in ipairs(changes) do
    for _, global in ipairs(globals) do
      if t < 5 or c < 5 then
        for _, before in ipairs({ '', 'undo 0' }) do
          vim.cmd('enew!')
          vim.api.nvim_buf_set_lines(0, 0, -1, false, text)
          split()
          for _, change in ipairs(list) do run(change); split() end
          local command = global
          if before ~= '' then run(before); command = global:gsub('undo', 'redo'):gsub('! u', '! \18'):gsub('earlier', 'later') end
          run(command)
          local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
          local shown = #lines < 20 and lines or { #lines, vim.fn.sha256(table.concat(lines, '\n')) }
          local tree = vim.fn.undotree()
          out[#out + 1] = vim.json.encode({ 'global', t, c, command, shown, tree.seq_cur, tree.seq_last, vim.fn.getpos('.'), vim.fn.getpos("'["),
            vim.fn.getpos("']"), vim.bo.modified, vim.fn.line2byte(vim.fn.line('$') + 1) })
          -- The marks are gone: a second :global visits what it matches.
          run('g/a/s/$/=/')
          out[#out + 1] = vim.json.encode({ 'then', t, c, command, vim.fn.sha256(table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\n')) })
          vim.cmd('bwipe!')
        end
      end
    end
  end
end

vim.fn.writefile({}, 'empty')
vim.fn.writefile({ 'one' }, 'one')
vim.fn.writefile({ 'one', 'two', 'three' }, 'three')
local origins = { 'enew!', 'edit! empty', 'edit! one', 'edit! three', 'edit! missing' }
local edits = { 'normal! ix', 'normal! ixyz', 'normal! ix\27x', 'normal! ia\rb', 'normal! ob', 'normal! Oa', '%d', '1d', '1s/$/q/', '1s/^./Q/',
  "call setline(1, '')", "call setline(1, 'ab')", "call setline(1, ['ab', 'cd'])", "call append(0, 'z')", '%s/.//', 'normal! x', 'normal! ~',
  'normal! ix\27ay', 'put =\'k\'', 'normal! yyp' }
local steps = { '', 'undo', 'undo|redo', 'undo|redo|undo', 'undo 0' }
local function offsets()
  local r = {}
  for l = 0, 5 do r[#r + 1] = vim.fn.line2byte(l) end
  for b = 0, 6 do r[#r + 1] = vim.fn.byte2line(b) end
  r[#r + 1] = vim.fn.wordcount().bytes
  return r
end
for _, origin in ipairs(origins) do
  for i, first in ipairs(edits) do
    for j, second in ipairs({ '', unpack(edits) }) do
      for _, step in ipairs(steps) do
        for _, ask in ipairs(j < 4 and { false, true } or { false }) do
          vim.cmd('silent! ' .. origin)
          run(first)
          split()
          if ask then vim.fn.line2byte(1) end
          if second ~= '' then run(second); split() end
          for command in vim.gsplit(step, '|', { trimempty = true }) do run(command) end
          out[#out + 1] = vim.json.encode({ 'offset', origin, first, second, step, ask, offsets(), vim.fn.getline(1, '$') })
          vim.cmd('bwipe!')
        end
      end
    end
  end
end
vim.fn.writefile(out, 'out')
vim.cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "s.lua").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.lua"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=240,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    assert len(got) == len(want) > 5000, f"{len(got)} rows, nvim has {len(want)}"
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:12]:
        print(f"FAIL\n  rvim {ours}\n  nvim {theirs}")
    print(f"undo under :global and line2byte(): {len(want)} rows, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
