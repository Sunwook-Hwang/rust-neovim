#!/usr/bin/env python3
"""Edits inside a line give what nvim gives: text, cursor, events, deleted sizes, undo.

usage: line_edit_services_parity.py [BIN] [SEEDS]

Random runs of Insert, Replace and Virtual Replace mode, <Tab> with 'softtabstop', r, x, ~, <C-a>,
J, formatting, undo and redo under random options, on short, long and multibyte lines, with nobody
listening, with on_lines (and its sizes in characters) and with on_bytes.
"""
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("ORACLE_NVIM", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))

LUA = r"""
local api, fn = vim.api, vim.fn
local seed = tonumber(os.getenv('SEED'))
local function pick(n) seed = (seed * 48271) % 2147483647 return seed % n + 1 end
local function one(list) return list[pick(#list)] end
local out = {}
local function say(...) out[#out + 1] = table.concat(vim.tbl_map(tostring, { ... }), ' ') end

vim.cmd('set nomore noswapfile undolevels=1000 shortmess+=F matchtime=0 matchpairs+=<:> backspace=indent,eol,start')
local options = {
  { 'tabstop=8', 'tabstop=3', 'vartabstop=4,7,2' },
  { 'softtabstop=0', 'softtabstop=4', 'softtabstop=5', 'softtabstop=-1', 'varsofttabstop=3,6' },
  { 'noexpandtab', 'noexpandtab', 'expandtab' },
  { 'shiftwidth=0', 'shiftwidth=2', 'shiftwidth=4 smarttab', 'shiftwidth=6 shiftround' },
  { 'noautoindent', 'autoindent', 'autoindent copyindent', 'smartindent', 'cindent' },
  { 'nodelcombine', 'delcombine' },
  { 'virtualedit=', 'virtualedit=all', 'virtualedit=onemore', 'virtualedit=insert' },
  { 'nolist', 'list listchars=tab:>-', 'list listchars=eol:$', 'list cpoptions+=L' },
  { 'textwidth=0', 'textwidth=0', 'textwidth=6 formatoptions+=wa', 'textwidth=18', 'textwidth=18 formatoptions+=wa', 'wrapmargin=5' },
  { 'comments=://,b:-,s1:/*,mb:*,ex:*/ formatoptions+=ro', 'comments=n:>,fb:-' },
  { 'norevins', 'norevins', 'norevins', 'revins' },
  { 'noshowmatch', 'showmatch' },
  { 'nrformats=bin,hex', 'nrformats=alpha,octal,unsigned' },
}
for _, choices in ipairs(options) do
  local set = one(choices)
  vim.cmd('set ' .. set)
  say('set', set)
end
local lines = {
  '', 'plain text with (some) words', '\tindented by a tab', '        eight spaces and more', '  \t mixed \t white ',
  'e\204\129\204\130 cafe\204\129 composing', '\237\149\156\234\184\128 wide \234\184\128\236\158\144', '// a comment that is long enough to break',
  '- item 0x0f -12 z 077 9', '\255\254 not utf-8 \192', ('long '):rep(300), '\240\159\145\169\226\128\141\240\159\145\169 zwj {[<>]}', 'x',
  'tab\tin\tthe\tmiddle', '/* block', ' * more */', '> quoted text that goes on and on',
}
fn.setline(1, lines)
local mode = one({ 'nobody', 'lines', 'characters', 'bytes', 'bytes' })
say('listen', mode)
if mode ~= 'nobody' then
  local on = { utf_sizes = mode == 'characters' }
  if mode == 'bytes' then
    on.on_bytes = function(_, _, _, ...) say('bytes', ...) end
  else
    on.on_lines = function(_, _, _, ...) say('lines', ...) end
  end
  api.nvim_buf_attach(0, false, on)
end

local texts = {
  'a', 'word ', 'two words', '\t', '\t', ' \t', '\t\t', '    \tx', '\195\169', 'e\204\129', '\204\129', '\237\149\156', '\240\159\152\128',
  '<BS>', '<BS><BS><BS>', '<C-W>', '<C-U>', '<Del>', '<CR>', '<CR><CR>x', '<C-T>', '<C-D>', '<C-V>x00', '<C-V>\t', '<C-V>u00e9',
  '<C-E>', '<C-Y>', '<Left>', '<Right>y', '<Up>', '<Down>', '<Home>', '<End>', ')', '}', '<', ('m'):rep(40), '<C-K>a:', '<C-O>x', '0', '*/', '// ',
}
local function typed()
  local t = {}
  for i = 1, pick(5) do t[i] = one(texts) end
  return table.concat(t)
end
local starts = { 'i', 'a', 'A', 'I', 'o', 'O', 'R', 'R', 'gR', 'gR', 'gi', 's', 'cw', 'C', 'S', '3i', '2R', '3a', 'cl' }
local plain = {
  'x', '3x', 'X', '5X', '20x', 'ra', '3r\195\169', 'r\t', '2r ', 'r<CR>', 'r<C-E>', 'r<C-Y>', 're\204\129', '~', '6~', 'g~~', 'gUw', 'D', 'J', '3J', 'gJ',
  '<C-A>', '7<C-X>', 'gqq', 'gqj', '>>', '<<', 'dw', 'db', 'dl', 'yyp', 'yiwP', 'xp', 'gr\t', 'gra', '3grx', '.', '.', 'U', 'u', 'u', 'u', '<C-R>', '<C-R>',
  '<C-V>jlx', '<C-V>jl~', '<C-V>jrz', '<C-V>jIab<Esc>', '<C-V>jAcd<Esc>', '<C-V>j$Aef<Esc>', 'vj~', 'vjd', 'g??', 'd$', 'dd',
}
local motions = { 'j', 'k', 'w', 'b', '0', '$', '^', '5l', '3h', 'gg', 'G', 'e', '20|', 'fe', '' }
local function keys(k) return (k:gsub('<%w[%w-]*>', function(x) return api.nvim_replace_termcodes(x, true, true, true) end)) end
for step = 1, 60 do
  local k = one(motions)
  if pick(2) == 1 then k = k .. one(plain) else k = k .. one(starts) .. typed() .. '<Esc>' end
  say(step, vim.inspect(k))
  local ok, err = pcall(api.nvim_feedkeys, keys(k) .. keys('<Esc>'), 'ntx', false)
  if not ok then say('error', err) end
  local all = api.nvim_buf_get_lines(0, 0, -1, false)
  local stats = api.nvim__buf_stats(0)
  say('at', vim.inspect(fn.getpos('.')), fn.virtcol('.'), api.nvim_get_mode().mode, vim.b.changedtick)
  say('left', stats.dirty_bytes, stats.dirty_bytes2, fn.line2byte(fn.line('$') + 1))
  say('text', fn.sha256(table.concat(all, '\n')), vim.inspect(api.nvim_get_current_line()))
  say('marks', vim.inspect(fn.getpos("'[")), vim.inspect(fn.getpos("']")), vim.inspect(fn.getpos("'^")))
end
-- The path of the script and the age of a change differ from run to run.
local messages = fn.execute('messages'):gsub('script [^\n]*', 'script'):gsub('%d+ seconds? ago', ''):gsub('%d+:%d+:%d+', '')
say('messages', messages)
while fn.undotree().seq_cur > 0 do vim.cmd('silent undo') end
say('undone', fn.sha256(table.concat(api.nvim_buf_get_lines(0, 0, -1, false), '\n')))
fn.writefile(vim.split(table.concat(out, '\n'), '\n'), os.getenv('OUT'))
vim.cmd('qa!')
"""


def run(binary, seed):
    with tempfile.TemporaryDirectory(prefix="line-edit-") as home:
        script, out = Path(home) / "t.lua", Path(home) / "out"
        script.write_text(LUA)
        env = editor_env(binary, home, SEED=str(seed), OUT=str(out))
        argv = [str(binary), "--clean", "-n", "-i", "NONE", "--headless", "-S", str(script), "-c", "cquit"]
        done = subprocess.run(argv, env=env, capture_output=True, text=True, errors="replace", timeout=120, stdin=subprocess.DEVNULL)
        assert out.exists(), f"seed {seed}: {binary} wrote nothing\n{done.stdout}\n{done.stderr}"
        return out.read_text(errors="surrogateescape").splitlines()


def differs(binary, seed):
    want, got = run(ORACLE, seed), run(binary, seed)
    if want == got:
        return None
    at = next((i for i, (a, b) in enumerate(zip(want, got)) if a != b), min(len(want), len(got)))
    show = lambda lines: "\n    ".join(line[:300].encode(errors="backslashreplace").decode() for line in lines[at : at + 3])
    context = [line for line in want[:at] if line[:1].isdigit()][-3:]
    return f"seed {seed}, after {context}\n  {' | '.join(line for line in want if line.startswith(('set', 'listen')))}\n  nvim\n    {show(want)}\n  rvim\n    {show(got)}"


def main():
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    seeds = range(1, 1 + int(sys.argv[2])) if len(sys.argv) > 2 else range(1, 41)
    with ThreadPoolExecutor(3) as pool:
        failed = [text for text in pool.map(lambda seed: differs(binary, seed), seeds) if text]
    print("\n\n".join(failed[:6]))
    assert not failed, f"{len(failed)} of {len(seeds)} runs differ from nvim"
    print(f"line_edit_services_parity: {len(seeds)} runs of 60 steps equal nvim")


if __name__ == "__main__":
    main()
