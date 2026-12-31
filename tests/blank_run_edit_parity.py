#!/usr/bin/env python3
"""Runs of blanks, keymaps and the small edits around them give the results of nvim 0.12.6.

`:retab` with every argument, <Tab> and <BS> with 'softtabstop', 'smarttab' and the Replace modes,
'keymap' and `:loadkeymap`, 'indentexpr', `gq` with marks and :lockmarks, 'breakindent', `:registers`, 'showcmd'.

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
local function keys(text) vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes(text, true, false, true), 'xt', false) end
local function lines() return vim.api.nvim_buf_get_lines(0, 0, -1, true) end
local function set(text) vim.api.nvim_buf_set_lines(0, 0, -1, true, text) end
local function state() return { lines(), vim.fn.getpos('.'), vim.fn.getpos("'["), vim.fn.getpos("']"), vim.v.errmsg } end
vim.o.more = false

local texts = {
  '', ' ', '\t', '        x', '\tx  y\t\tz', '    \t  a    b', 'a\t', 'a       b', '\t\t\t\t',
  'é    \t ü  é', '한글  \t글', 'e\204\129    \tx', 'a \1  \tb', '\255    \tx', '  \tx  ', 'x         y          z',
}
local mark = vim.api.nvim_create_namespace('m')
for _, arg in ipairs({ '', ' 4', ' 8', '!', '! 4', '! 3,5', ' 4,8,2', ' -indentonly', '! -indentonly 4', ' -indentonly 2,3', ' 0', ' x', ' 4,', ' 4x' }) do
  for _, option in ipairs({ 'noet ts=8', 'et ts=8', 'noet ts=4', 'et ts=3', 'noet vts=4,6 ts=8', 'et vts=2,3,4 ts=8' }) do
    vim.cmd('enew! | setlocal vts= ' .. option .. ' list')
    set(texts)
    for n = 1, #texts do vim.api.nvim_buf_set_extmark(0, mark, n - 1, math.min(3, #texts[n]), {}) end
    vim.v.errmsg = ''
    vim.cmd('silent! 2,$retab' .. arg)
    add('retab' .. arg .. ' ' .. option, { state(), vim.bo.tabstop, vim.bo.vartabstop, vim.wo.list, vim.bo.modified, vim.api.nvim_buf_get_extmarks(0, mark, 0, -1, {}) })
    vim.cmd('silent! undo')
    add('undo', lines())
  end
end
vim.cmd('enew! | setlocal noma list')
add('retab nomodifiable', { pcall(vim.cmd, 'retab! 4'), lines() })

for _, option in ipairs({ 'noet sts=4 ts=8', 'noet sts=0 sw=4 sta ts=8', 'et sts=4', 'noet sts=0 vsts=2,5,3 ts=8', 'noet sts=4 vts=3,5 ts=8', 'noet sts=-1 sw=3 ts=5', 'noet sts=4 ts=8 list', 'noet sts=4 ts=8 cpo+=L list', 'noet sts=4 ts=8 ai' }) do
  for _, start in ipairs({ 'i', 'A', 'R', 'gR', 'lli', 'llR', 'llgR', 'o' }) do
    for _, text in ipairs({ '', 'abc', '  \tabc', '      x  y', 'a   b', '한 글', '\tab' }) do
      for _, typed in ipairs({ '<Tab>', '<Tab><Tab>x<Tab>', ' <Tab> <Tab>', '<Tab><Tab><BS>', '    <BS>x', '<Tab> <BS><BS><BS>', 'ab  <Tab><BS><BS>y', 'x<Tab><C-W>', '  <C-U>z' }) do
        vim.cmd('enew! | set bs=indent,eol,start cpo& nosta | setlocal vts= vsts= nolist | set ' .. option)
        set({ text, 'next' })
        vim.v.errmsg = ''
        keys('gg0' .. start .. typed .. '<Esc>')
        add(table.concat({ option, start, text, typed }, ' | '), { state(), vim.fn.getreg('.'), vim.wo.list })
      end
    end
  end
end
vim.cmd('set nosta cpo&')
for _, bs in ipairs({ '', 'indent', 'eol', 'start', 'nostop', 'indent,eol,start' }) do
  for _, typed in ipairs({ '<BS>', '<C-W>', '<C-U>', 'x y.z <C-W><C-W><C-W><C-W>', '<Left><BS>', '<CR><BS><BS>', 'é한e<BS><BS>', 'ab<C-U><C-U>' }) do
    for _, more in ipairs({ 'nodeco noai', 'deco ai', 'nodeco ai fo+=aw' }) do
      vim.cmd('enew! | set fo& ' .. more .. ' bs=' .. bs)
      set({ 'one two ', '   foo.bar e\204\129\204\128z 한글 ', 'x' })
      vim.v.errmsg = ''
      keys('2G$i' .. typed .. '<Esc>')
      add('bs=' .. bs .. ' ' .. typed .. ' ' .. more, state())
      keys('2G0i' .. typed .. '<Esc>')
      add('bs=' .. bs .. ' start ' .. typed .. ' ' .. more, state())
      keys('2G0llR' .. typed .. '<Esc>')
      add('bs=' .. bs .. ' replace ' .. typed .. ' ' .. more, state())
    end
  end
end
vim.cmd('set nodeco noai fo& bs& ')

vim.fn.mkdir('keymap')
local function map_file(name, text) vim.fn.writefile(text, 'keymap/' .. name .. '.vim') end
map_file('good', { 'let b:keymap_name = "GG"', 'loadkeymap', '" comment', 'a\tb trailing', '', '  ab   \tcd', 'é ü', '| <Bar>', 'x' .. ('y'):rep(150) .. ' z' })
map_file('odd', { 'loadkeymap', 'alone', 'q w', ('l'):rep(150) .. ' ' .. ('m'):rep(60), '\\x <lt>', 'a A' })
map_file('none', { 'let g:loaded = 1' })
map_file('empty', { 'loadkeymap' })
vim.o.runtimepath = vim.fn.getcwd() .. ',' .. vim.o.runtimepath
for _, name in ipairs({ 'good', 'odd', 'good', 'none', 'empty', 'odd', '', 'good', 'missing', 'odd', '', 'bad/name', '' }) do
  vim.v.errmsg = ''
  local ok, err = pcall(vim.cmd, 'set keymap=' .. name)
  add('keymap ' .. name, { ok, err, vim.bo.keymap, vim.bo.iminsert, vim.bo.imsearch, vim.fn.exists('b:keymap_name'), vim.v.errmsg, vim.fn.execute('lmap') })
  set({ '' })
  keys('iabaqé|\\x<Esc>')
  add('typed ' .. name, { lines(), vim.api.nvim_eval_statusline('%k', {}).str })
end
add('loadkeymap typed', { pcall(vim.cmd, 'loadkeymap') })
vim.cmd('set keymap=good')
vim.cmd('enew!')
vim.cmd('bwipeout! #')
add('wiped', vim.fn.execute('lmap'))

vim.cmd([[
func Look()
  let g:seen += [[v:lnum, getcurpos(), mode(1)]
  call cursor(1, 1)
  return g:answer
endfunc
]])
for _, answer in ipairs({ 0, 4, 12, -1, -7 }) do
  vim.g.answer = answer
  vim.g.seen = {}
  vim.cmd('enew! | set noet ts=8 sts=0 sw=4 | setlocal indentexpr=Look()')
  set({ 'a', '  b', '\tc', 'd' })
  vim.v.errmsg = ''
  keys('2G$==3G2l==ofoo<Esc>GIx<C-F><Esc>')
  add('indentexpr ' .. answer, { state(), vim.g.seen, vim.fn.winsaveview().curswant })
end
for _, expression in ipairs({ 'nosuch()', "execute('setlocal indentexpr=3')[-1:]", 'x:y', "''", '2.5', '[]' }) do
  vim.cmd('enew!')
  vim.bo.indentexpr = expression
  set({ '  a', 'b' })
  vim.v.errmsg = ''
  add('indentexpr ' .. expression, { pcall(keys, 'G=='), state(), vim.bo.indentexpr })
end

for _, mark_command in ipairs({ 'normal! gqG', 'lockmarks normal! gqG', 'normal! gwG', 'lockmarks normal! gwG', 'normal! VGgq' }) do
  for _, option in ipairs({ 'fo=tcq', 'fo=tcqn ai', 'fo=tcq2', 'fo=tcqw', 'fo=tcqmB', 'fo=tcqm]' }) do
    vim.cmd('enew! | set noai tw=20 ' .. option)
    set({ 'first', '  1. some words that are long enough to break', '     more of them', '', '한글한글한글한글한글한글, 한글한글 한글한글한글', '# a comment that goes on for quite a while' })
    vim.cmd('1mark [ | 1mark ]')
    vim.fn.cursor(2, 4)
    vim.cmd(mark_command)
    add(mark_command .. ' ' .. option, state())
  end
end

vim.cmd('set fo& tw=0 columns=60 lines=20 laststatus=0')
for _, option in ipairs({ 'briopt=', 'briopt=shift:4', 'briopt=shift:-3,sbr showbreak=>>', 'briopt=min:50', 'briopt=list:2', 'briopt=list:-1', 'briopt=column:7,shift:2', 'briopt=list:-1 list', 'briopt=list:-1 nu cpo+=n' }) do
  vim.cmd('enew! | set showbreak= nonu cpo& nolist ts=8 vts= wrap breakindent ' .. option)
  set({ '    ' .. ('word '):rep(30), '\t1. ' .. ('word '):rep(30), '  12) 한글 ' .. ('word '):rep(30) })
  vim.cmd('redraw!')
  local shown = {}
  for row = 1, 14 do
    local text = ''
    for column = 1, 60 do text = text .. vim.fn.screenstring(row, column) end
    shown[row] = text
  end
  add('breakindent ' .. option, { shown, vim.fn.virtcol({ 1, 100 }), vim.fn.screenpos(0, 2, 90) })
end

vim.cmd('enew!')
vim.fn.setreg('a', { 'one\ttwo', 'é한' }, 'l')
add('registers without names', vim.fn.execute('registers a . % # : / ='))
vim.cmd('silent write one.txt | silent edit two.txt')
set({ '' })
keys('ihello <C-V>u1234 e\204\129<Esc>')
add('registers', { vim.fn.execute('registers'), vim.fn.execute('registers .%#'), vim.fn.getreg('#'), vim.fn.getreg('.') })
keys('i<C-R>#<C-R>.<Esc>')
add('put', lines())
vim.cmd('silent bwipeout! one.txt')
add('no alternate', { vim.fn.execute('registers #'), vim.fn.getreg('#'), pcall(vim.cmd, 'normal! "#p'), vim.v.errmsg })

add('getmousepos', vim.fn.getmousepos())
vim.api.nvim_input_mouse('left', 'press', '', 0, 1, 3)
vim.wait(20)
add('getmousepos after a click', vim.fn.getmousepos())
vim.cmd('mark A | delmarks a')
vim.cmd("normal! `A")
add('file marks', vim.fn.getmarklist())
local f = assert(io.open(vim.env.OUT, 'wb'))
f:write(table.concat(out, '\n'))
f:close()
vim.cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with same_directory() as home:
        (home / "t.lua").write_text(SCRIPT, encoding="utf-8")
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua", "+cquit"],
            cwd=home, env=editor_env(binary, home, OUT=str(home / "out")), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, errors="replace", timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-1500:]}"
        return out.read_text(encoding="utf-8", errors="backslashreplace").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    got, want = run(rvim), run(str(oracle_path()))
    assert len(got) == len(want) > 5000, (len(got), len(want))
    wrong = [(a, b) for a, b in zip(got, want) if a != b]
    for ours, theirs in wrong[:10]:
        print(f"FAIL rvim {ours!r}\n     nvim {theirs!r}")
    print(f"runs of blanks and keymaps: {len(want)} results, {len(wrong)} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
