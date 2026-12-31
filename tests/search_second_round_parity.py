#!/usr/bin/env python3
"""The second round of a search, behind the end of the text, stops at the line where the search began, as in nvim.

With an offset to the end of the match and a pattern of several lines, a backward search from the end of the only match
finds nothing: the match starts before that line. rvim's quick ways over lines without a match went on (#832).

Small texts are searched from each position, with every set of flags, engines, 'wrapscan' and 'cpoptions'; the same
again in a text that is long enough for the search in blocks.
"""

from __future__ import annotations

import sys

from _same_answers import compare

SCRIPT = r"""
set noswapfile shortmess+=S
let s:seed = srand(832)
func Pick(list)
  return a:list[rand(s:seed) % len(a:list)]
endfunc
let s:patterns = ['foo\nbar', 'foo\_s*bar', 'o\nb', 'foo\nbar\nx', 'x\_.\{-}foo', '\nbar', 'foo\n', '^\n', 'foo', 'bar$', '^x', 'fo\+\ze\nbar', 'foo\zs\nbar', 'x\@<=\nfoo', 'nothere\nbar', '\%[foo]\nbar', 'FOO\nbar\c', "\u00e4o\nbar"]
let s:flags = ['', 'b', 'e', 'be', 'c', 'bc', 'ce', 'bce', 'W', 'bW', 'beW', 'z', 'ez', 'cez']
let s:lines = ['x', 'foo', 'bar x', 'bar', '', 'x foo', 'foo bar', "\u00e4o", 'barfoo']
" In one function: the last pattern is that of the caller again when a function ends.
func Typed(pattern, lnum, col)
  let found = []
  for keys in ['/' .. a:pattern .. "/e\r", 'n', 'n', 'N', 'N', '?' .. a:pattern .. "?e-1\r", 'n', 'N', '2N', '/' .. a:pattern .. "/s+1\r", 'N', 'n', '2n', '?' .. a:pattern .. "?+1\r", 'n', 'N', 'gn']
    if keys[0] =~ '[/?]' | call cursor(a:lnum, a:col) | endif
    let error = ''
    try
      exe 'normal! ' .. keys
    catch
      let error = matchstr(v:exception, 'E\d\+')
    endtry
    call add(found, [error, mode()] + getpos('.')[1:2] + getpos('v')[1:2])
    exe "normal! \<Esc>"
  endfor
  return found
endfunc
for s:case in range(36)
  let s:text = s:case == 0 || s:case % 12 == 4 ? ['x', 'foo', 'bar x'] : map(range(2 + s:case % 5), 'Pick(s:lines)')
  let s:before = s:case % 12 == 4 ? 1100 : 0
  let s:after = s:case % 24 == 4 ? 1100 : 0
  %bwipe!
  call setline(1, repeat(['-'], s:before) + s:text + repeat(['-'], s:after))
  let &regexpengine = s:case / 5 % 3
  let &ignorecase = s:case % 2
  let &cpoptions = s:case % 3 ? 'aABceFs_' : 'aABeFs_'
  for s:pattern in s:case == 0 ? s:patterns : s:before ? ['foo\nbar'] : map(range(3), 'Pick(s:patterns)')
    for &wrapscan in [1, 0]
      for s:lnum in range(s:before + 1, s:before + len(s:text))
        for s:col in range(1, max([1, len(getline(s:lnum))]))
          let s:found = []
          for s:flag in s:flags
            call cursor(s:lnum, s:col)
            call add(s:found, searchpos(s:pattern, s:flag .. 'n'))
          endfor
          let s:found += Typed(s:pattern, s:lnum, s:col)
          call add(g:o, string([s:case, s:pattern, &regexpengine, &wrapscan, s:lnum, s:col, s:found]))
        endfor
      endfor
    endfor
  endfor
endfor
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
