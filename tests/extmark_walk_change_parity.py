#!/usr/bin/env python3
"""Extmarks that change while the editor walks over them, in a buffer with hundreds of marks.

Random edits with undo and redo run over ranges, virtual text and lines, signs and conceal; every mark is
listed after each. Then decoration providers and 'foldexpr' set, move and delete marks, and listeners
change the text, while lines are drawn, folds are found and marks are moved. The marks, the arguments of
the listeners and the screen have to be those of nvim.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local api, fn = vim.api, vim.fn
local out = {}
local function add(...) out[#out + 1] = vim.inspect({ ... }, { newline = ' ', indent = '' }) end
vim.o.lines, vim.o.columns, vim.o.conceallevel, vim.o.signcolumn = 24, 60, 2, 'auto:3'
vim.o.swapfile, vim.o.undolevels = false, 1000
local ns, other = api.nvim_create_namespace('walk'), api.nvim_create_namespace('other')
local seed = 4711
local function random(n) seed = (seed * 48271) % 2147483647 return seed % n end
local function set(row, col, opts, space)
  local ok, id = pcall(api.nvim_buf_set_extmark, 0, space or ns, row, col, opts)
  return ok and id or tostring(id)
end
local function options(row)
  local kinds = {
    function() return { end_row = row + random(12), end_col = 0, hl_group = 'Search', strict = false } end,
    function() return { end_row = row + random(4), end_col = 1, hl_group = 'Todo', invalidate = true, strict = false } end,
    function() return { virt_text = { { 'v' .. random(100), 'Error' } }, virt_text_pos = 'inline' } end,
    function() return { virt_text = { { 'e' .. random(100), 'Todo' } } } end,
    function() return { sign_text = 'S' .. random(9), priority = random(50), invalidate = random(2) == 0 } end,
    function() return { end_col = 3, conceal = '', strict = false } end,
    function() return { right_gravity = false, end_row = row, end_col = 6, end_right_gravity = true, strict = false } end,
    function() return { virt_lines = { { { 'below ' .. random(100), 'Todo' } } }, virt_lines_above = random(2) == 0 } end,
    function() return {} end,
  }
  return kinds[random(#kinds) + 1]()
end
local function buffer(lines, marks)
  vim.cmd('enew!')
  local text = {}
  for i = 1, lines do text[i] = ('line %d 한글 text %s'):format(i, ('x'):rep(random(12))) end
  api.nvim_buf_set_lines(0, 0, -1, false, text)
  vim.bo.undolevels = vim.bo.undolevels
  for _ = 1, marks do local row = random(lines) set(row, random(8), options(row), random(5) == 0 and other or ns) end
end
local function list(label)
  local all = api.nvim_buf_get_extmarks(0, -1, 0, -1, { details = true })
  add(label, #all, fn.sha256(vim.inspect(all)), fn.line('$'))
  local row = random(fn.line('$'))
  add('around', row, api.nvim_buf_get_extmarks(0, ns, { row, 2 }, { row + 1, 0 }, { overlap = true }))
end
local function screen(label)
  vim.cmd('redraw!')
  local rows = {}
  for row = 1, vim.o.lines - 2 do
    local cells = {}
    for col = 1, vim.o.columns do cells[col] = fn.screenstring(row, col) end
    rows[row] = table.concat(cells)
  end
  add('screen', label, rows)
end
local function keys(k) api.nvim_feedkeys(api.nvim_replace_termcodes(k, true, true, true), 'ntx', false) end

-- 1. random edits
local function edit()
  local last = fn.line('$')
  local row = random(last)
  local kind = random(14)
  if kind == 0 then api.nvim_buf_set_lines(0, row, math.min(last, row + random(30)), false, { 'new', '한' })
  elseif kind == 1 then api.nvim_buf_set_lines(0, row, row, false, { 'a', 'b', 'c' })
  elseif kind == 2 then keys((row + 1) .. 'G' .. (random(9) + 1) .. 'dd')
  elseif kind == 3 then keys((row + 1) .. 'G' .. random(8) .. 'lx')
  elseif kind == 4 then keys((row + 1) .. 'GIab<Esc>')
  elseif kind == 5 then keys((row + 1) .. 'GyyP')
  elseif kind == 6 then vim.cmd(('%d,%dmove %d'):format(1, math.min(last, 1 + random(8)), last))
  elseif kind == 7 then keys((row + 1) .. 'G3J')
  elseif kind == 8 then pcall(api.nvim_buf_set_text, 0, row, 1, math.min(row + 2, last - 1), 0, { 'm', 'n' })
  elseif kind == 9 then for _ = 1, 20 do local at = random(last) set(at, random(4), options(at)) end
  elseif kind == 10 then for id = random(10), 400, 9 do api.nvim_buf_del_extmark(0, ns, id) end
  elseif kind == 11 then api.nvim_buf_clear_namespace(0, ns, row, row + random(20))
  elseif kind == 12 then for id = 1, 60, 7 do if #api.nvim_buf_get_extmark_by_id(0, ns, id, {}) > 0 then set(random(last), 0, { id = id }) end end
  else vim.cmd('silent! %s/line \\(\\d\\)/L\\1/') end
end
for round = 1, 4 do
  buffer(120, 450)
  list('start')
  for step = 1, 60 do
    add('step', round, step, pcall(edit))
    list('after')
    if step % 7 == 0 then vim.cmd('silent! undo') list('undo') end
    if step % 14 == 0 then vim.cmd('silent! redo') list('redo') end
  end
  screen('edited')
  for _ = 1, 90 do vim.cmd('silent! undo') end
  list('all undone')
end

-- 2. listeners that change the text and the marks while an edit moves them
for case = 1, 3 do
  buffer(60, 200)
  local calls = 0
  api.nvim_buf_attach(0, false, {
    on_bytes = function(_, _, _, ...)
      add('bytes', ...)
      calls = calls + 1
      if calls > 30 then return true end
      if case == 1 then add(pcall(api.nvim_buf_set_text, 0, 3, 0, 3, 1, { 'Q', 'R' }))
      elseif case == 2 then for id = calls, 200, 11 do api.nvim_buf_del_extmark(0, ns, id) end
      else for i = 1, 25 do set(i, 1, { id = 1000 + i, end_row = i + 2, invalidate = true }) end end
    end,
  })
  for step = 1, 25 do add('step', case, step, pcall(edit)) list('after') end
end

-- 3. providers that change the marks of the lines being drawn
local changes = {
  function(row) set(row, 2, { id = 700 + row, virt_text = { { 'P' .. row, 'Error' } }, virt_text_pos = 'inline' }) end,
  function(row) set(row + 1, 0, { id = 800, virt_text = { { 'next ' .. row, 'Error' } }, virt_text_pos = 'overlay' }) end,
  function(row) for id = row + 1, 300, 20 do api.nvim_buf_del_extmark(0, other, id) end set(row, 0, { id = 900 }, other) end,
  function(row) for i = 1, 30 do set(40 + i, 0, { id = 2000 + i + 40 * (row % 2) }) end end,
  function(row) api.nvim_buf_clear_namespace(0, other, row, row + 1) set(row, 4, { virt_text = { { 'C', 'Todo' } }, ephemeral = true }) end,
}
for case, change in ipairs(changes) do
  buffer(60, 200)
  local lines = 0
  local provider = api.nvim_create_namespace('provider')
  api.nvim_set_decoration_provider(provider, {
    on_win = function() return true end,
    on_line = function(_, _, _, row) lines = lines + 1 if lines < 300 then change(row) end end,
  })
  for _, top in ipairs({ 1, 9, 30, 2 }) do
    fn.winrestview({ topline = top, lnum = top })
    screen('provider ' .. case)
  end
  api.nvim_set_decoration_provider(provider, {})
  list('provider')
end

-- 4. 'foldexpr' that changes marks while virtual lines are counted
for case = 1, 3 do
  buffer(60, 200)
  _G.level = function()
    local row = vim.v.lnum - 1
    if case == 1 then set(row, 0, { id = 3000 + row })
    elseif case == 2 then for i = 0, 12 do set(50, i, { id = 4000 + i + row % 3 }) end
    else set(row, 1, { id = 5000, virt_text = { { 'fold', 'Todo' } } }) end
    return row % 10 > 6 and 1 or 0
  end
  vim.wo.foldmethod, vim.wo.foldexpr, vim.wo.foldenable = 'expr', 'v:lua.level()', true
  for _, k in ipairs({ 'gg', '<C-f>', 'G', '<C-b>', 'zR', '10Gdd', 'u', 'zM' }) do
    keys(k)
    screen('fold ' .. case .. k)
  end
  vim.wo.foldmethod, vim.wo.foldexpr = 'manual', '0'
  list('fold')
end

-- 5. inline text at the cursor: insert mode stands before it, normal mode after it
buffer(5, 0)
_G.note = function(where) add(where, fn.mode(), fn.col('.'), fn.wincol(), fn.virtcol('.')) end
vim.keymap.set({ 'i', 'n' }, '<F2>', '<Cmd>lua note("key")<CR>')
for _, right in ipairs({ true, false }) do
  api.nvim_buf_clear_namespace(0, ns, 0, -1)
  for _, col in ipairs({ 0, 3 }) do
    set(1, col, { virt_text = { { 'INLINE', 'Todo' } }, virt_text_pos = 'inline', right_gravity = right })
  end
  for _, k in ipairs({ 'i', 'a', 'I', 'A', 'R', 'gi' }) do
    for _, start in ipairs({ '2G0', '2G03l', '2G$' }) do
      api.nvim_feedkeys(api.nvim_replace_termcodes(start .. '<F2>' .. k .. '<F2><Right><F2><Left><F2><Esc><F2>', true, true, true), 'mtx', false)
    end
  end
end
fn.writefile(out, 'out')
vim.cmd('qall!')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "s.lua").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.lua", "-c", "cquit"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=300,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-900:]}"
        return out.read_text(errors="replace").splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    bad = [i for i in range(max(len(want), len(got))) if want[i : i + 1] != got[i : i + 1]]
    if bad:
        first = bad[0]
        for label, rows in (("nvim", want), ("rvim", got)):
            print(f"{label}:", *(row[:1200] for row in rows[max(first - 2, 0) : first + 1]), sep="\n  ")
        print(f"extmark_walk_change_parity: {len(bad)} rows differ, first {first} ({len(got)} rows, nvim {len(want)})")
        return 1
    assert len(want) > 1000, f"only {len(want)} rows"
    print(f"extmark_walk_change_parity: {len(want)} rows equal")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
