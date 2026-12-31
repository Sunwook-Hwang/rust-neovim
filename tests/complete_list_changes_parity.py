#!/usr/bin/env python3
"""A listener that changes the list of matches while completion adds them.

With "longest" each match can shorten the inserted text, and an on_bytes listener runs then. What it does
to the list, or to a dictionary in it, is seen by the rest of the walk as nvim 0.12.6 sees it: a match
that comes in front is not added and moves nothing, one that comes behind is added. The list comes from
complete(), 'completefunc' (the list or the "words" of a dictionary) or a function in 'complete'.
"""

from __future__ import annotations

import sys

from _same_answers import compare

SCRIPT = r"""
set hidden columns=60 lines=24 noswapfile noshowmode shortmess+=cC
let g:words = [
      \ ['alphabet', 'alphabeta', 'alphab', 'alphx', 'alps', 'alcatraz', 'abc', 'azure'],
      \ [{'word': 'alphabet', 'dup': 1}, {'word': 'alphabeta'}, {'word': 'alphx', 'menu': 'm'}, 'alps', {'word': 'alcatraz', 'user_data': [1]}, {'word': 'abc'}],
      \ ['alphabet', {'word': ''}, 'alphx', {'word': '', 'empty': 1}, 'alps', 5, 'abc', {}, 'azure'],
      \ ['same', 'same', 'sam', 'sa', 'same'],
      \ ]
" Never the match that is being added is taken out: nvim reads its place afterwards.
let g:ops = {
      \ 'nothing': {-> 0},
      \ 'front': {-> insert(g:list, 'afront', 0)},
      \ 'front two': {-> [insert(g:list, 'afront', 0), insert(g:list, {'word': 'asecond'}, 0)]},
      \ 'end': {-> len(g:list) < 14 ? add(g:list, 'aend' .. len(g:list)) : 0},
      \ 'before the last': {-> insert(g:list, 'alate', -1)},
      \ 'the last goes': {-> len(g:list) > 5 ? remove(g:list, -1) : 0},
      \ 'the first goes': {-> Passed() ? remove(g:list, 0) : 0},
      \ 'turned around': {-> reverse(g:list)},
      \ 'in order': {-> sort(g:list, {a, b -> string(a) < string(b) ? -1 : string(a) > string(b)})},
      \ 'other words': {-> map(g:list, {i, v -> type(v) == v:t_string ? 'a' .. i .. v : v})},
      \ 'other dictionaries': {-> map(copy(g:list), {i, v -> type(v) == v:t_dict ? extend(v, {'word': 'ad' .. i, 'menu': 'new'}) : 0})},
      \ 'more of itself': {-> len(g:list) < 14 ? extend(g:list, g:list) : 0},
      \ }
" Once for each list, when a later match has shortened the text of the first one.
func! Passed()
  let first = type(g:list[0]) == v:t_dict ? get(g:list[0], 'word', '') : g:list[0]
  let line = getline(1)
  let g:state = line ==# first ? 1 : g:state == 1 && len(line) > 1 && stridx(first, line) == 0 ? 2 : g:state == 2 ? 3 : g:state
  return g:state == 2
endfunc
let g:adding = 0
func! Changed()
  if g:adding
    let g:hits += 1
    if g:hits >= g:from
      call call(g:ops[g:op], [])
    endif
  endif
endfunc
func! Give(findstart, base)
  if a:findstart
    return 0
  endif
  let g:adding = 1
  return g:from_dict ? {'words': g:list} : g:list
endfunc
func! Direct()
  let g:adding = 1
  call complete(1, g:list)
  return ''
endfunc
func! Shot()
  let g:adding = 0
  let info = complete_info(['items', 'selected'])
  call add(g:o, string([g:about, g:hits, info.selected, map(copy(info.items), '[v:val.word, v:val.menu, v:val.user_data]'), getline(1), g:list]))
endfunc
lua vim.api.nvim_buf_attach(0, false, {on_bytes = function() vim.cmd('call Changed()') end})
set completefunc=Give
let g:ways = {'complete()': "\<C-r>=Direct()\<CR>", 'completefunc': "\<C-x>\<C-u>", 'a dictionary': "\<C-x>\<C-u>", 'complete': "\<C-n>", 'complete backwards': "\<C-p>"}
for s:way in sort(keys(g:ways))
  let g:from_dict = s:way is 'a dictionary'
  let &complete = 'FGive'
  for s:menu in ['menu,menuone,longest', 'menuone,longest,noselect,fuzzy', 'menu,menuone', 'longest']
    let &completeopt = s:menu
    for s:words in range(len(g:words))
      for g:op in sort(keys(g:ops))
        " nvim crashes there.
        if g:op is 'the first goes' && g:ways[s:way] is "\<C-x>\<C-u>"
          continue
        endif
        for g:from in g:op is 'nothing' ? [1] : [1, 2, 3]
          let g:about = [s:way, s:menu, s:words, g:op, g:from]
          let g:adding = 0
          let g:list = deepcopy(g:words[s:words])
          %delete _
          let [g:hits, g:state] = [0, 0]
          call feedkeys('i' .. (s:words == 3 ? 's' : 'a') .. g:ways[s:way] .. "\<Cmd>call Shot()\<CR>\<C-e>\<Esc>", 'tx')
          let g:adding = 0
        endfor
      endfor
    endfor
  endfor
endfor
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
