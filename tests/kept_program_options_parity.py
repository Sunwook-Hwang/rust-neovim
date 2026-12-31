#!/usr/bin/env python3
"""A compiled pattern that is kept does not know how it was used before: its next user gets what nvim gives.

A run of the old engine shortens the text that it looks for first, when it ignores case. In nvim each user has
compiled the pattern for itself, so this ends with it. rvim lends one program to many, and a user who came after
`set noignorecase` found what does not match (#1037 in the cache of all programs, #864 in a compiled function).

Each case is one pattern and one text. Every way to use a pattern gets them with several sets of options in turn,
forwards and backwards, so each set comes after every other one. The ways that nvim keeps a program for as well
(autocommands, matchadd(), :syntax, 'errorformat', vim.regex()) keep what a run left there, like nvim.
"""

from __future__ import annotations

import sys

from _same_answers import compare

SCRIPT = r"""
set noswapfile nowrapscan shortmess+=sS maxmempattern=2000 tagcase=followic
let s:seed = srand(864)
func Pick(list)
  return a:list[rand(s:seed) % len(a:list)]
endfunc
" Texts whose length changes with the case, or with what joins them.
let s:units = ['s', 'S', "\u017f", 'k', 'K', "\u212a", "\ufe0f", "\u0301", "\u00e4", "\u00c4", "\u1e9e", "\u00df", 'i', "\u0130", "\u0131", ' ', '-', "\u2c65", "\u023a"]
func Text(some, count)
  return join(map(range(a:count), 'Pick(a:some)'), '')
endfunc
" The text with something more between its characters, and in the other case.
let s:joiners = ["\ufe0f", "\u0301", "\u200d"]
func Loose(text)
  return ' ' .. join(map(split(a:text, '\zs\ze.'), 'v:val .. repeat(Pick(s:joiners[:1]), rand(s:seed) % 3)'), '') .. (rand(s:seed) % 2 ? toupper(a:text) : '')
endfunc
let s:sets = ['set ignorecase nosmartcase', 'set noignorecase', 'set ignorecase smartcase', 'set noignorecase regexpengine=2', 'set ignorecase regexpengine=0', 'set noignorecase iskeyword=@,45', 'set ignorecase casemap=', 'set noignorecase casemap=internal fileignorecase', 'set nofileignorecase regexpengine=1']
func Try(name, code)
  let l:answer = []
  try
    let l:answer = eval(a:code)
  catch
    let l:answer = v:exception
  endtry
  call add(g:o, string([g:about, a:name, l:answer]))
endfunc
func Lines(command)
  call setline(1, g:lines)
  exe 'silent!' a:command
  return getline(1, '$')
endfunc
func Commands(command)
  let g:hits = []
  call setline(1, g:lines)
  exe 'silent!' a:command
  return g:hits
endfunc
func Events()
  let g:hits = []
  exe 'silent! doautocmd User' fnameescape(g:text)
  return g:hits
endfunc
func Names()
  let l:names = []
  redraw
  for l:lnum in range(1, line('$'))
    call add(l:names, map(range(1, 9), 'synIDattr(synID(l:lnum, v:val, 1), "name")'))
  endfor
  return l:names
endfunc
" What is drawn while a match, the syntax, 'hlsearch' and a function have the same pattern, each with a use of its
" own before the others. The numbers of the attributes are those in the order they are seen in.
func Together()
  call setline(1, g:lines)
  let l:seen = {}
  let l:drawn = []
  for l:step in ['redraw!', 'call search(g:pattern, "nw")', 'call g:Match(g:text)', 'silent! %s/' .. g:pattern .. '/&/gn', 'call setline(1, g:lines)']
    exe l:step
    redraw!
    for l:lnum in range(1, len(g:lines))
      let l:numbers = []
      for l:column in range(1, 14)
        let l:attribute = screenattr(l:lnum, l:column)
        let l:seen[l:attribute] = get(l:seen, l:attribute, len(l:seen))
        call add(l:numbers, l:seen[l:attribute])
      endfor
      call add(l:drawn, join(l:numbers, ''))
    endfor
  endfor
  return l:drawn
endfunc
func Tags()
  return map(taglist(g:pattern), 'v:val.name')
endfunc
func Quick()
  return map(getqflist({'lines': map(copy(g:lines), '"f " .. v:val'), 'efm': 'f ' .. escape(g:pattern, '%,') .. '%m,%-G%.%#'}).items, 'v:val.text')
endfunc
func Grep()
  call setline(1, g:lines)
  exe 'silent! vimgrep /' .. g:pattern .. '/gj %'
  return map(getqflist(), '[v:val.lnum, v:val.col]')
endfunc
func Complete()
  call setline(1, g:lines + [strcharpart(g:text, 0, 1)])
  exe "silent! normal! G$a\<C-N>\<C-N>\<Esc>"
  return getline('$')
endfunc
set hlsearch
highlight Mine ctermfg=1 guifg=#010101
highlight Other ctermfg=2 guifg=#020202
highlight Found ctermbg=3 guibg=#030303
lua << EOF
kept = {}
function Kept(pattern, text)
  kept[pattern] = kept[pattern] or vim.regex(pattern)
  return { kept[pattern]:match_str(text) }
end
EOF
let s:ways = [['match', 'match(g:text, g:pattern)'], ['matchend', 'matchend(g:text, g:pattern, 1)'], ['matchstrpos', 'matchstrpos(g:text, g:pattern)'], ['matchlist', 'matchlist(g:text, g:pattern)'], ['=~', '[g:text =~ g:pattern, g:text =~# g:pattern, g:text =~? g:pattern, g:text !~ g:pattern]'], ['substitute', 'substitute(g:text, g:pattern, "<&>", "g")'], ['split', 'split(g:text, g:pattern, 1)'], ['filter', 'filter(copy(g:lines), "v:val =~ g:pattern")'], ['matchbufline', 'matchbufline("%", g:pattern, 1, "$")'], ['matchstrlist', 'matchstrlist(g:lines, g:pattern)'],
  \ ['search', '[cursor(1, 1), search(g:pattern, "W"), searchpos(g:pattern, "W"), searchpos(g:pattern, "bW")]'], ['searchpair', '[cursor(1, 1), searchpairpos(g:pattern, "", "xx", "W")]'], ['searchcount', 'searchcount(#{pattern: g:pattern, recompute: 1, timeout: 0})'], [':s', 'Lines("%s/" .. g:pattern .. "/<&>/g")'], [':g', 'Commands("g/" .. g:pattern .. "/call add(g:hits, line(''.''))")'], [':v', 'Commands("v/" .. g:pattern .. "/call add(g:hits, line(''.''))")'], ['vimgrep', 'Grep()'], [':sort', 'Lines("sort /" .. g:pattern .. "/")'], ['taglist', 'Tags()'], ['errorformat', 'Quick()'], ['autocommand', 'Events()'], ['syntax', 'Names()'], ['together', 'Together()'], ['vim.regex', 'luaeval("Kept(_A[1], _A[2])", [g:pattern, g:text])'], ['CTRL-N', 'Complete()'], ['compiled Match', 'g:Match(g:text)'], ['compiled Is', 'g:Is(g:text)'], ['compiled Same', 'g:Same(g:text)'], ['compiled Any', 'g:Any(g:text)'], ['compiled Not', 'g:Not(g:text)'], ['compiled loop', 'g:Loop(g:lines)']]
for s:case in range(90)
  let s:some = s:case % 4 ? [Pick(s:joiners), Pick(s:units[:9]), Pick(s:units[:5])] : map(range(3), 'Pick(s:units)')
  let s:word = Text(s:some, 2 + s:case % 2)
  let g:pattern = Pick(['\<', '\<', '\%[x]', '', '', '\zs', '.\?']) .. s:word .. Pick(['', '', '\>', '\+', '\ze.'])
  let g:text = s:case % 2 ? Loose(s:word) : Text(s:some + [' '], 5 + s:case % 4)
  " First each number of joiners in the text for a word with one: the length of what is looked for changes.
  if s:case < 54
    let [s:joiner, s:letter] = [s:joiners[s:case % 2], ['s', 'k', "\u00e4"][s:case / 2 % 3]]
    let s:some = [s:joiner, s:letter, toupper(s:letter)]
    let s:word = s:joiner .. repeat(s:letter, 2)
    let g:pattern = (s:case / 6 % 2 ? '' : '\<') .. s:word
    let g:text = ' ' .. repeat(s:joiner, 1 + s:case / 18) .. s:letter .. repeat(s:joiner, s:case / 6 % 3) .. s:letter
  endif
  let g:lines = [g:text, Loose(s:word), Loose(s:word)] + map(range(3), 'Text(s:some + [" "], 6)') + [s:word]
  %bwipe!
  call setline(1, g:lines)
  syntax clear
  set regexpengine=1
  exe 'silent! syntax match Mine /' .. g:pattern .. '/'
  syntax case ignore
  exe 'silent! syntax match Other /' .. g:pattern .. '$/'
  syntax case match
  call clearmatches()
  silent! call matchadd('Found', g:pattern)
  let @/ = g:pattern
  autocmd! User
  exe 'silent! autocmd User *' .. escape(s:word, ' ') .. '[!x]* call add(g:hits, 1)'
  exe 'silent! autocmd User ' .. escape(s:word, ' ') .. '* call add(g:hits, 2)'
  " The pattern stands in the text of the function, which is compiled once.
  let s:quoted = string(g:pattern)
  for [s:name, s:code] in [['Match', 'match(a:s, %s)'], ['Is', 'a:s =~ %s'], ['Same', 'a:s =~# %s'], ['Any', 'a:s =~? %s'], ['Not', 'a:s !~ %s']]
    exe "func! g:" .. s:name .. "(s)\n  return " .. substitute(s:code, '%s', escape(s:quoted, '\&~'), '') .. "\nendfunc"
  endfor
  exe "func! g:Loop(list)\n  let l:n = 0\n  for l:s in a:list\n    if l:s =~ " .. s:quoted .. "\n      let l:n += 1\n    endif\n  endfor\n  return l:n\nendfunc"
  for s:options in s:sets + reverse(copy(s:sets))
    set regexpengine=1 iskeyword& casemap& nosmartcase
    exe s:options
    for [s:name, s:code] in s:ways
      " It draws much.
      if s:name ==# 'together' && s:case % 6
        continue
      endif
      let g:about = [s:case, g:pattern, g:text, s:options]
      call Try(s:name, s:code)
      if s:name =~# '^:\|vimgrep\|CTRL-N'
        silent! %delete _
        call setline(1, g:lines)
      endif
    endfor
  endfor
endfor
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
