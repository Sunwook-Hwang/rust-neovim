#!/usr/bin/env python3
"""The words that <C-n> takes from another buffer are those that a search in it finds.

rvim keeps an index of the words of the other buffers, nvim 0.12.6 searches each time. So every kind of
byte stands in a buffer of its own, at the start, in the middle and at the end of a word, next to plain
words: stored NULs, the tail of a line that ++bad=drop leaves, CR, overlong forms, broken sequences,
composing characters, joiners, other scripts, characters above 255. Several leaders, both regex engines,
several values of 'iskeyword', both directions, plain and fuzzy, small buffers and those that a thread
indexes.
"""

from __future__ import annotations

import sys

from _same_answers import compare

SCRIPT = r"""
set hidden columns=60 lines=24 noswapfile noshowmode shortmess+=cC complete=b fileencodings=utf-8 completeopt=menu,menuone,noselect
let g:kinds = {
      \ 'plain': 0z78, 'NUL': 0z00, 'CR': 0z0D, 'tab': 0z09, 'control': 0z01, 'DEL': 0z7F,
      \ 'overlong a': 0zC1A1, 'overlong a of 3': 0zE081A1, 'overlong a of 4': 0zF08081A1, 'overlong slash': 0zC0AF, 'overlong NUL': 0zC080, 'overlong e acute': 0zE083A9,
      \ 'lead alone': 0zC3, 'continuation alone': 0zA1, 'FF': 0zFF, 'cut of 3': 0zE282, 'surrogate': 0zEDA080, 'of 5 bytes': 0zF888808080, 'above 10FFFF': 0zF4908080,
      \ 'e acute': 0zC3A9, 'acute': 0zCC81, 'two marks': 0zCC81CCA3, 'ZWJ': 0zE2808D, 'ZWNJ': 0zE2808C, 'selector': 0zEFB88F, 'BOM': 0zEFBBBF, 'nbsp': 0zC2A0, 'soft hyphen': 0zC2AD, 'section': 0zC2A7,
      \ 'hangul': 0zED959C, 'jamo': 0zE18480E185A1, 'han': 0zE4B8AD, 'kana': 0zE38182, 'arabic': 0zD984D8A7, 'thai mark': 0zE0B8B4, 'devanagari': 0zE0A495E0A4BF, 'emoji': 0zF09F9880, 'skin': 0zF09F918BF09F8FBD, 'flag': 0zF09F87B0F09F87B7, 'arrow': 0zE28692, 'kelvin': 0zE284AA, 'dotless': 0zC4B1,
      \ }
func! Lines(bytes)
  let [fa, bar, sp] = [0z6661, 0z626172, 0z20]
  " At the start, in the middle, at the end, alone, twice, behind a dot.
  return fa + a:bytes + bar + sp + a:bytes + fa + 0z31 + sp + fa + 0z32 + a:bytes + 0z0A
        \ + a:bytes + sp + a:bytes + a:bytes + sp + 0z2E + a:bytes + 0z6F + sp + 0z66 + a:bytes + 0z0A
        \ + 0z666162206661636520 + 0z0A + 0z0A + 0z6661 + a:bytes
endfunc
func! Take(keys)
  %delete _
  call feedkeys('i' .. a:keys .. "\<Cmd>call Shot()\<CR>\<C-e>\<Esc>", 'tx')
endfunc
func! Shot()
  let info = complete_info(['items'])
  call add(g:o, string([g:about, map(copy(info.items), 'v:val.word'), getline(1)]))
endfunc
for s:kind in sort(keys(g:kinds))
  for s:bad in ['', '++bad=drop', '++bad=keep']
    " Dropped bytes matter only where some are bad.
    if s:bad isnot '' && s:kind !~# 'NUL\|alone\|FF\|cut\|overlong\|surrogate\|5 bytes\|10FFFF'
      continue
    endif
    for s:large in [0, 1]
      if s:large && s:kind !~# 'NUL\|plain\|CR\|control'
        continue
      endif
      let s:bytes = g:kinds[s:kind]
      let s:blob = Lines(s:bytes)
      if s:large
        let s:filler = 0z
        for s:i in range(700)
          let s:filler += eval('0z' .. join(map(split(printf("fa%d line of filler\n", s:i % 90), '\zs'), 'printf("%02x", char2nr(v:val))'), ''))
        endfor
        let s:blob = s:filler + s:blob + 0z0A + s:filler
      endif
      call writefile(s:blob, 'other', 'b')
      silent! %bwipeout!
      execute 'silent! edit!' s:bad 'other'
      edit main
      let s:leaders = s:large ? ['fa', 'fa8', ''] : ['fa', 'f', '', 'fab', "\u00e9", list2str(blob2list(s:bytes)), 'FA']
      for s:keyword in s:large ? ['@,48-57,_,192-255'] : ['@,48-57,_,192-255', '@,48-57,_', '33-255', '@,10,48-57,128-255']
        let &g:iskeyword = s:keyword
        bufdo let &l:iskeyword = s:keyword
        buffer main
        for s:engine in s:keyword =~# '^@,48-57,_,192\|^33' ? [0, 1] : [0]
          let &regexpengine = s:engine
          for s:leader in uniq(sort(copy(s:leaders)))
            for s:menu in ['', 'fuzzy', 'ignorecase']
              if s:menu isnot '' && (s:engine == 1 || s:keyword isnot '@,48-57,_,192-255')
                continue
              endif
              let &completeopt = 'menu,menuone,noselect' .. (s:menu is 'fuzzy' ? ',fuzzy' : '')
              let &ignorecase = s:menu is 'ignorecase'
              for s:key in s:leader is 'fa' ? ["\<C-n>", "\<C-p>"] : ["\<C-n>"]
                let g:about = [s:kind, s:bad, s:large, s:keyword, s:engine, s:leader, s:menu, strtrans(s:key)]
                if s:large
                  " The first time a thread makes the index, the second time it is there.
                  call Take(s:leader .. s:key)
                  sleep 30m
                endif
                call Take(s:leader .. s:key)
              endfor
            endfor
          endfor
        endfor
      endfor
      set iskeyword& regexpengine& ignorecase&
    endfor
  endfor
endfor
" Leader and words of the same few letters and marks: a mark matches in any order after its letter (#897).
let s:marks = ["\u0301", "\u0903", "\U1f3fb", "\u200c", "\u200d", "\ufe0f", "\u0323", "\u1161", "\u0627", "\u064b"]
let s:letters = ['a', 'b', "\u0644", "\u1100", "\U1f468", "\uac00", "\u00e9", "\u0915"]
let s:seed = srand(897)
func! Word(from, length)
  return join(map(range(a:length), 'a:from[rand(s:seed) % len(a:from)]'), '')
endfunc
for s:case in range(400)
  let s:some = map(range(2), 's:letters[rand(s:seed) % len(s:letters)]') + map(range(2 + rand(s:seed) % 2), 's:marks[rand(s:seed) % len(s:marks)]')
  silent! %bwipeout!
  edit other
  call setline(1, map(range(3), {-> join(map(range(4), {-> Word(s:some, 1 + rand(s:seed) % 5)}), rand(s:seed) % 4 ? ' ' : '.')}))
  edit main
  let &g:iskeyword = rand(s:seed) % 2 ? '@,48-57,_,192-255' : '33-45,47-255'
  bufdo let &l:iskeyword = &g:iskeyword
  buffer main
  let &regexpengine = s:case % 3
  for s:leader in ['', Word(s:some, 1), Word(s:some, 2), Word(s:some, 3)]
    let g:about = ['random', s:case, s:leader]
    call Take(s:leader .. (s:case % 2 ? "\<C-n>" : "\<C-p>"))
  endfor
endfor
set iskeyword& regexpengine&
" No line, and one long word at the border of a block.
for s:lines in [[], [''], [repeat('x', 5000) .. ' xy', 'xz'], [repeat("\u00e9", 3000), "\u00e9a"], repeat(['xa ' .. repeat('b', 300) .. ' xb'], 40) + ['xlast']]
  silent! %bwipeout!
  edit other
  call setline(1, s:lines)
  edit main
  for s:leader in ['', 'x', "\u00e9"]
    let g:about = [len(s:lines), s:leader]
    call Take(s:leader .. "\<C-n>")
    call Take(s:leader .. "\<C-p>")
  endfor
endfor
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
