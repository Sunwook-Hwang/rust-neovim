#!/usr/bin/env python3
"""What is kept of a match never outlives an option that it depends on.

rvim keeps the matched places of the rows of the menu, which matches missed a shorter leader, the words
of other buffers, the lowered pattern of a fuzzy match and the places of a search. So every option that
could matter for one of them changes between two uses of all of them, also while the menu is open, and
goes back again. So does the text before the completion, which the matches of a source that starts
earlier are compared with. The matches, their order, the highlighted cells of the menu and the places of the
search must be those of nvim 0.12.6, which keeps nothing.
"""

from __future__ import annotations

import sys

from _same_answers import compare

SCRIPT = r"""
set completeopt=menu,menuone,fuzzy,noselect complete=.,b hidden columns=60 lines=24 noswapfile
hi PmenuMatch guifg=#ff0000 ctermfg=1
hi PmenuMatchSel guifg=#00ff00 ctermfg=2
let g:words = ['a#x_b/#_x', 'x#a', "\u0633\u0644\u0627\u0645", "\u0627\u0628", "\u0644\u0627", "\u00c4rger", "\u00e4rger", 'Id', "\u0130d", "\u0131d", 'id', "\ud55c\uae00x", "\u2192x", "\U1f600x", "\u03a3x", "\u03c3x"]
let g:other = ['one a#x_b two', 'x#a#x Alpha alpha ALPHA', "\u0633\u0644\u0627\u0645 \u0627\u0628 \u0644\u0627\u0645", "\u00c4rger \u00e4rger \u00c4RGER", "Id \u0130d \u0131d id", "\ud55c\uae00x \u2192x \U1f600x"]
edit other
call setline(1, g:other)
edit main

func! Shot(name)
  redraw
  let rows = []
  for row in range(1, 16)
    let cells = map(range(1, 30), {_, col -> screenattr(row, col)})
    let text = join(map(range(1, 30), {_, col -> screenstring(row, col)}), '')
    if text =~# '\S' && text !~# '^\~\s*$'
      " The numbers of attributes are not the same in two editors: which cells are alike counts.
      let seen = []
      call map(cells, {_, attr -> index(seen, attr) >= 0 ? index(seen, attr) : len(add(seen, attr)) - 1})
      call add(rows, [text, join(cells, '')])
    endif
  endfor
  let info = complete_info(['items', 'selected', 'pum_visible'])
  call add(g:o, string([g:about, a:name, info.pum_visible, info.selected, map(copy(info.items), 'v:val.word'), rows]))
endfunc
func! Type(keys)
  call feedkeys(substitute(a:keys, '<[^>]*>', '\=eval("\"\\" .. submatch(0) .. "\"")', 'g'), 'tx')
endfunc
let g:shot = "\<Cmd>call Shot('menu')\<CR>"

func! Menu(leader, change, back)
  " The menu with one leader, a longer and a shorter one, the option changing while it is open.
  let [first, rest] = [strcharpart(a:leader, 0, 1), strcharpart(a:leader, 1)]
  let keys = "\<C-r>=complete(1, g:words) ? '' : ''\<CR>"
  %delete _
  call feedkeys("i" .. keys .. first .. g:shot .. "\<Cmd>" .. a:change .. "\<CR>" .. g:shot .. rest .. g:shot .. "\<Cmd>" .. a:back .. "\<CR>" .. g:shot
        \ .. "\<BS>" .. g:shot .. rest .. g:shot .. "\<C-e>\<Esc>", 'tx')
endfunc
func! Words(leader)
  " The words of the other buffer.
  %delete _
  call feedkeys("i" .. a:leader .. "\<C-n>\<Cmd>call Shot('words')\<CR>\<C-e>\<Esc>", 'tx')
endfunc
func! Lists(pattern)
  call add(g:o, string([g:about, 'fuzzy', a:pattern, matchfuzzypos(g:words, a:pattern)]))
  call add(g:o, string([g:about, 'command line', getcompletion(a:pattern, 'buffer')]))
endfunc
func! Places(pattern)
  buffer other
  let @/ = a:pattern
  for engine in [0, 1, 2]
    let &regexpengine = engine
    call cursor(1, 1)
    let places = []
    for _ in range(4)
      silent! normal! n
      call add(places, [line('.'), col('.'), searchcount({'recompute': 1, 'timeout': 0})])
    endfor
    call add(g:o, string([g:about, 'search', a:pattern, engine, places]))
  endfor
  set regexpengine&
  buffer main
endfunc
func! All(what)
  let g:about = a:what
  for leader in ['#x', 'x', "\u0627\u0645", "\u0644", "\u00e4r", 'id', "\u0131d", "\u03c3"]
    call Words(leader)
    call Lists(leader)
  endfor
  for pattern in ["\u00e4rger", "\u0131d", 'id', "\u0627", "\u0644", 'a#x', "x\\>", '\k\+x']
    call Places(pattern)
  endfor
endfunc

let s:changes = [
      \ ['let &l:iskeyword = "@,48-57,_"', 'let &l:iskeyword = "@,48-57,_,#"'],
      \ ['let &l:iskeyword = "@,48-57,_,#,/"', 'let &l:iskeyword = "@,48-57,_"'],
      \ ['set arabicshape', 'set noarabicshape'],
      \ ['set notermbidi', 'set termbidi'],
      \ ['set casemap=internal,keepascii', 'set casemap='],
      \ ['set casemap=internal', 'set casemap=keepascii'],
      \ ['set casemap=', 'set casemap=internal'],
      \ ['set noignorecase', 'set ignorecase'],
      \ ['set ignorecase nosmartcase', 'set ignorecase smartcase'],
      \ ['set ignorecase noinfercase', 'set ignorecase infercase'],
      \ ['set completeopt=menu,menuone,fuzzy,noselect', 'set completeopt=menu,menuone,noselect'],
      \ ['set completeopt=menu,menuone,fuzzy,noselect', 'set completeopt=menu,menuone,fuzzy,nosort,noselect'],
      \ ['set ambiwidth=single', 'set ambiwidth=double'],
      \ ['set emoji', 'set noemoji'],
      \ ['call setcellwidths([])', 'call setcellwidths([[0xac00, 0xd7a3, 1], [0x3a3, 0x3c3, 2]])'],
      \ ['set isprint&', 'set isprint=@'],
      \ ]
for [s:first, s:then] in s:changes
  for [s:leader] in [['#x'], ["\u0627\u0645"], ["\u00e4r"], ['id'], ["\u0131d"], ["\u0644\u0627"], ["\u03c3x"]]
    let g:about = [s:first, s:then, s:leader]
    execute s:first
    call Menu(s:leader, s:then, s:first)
  endfor
  for s:turn in [s:first, s:then, s:first]
    execute s:turn
    buffer other
    execute s:turn
    buffer main
    call All([s:first, s:then, s:turn])
  endfor
  set iskeyword& arabicshape& termbidi& casemap& ignorecase& smartcase& infercase& ambiwidth& emoji& isprint&
  set completeopt=menu,menuone,fuzzy,noselect
  call setcellwidths([])
endfor

" The text before the completion changes while the menu is open.
func! Whole(findstart, base)
  return a:findstart ? 0 : ['X.ab', 'Y.ab', 'y.ac', 'X.b', 'Yab', 'Y.a']
endfunc
func! Middle(findstart, base)
  return a:findstart ? 1 : ['.ab', '.ac', 'ab']
endfunc
func! Near(findstart, base)
  return a:findstart ? 2 : ['ab', 'ac', 'abc', 'b']
endfunc
for s:sources in ['FNear,FWhole', 'FWhole,FNear', 'FWhole,FMiddle,FNear', 'FMiddle^2,FWhole^2,FNear']
  let &complete = s:sources
  for s:menu in ['menu,menuone,noselect', 'menu,menuone,noselect,fuzzy', 'menu,menuone', 'menu,longest,fuzzy']
    let &completeopt = s:menu
    for s:text in ['Y.', 'y.', 'Yx', 'X.']
      for s:keys in ['ab', "a\<BS>b", "ab\<BS>c", "b\<BS>ab"]
        for s:case in ['noignorecase', 'ignorecase']
          let g:about = [s:sources, s:menu, s:text, s:keys, s:case]
          execute 'set' s:case
          %delete _
          let s:change = "\<Cmd>call setline(1, '" .. s:text .. "' .. getline(1)[2:])\<CR>"
          call feedkeys("iX.\<C-n>" .. g:shot .. s:keys[0] .. g:shot .. s:change .. g:shot .. substitute(s:keys[1:], '\(\%x80..\|.\)', {m -> m[0] .. g:shot}, 'g') .. "\<C-e>\<Esc>", 'tx')
        endfor
      endfor
    endfor
  endfor
endfor
set ignorecase& complete& completeopt&

" Which of several equally good places is taken hangs on the last bit of a score.
let s:seed = srand(5)
for s:_ in range(1500)
  let s:text = join(map(range(3 + rand(s:seed) % 60), {-> 'aabbvV_-./ x'[rand(s:seed) % 12]}), '')
  let s:pattern = join(map(range(1 + rand(s:seed) % 3), {-> 'abvx'[rand(s:seed) % 4]}), '')
  call add(g:o, string([s:text, s:pattern, matchfuzzypos([s:text], s:pattern)]))
endfor
"""

if __name__ == "__main__":
    raise SystemExit(compare(sys.argv, SCRIPT))
