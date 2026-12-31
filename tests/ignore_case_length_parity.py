#!/usr/bin/env python3
"""Text is the same without regard to case also when its two cases have a different length, as in nvim.

An "s" is one byte and folds together with the long s of two, U+023A has two bytes and its small letter three, and
the ohm sign, the angstrom sign and the kelvin sign fold to letters. nvim has one function for it that walks both
sides, utf_strnicmp(); rvim had several copies, and count() of a String cut its text to the length of the other
one before (#861). A part of a character is not found in one, neither in front nor
at the end of the text (#997). Each way to compare or to look something up without regard to case runs with such pairs, in both
directions, alone and with text around, and with bytes that are no text.

usage: ignore_case_length_parity.py [binary]
"""

import sys
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
local api, fn, out = vim.api, vim.fn, {}
vim.cmd('set fileencodings= noswapfile nomore report=99999 shortmess=aoOtTWIcCqFSs nofsync hidden complete=.')
local pairs_of = {
  { 's', '\u{17f}' }, { 'k', '\u{212a}' }, { '\u{23a}', '\u{2c65}' }, { '\u{23e}', '\u{2c66}' }, { '\u{e5}', '\u{212b}' }, { '\u{3c9}', '\u{2126}' }, { '\u{df}', '\u{1e9e}' },
  { '\u{26b}', '\u{2c62}' }, { '\u{e9}', '\u{c9}' }, { 'a', 'A' }, { '\u{13b0}', '\u{ab80}' }, { '\u{1e61}', '\u{1e9b}' }, { 'i', '\u{130}' }, { '\u{3c3}', '\u{3c2}' }, { '\xff', '\xff' }, { '\xc3', '\u{c3}' }, { '\x80', '\xc2' },
  -- Parts of a character and bytes that are none, as the text that is looked for and as the one that is looked through.
  { '\u{e9}', '\xa9' }, { '\u{e9}', '\xc3' }, { '\u{e9}\xc3', '\xc3' }, { '\u{212a}', '\xe2\x84' }, { '\u{212a}', '\xaa' }, { '\u{17f}', '\xc5' }, { 's', '\xbf' }, { '\u{e9}', '\xe9' },
  { '\u{fffd}', '\xc3' }, { '\u{1f600}', '\xf0\x9f\x98' }, { '\u{1f600}', '\x80' }, { 'e\u{301}', '\xcc' }, { 'e\u{301}', '\x81' }, { '\xc1\xab', 'k' }, { '\xc3\xc3', '\xc3' },
}
local function ask(f, ...) local ok, r = pcall(f, ...) if ok then return r == nil and 'nothing' or r end return tostring(r):match('E%d+.*') or 'error' end
local function lines_of(command, text)
  vim.cmd('enew!') api.nvim_buf_set_lines(0, 0, -1, false, text) pcall(vim.cmd, 'silent! ' .. command)
  return api.nvim_buf_get_lines(0, 0, -1, false)
end
local function typed(keys, text)
  vim.cmd('enew!') api.nvim_buf_set_lines(0, 0, -1, false, text) fn.cursor(#text, 1)
  pcall(api.nvim_feedkeys, vim.keycode(keys), 'nx', false)
  return api.nvim_buf_get_lines(0, 0, -1, false)
end
local function is_text(s) return fn.list2str(fn.str2list(s)) == s end
local ways = {
  { 'count', function(a, b) return { ask(fn.count, a, b, 1), ask(fn.count, a .. a, b, 1), ask(fn.count, { a, b }, b, 1), ask(fn.count, { x = a }, b, 1), ask(fn.count, a, b) } end },
  { 'index', function(a, b) return { ask(fn.index, { 'x', a }, b, 0, 1), ask(fn.index, { a, b }, b) } end },
  { 'equal', function(a, b) vim.g.a, vim.g.b = a, b return api.nvim_eval('[g:a ==? g:b, g:a !=? g:b, g:a is? g:b, g:a <? g:b, g:a >? g:b, g:a <=? g:b, g:a =~? g:b, [g:a] ==? [g:b], {"k": g:a} ==? {"k": g:b}]') end },
  { 'match', function(a, b) return { ask(fn.match, a, '\\c' .. b), ask(fn.matchstr, a, '\\c' .. b), ask(fn.matchend, a, '\\c' .. b), ask(fn.matchend, a, '\\c\\%#=1' .. b), ask(fn.substitute, a, '\\c' .. b, '<&>', 'g'), ask(fn.split, a, '\\c' .. b, 1) } end },
  { 'backreference', function(a, b) return { ask(fn.matchend, a .. b, '\\c\\(' .. a .. '\\)\\1'), ask(fn.matchend, a .. b, '\\c\\%#=1\\(' .. a .. '\\)\\1') } end },
  { 'sort', function(a, b) return { ask(fn.sort, { b, a, 'm', b .. 'x', a .. 'a' }, 'i'), ask(fn.uniq, { a, b, 'q', b, a }, 'i') } end },
  { ':sort', function(a, b) return { lines_of('sort i', { b, a, 'm', b .. 'x', a .. 'a' }), lines_of('sort iu', { b, a, 'm', b .. 'x', a .. 'a' }), lines_of('uniq i', { b, a, 'm', a, b }) } end },
  { 'search', function(a, b) vim.o.ignorecase = true vim.cmd('enew!') api.nvim_buf_set_lines(0, 0, -1, false, { 'x', a .. ' y', 'x' }) local r = { ask(fn.search, b), ask(fn.searchpos, b, 'e'), ask(fn.searchcount, { pattern = b }).total } vim.o.ignorecase = false return r end },
  -- With 'infercase' nvim cuts the word off at the length that it had before: "\u{2c62}wor" for "\u{26b}word". A byte that
  -- is no text grows as well.
  { 'complete', function(a, b)
    if a:find('[\x80\xff]$') and #a == 1 then return {} end
    vim.o.ignorecase = true
    local r = {}
    for _, ic in ipairs({ false, true }) do
      vim.o.infercase = ic
      if not ic or #a == #b and is_text(a .. b) then for _, keys in ipairs({ '<C-N>', '<C-X><C-L>', '<C-X><C-N>', '<C-X><C-P>' }) do r[#r + 1] = typed('A' .. keys .. '<Esc>', { a .. 'word one', 'zz', b .. 'wo' }) end end
    end
    vim.o.ignorecase, vim.o.infercase = false, false
    return r
  end },
  { 'tag', function(a, b)
    fn.writefile({ '!_TAG_FILE_SORTED\t0\t//', a .. 'name\tfile\t1', 'zz\tfile\t2' }, 'tags')
    local r = {}
    for _, case in ipairs({ 'ignore', 'followic', 'match' }) do
      vim.o.tagcase = case
      r[#r + 1] = #ask(fn.taglist, '^' .. b .. 'name$') r[#r + 1] = ask(fn.getcompletion, b .. 'na', 'tag')
      vim.cmd('enew!') r[#r + 1] = ask(function() vim.cmd('silent tag ' .. b .. 'name') return fn.expand('%') end)
      vim.o.taglength = 2 vim.cmd('enew!') r[#r + 1] = ask(function() vim.cmd('silent tag ' .. b .. 'name') return fn.expand('%') end) vim.o.taglength = 0
    end
    return r
  end },
  { 'sorted tag', function(a, b)
    local r = {}
    for _, sorted in ipairs({ 1, 2 }) do
      fn.writefile({ '!_TAG_FILE_SORTED\t' .. sorted .. '\t//', 'aa\tfile\t2', a .. 'name\tfile\t1', '\u{ffff}z\tfile\t2' }, 'tags')
      vim.o.tagcase = 'ignore' vim.cmd('enew!') r[#r + 1] = ask(function() vim.cmd('silent tag ' .. b .. 'name') return fn.expand('%') end) r[#r + 1] = #ask(fn.taglist, '^' .. b .. 'name$')
    end
    return r
  end },
  { 'syntax', function(a, b)
    vim.cmd('enew!') api.nvim_buf_set_lines(0, 0, -1, false, { a .. 'word ' .. b .. 'word' }) vim.bo.iskeyword = '@,48-57,_,128-255'
    vim.cmd('syntax case ignore') pcall(vim.cmd, 'syntax keyword Error ' .. b .. 'word') pcall(vim.cmd, 'syntax match Todo /' .. b .. 'w/')
    local r = {} for c = 1, #a + #b + 9 do r[c] = fn.synIDattr(fn.synID(1, c, 1), 'name') end
    return r
  end },
  { 'syntax region', function(a, b)
    vim.cmd('enew!') api.nvim_buf_set_lines(0, 0, -1, false, { '<' .. a .. ' text ' .. b .. '> text', 'x' })
    vim.cmd('syntax case ignore') pcall(vim.cmd, 'syntax region Error start=/<\\z(' .. a .. '\\)/ end=/\\z1>/')
    local r = {} for c = 1, #a + #b + 12, 1 do r[c] = fn.synID(1, c, 1) end r[#r + 1] = fn.synID(2, 1, 1)
    return r
  end },
  { 'cinwords', function(a, b)
    local r = {}
    for _, keys in ipairs({ '0=~' .. b .. 'end', '=~' .. b .. 'end' }) do
      vim.cmd('enew! | setl cindent sw=4 nosmartindent') vim.bo.iskeyword = '@,48-57,_,128-255' vim.bo.cinkeys = keys vim.bo.indentkeys = keys vim.bo.indentexpr = '8'
      api.nvim_buf_set_lines(0, 0, -1, false, { '{', '' }) fn.cursor(2, 1)
      pcall(api.nvim_feedkeys, vim.keycode('i' .. a .. 'end<Esc>'), 'nx', false) r[#r + 1] = api.nvim_buf_get_lines(0, 0, -1, false)
    end
    return r
  end },
  { 'names', function(a, b)
    if a:find('[\x80-\xff]') and not vim.str_utfindex(a) then return {} end
    local r = {}
    for _, fic in ipairs({ true, false }) do
      vim.o.fileignorecase, vim.o.wildignorecase = fic, fic
      vim.cmd('silent! %bwipe!') pcall(vim.cmd, 'badd ' .. a .. 'buffer.txt')
      r[#r + 1] = ask(fn.bufname, b .. 'buffer') r[#r + 1] = ask(fn.bufexists, b .. 'buffer.txt') r[#r + 1] = ask(fn.getcompletion, b .. 'buf', 'buffer')
      r[#r + 1] = ask(fn.fnamemodify, fn.getcwd() .. '/' .. a, ':.')
    end
    vim.o.fileignorecase, vim.o.wildignorecase = false, false
    return r
  end },
  { 'command line', function(a, b)
    vim.g.words = { a .. 'word', 'other' } vim.cmd("command! -nargs=1 -complete=customlist,v:lua.Words Take :")
    vim.o.wildignorecase, vim.o.ignorecase = true, true
    pcall(vim.cmd, 'command! -nargs=1 -complete=custom,v:lua.Text Give :')
    local r = { ask(fn.getcompletion, 'Give ' .. b, 'cmdline'), ask(fn.getcompletion, 'Take ' .. b, 'cmdline') }
    vim.o.wildignorecase, vim.o.ignorecase = false, false
    return r
  end },
  { 'stricmp', function(a, b) return { ask(vim.stricmp, a, b), ask(vim.stricmp, a .. 'x', b .. 'X'), ask(vim.stricmp, a .. '\0' .. b, b .. '\0' .. a) } end },
  { 'include', function(a, b)
    vim.o.ignorecase = true
    fn.writefile({ a .. 'word here' }, 'inc.h') vim.cmd('enew!') api.nvim_buf_set_lines(0, 0, -1, false, { '#include "inc.h"', a .. 'word', b .. 'word' }) vim.bo.iskeyword = '@,48-57,_,128-255'
    local r = { ask(function() return api.nvim_exec2('ilist! ' .. b .. 'word', { output = true }).output end), typed('A<C-X><C-I><Esc>', { a .. 'word', b .. 'wo' }) }
    vim.o.ignorecase = false
    return r
  end },
  { 'diff', function(a, b)
    vim.cmd('silent! only! | enew!') api.nvim_buf_set_lines(0, 0, -1, false, { 'x', a .. 'line', 'y' }) vim.o.diffopt = 'internal,filler,icase' vim.cmd('diffthis | vnew') api.nvim_buf_set_lines(0, 0, -1, false, { 'x', b .. 'line', 'y' }) vim.cmd('diffthis')
    local r = {} for i = 1, 3 do r[i] = fn.diff_hlID(i, 1) end r[4] = ask(vim.text.diff, a .. 'l\n', b .. 'l\n', { result_type = 'indices' })
    vim.cmd('diffoff! | silent! only!')
    return r
  end },
  { 'popup menu', function(a, b)
    vim.cmd('enew!') vim.o.completeopt = 'menuone,noinsert'
    vim.cmd('hi Pmenu ctermfg=1 ctermbg=2 | hi PmenuSel ctermfg=3 ctermbg=4 | hi PmenuMatch ctermfg=5 cterm=bold | hi PmenuMatchSel ctermfg=6 cterm=bold')
    Seen = {}
    function Look()
      vim.cmd('redraw')
      local kinds, count = {}, 0
      for r = 1, 4 do local row = {} for c = 1, 24 do local x = fn.screenattr(r, c) if not kinds[x] then count = count + 1 kinds[x] = count end row[c] = kinds[x] .. fn.screenstring(r, c) end Seen[r] = table.concat(row) end
    end
    vim.g.items = { a .. 'word', b .. 'word', 'x' .. a .. 'w' .. a, 'zz' }
    pcall(api.nvim_feedkeys, vim.keycode('i' .. b .. '<C-R>=complete(1, g:items) ?? ""<CR><Cmd>lua Look()<CR><Esc>'), 'nx', false)
    vim.o.completeopt = 'menu,popup'
    return Seen
  end },
  { 'shada', function(a, b)
    local r, here = {}, fn.getcwd()
    vim.o.shadafile = ''
    for _, skip in ipairs({ '/none', here .. '/' .. b }) do
      vim.cmd('silent! %bwipe!') pcall(api.nvim_buf_set_name, 0, here .. '/' .. a .. 'file') api.nvim_buf_set_lines(0, 0, -1, false, { 'one', 'two' }) pcall(vim.cmd, 'mark a')
      vim.opt.shada = { "'100", 'r' .. skip:gsub(',', '') }
      r[#r + 1] = ask(function() vim.cmd('wshada! other.shada') return fn.readblob('other.shada'):find(a .. 'file', 1, true) ~= nil end)
    end
    vim.cmd('silent! %bwipe!') vim.o.shadafile = 'NONE'
    return r
  end },
  { 'spell completion', function(a, b)
    fn.writefile({ a .. 'word', 'zz', 'x' .. a }, 'words') pcall(vim.cmd, 'silent! mkspell! own words')
    local r = {}
    vim.o.ignorecase = true
    r[1] = ask(function()
      vim.cmd('enew!') vim.cmd('setlocal spell spelllang=' .. fn.fnameescape(fn.glob('own.utf-8.spl')) .. ' complete=kspell')
      api.nvim_feedkeys(vim.keycode('i' .. b .. 'wo<C-N><Esc>'), 'nx', false)
      return api.nvim_buf_get_lines(0, 0, -1, false)
    end)
    vim.o.ignorecase = false vim.cmd('setlocal nospell')
    return r
  end },
  { 'spell', function(a, b) return { ask(fn.spellbadword, a .. 'and'), #ask(fn.spellsuggest, b .. 'nd', 3) } end },
}
function Words(lead) return vim.tbl_filter(function(w) return true end, vim.g.words) end
function Text() return table.concat(vim.g.words, '\n') end
for _, pair in ipairs(pairs_of) do for turn = 1, 2 do
  local x, y = pair[turn], pair[3 - turn]
  for _, form in ipairs({ { x, y }, { x .. 'ab', y .. 'aB' }, { 'q' .. x, 'Q' .. y }, { 'ab' .. x .. 'cd' .. x, 'aB' .. y .. 'Cd' }, { x .. y, y .. x }, { x .. x .. y, y .. y } }) do
    for _, way in ipairs(ways) do
      local ok, row = pcall(way[2], form[1], form[2])
      out[#out + 1] = ('%s of %s and %s: %s'):format(way[1], vim.inspect(form[1]), vim.inspect(form[2]), (vim.inspect(ok and row or 'ERROR ' .. tostring(row)):gsub('%s+', ' ')))
    end
  end
end end
fn.writefile(out, vim.env.OUT)
vim.cmd('qa!')
"""


def run(binary: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve() / "same"
        home.mkdir()
        (home / "t.lua").write_text(SCRIPT)
        (home / "file").write_text("one\ntwo\n")
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "t.lua"], cwd=home,
            env=editor_env(binary, home, OUT="out"),
            stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=300,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-900:]}"
        return out.read_text(errors="backslashreplace").replace(str(home), "HOME").split("\n")


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    with ThreadPoolExecutor(2) as pool:
        got, want = pool.map(run, [rvim, str(oracle_path())])
    assert len(got) == len(want) > 8000, (len(got), len(want))
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:40]:
        print(f"FAIL rvim {ours[:600]}\n     nvim {theirs[:600]}")
    print(f"texts whose two cases have different lengths: {len(want)} answers, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
