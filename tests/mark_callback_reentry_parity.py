#!/usr/bin/env python3
"""Lua code that runs while the marks are walked or drawn can set, delete and read marks and change text.

Each callback that a redraw or a change of the text runs (the callbacks of a decoration provider,
'foldexpr', 'foldtext', 'statuscolumn', 'statusline', 'winbar', on_bytes, on_lines, 'indentexpr')
runs each action once per call: set marks of all kinds, replace one, delete one, clear a namespace,
list them, look one up, place and unplace signs, change the text, redraw, move the cursor.

What the action gave, the marks that are left, the text and the screen are the same as in nvim. An
action that frees marks in code that nvim runs while it uses them makes nvim read freed memory and
crash: there only rvim runs, and has to go on and keep the right marks.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local api, fn = vim.api, vim.fn
local frees = vim.env.MARKS_FREED == '1'
local out = assert(io.open('out', 'w'))
local function add(...) out:write(vim.inspect({ ... }, { newline = ' ', indent = '' }), '\n') end
vim.o.lines, vim.o.columns, vim.o.conceallevel, vim.o.signcolumn = 16, 60, 2, 'auto:3'
vim.o.swapfile, vim.o.laststatus, vim.o.undolevels = false, 2, 1000
local ns, other, prov = api.nvim_create_namespace('a'), api.nvim_create_namespace('b'), api.nvim_create_namespace('p')
fn.sign_define('Sg', { text = 'sg', texthl = 'Error', linehl = 'Visual' })
local function set(row, col, opts, space) return api.nvim_buf_set_extmark(0, space or ns, row, col, opts) end
local function marks(space, base)
  set(base, 1, { virt_text = { { 'inl', 'Error' }, { 'ine' } }, virt_text_pos = 'inline' }, space)
  set(base, 0, { virt_text = { { 'eol', { 'Todo', 'Error' } } }, end_col = 4, hl_group = { 'Search', 'Todo' } }, space)
  set(base, 2, { virt_text = { { 'OV', 'Todo' } }, virt_text_pos = 'overlay', virt_lines = { { { 'both', 'Todo' } } } }, space)
  set(base + 1, 0, { virt_lines = { { { 'below', 'Todo' } }, { { 'below 2' } } } }, space)
  set(base + 1, 0, { virt_lines = { { { 'above', 'Todo' } } }, virt_lines_above = true }, space)
  set(base + 1, 0, { sign_text = 'S1', sign_hl_group = 'Error', number_hl_group = 'Todo' }, space)
  set(base, 5, { end_row = base + 2, end_col = 3, hl_group = 'Visual', hl_eol = true, url = 'https://example.com' }, space)
  set(base + 2, 1, { end_col = 4, conceal = '*' }, space)
  set(base + 3, 0, { end_col = 0, end_row = base + 4, conceal_lines = '' }, space)
end
local actions = {
  set = function() marks(other, 2) end,
  replace = function(n) set(n % 4, 0, { id = 1, virt_text = { { 'new' .. n % 3 } }, virt_text_pos = 'inline' }) set(1, 0, { id = 4, virt_lines = { { { 'new line' } } } }) end,
  list = function(n) return #api.nvim_buf_get_extmarks(0, -1, 0, -1, { details = true, overlap = true }), api.nvim_buf_get_extmark_by_id(0, ns, 1 + n % 9, {}) end,
  signs = function(n) fn.sign_place(77, 'g', 'Sg', '%', { lnum = 1 + n % 5 }) return #fn.sign_getplaced('%', { group = '*' })[1].signs end,
  text = function(n) api.nvim_buf_set_lines(0, 1, 2, true, { 'changed ' .. n, 'more' }) end,
  redraw = function() vim.cmd('redraw') end,
  cursor = function(n) api.nvim_win_set_cursor(0, { 1 + n % 4, 0 }) end,
}
local freeing = {
  delete = function(n) return api.nvim_buf_del_extmark(0, ns, 1 + n % 9) end,
  clear = function() api.nvim_buf_clear_namespace(0, -1, 0, -1) end,
  clear_and_set = function() api.nvim_buf_clear_namespace(0, -1, 0, -1) marks(ns, 0) marks(other, 1) end,
  unplace = function() fn.sign_unplace('*') fn.sign_undefine('Sg') fn.sign_define('Sg', { text = 'sg' }) end,
  undo = function() vim.cmd('silent! undo') end,
}
local current, calls, busy
local function call(where, ...)
  if busy or not current then return end
  calls = calls + 1
  if calls > 150 then return end
  busy = true
  local ok, a, b = pcall(current, calls)
  busy = false
  if not frees then add(where, calls, ok, ok and a or tostring(a):gsub('^.-:%d+: ', ''), b, ...) end
end
_G.call = call
_G.fold = function(l) call('foldexpr') return l % 6 == 4 and '>1' or l % 6 == 5 and '1' or '0' end
_G.foldtext = function() call('foldtext') return { { 'fold ', 'Error' }, { 'text' .. vim.v.foldstart, 'Todo' } } end
_G.column = function() call('statuscolumn') return vim.v.lnum % 10 .. '|' end
_G.line = function() call('statusline') return 'st' end
_G.indent = function() call('indentexpr') return 2 end
local function provider(name)
  return function()
    local callbacks = {}
    callbacks[name] = function(_, a, b, c)
      call(name)
      if name == 'on_line' then
        pcall(set, c, 0, { ephemeral = true, virt_text = { { 'eph' .. c, 'Error' } }, virt_text_pos = c % 2 == 0 and 'right_align' or 'inline', hl_group = 'Todo', end_row = c + 1, end_col = 0, url = 'u' .. c }, prov)
      end
    end
    -- lines and marks are drawn with a provider that says yes to each window
    callbacks.on_win = callbacks.on_win or function() return true end
    api.nvim_set_decoration_provider(prov, callbacks)
  end
end
local of_marks = { Error = true, Todo = true, Search = true, Visual = true }
local function option(name, value) return function() vim.wo[name] = value end end
local places = {
  on_start = provider('on_start'), on_buf = provider('on_buf'), on_win = provider('on_win'), on_line = provider('on_line'), on_end = provider('on_end'),
  _on_conceal_line = provider('_on_conceal_line'), _on_spell_nav = provider('_on_spell_nav'),
  -- asked for the attributes of each highlight that a mark names, in the middle of the walk over them
  _on_hl_def = function()
    api.nvim_set_decoration_provider(prov, { _on_hl_def = function(_, _, name)
      if of_marks[name] then call('_on_hl_def', name) end
      return { fallback = #name % 2 == 0, bold = true }
    end })
    api.nvim_set_hl_ns(prov)
  end,
  foldexpr = function() vim.wo.foldexpr = 'v:lua.fold(v:lnum)' vim.wo.foldmethod = 'expr' end,
  foldtext = function() vim.wo.foldtext = 'v:lua.foldtext()' vim.wo.foldmethod = 'manual' vim.cmd('5,7fold') end,
  statuscolumn = option('statuscolumn', '%{%v:lua.column()%}'),
  statusline = option('statusline', '%{%v:lua.line()%}'),
  winbar = option('winbar', '%{%v:lua.line()%}'),
  indentexpr = function() vim.bo.indentexpr = 'v:lua.indent()' end,
  on_bytes = function() api.nvim_buf_attach(0, false, { on_bytes = function(_, _, _, ...) call('on_bytes', ...) end }) end,
  on_lines = function() api.nvim_buf_attach(0, false, { on_lines = function(_, _, _, ...) call('on_lines', ...) end }) end,
}
-- In nvim these run while a redraw uses the marks: it crashes when one of them frees a mark.
local in_a_line = { _on_conceal_line = true, _on_hl_def = true, foldexpr = true, foldtext = true, statuscolumn = true, statusline = true, winbar = true }
local function screen()
  local rows = {}
  for row = 1, vim.o.lines - 1 do
    local cells = {}
    for col = 1, vim.o.columns do cells[col] = fn.screenstring(row, col) end
    rows[row] = table.concat(cells)
  end
  return rows
end
local function sorted(t) local k = vim.tbl_keys(t) table.sort(k) return k end
local function run(place, name, action)
  vim.cmd('silent! only! | enew!')
  local lines = {}
  for i = 1, 30 do lines[i] = 'line ' .. i .. ' of 한글 text misstake' end
  api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.bo.undolevels = vim.bo.undolevels
  marks(ns, 0)
  add('case', place, name)
  out:flush()
  calls, busy, current = 0, false, action
  places[place]()
  local steps = {
    'redraw!', 'normal! x', 'redraw', 'normal! 3Gddp', 'redraw', 'normal! zE', 'normal! gg', 'silent! normal! ]s', '1,3>', 'normal! gg=j',
    'normal! u', 'redraw!', 'vsplit', 'redraw!', 'normal! 5Gzt', 'redraw', 'normal! ' .. api.nvim_replace_termcodes('<C-d><C-u>', true, true, true),
  }
  for _, step in ipairs(steps) do
    if step ~= 'normal! zE' or vim.wo.foldmethod == 'manual' and place ~= 'foldtext' then
      local ok, err = pcall(vim.cmd, step)
      if not ok and not frees then add(step, tostring(err):match('Vim.*') or err) end
    end
  end
  current = nil
  add('text', fn.line('$'), api.nvim_buf_get_lines(0, 0, 8, false))
  if not frees then add('marks', api.nvim_buf_get_extmarks(0, -1, 0, -1, { details = true })) end
  -- and it goes on as if nothing had been
  api.nvim_set_hl_ns(0)
  api.nvim_buf_set_lines(0, 0, -1, false, lines)
  api.nvim_buf_clear_namespace(0, -1, 0, -1)
  marks(ns, 0)
  api.nvim_set_decoration_provider(prov, {})
  vim.cmd('silent! only! | redraw!')
  add('marks again', #api.nvim_buf_get_extmarks(0, -1, 0, -1, {}), screen())
  vim.cmd('silent! bwipeout!')
end
vim.o.spell, vim.o.spelllang = false, 'en'
for _, place in ipairs(sorted(places)) do
  if frees == (in_a_line[place] or false) then
    for _, name in ipairs(sorted(freeing)) do run(place, name, freeing[name]) end
  end
  if not frees then
    for _, name in ipairs(sorted(actions)) do
      if not (in_a_line[place] and name == 'replace') then run(place, name, actions[name]) end
    end
  end
end
if frees then
  for _, place in ipairs(sorted(in_a_line)) do run(place, 'replace', actions.replace) end
end
add('end')
out:close()
vim.cmd('qall!')
"""


def run(binary: str, frees: bool) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "s.lua").write_text(SCRIPT)
        env = editor_env(binary, home)
        env["MARKS_FREED"] = str(int(frees))
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.lua", "-c", "cquit"],
            cwd=home, env=env, stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=300,
        )  # fmt: skip
        out = home / "out"
        rows = out.read_text(errors="replace").splitlines() if out.exists() else [""]
        assert rows[-1:] == ['{ "end" }'], (
            f"{binary}: exit {done.returncode} in {[row for row in rows if '\"case\"' in row[:10]][-1:]}: {done.stderr[-1500:]}"
        )
        return rows


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path()), False), run(rvim, False)
    bad = [i for i in range(max(len(want), len(got))) if want[i : i + 1] != got[i : i + 1]]
    if bad:
        first = bad[0]
        start = max((i for i in range(first + 1) if want[i : i + 1] and '"case"' in want[i][:10]), default=0)
        print("case:", want[start][:200] if want else "", f"(row {start})")
        for label, rows in (("nvim", want), ("rvim", got)):
            print(f"{label}:", *(row[:1500] for row in rows[max(first - 1, 0) : first + 2]), sep="\n  ")
        print(f"mark_callback_reentry_parity: {len(bad)} rows differ, first {first} ({len(got)} rows, nvim {len(want)})")
        return 1
    freed = run(rvim, True)
    again = {row for row in freed if '"marks again"' in row[:20]}
    assert len(again) >= 1 and all('"marks again", 9,' in row for row in again), again
    print(f"mark_callback_reentry_parity: {len(want)} rows equal, {len(freed)} rows of freed marks")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
