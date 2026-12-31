#!/usr/bin/env python3
"""Every command and function that reads buffer lines gives what nvim gives.

A read replaces the line that the buffer keeps in its cache, so the places that compare or join two
lines, read a line of a buffer that is not current, or ask for a line that is not there are walked:
buffer API, byte offsets, diff, :move, vimgrep, matchbufline(), sourced lines, syntax regions that
end on another line, the undo file's hash, and the cursor in 'rightleft' and 'virtualedit' windows.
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
local function try(tag, f, ...) add(tag, pcall(f, ...)) end
local function ex(cmd)
  local ok, res = pcall(api.nvim_exec2, cmd, { output = true })
  add(cmd, ok, ok and res or res:match('Vim%(.*'))
end
local lines = { 'one two', '', '\tab\tc', '한글 wide 漢字', 'e\204\129 x\204\129\204\130', 'bad \255\192 tail', 'nul \0 in', 'back\\', '\\ slash', ('long '):rep(60), 'last  ' }
local function fresh() vim.cmd('silent! only | enew! | set modifiable') api.nvim_buf_set_lines(0, 0, -1, true, lines) end
fresh()
local count = #lines
local hidden = api.nvim_create_buf(true, false)
api.nvim_buf_set_lines(hidden, 0, -1, true, { 'hidden', '', '漢' })
local unloaded = fn.bufadd('not-loaded')

-- buffer API and byte offsets: the current buffer, one that is not, one without text
for _, b in ipairs({ 0, hidden, unloaded }) do
  for l = -3, count + 2 do
    try('get_lines', api.nvim_buf_get_lines, b, l, l + 2, false)
    try('strict', api.nvim_buf_get_lines, b, l, l + 2, true)
    try('offset', api.nvim_buf_get_offset, b, l)
    add('getbufline', fn.getbufline(b == 0 and '%' or b, l, l + 1))
    for _, c in ipairs({ { 0, -1 }, { 1, 3 }, { 3, 1 }, { -4, -2 }, { 0, 999 }, { 999, 999 } }) do
      try('get_text', api.nvim_buf_get_text, b, l, c[1], l, c[2], {})
      try('get_text2', api.nvim_buf_get_text, b, l, c[1], l + 1, c[2], {})
    end
  end
end
for _, ff in ipairs({ 'unix', 'dos', 'mac' }) do
  for _, bin in ipairs({ 'nobinary noeol nofixeol', 'binary eol', 'nobinary eol fixeol' }) do
    vim.cmd('set ff=' .. ff .. ' ' .. bin)
    for l = -1, count + 2 do add(ff, bin, l, fn.line2byte(l)) end
    for b = -1, 460, 7 do
      add(ff, bin, b, fn.byte2line(b))
      if b > 0 then vim.cmd('silent! goto ' .. b) add(fn.getpos('.')) end
    end
    vim.cmd('normal! 3Gl')
    ex('normal! g\7')
    add(api.nvim_eval_statusline('%o %O %b %B', {}))
  end
end
fresh()
for l = 0, count + 1 do
  for c = 0, 12, 3 do
    add('index', fn.virtcol({ l, c }), fn.virtcol({ l, c, 2 }, 1), fn.charidx(fn.getline(l), c), fn.virtcol2col(0, l, c), fn.nextnonblank(l), fn.prevnonblank(l), fn.indent(l))
    add('pos', fn.setcharpos('.', { 0, l, c, 0 }), fn.getcharpos('.'), fn.getpos('.'), fn.expand('<cword>'), fn.expand('<cWORD>'), fn.expand('<cexpr>'))
  end
end

-- columns in long lines, asked at once, forward and backward
local long = { ('plain text '):rep(60), ('ab\tcd\1'):rep(90), ('abcdef\204\129gh '):rep(50), ('ascii run then 漢字 '):rep(40), ('x'):rep(255) .. '\204\129' .. ('y'):rep(300), ('x'):rep(256) .. '\t' .. ('y'):rep(600) }
api.nvim_buf_set_lines(0, 0, -1, true, long)
for l = 1, #long do
  local cols = {}
  for c = #long[l] + 2, 1, -7 do cols[#cols + 1] = fn.virtcol({ l, c }, 1) end
  for c = 1, #long[l] + 2 do cols[#cols + 1] = fn.virtcol({ l, c }) end
  add('long', l, cols, fn.virtcol({ l, '$' }), fn.strdisplaywidth(long[l]))
  for _, k in ipairs({ '$', '0', '300|', 'gM', '127l', 'l', '130h' }) do
    vim.cmd('normal! ' .. l .. 'G' .. k)
    add('long', l, k, fn.getcurpos(), fn.virtcol('.', 1))
  end
end

-- text of a region that crosses lines, and marks that move with it
for _, e in ipairs({ { 0, 3, 2, 1 }, { 3, 3, 3, 6 }, { 1, 0, 1, 0 }, { 0, 99, 1, 0 }, { 2, 1, 1, 0 }, { 4, -1, 5, -1 }, { 9, 5, 10, 6 } }) do
  fresh()
  vim.cmd('normal! 6G4l')
  local mark = api.nvim_buf_set_extmark(0, api.nvim_create_namespace('m'), 4, 2, { end_row = 9, end_col = 3 })
  try('set_text', api.nvim_buf_set_text, 0, e[1], e[2], e[3], e[4], { 'X', 'yy' })
  add(api.nvim_buf_get_lines(0, 0, -1, true), fn.getpos('.'), api.nvim_buf_get_extmark_by_id(0, api.nvim_create_namespace('m'), mark, { details = true }))
end
for _, cmd in ipairs({ '1,3move 7', '5,6move 0', '4move $', '3move 1', '2,4move 3', '2,4copy $', '4copy 0' }) do
  fresh()
  local ns = api.nvim_create_namespace('mv')
  for l = 0, count - 1 do api.nvim_buf_set_extmark(0, ns, l, 0, {}) end
  ex(cmd)
  add(api.nvim_buf_get_lines(0, 0, -1, true), fn.getpos('.'), api.nvim_buf_get_extmarks(0, ns, 0, -1, {}))
end

-- searches over lines
fresh()
fn.writefile({ 'foo bar foo', 'x', 'foo', 'bar foo', 'fxoxo' }, 'g.txt')
for _, cmd in ipairs({ 'vimgrep /foo/ g.txt', 'vimgrep /foo/g g.txt', 'vimgrep /foo\\nbar/g g.txt', 'vimgrep /o\\zs/g g.txt', 'vimgrep /foo/f g.txt', 'vimgrep /foo/gfj g.txt', '2vimgrep /foo/g g.txt', 'vimgrep /none/ g.txt' }) do
  ex(cmd)
  for _, i in ipairs(fn.getqflist()) do add(i.lnum, i.end_lnum, i.col, i.end_col, i.text) end
  vim.cmd('copen') add(api.nvim_buf_get_lines(0, 0, -1, true)) vim.cmd('cclose')
end
fresh()
for _, p in ipairs({ 'l', 'o', '^', '$', '\\k\\+', '[^a-z]\\+' }) do
  try('matchbufline', fn.matchbufline, '%', p, 1, '$')
  try('matchbufline', fn.matchbufline, hidden, p, 2, 9, { submatches = true })
end
vim.cmd('bwipeout! g.txt')
vim.cmd('set errorformat=%f:%l:%m')
api.nvim_buf_set_lines(0, 0, -1, true, { 'a:1:one', 'junk', 'b:2:two', ('c:3:' .. ('x'):rep(2000)) })
ex('cgetbuffer') ex('2,3caddbuffer') ex('cbuffer')
for _, i in ipairs(fn.getqflist()) do add(i.lnum, i.valid, i.text) end

-- sourced lines, :print and :global with a message filter
fresh()
api.nvim_buf_set_lines(0, 0, -1, true, { 'let g:s = [1,', "\\ 'two',", '\\ 3]', 'let g:t = 5' })
ex('1,4source') add(vim.g.s, vim.g.t)
ex('filter /two/ 1,4print') ex('filter! /two/ 1,4number') ex('2,3list')

-- diff: whole lines, spaces, case, and changes inside a line
local a = { 'same', 'The quick brown', 'x  y', 'CASE', 'tail  ', 'one, two, three', '한글 text', 'end' }
local b = { 'same', 'The slow brown', 'x y', 'case', 'tail', 'one; two; four', '한국 text', 'new', 'end' }
for _, opt in ipairs({ 'internal,filler', 'internal,iwhite', 'internal,iwhiteall,icase', 'internal,iwhiteeol,inline:none', 'internal,inline:char', 'internal,inline:word', 'internal,inline:simple,linematch:20', 'internal,inline:char,linematch:60' }) do
  fresh()
  vim.o.diffopt = opt
  api.nvim_buf_set_lines(0, 0, -1, true, a)
  vim.cmd('diffthis | vnew')
  api.nvim_buf_set_lines(0, 0, -1, true, b)
  vim.cmd('diffthis | redraw')
  for _ = 1, 2 do
    vim.cmd('wincmd w')
    for l = 1, fn.line('$') + 1 do
      local ids = {}
      for c = 1, 16 do ids[c] = fn.synIDattr(fn.diff_hlID(l, c), 'name') end
      add(opt, l, fn.diff_filler(l), ids)
    end
  end
  vim.cmd('normal! 2G') ex('diffget') add(api.nvim_buf_get_lines(0, 0, -1, true))
  vim.cmd('normal! G') ex('%diffput') vim.cmd('wincmd w') add(api.nvim_buf_get_lines(0, 0, -1, true))
  vim.cmd('diffoff!')
end

-- syntax that ends on, or is offset to, another line
fresh()
api.nvim_buf_set_lines(0, 0, -1, true, { 'a START in', 'key 漢 key', 'STOP key', '#def x \\', 'more key', 'key', '"str\\', 'ing" key' })
vim.cmd([[syntax on
syntax keyword Kk key
syntax region Rr start=/START/hs=e+1 end=/STOP/me=e-2,he=s-1 contains=Kk
syntax region Dd start=/#def/ skip=/\\$/ end=/$/ contains=Kk keepend
syntax region Ss start=/"/ end=/"/re=s+1
syntax match Mm /漢/ms=s,hs=s+1
syntax sync linecont /\\$/ minlines=1]])
for _ = 1, 2 do
  for l = 1, fn.line('$') do
    local ids = {}
    for c = 1, #fn.getline(l) + 1 do ids[c] = fn.synIDattr(fn.synID(l, c, 1), 'name') end
    add('syn', l, ids)
  end
  vim.cmd('5,6delete')
end
vim.cmd('syntax off')

-- insert mode at the ends of lines, 'rightleft' and 'virtualedit' cursors
local function keys(k) return api.nvim_replace_termcodes(k, true, true, true) end
for _, fo in ipairs({ 'tcq', 'taw', '' }) do
  for _, k in ipairs({ '3GI<BS><Esc>', '5GI<BS>x<Esc>', '11GI<BS><BS><Esc>', '2Gi<BS><Esc>', '1GA <Esc>2GI<BS>y<Esc>', '4GA<Del>z<Esc>' }) do
    fresh()
    vim.cmd('set backspace=indent,eol,start fo=' .. fo)
    vim.cmd('normal! ' .. keys(k))
    add(fo, k, api.nvim_buf_get_lines(0, 0, -1, true), fn.getpos('.'))
  end
end
fresh()
for _, set in ipairs({ 'set rightleft', 'set norightleft virtualedit=all' }) do
  vim.cmd(set)
  for l = 1, count do
    for _, k in ipairs({ '0', '3l', '2l', '$', 'l' }) do
      vim.cmd('normal! ' .. (k == '0' and l .. 'G0' or k))
      vim.cmd('redraw')
      add(set, l, k, fn.screencol(), fn.wincol(), fn.virtcol('.', 1), fn.getcurpos())
    end
  end
end
vim.cmd('set virtualedit=')

-- the undo file holds a hash of all lines: it is read for the same text and refused for another
fresh()
vim.cmd('silent write! u.txt | normal! 1Gx')
vim.cmd('silent write | wundo u.un')
add(fn.readblob('u.un', 0, 60))
ex('silent! rundo u.un')
vim.cmd('normal! 2Gix')
ex('rundo u.un')
vim.cmd('silent undo 0')
add(api.nvim_buf_get_lines(0, 0, -1, true))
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
            capture_output=True, text=True, errors="replace", timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    assert len(got) == len(want) > 1500, f"{len(got)} rows, nvim has {len(want)}"
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:10]:
        print(f"rvim: {ours}\nnvim: {theirs}")
    if bad:
        print(f"line_read_paths_parity: {len(bad)} of {len(want)} rows differ")
        return 1
    print(f"line_read_paths_parity: {len(want)} rows equal")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
