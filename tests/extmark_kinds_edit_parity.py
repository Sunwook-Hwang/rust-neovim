#!/usr/bin/env python3
"""Extmarks of every kind end up where nvim puts them after every kind of edit, undo and redo.

Each edit runs in a buffer that holds virtual text at all positions, virtual lines, signs, conceal,
urls, ranges, right gravity, `invalidate` and `undo_restore` marks. The marks are listed with all the
options of nvim_buf_get_extmarks, before and after undo and redo, with the arguments that on_bytes and
on_lines got. A second pass has listeners that delete marks, clear the namespace, set marks and change
the text while the edit runs. The screen is compared once per edit too.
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
vim.o.lines, vim.o.columns, vim.o.conceallevel, vim.o.signcolumn = 24, 70, 2, 'auto:4'
vim.o.swapfile, vim.o.shiftwidth, vim.o.expandtab, vim.o.undolevels = false, 2, true, 1000
local ns, other = api.nvim_create_namespace('kinds'), api.nvim_create_namespace('other')
local long = ('long 한글 text '):rep(60)
local text = { 'first line of text', '한글 두 번째 줄', '\tindented (one)', '', 'delta five', 'alpha six', 'charlie 7', long, 'x', 'last line' }
local function set(row, col, opts, space)
  local ok, id = pcall(api.nvim_buf_set_extmark, 0, space or ns, row, col, opts)
  add('set', ok and id or tostring(id))
end
local kinds = { 'eol', 'eol_right_align', 'inline', 'overlay', 'right_align' }
local function marks()
  for i, pos in ipairs(kinds) do set(i - 1, 0, { virt_text = { { 'v' .. pos, 'Error' } }, virt_text_pos = pos }) end
  set(1, 4, { virt_text = { { 'W', 'Todo' } }, virt_text_win_col = 30, hl_mode = 'blend' })
  set(0, 3, { virt_lines = { { { 'below', 'Todo' } }, { { 'below 2', 'Todo' } } } })
  set(2, 0, { virt_lines = { { { 'above', 'Todo' } } }, virt_lines_above = true, virt_lines_leftcol = true })
  set(0, 0, { sign_text = 'S1', sign_hl_group = 'Error', priority = 20 })
  set(4, 0, { sign_text = 'S2', number_hl_group = 'Todo', line_hl_group = 'Visual', end_row = 6 })
  set(5, 0, { sign_text = 'S3', cursorline_hl_group = 'Todo', invalidate = true, undo_restore = false })
  set(0, 6, { end_col = 10, conceal = '*', hl_group = 'Search' })
  set(4, 0, { end_col = 5, url = 'https://example.com' })
  set(1, 3, { end_row = 5, end_col = 2, hl_group = 'Search', hl_eol = true, right_gravity = false, end_right_gravity = true })
  set(5, 2, { end_row = 5, end_col = 5, hl_group = 'Todo', invalidate = true })
  set(6, 1, { end_row = 8, end_col = 0, hl_group = 'Todo', invalidate = true, undo_restore = false })
  set(7, 5, { right_gravity = false })
  set(7, 5, { id = 900 })
  set(7, 300, { end_col = 310, hl_group = 'Search', priority = 7 })
  set(9, 9, { strict = false, end_row = 9, end_col = 400 })
  set(3, 0, { invalidate = true })
  set(6, 0, { end_col = 3, spell = true, ui_watched = true }, other)
end
local function list(label)
  add(label, api.nvim_buf_get_extmarks(0, -1, 0, -1, { details = true }))
  add('reverse', api.nvim_buf_get_extmarks(0, ns, -1, 0, { limit = 5 }))
  add('range', api.nvim_buf_get_extmarks(0, ns, { 1, 2 }, { 6, 0 }, {}), api.nvim_buf_get_extmarks(0, ns, { 1, 2 }, { 6, 0 }, { overlap = true }))
  for _, kind in ipairs({ 'sign', 'virt_text', 'virt_lines', 'highlight' }) do
    add(kind, #api.nvim_buf_get_extmarks(0, -1, 0, -1, { type = kind }), api.nvim_buf_get_extmarks(0, -1, 0, -1, { type = kind, limit = 2 }))
  end
  add('id', api.nvim_buf_get_extmark_by_id(0, ns, 900, { details = true }), api.nvim_buf_get_extmark_by_id(0, ns, 3, {}))
  add('text', fn.sha256(table.concat(api.nvim_buf_get_lines(0, 0, -1, false), '\n')), fn.line('$'), fn.getpos('.'))
end
local function screen()
  vim.cmd('redraw!')
  local rows = {}
  for row = 1, vim.o.lines - 2 do
    local cells = {}
    for col = 1, vim.o.columns do cells[col] = fn.screenstring(row, col) end
    rows[row] = table.concat(cells)
  end
  add('screen', rows)
end
local function keys(k) return function() api.nvim_feedkeys(api.nvim_replace_termcodes(k, true, true, true), 'ntx', false) end end
local function ex(c) return function() vim.cmd(c) end end
local function lines(first, last, new) return function() api.nvim_buf_set_lines(0, first, last, true, new) end end
local edits = {
  keys('ggIab<Esc>'), keys('gg5lxx'), keys('2Gx'), keys('2GA글<Esc>'), keys('gg6lD'), keys('ggdd'), keys('Gdd'), keys('3GdG'), keys('ggdG'),
  keys('ggdj'), keys('2Gddp'), keys('2Gddkp'), keys('2GyyP'), keys('ggJ'), keys('gg4J'), keys('gggJ'), keys('5Gcc new<Esc>'),
  keys('5Go<Esc>'), keys('5GOabc<Esc>'), keys('gg5li<CR><Esc>'), keys('2G3li<CR>x<BS><BS><BS><Esc>'), keys('8G300l100x'), keys('8G500lD'),
  keys('gg0<C-v>3j3ld'), keys('gg0<C-v>3jIzz<Esc>'), keys('gg0<C-v>3jAzz<Esc>'), keys('gg0<C-v>2j2ly5GP'), keys('gg0<C-v>3jcq<Esc>'), keys('gg0<C-v>2j3lrx'),
  keys('ggv2jd'), keys('gg4lvjj~'), keys('ggVjy5Gp'), keys('gg>G'), keys('3G<<'), keys('ggwcwword<Esc>'), keys('ggRnew<Esc>'), keys('ggguG'), keys('gggUG'), keys('5G3<C-a>'), keys('7GwRa<BS><BS><Esc>'),
  ex('1move 5'), ex('5move 0'), ex('2,4move $'), ex('sort'), ex('sort!'), ex('5,7sort'), ex('1copy 3'), ex('%s/e/EE/g'), ex([[1s/line/a\rb/]]), ex([[%s/\n//]]), ex('g/e/d'), ex('g/a/move 0'), ex('v/e/s/^/>/'),
  ex('normal! ggqqxjq3@q'), ex('2,5join'), ex('2,5join!'), ex('retab! 4'), ex('1,3center 60'), ex('1,3d | 2put'), ex('5,6!tr a-z A-Z'), ex([[2put =['p','q'] ]]), ex('undojoin | normal! ggx'),
  lines(0, 1, { 'A' }), lines(0, 0, { 'A', 'B' }), lines(4, 5, {}), lines(9, 10, { 'Z' }), lines(10, 10, { 'Z' }), lines(0, -1, {}), lines(0, -1, { 'only' }), lines(2, 6, { 'c', 'd' }), lines(7, 8, { long .. long }),
  function() api.nvim_buf_set_text(0, 0, 2, 2, 1, { 'mid', 'dle' }) end, function() api.nvim_buf_set_text(0, 7, 300, 7, 305, { '' }) end, function() api.nvim_buf_set_text(0, 9, 9, 9, 9, { '!' }) end,
  function() fn.setline(1, { 'one', 'two' }) end, function() fn.append(0, 'zero') end, function() fn.append('$', { 'e', 'f' }) end, function() fn.deletebufline('%', 2, 4) end, function() fn.setline(8, 'short') end,
  function() api.nvim_buf_clear_namespace(0, ns, 1, 5) end, function() api.nvim_buf_clear_namespace(0, -1, 0, -1) set(0, 1, {}) end, function() api.nvim_buf_clear_namespace(0, other, 0, -1) set(0, 1, {}, other) end,
  function() add(api.nvim_buf_del_extmark(0, ns, 900), api.nvim_buf_del_extmark(0, ns, 900), api.nvim_buf_del_extmark(0, other, 4)) set(1, 1, { id = 5 }) set(1, 1, { id = 5, end_row = 3 }) set(2, 0, { id = 9, sign_text = 'N' }) set(2, 0, { id = 9, hl_group = 'Todo', end_col = 1 }) set(1, 0, { id = 2000 }) set(1, 0, {}) end,
}
local cases = 0
local function run(edit, listener)
  cases = cases + 1
  vim.cmd('enew!')
  api.nvim_buf_set_lines(0, 0, -1, false, text)
  -- the lines are an undo step of their own
  vim.bo.undolevels = vim.bo.undolevels
  marks()
  local calls, active = 0, true
  api.nvim_buf_attach(0, false, {
    on_bytes = function(_, _, _, ...)
      if not active then return true end
      add('bytes', ...)
      if listener then listener('bytes', calls) end
      calls = calls + 1
    end,
    on_lines = function(_, _, _, ...)
      if not active then return true end
      add('lines', ...)
      if listener then listener('lines', calls) end
      calls = calls + 1
    end,
  })
  add('edit', cases, pcall(edit))
  list('after')
  if not listener then screen() end
  for _, command in ipairs({ 'undo', 'redo', 'undo', 'undo 0' }) do
    add(command, pcall(vim.cmd, 'silent! ' .. command))
    list(command)
  end
  active = false
  vim.cmd('silent! bwipeout!')
end
for _, edit in ipairs(edits) do run(edit) end
local listeners = {
  function(_, n) if n < 3 then api.nvim_buf_clear_namespace(0, -1, 0, -1) end end,
  function(_, n) for id = 1, 25 do if id % 3 == n % 3 then api.nvim_buf_del_extmark(0, ns, id) end end end,
  function(kind, n) if n < 6 then set(0, 0, { sign_text = 'L', end_row = 1, invalidate = true }) set(1, 0, { virt_text = { { kind } } }, other) end end,
}
for _, listener in ipairs(listeners) do
  for i, edit in ipairs(edits) do if i % 2 == 1 then run(edit, listener) end end
end
-- a line of an empty buffer
for _, edit in ipairs({ keys('dd'), keys('ix<Esc>'), keys('o<Esc>'), lines(0, 1, { 'a', 'b' }), lines(0, 0, { 'a' }), lines(0, -1, {}) }) do
  vim.cmd('enew!')
  set(0, 0, { sign_text = 'E' }) set(0, 0, { right_gravity = false }) set(0, 0, { invalidate = true })
  add('empty', pcall(edit)) list('empty')
  vim.cmd('silent! undo') list('empty undo')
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
        start = max((i for i in range(first + 1) if want[i : i + 1] and '"edit"' in want[i][:12]), default=0)
        print("case:", want[start][:200] if want else "", f"(row {start})")
        for label, rows in (("nvim", want), ("rvim", got)):
            print(f"{label}:", *(row[:1500] for row in rows[max(first - 1, 0) : first + 2]), sep="\n  ")
        print(f"extmark_kinds_edit_parity: {len(bad)} rows differ, first {first} ({len(got)} rows, nvim {len(want)})")
        return 1
    assert len(want) > 8000, f"only {len(want)} rows"
    print(f"extmark_kinds_edit_parity: {len(want)} rows equal")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
