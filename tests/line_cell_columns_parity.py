#!/usr/bin/env python3
"""Screen columns of awkward text are the ones of nvim in every place that measures a line.

Drawing, clicks, operators, horizontal scroll and searches by column share one measure of a character.
'linebreak' keeps one measuring context for the whole drawn line, so the indent of 'breakindent' and
'showbreak' is known after the first break; with 'spell' the text can move while the line is drawn.
Lines hold invalid and cut-off bytes, composing characters, wide characters, tabs and control bytes.
Drawn cells with their attributes, cursor columns, registers and changed text must match nvim.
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
local function add(...) out[#out + 1] = vim.inspect({ ... }, { newline = ' ', indent = '' }):gsub('[\128-\255]', function(c)
  return ('\\x%02x'):format(c:byte()) end) end
local function keys(k) return api.nvim_replace_termcodes(k, true, true, true) end
local function where(tag)
  local v = fn.winsaveview()
  add(tag, v.lnum, v.col, v.coladd, v.curswant, v.leftcol, v.skipcol, v.topline, fn.virtcol('.'), fn.wincol(), fn.winline())
end
local function screen(tag)
  vim.cmd('redraw!')
  for row = 0, vim.o.lines - 3 do
    local text, marks = {}, {}
    for col = 0, vim.o.columns - 1 do
      local cell = api.nvim__inspect_cell(1, row, col)
      text[#text + 1] = cell[1]
      local attr = cell[2] or {}
      marks[#marks + 1] = (attr.undercurl or attr.underline) and 'u' or next(attr) and 'a' or '.'
    end
    add(tag, row, table.concat(text), table.concat(marks))
  end
end

local function text()
  return {
    '    indented words that are wrogn and mispeled in a long line of text that wraps, again and agian to the end',
    '\tTab first thn words\tand a tab betwen them\tfollowed by more-text/with.breaks;in:it and a sentnce. next',
    '  - list itme with 한글 단어 and 漢字 mixed into wrds, wide characters at the brder of the window 가나다라마바사',
    'bad \255 bytes \228\184 cut off \192\128 here \237\160\128 and \244\144\128\128 more \128\129 of them, wrpped aroud \255\254 the edge',
    'e\204\129 composing a\204\138\204\163 marks o\204\136 and \204\129 alone, \t\204\129 after a tab, 가\204\129 wide, x\204\129\204\130\204\131 three of them wrpped',
    'control \1\2\27 bytes \127 and \194\128 \194\160 nbsp \226\128\139 zero width \240\159\145\169\226\128\141\240\159\146\187 joined \240\159\135\176\240\159\135\183 flag wrds',
    'This sentence stops at the end of the',
    'the next line repeats the last word',
    '\255', '\204\129', '\t', '',
    ('longwordwithoutanybreaks'):rep(4),
  }
end
local function fresh(columns, options)
  vim.cmd('silent! only | silent! %bwipeout! | set all& | set belloff=all noswapfile laststatus=0 noshowcmd noruler spelllang=en')
  vim.o.lines, vim.o.columns = 24, columns
  vim.cmd('syntax off')
  if options ~= '' then vim.cmd('set ' .. options) end
  api.nvim_buf_set_lines(0, 0, -1, false, text())
end

-- Drawn cells: every break of a line measures with the context of its first break.
local wraps = { 'linebreak', 'linebreak breakindent', 'linebreak showbreak=+>', 'linebreak breakindent showbreak=>>\\ ',
  'linebreak breakindent showbreak=>>\\  breakindentopt=shift:3,sbr', 'linebreak breakindent breakindentopt=min:5,shift:-2',
  'linebreak breakindent breakindentopt=list:-1 showbreak=:', 'linebreak breakindent showbreak=é- number cpoptions+=n',
  'linebreak list listchars=tab:>-,trail:~,nbsp:+,eol:$ breakindent', 'linebreak breakindent breakat=\\ -/ tabstop=5 numberwidth=6 number',
  'nolinebreak breakindent showbreak=>', 'linebreak breakindent smoothscroll foldcolumn=2' }
for _, columns in ipairs({ 17, 31, 46 }) do
  for _, option in ipairs(wraps) do
    for _, spell in ipairs({ '', ' spell', ' spell spellcapcheck=[.] cursorline' }) do
      for _, top in ipairs({ 1, 4 }) do
        fresh(columns, option .. spell)
        local ns = api.nvim_create_namespace('cells')
        if top == 4 then
          api.nvim_buf_set_extmark(0, ns, 4, 6, { virt_text = { { 'inline 가 text' } }, virt_text_pos = 'inline' })
          api.nvim_buf_set_extmark(0, ns, 3, 5, { end_col = 9, conceal = '*' })
        end
        vim.cmd('normal! ' .. top .. 'Gzt')
        screen(columns .. option .. spell .. top)
        where('after')
      end
    end
  end
end

-- Clicks and drags on every cell.
for _, option in ipairs({ 'nowrap', 'nowrap sidescroll=1 list', 'wrap', 'linebreak breakindent showbreak=>>', 'display=uhex', 'virtualedit=all', 'nowrap virtualedit=all' }) do
  fresh(37, option)
  vim.cmd('normal! 4Gzt')
  if option:find('nowrap') then vim.cmd('normal! 7zl') end
  vim.cmd('redraw')
  local view = fn.winsaveview()
  for row = 0, 8 do
    for col = 0, 36 do
      fn.winrestview(view)
      vim.cmd('redraw')
      api.nvim_input_mouse('left', 'press', '', 0, row, col)
      fn.getchar(0)
      local at = fn.getmousepos()
      add(option, row, col, at.line, at.column, at.coladd)
      vim.cmd('normal! ' .. keys('<LeftMouse>'))
      where('click')
    end
  end
end

-- Columns of every byte, both ways.
for _, option in ipairs({ '', 'nowrap', 'linebreak breakindent showbreak=>>', 'list listchars=tab:>-', 'display=uhex', 'ambiwidth=double' }) do
  fresh(37, option)
  for lnum = 1, fn.line('$') do
    for col = 1, #fn.getline(lnum) + 1 do
      local p = fn.screenpos(0, lnum, col)
      add(option, lnum, col, fn.virtcol({ lnum, col }, true), p.row, p.col, p.curscol, p.endcol)
    end
    for vcol = 1, 60 do add('virtcol2col', lnum, vcol, fn.virtcol2col(0, lnum, vcol)) end
    fn.cursor(1, 1)
    for _, pattern in ipairs({ '\\%13v.', '\\%<9v.\\%>8v', '\\%>40v.', '\\%20c.', '.\\%30v' }) do
      add(pattern, fn.matchstrpos(fn.getline(lnum), pattern))
      add('search', fn.searchpos('\\%' .. lnum .. 'l' .. pattern, 'nw'))
    end
    for n = 1, 45, 4 do vim.cmd('normal! ' .. lnum .. 'G' .. n .. '|') where(n) end
  end
  for _, move in ipairs({ 'gj', 'gk', 'j', 'k', 'w', 'e', 'b', 'g$', 'g0', 'gm', '$', 'l', 'h', 'ge' }) do
    vim.cmd('normal! 4G12|')
    for _ = 1, 9 do vim.cmd('normal! ' .. move) where(option .. move) end
  end
end

-- Operators on a block and on characters.
for _, option in ipairs({ '', 'nowrap', 'linebreak breakindent showbreak=>>', 'virtualedit=all', 'virtualedit=block', 'selection=exclusive' }) do
  for _, start in ipairs({ '3G9|', '4G5|', '4G13|', '5G1|' }) do
    for _, size in ipairs({ '2j6l', '2jl', '1j$', '3j11l' }) do
      for _, op in ipairs({ 'd', 'y', 'r-', 'cnew\27', 'Aend\27', 'Ipre\27', '>', '<', '~', 'ygP', 'J', 'p' }) do
        fresh(37, option)
        fn.setreg('"', 'put 가', 'c')
        vim.cmd('silent! normal! ' .. start .. '\22' .. size .. op)
        where(option .. start .. size .. op)
        add(api.nvim_buf_get_lines(0, 2, 8, false), fn.getreg('"'), fn.getregtype('"'))
      end
    end
  end
end

-- Horizontal scroll.
for _, option in ipairs({ '', 'sidescroll=0', 'sidescroll=1 sidescrolloff=0', 'sidescroll=5 sidescrolloff=4', 'sidescrolloff=99', 'virtualedit=all', 'list listchars=tab:>-,precedes:<,extends:>' }) do
  for lnum = 1, 6 do
    fresh(23, 'nowrap')
    if option ~= '' then vim.cmd('set ' .. option) end
    vim.cmd('normal! ' .. lnum .. 'G0')
    for _, k in ipairs({ 'zl', '3zl', 'zL', 'zh', 'zs', 'ze', '$', 'zs', '5zh', 'b', 'b', 'b', 'zH', '0', '30|', 'g$', 'g0', 'w', '9l', '9h' }) do
      vim.cmd('normal! ' .. k)
      where(option .. lnum .. k)
    end
    vim.cmd('normal! 0')
    for _ = 1, #fn.getline('.') do vim.cmd('normal! l') vim.cmd('redraw') where('l') end
    screen(option .. lnum)
  end
end
fn.writefile(out, 'out')
vim.cmd('qa!')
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
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    assert len(got) == len(want) > 10000, f"{len(got)} rows, nvim has {len(want)}"
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:10]:
        print(f"rvim: {ours}\nnvim: {theirs}")
    if bad:
        print(f"line_cell_columns_parity: {len(bad)} of {len(want)} rows differ")
        return 1
    print(f"line_cell_columns_parity: {len(want)} rows equal")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
