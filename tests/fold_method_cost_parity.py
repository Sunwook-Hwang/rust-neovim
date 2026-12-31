#!/usr/bin/env python3
"""Folds by indent, marker and expression are those of nvim 0.12.6 for every option, and cost less.

A fold by marker looked at each character of each line, and every step of an update asked for the window, its
options and its folds again: 1.6 times the work of nvim, 2.4 for short lines. The folds are out of the window
while levels are computed that depend on the text alone; an expression can look at them and change them.

usage: fold_method_cost_parity.py [binary]; the work part needs an optimized binary.
"""

import os
import sys
import tempfile
from pathlib import Path

import _work_meter
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
ANSWERS = r"""
local api, fn, out = vim.api, vim.fn, {}
local function folds(name)
  vim.cmd('silent! normal! zX')
  local t = {}
  for l = 1, fn.line('$') do t[#t + 1] = fn.foldlevel(l) .. (fn.foldclosed(l) > 0 and 'c' .. fn.foldclosed(l) .. '-' .. fn.foldclosedend(l) or '') end
  out[#out + 1] = name .. ' ' .. table.concat(t, ' ') .. ' ' .. vim.v.errmsg
  vim.v.errmsg = ''
end
local seed = 7
local function random(n) seed = (seed * 1103515245 + 12345) % 2147483648 return math.floor(seed / 65536) % n end
local function pick(t) return t[random(#t) + 1] end
local function fill(parts, count, most)
  local lines = {}
  for i = 1, count do local s = '' for _ = 1, random(most + 1) do s = s .. pick(parts) end lines[i] = s end
  api.nvim_buf_set_lines(0, 0, -1, true, lines)
end
-- a change of some lines updates only a part of the folds
local function change(parts)
  for i = 1, 4 do
    local first = random(fn.line('$')) + 1
    if i == 2 then vim.cmd('silent ' .. first .. ',' .. math.min(first + 3, fn.line('$')) .. 'delete _') elseif i == 3 then vim.cmd('silent undo')
    else fn.append(first - 1, pick(parts) .. pick(parts)) end
    folds('change ' .. i)
  end
end
vim.o.foldlevel, vim.o.more, vim.o.report = 1, false, 9999
local blanks = { ' ', '  ', '\t', '    ', '#', 'x', '\0', 'é', '\169', '' }
for _, ignored in ipairs { '#', '', 'x', 'é', '©', '#x' } do
  for _, sizes in ipairs { { 8, 8, '' }, { 2, 4, '' }, { 0, 3, '' }, { 3, 8, '2,5,3' }, { 0, 8, '4,2' } } do
    fill(blanks, 40, 5)
    vim.o.shiftwidth, vim.o.tabstop, vim.o.vartabstop, vim.o.foldignore = sizes[1], sizes[2], sizes[3], ignored
    for _, most in ipairs { 20, 2, 0 } do vim.o.foldnestmax = most vim.o.foldmethod = 'indent' folds('indent ' .. ignored .. table.concat(sizes, ' ') .. ' ' .. most) end
    vim.o.foldnestmax = 20 change(blanks)
  end
end
for _, marker in ipairs { '{{{,}}}', 'a,b', 'aa,a', 'a,aa', 'é,è', '\204\129,e', 'e,\204\129', '{,{', '\169,\195', 'x,1', '日,}}}' } do
  local first, last = marker:match('^(.-),(.*)$')
  local parts = { first, last, first .. '1', first .. '2', last .. '1', last .. '3', first .. '0', first .. '25', 'x', 'é', 'e\204\129', '\204\129', '\195', '日本', ' text ', '\0', ('z'):rep(20), '1' }
  for _ = 1, 4 do
    fill(parts, 30, 5)
    if pcall(function() vim.wo.foldmarker = marker end) then vim.o.foldmethod = 'marker' folds('marker ' .. marker) change(parts) end
  end
end
vim.o.foldmarker = '{{{,}}}'
-- what an expression sees of the folds, and what it does to them
fill({ 'a', 'b', ' ' }, 25, 3)
local seen
function _G.Level(line)
  seen[#seen + 1] = fn.foldlevel(line) .. ',' .. fn.foldlevel(line - 1) .. ',' .. fn.foldclosed(1)
  if line == 9 and _G.act then pcall(vim.cmd, _G.act) end
  return pick { 0, 1, 2, '>1', '>2', '<1', '<2', 'a1', 's1', '=', -1, '3' }
end
for _, act in ipairs { '', 'normal! zE', 'normal! zR', 'normal! zM', 'setlocal foldmethod=manual', 'new | close', '2,4foldopen', 'setlocal foldlevel=0', 'setlocal foldmethod=indent | setlocal foldmethod=expr' } do
  seen, _G.act = {}, act ~= '' and act or nil
  vim.o.foldexpr = 'v:lua.Level(v:lnum)' vim.o.foldmethod = 'expr'
  folds('expr ' .. act)
  folds('expr again ' .. act)
  out[#out + 1] = table.concat(seen, ' ')
end
-- the window goes away in the middle
for _, act in ipairs { 'close!', 'only!', 'bwipeout!' } do
  vim.cmd('silent! only! | split | enew!') vim.bo.bufhidden = 'hide'
  fill({ 'a', 'b' }, 25, 3)
  seen, _G.act = {}, act
  vim.o.foldexpr = 'v:lua.Level(v:lnum)' vim.o.foldmethod = 'expr'
  folds('gone ' .. act)
  out[#out + 1] = #seen .. ' ' .. fn.winnr('$')
end
return out
"""
FLAT = "local t={} for i=1,3000 do t[i]=('line '..i..' the quick brown fox jumps over the lazy dog '):rep(3):sub(1,110) end vim.api.nvim_buf_set_lines(0,0,-1,true,t) "
INDENTED = "local t={} for i=1,3000 do t[i]=(' '):rep(8*(math.floor(i/5)%4))..'some text of line '..i end vim.api.nvim_buf_set_lines(0,0,-1,true,t) "
MARKED = "local t={} for i=1,3000 do t[i]=(i%10==1 and 'head {{{ ' or i%10==0 and 'tail }}} ' or 'some text of line ')..i end vim.api.nvim_buf_set_lines(0,0,-1,true,t) "
UPDATE = "for _=1,10 do vim.cmd('normal! zX') end return true"
# name: (setup, step, most of nvim's work)
COSTS = {
    "indent, no folds": (FLAT + "vim.o.foldmethod='indent'", UPDATE, 1.0),
    "indent": (INDENTED + "vim.o.foldmethod='indent'", UPDATE, 1.0),
    "marker, no folds": (FLAT + "vim.o.foldmethod='marker'", UPDATE, 1.0),
    "marker": (MARKED + "vim.o.foldmethod='marker'", UPDATE, 1.0),
    "marker, one line changed": (
        MARKED + "vim.o.foldmethod='marker'",
        "for i=1,280 do vim.api.nvim_buf_set_lines(0,i*10+5,i*10+6,true,{'        x'..i}) end return true",
        1.0,
    ),
    "expression": (INDENTED + "vim.o.foldexpr='indent(v:lnum)/8' vim.o.foldmethod='expr'", UPDATE, 1.0),
}


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    oracle, failed = oracle_path(), 0
    with tempfile.TemporaryDirectory(prefix="fold-method-") as scratch:
        home = os.path.realpath(scratch)

        def run(which: Path, setup: str, step: str) -> tuple[int, object]:
            return _work_meter.lua_work(which, editor_env(which, home), setup, step)

        want, got = run(oracle, "", ANSWERS)[1], run(binary, "", ANSWERS)[1]
        different = [pair for pair in zip(want, got, strict=True) if pair[0] != pair[1]]
        for pair in different[:8]:
            print("nvim: {}\nrvim: {}".format(*pair))
        failed += len(different)
        if _work_meter.available():
            for name, (setup, step, limit) in COSTS.items():
                theirs, ours = (min(run(which, setup, step)[0] for _ in range(3)) for which in (oracle, binary))
                bad = ours > theirs * limit
                failed += bad
                print(f"{'FAIL' if bad else 'ok'} {name}: {ours:,} instructions, nvim {theirs:,} = {ours / theirs:.2f}x")
    print(f"fold_method_cost_parity: {len(want)} answers compared, {len(different)} differ")
    return int(failed > 0)


if __name__ == "__main__":
    sys.exit(main())
