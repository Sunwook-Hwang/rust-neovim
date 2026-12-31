#!/usr/bin/env python3
"""'infercase' converts the text up to the end of the line and takes as many bytes of it as the word has.

So a word that gets shorter or longer with another case, or loses a combining character, is followed by
a part of its line, or is cut. Every source of words (this buffer, another one, a dictionary, a
thesaurus, registers, included files), forwards and backwards, with "fuzzy", added words and whole lines, must offer
what nvim 0.12.6 offers.
"""

from __future__ import annotations

import sys

from _same_answers import compare

SCRIPT = r"""
set hidden columns=60 lines=24 noswapfile ignorecase noshowmode shortmess+=cC
let g:lines = ["\u0633\u0644\u0627\u0645 other", "\u0633\u0644\u0627\u0645", 'cafe' .. "\u0301" .. 's and more', 'CAFE' .. "\u0301" .. 'S',
      \ "\u0130stanbul next", "i\u0307stanbul", "\u0131spanak", "ISPANAK\u0301 tail text", "\u1e9estra\u00dfe x", "stra\u1e9ee STRA\u00dfE", "foo\u0301", "FOO bar", 'Foobar. next',
      \ "\u2c65bc \u023abc \u023aBC", "\u023e\u023e z", "\u2c66\u2c66", 'plain Plain PLAIN', "a\u0300b\u0300c\u0300 d", "k\u212a k \u212a\u212a end", "\ud55c\uae00\u0301 x"]
call writefile(g:lines, 'words')
call writefile(g:lines, 'part.h')
set path=.
set dictionary=words thesaurus=words
edit other
call setline(1, g:lines)
call setreg('a', g:lines, 'l')
edit main

func! Shot(where)
  let info = complete_info(['items', 'selected'])
  call add(g:o, string([g:about, a:where, info.selected, map(copy(info.items), 'v:val.word'), getline(1, '$')[-3:]]))
endfunc
let g:shot = "\<Cmd>call Shot('menu')\<CR>"
for s:case in ['infercase', 'infercase noarabicshape']
  set arabicshape casemap&
  execute 'set' s:case
  " Not with "longest": nvim does not end when a match becomes shorter than the typed text.
  for s:menu in ['menu,menuone', 'menu,menuone,fuzzy']
    let &completeopt = s:menu
    for s:text in s:case is 'infercase' ? ["\u0633", 'c', 'CA', "caf\u00e9", 'i', "\u0130", 's', 'ST', 'fo', 'FO', 'Fo', "\u023a", "\u023e", 'A', "a\u0300", 'K', "\ud55c", ''] : ["\u0633", '']
      for s:keys in ["\<C-n>", "\<C-p>", "\<C-x>\<C-n>", "\<C-x>\<C-k>", "\<C-x>\<C-t>", "\<C-x>\<C-l>", "\<C-x>\<C-r>", "\<C-x>\<C-i>", "\<C-x>\<C-i>\<C-x>\<C-i>", "\<C-x>\<C-n>\<C-x>\<C-n>", "\<C-x>\<C-r>\<C-x>\<C-r>", "\<C-x>\<C-l>\<C-x>\<C-l>"]
        let g:about = [s:case, s:menu, s:text, strtrans(s:keys)]
        for s:complete in s:keys[1] is "\<C-i>" ? ['.', 'include'] : s:keys[0] is "\<C-x>" ? ['.'] : ['.', 'b', 'k']
          let &complete = s:complete is 'include' ? '.' : s:complete
          %delete _
          if s:complete is '.'
            call setline(1, g:lines)
          elseif s:complete is 'include'
            call setline(1, '#include "part.h"')
          endif
          call feedkeys('Go' .. s:text .. s:keys .. g:shot .. "\<C-n>" .. g:shot .. "\<C-e>\<Esc>", 'tx')
        endfor
      endfor
    endfor
  endfor
endfor
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
