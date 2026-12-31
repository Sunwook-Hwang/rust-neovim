#!/usr/bin/env python3
"""Characters that are combined with the one before them match in any order, also on the quick ways.

A pattern whose characters stand alone is found where its bytes are, and rvim looks for the bytes: in the word index
of another buffer, in the lines of :g, :s, :vimgrep and a search. For what is combined (composing characters, joiners,
skin tones, the letters of a Hangul syllable, lam with alef) it has to ask the regex engine as nvim 0.12.6 does. A
sample of all such characters is looked for in words that have them in another order and among others.
"""

from __future__ import annotations

import sys

from _same_answers import compare

SCRIPT = r"""
set hidden noswapfile complete=b completeopt=menu,menuone,noselect shortmess+=cC iskeyword=33-255
" Each character that a letter takes in, some of them and those of different kinds.
let s:marks = filter(range(0x80, 0x1ffff) + range(0xe0000, 0xe01ff), 'v:val < 0xd800 || v:val > 0xdfff')
let s:marks = filter(s:marks, 'strcharlen("a" .. nr2char(v:val)) == 1')
let s:count = len(s:marks)
let s:marks = filter(s:marks, 'v:key % 60 == 0') + [0x301, 0x903, 0x1f3fb, 0x200c, 0x200d, 0xfe0f, 0xe33, 0x3099]
let s:marks = map(uniq(sort(s:marks, 'n')), 'nr2char(v:val)')
call add(g:o, string([s:count, len(s:marks)]))
let s:lines = {}
for s:mark in s:marks
  let s:lines['a' .. s:mark] = ["a\u0301" .. s:mark .. 'bar', 'a' .. s:mark .. "\u0301baz", 'a' .. s:mark .. 'qux', s:mark .. 'a']
endfor
" What is combined by itself, and what looks like it and is not.
let s:lines["\u1100\u1161"] = ["\u1100\u1161x", "\u1100\u1161\u11a8y", "\u1100z"]
let s:lines["\U1f1f0\U1f1f7"] = ["\U1f1f0\U1f1f7x", "\U1f1f0\U1f1f7\U1f1f0\U1f1f7y"]
let s:lines["\u0644\u0627"] = ["\u0644\u0627x", "\u0644\u064b\u0627y"]
let s:lines["\U1f468\u200d\U1f469"] = ["\U1f468\u200d\U1f469x", "\U1f468\u0301\u200d\U1f469y"]
let s:lines["\u00e9"] = ["\u00e9x", "\u00e9\u0301y", "e\u0301z"]
let s:lines["\ud55c"] = ["\ud55cx", "\ud55c\u0301y"]
let s:lines['a'] = ['ax', "a\u0301y", "a\u200dz"]

func! Shot(name)
  call add(g:o, string([a:name, map(complete_info(['items']).items, 'v:val.word')]))
endfunc
func! Counts(pattern)
  let out = [searchcount(#{pattern: a:pattern, timeout: 0}).total]
  call cursor(1, 1)
  call add(out, [search(a:pattern, 'nW'), search(a:pattern, 'nbw'), len(matchbufline('%', a:pattern, 1, '$'))])
  let g:seen = []
  silent! exe 'g/' .. a:pattern .. '/call add(g:seen, line("."))'
  call add(out, g:seen)
  let g:seen = []
  silent! exe 'v/' .. a:pattern .. '/call add(g:seen, line("."))'
  call add(out, g:seen)
  silent! call setqflist([], 'f')
  silent! exe 'vimgrep /' .. a:pattern .. '/gj %'
  call add(out, map(getqflist(), '[v:val.lnum, v:val.col, v:val.end_col]'))
  silent exe '%s/' .. a:pattern .. '/<&>/ge'
  call add(out, getline(1, '$'))
  silent! undo
  silent exe '%s/' .. a:pattern .. '/Q/ge'
  call add(out, getline(1, '$'))
  silent! undo
  return out
endfunc
edit main
edit other
for [s:prefix, s:words] in sort(items(s:lines))
  buffer other
  silent %delete _
  call setline(1, s:words)
  silent write!
  for s:engine in [0, 1, 2]
    let &regexpengine = s:engine
    for s:arabic in s:prefix =~# "\u0644" ? [1, 0] : [1]
      let &arabicshape = s:arabic
      buffer other
      for s:pattern in [s:prefix, '^' .. s:prefix, s:prefix .. '$']
        call add(g:o, string([s:engine, s:arabic, s:pattern, Counts(s:pattern)]))
      endfor
      " Each word by itself too: one that needs the engine would send the others there as well.
      for s:only in [s:words] + map(copy(s:words), '[v:val]')
        buffer other
        silent %delete _
        call setline(1, s:only)
        buffer main
        silent %delete _
        let g:about = [s:engine, s:arabic, s:prefix, len(s:only)]
        call feedkeys('i' .. s:prefix .. "\<C-n>\<Cmd>call Shot(g:about)\<CR>\<C-e>\<Esc>", 'tx')
      endfor
      buffer other
      silent %delete _
      call setline(1, s:words)
    endfor
  endfor
endfor
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
