#!/usr/bin/env python3
"""A character that joins the one before it, with nothing to join (an emoji modifier, Thai SARA AM, a
combining accent at the line start or after a TAB, a control character or an illegal byte), stands on
a space of its own in the same cells as in nvim 0.12.6: in buffer text, at the right screen edge, with
'list', 'rightleft' and conceal characters, in virtual text, signs, 'statuscolumn', 'statusline',
'listchars', folds, floats, the popup menu, the command line and messages.

    lone_joining_character_parity.py <editor binary>
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local joining = {'\u{1F3FD}', '\u{E33}', '\u{EB3}', '\u{301}', '\u{200D}', '\u{FE0F}', '\u{1161}', '\u{11A8}', '\u{903}',
  '\u{64B}', '\u{1F1E6}', '\u{20E3}', '\u{E0061}', '\u{D4E}'}
local before = {'', '\t', '\1', '\u{200B}', '\x80', '\xF0\x9F', 'a', '한', '  ', '\u{85}', '\u{FFFD}', '\u{1F44D}\t'}
local after = {'xy', '\u{301}xy', '', '한\u{1F3FD}y'}
vim.o.lines, vim.o.columns, vim.o.shortmess = 30, 40, vim.o.shortmess .. 'I'
local ns, out = vim.api.nvim_create_namespace('a'), {}
local function shown(name)
  vim.cmd('redraw')
  local rows = {}
  for row = 1, vim.o.lines do
    local cells = {}
    for column = 1, vim.o.columns do cells[column] = vim.fn.screenstring(row, column) end
    rows[row] = table.concat(cells, '|'):gsub('[| ]+$', '')
  end
  out[#out + 1] = (name .. '\t' .. table.concat(rows, '\\n')):gsub('[^ -~\t]', function(c) return ('<%02x>'):format(c:byte()) end)
end
local function try(name, ...)
  local ok, message = pcall(...)
  shown(name .. (ok and '' or ' ' .. (message:match('E%d+: .*') or message)))
end
for j, char in ipairs(joining) do
  vim.cmd('silent! only! | enew!')
  local lines = {}
  for _, a in ipairs(before) do for _, b in ipairs(after) do lines[#lines + 1] = a .. char .. b end end
  for start = 1, #lines, 24 do
    vim.api.nvim_buf_set_lines(0, 0, -1, false, vim.list_slice(lines, start, start + 23))
    for _, options in ipairs({'', 'list', 'rightleft', 'list listchars=tab:<->,nbsp:+', 'nowrap', 'display=uhex', 'number'}) do
      vim.cmd('set nolist norightleft listchars& wrap display& nonumber ' .. options)
      shown(j .. ' text ' .. options)
    end
    vim.cmd('set nonumber')
  end
  -- At the right edge of the screen, and scrolled sideways.
  lines = {}
  for width = 36, 40 do for _, a in ipairs({'', '\t', '\1'}) do lines[#lines + 1] = ('z'):rep(width) .. a .. char .. 'xy' end end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  shown(j .. ' edge')
  vim.cmd('set nowrap')
  for left = 37, 41 do vim.fn.winrestview({leftcol = left, lnum = 1, col = 41}) shown(j .. ' leftcol ' .. left) end
  vim.cmd('set wrap')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'one two', '\t' .. char .. 'x', 'three', 'four', char, 'five'})
  local mark = vim.api.nvim_buf_set_extmark
  try(j .. ' overlay', mark, 0, ns, 0, 2, {virt_text = {{char .. 'v'}}, virt_text_pos = 'overlay'})
  try(j .. ' inline', mark, 0, ns, 2, 2, {virt_text = {{'\t' .. char .. 'v'}}, virt_text_pos = 'inline'})
  try(j .. ' eol', mark, 0, ns, 3, 0, {virt_text = {{char}, {char .. 'w'}}})
  try(j .. ' lines', mark, 0, ns, 3, 0, {virt_lines = {{{char .. 'l'}}, {{'\t' .. char .. 'l'}}}})
  try(j .. ' sign', mark, 0, ns, 0, 0, {sign_text = char})
  try(j .. ' sign 2', mark, 0, ns, 2, 0, {sign_text = 'a' .. char})
  vim.o.conceallevel = 2
  try(j .. ' conceal', mark, 0, ns, 5, 1, {end_col = 3, conceal = char})
  vim.api.nvim_buf_clear_namespace(0, ns, 0, -1)
  try(j .. ' statuscolumn', vim.cmd, "set statuscolumn=" .. char .. "%l\\ " .. char)
  vim.cmd('set statuscolumn=')
  try(j .. ' statusline', vim.cmd, "set laststatus=2 statusline=" .. char .. "a%=" .. char)
  try(j .. ' winbar', vim.cmd, "set winbar=" .. char .. "b")
  try(j .. ' tabline', vim.cmd, "set showtabline=2 tabline=" .. char .. "t")
  vim.cmd('set statusline& winbar= tabline= showtabline=1')
  try(j .. ' listchars', vim.cmd, "set list listchars=eol:" .. char .. ",tab:<" .. char)
  try(j .. ' fillchars', vim.cmd, "set fillchars=eob:" .. char)
  vim.cmd('set nolist listchars& fillchars&')
  vim.o.foldtext = "'" .. char .. "f'"
  vim.cmd('2,3fold')
  shown(j .. ' foldtext')
  vim.cmd('normal! zE')
  try(j .. ' float', vim.api.nvim_open_win, 0, false, {relative = 'editor', row = 9, col = 20, width = 9, height = 5,
    border = 'single', title = char .. 'title'})
  vim.cmd('silent! only! | silent! fclose!')
  vim.cmd('echo "\\t' .. char .. 'm"')
  shown(j .. ' message')
  vim.cmd('echo "' .. char .. 'm"')
  shown(j .. ' message at the start')
  vim.keymap.set({'c', 'i'}, '<F2>', function() shown(j .. ' ' .. vim.fn.mode()) end)
  vim.api.nvim_feedkeys(vim.keycode(':' .. char .. 'x<C-v><Tab>' .. char .. '<F2><C-c>'), 'xt', false)
  vim.api.nvim_feedkeys(vim.keycode('S' .. char .. 'q<Tab>' .. char .. '<F2><Esc>'), 'xt', false)
  _G.items = {char .. 'item', 'q\t' .. char}
  vim.keymap.set('i', '<F3>', function() vim.fn.complete(1, _G.items) return '' end, {expr = false})
  vim.api.nvim_feedkeys(vim.keycode('S<F3><F2><C-e><Esc>'), 'xt', false)
end
vim.fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as home:
        script, out = Path(home, "t.lua"), Path(home, "out")
        script.write_text(SCRIPT)
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", str(script)]
        env = {**editor_env(binary, home), "OUT": str(out)}
        done = subprocess.run(command, env=env, cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=300)
        assert out.exists(), f"{binary}: no answer, {done.returncode} {done.stderr[-600:]!r}"
        return out.read_text().splitlines()


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    with ThreadPoolExecutor(2) as pool:
        actual, expected = pool.map(run, (Path(sys.argv[1]).resolve(), Path(oracle_path())))
    assert len(actual) == len(expected), f"{len(actual)} screens, the oracle has {len(expected)}"
    failures = [(a, e) for a, e in zip(actual, expected) if a != e]
    for a, e in failures[:6]:
        name, rows = e.split("\t", 1)
        print(name if a.startswith(name + "\t") else f"{name}, editor {a.split(chr(9))[0]}")
        pairs = zip(a.split("\t", 1)[1].split("\\n"), rows.split("\\n"))
        for row, (x, y) in [(row, pair) for row, pair in enumerate(pairs, 1) if pair[0] != pair[1]][:3]:
            print(f"  row {row} editor {x}\n  row {row} oracle {y}")
    print(f"{'FAIL' if failures else 'PASS'} {len(expected)} screens, {len(failures)} differ")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
