#!/usr/bin/env python3
"""Spell suggestions for words with composing characters, wide characters and invalid bytes equal nvim.

One character is a base character with its composing characters: suggestions, affixes and affix flags
count and compare whole characters.
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

from _editor_env import oracle_path
from _long_line import compare

MATRIX = r"""
vim.cmd('set spell noswapfile shada=')
local acute, dots = '\204\129', '\204\136'
local dir = vim.fn.tempname()
vim.fn.mkdir(dir .. '/spell', 'p')
vim.opt.runtimepath:prepend(dir)
local function bytes(value)
  return (vim.inspect(value):gsub(vim.pesc(dir), 'DIR'):gsub('[\128-\255]', function(c) return ('<%02x>'):format(c:byte()) end))
end
local function language(name, affixes, words)
  vim.fn.writefile(affixes, dir .. '/' .. name .. '.aff')
  vim.fn.writefile(words, dir .. '/' .. name .. '.dic')
  result['mkspell ' .. name] = bytes(vim.fn.execute(('mkspell! %s/spell/%s %s/%s'):format(dir, name, dir, name), 'silent!'))
  vim.o.spelllang = name
  result['dump ' .. name] = bytes(vim.fn.execute('spelldump | %print | bwipeout!'))
end
language('xa', { 'SET UTF-8', 'TRY esianrtolcdugmphbyfvkwzéü' .. acute, 'MAP 4', 'MAP aáå' .. acute, 'MAP eéë', 'MAP (ss)ß', 'MAP a' .. dots .. 'o' .. dots,
  'REP 3', 'REP f ph', 'REP e' .. acute .. ' é', 'REP o_ö oo',
  'PFX P Y 2', 'PFX P 0 un .', 'PFX P e' .. acute .. ' E' .. acute .. ' e', 'PFXPOSTPONE',
  'SFX S Y 2', 'SFX S 0 s .', 'SFX S y ies y', 'SFX E Y 1', 'SFX E e' .. acute .. ' ed e' .. acute,
  'SFX Q' .. acute .. ' Y 1', 'SFX Q' .. acute .. ' 0 zz .',
  'COMPOUNDFLAG C', 'COMPOUNDMIN 2', 'KEEPCASE K', 'BAD B', 'RARE R' },
  { '20', 'cafe' .. acute .. '/SE', 'café/S', 'hello/SP', 'help/Q' .. acute .. 'S', 'naïve', 'nai' .. dots .. 've', 'straße', 'strasse',
    'Zürich/K', 'word/C', 'book/C', 'baby/S', 'wrong/B', 'rarely/R', '日本', 'привет', 'приветствие', 'e' .. acute .. 'tude/P', 'ab12' })
language('xb', { 'SET UTF-8', 'FLAG long', 'SOFOFROM abcdefghijklmnopqrstuvwxyz', 'SOFOTO abctefghejklnnepkrstevvkes',
  'SFX a' .. acute .. 'b Y 1', 'SFX a' .. acute .. 'b 0 ed .' },
  { '5', 'cafe' .. acute, 'colour/a' .. acute .. 'b', 'kolor/ab', 'help', 'привет' })
language('xc', { 'SET UTF-8', 'SAL A A', 'SAL E E', 'SAL PH F', 'SAL F F', 'SAL L L', 'SAL H H', 'SAL P P', 'SAL C K', 'SAL O _' },
  { '5', 'cafe' .. acute, 'phone', 'help', 'hello', 'cafephone' })
vim.fn.writefile({ 'colour/color', 'cafe' .. acute .. '/coffee', 'teh/the', 'x/' .. acute }, dir .. '/sug.txt')
_G.Suggest = function() return { { 'e' .. acute .. 'xpr', 4 }, { vim.v.val, 9 }, { 'long' .. acute, 90 } } end

local words = {
  plain = 'helo', capital = 'Helo', capitals = 'HELO', mixed = 'hElLo', digits = 'ab13', compound = 'wordbok', bad = 'wrong',
  composing = 'cafe' .. acute, composing_two = 'e' .. dots .. acute .. 'cafe', composing_first = acute .. 'cafe',
  composing_middle = 'he' .. acute .. 'lo', composing_last = 'helllo' .. acute, composing_only = acute,
  composing_upper = 'CAFE' .. acute, composing_long = ('ab' .. acute):rep(5), composing_swap = 'ce' .. acute .. 'fa',
  composing_end = 'helo' .. acute .. '.', wide = '日木', cyrillic = 'привт', sharp_s = 'strase', dotted_i = 'İstanbul',
  long = ('helo'):rep(60), long_composing = ('e' .. acute):rep(130), invalid = 'he\204lo', invalid_last = 'caf\233',
  emoji = 'he👍🏽lo', phonetic = 'fone', space = ' ', empty = '',
}
for lang, methods in vim.spairs({ en = { 'best' }, xa = { 'fast', 'best', 'double', 'file:' .. dir .. '/sug.txt,expr:v:lua.Suggest()' },
    xb = { 'best' }, ['xc,xa'] = { 'best', 'double' } }) do
  vim.o.spelllang = lang
  for name, word in vim.spairs(words) do
    result[('spellbadword %s %s'):format(lang, name)] = bytes(vim.fn.spellbadword(word))
    if #word <= 40 then
      for index, method in ipairs(methods) do
        vim.o.spellsuggest = method .. ',timeout:0'
        -- With a composing character at the end nvim reads behind the end of the string.
        local text = word:sub(-2) == acute and word .. ' end' or word
        result[('spellsuggest %s %d %s'):format(lang, index, name)] = bytes(vim.fn.spellsuggest(text, 12))
      end
    end
  end
end
vim.cmd('set spelllang=xa spellsuggest=best,timeout:0')
for name, word in vim.spairs(words) do
  if #word <= 40 then
    for _, command in ipairs({ '1z=', '3z=', 'vez=' }) do
      vim.cmd('%delete')
      vim.fn.setline(1, { ('the %s of %s. %s'):format(word, word, word), word, 'x ' .. word })
      vim.fn.cursor(1, 5)
      vim.v.errmsg = ''
      vim.fn.execute('normal! ' .. command, 'silent!')
      local replaced = lines()
      vim.fn.execute('spellrepall', 'silent!')
      result[command .. ' ' .. name] = bytes({ replaced, lines(), vim.fn.getpos('.'), vim.v.errmsg })
    end
  end
end
-- The walk over the lines: a word that needs a capital, words over a line break, numbers.
vim.cmd('set spelloptions= spelllang=en')
local walk = { 'the first helo. next one is Good? yes  ', '', '  also 0b1012 0x1fg 12ab 7th 0xZZ helo-wrld', 'the end of the',
  'the line. ' .. acute .. 'x cafe' .. acute .. "  don't helo", '\t# * and', '\t# * and heloWorld wrldHELOWord', '1. next helo' }
vim.cmd('%delete')
vim.fn.setline(1, walk)
for _, options in ipairs({ '', 'camel', 'noplainbuffer' }) do
  vim.o.spelloptions = options
  for _, wrap in ipairs({ 'wrapscan', 'nowrapscan' }) do
    vim.cmd('set ' .. wrap)
    for _, command in ipairs({ ']s', '[s', ']S', '[S', ']r', '[r' }) do
      vim.fn.cursor(command:sub(1, 1) == ']' and { 1, 1 } or { #walk, 1 })
      local seen = {}
      for _ = 1, 30 do
        vim.fn.execute('normal! ' .. command, 'silent!')
        seen[#seen + 1] = table.concat(vim.fn.getpos('.'), ',')
      end
      result[('walk %s %s %s'):format(options, wrap, command)] = seen
    end
  end
  for lnum, line in ipairs(walk) do
    result[('spell.check %s %d'):format(options, lnum)] = bytes(vim.spell.check(line .. '\0helo'))
    for _, col in ipairs({ 1, 8, 20 }) do
      vim.fn.cursor(lnum, col)
      result[('spellbadword() %s %d %d'):format(options, lnum, col)] = bytes({ vim.fn.spellbadword(), vim.fn.getpos('.') })
    end
  end
end
for _, value in ipairs({ 'a.add', 'a.add,b.add', 'a.ad', 'a.add,', '.add', 'a|b.add', '' }) do
  result['spellfile ' .. value] = { pcall(vim.api.nvim_set_option_value, 'spellfile', value, {}) }
end
for _, value in ipairs({ 'en_us', 'en,xx/y', 'e n', 'en@x', '' }) do
  result['spelllang ' .. value] = bytes({ pcall(vim.fn.execute, 'noautocmd set spelllang=' .. value:gsub(' ', '\\ ')) })
end
vim.fn.delete(dir, 'rf')
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=lambda path: str(Path(path).resolve()))
    binary, oracle = parser.parse_args().binary, oracle_path()
    if not oracle:
        print("SKIP: no nvim 0.12.6 to compare with")
        return 0
    failures = compare(binary, oracle, MATRIX)
    print("FAIL" if failures else "PASS")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
