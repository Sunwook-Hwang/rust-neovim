#!/usr/bin/env python3
"""A search that is asked in the middle of a command sees the text as it is then.

searchcount() makes rvim keep the places of all matches, and `n`, search() and 'hlsearch' take them from
there. Text changes before changedtick moves: `:s` with the `c` flag draws the line as it will be,
on_bytes listeners run between the two. So searches are asked from an expression, from 'statusline', from
`:g`, a macro, listeners, autocommands and a decoration provider, while each kind of command changes the
text, and must give what nvim 0.12.6 gives.
"""

from __future__ import annotations

import sys

from _same_answers import compare

SCRIPT = r"""
set hidden columns=50 lines=16 noswapfile noshowmode shortmess+=cCsS laststatus=2 hlsearch noincsearch undolevels=100
hi Search guifg=#ff0000 ctermfg=1
hi CurSearch guifg=#00ff00 ctermfg=2
let [g:asking, g:busy] = [0, 0]
func! Ask(hook)
  if !g:asking || g:busy || a:hook isnot g:hook
    return ''
  endif
  let g:busy = 1
  let found = [searchpos('', 'nW'), searchpos('', 'bnw'), searchpos('a', 'nw')]
  let count = searchcount({'recompute': 1, 'timeout': 0, 'maxcount': 0})
  let again = [searchpos('', 'nW'), searchpos('', 'bnw'), searchpos('\Va', 'nwc')]
  call add(g:o, string([g:about, getline(1, 3), getcurpos()[1:2], found, count.current, count.total, count.exact_match, again]))
  let g:busy = 0
  return ''
endfunc
func! Screen()
  redraw
  let cells = []
  for row in range(1, 6)
    let seen = []
    let attrs = map(range(1, 24), {_, col -> screenattr(row, col)})
    call map(attrs, {_, attr -> index(seen, attr) >= 0 ? index(seen, attr) : len(add(seen, attr)) - 1})
    call add(cells, [join(map(range(1, 24), {_, col -> screenstring(row, col)}), ''), join(attrs, '')])
  endfor
  call add(g:o, string([g:about, 'screen', cells]))
endfunc
lua << EOF
local ask = function(hook) return function() if vim.g.asking == 1 then vim.fn.Ask(hook) end end end
function _G.attach()
  vim.api.nvim_buf_attach(0, false, {on_bytes = ask('on_bytes'), on_lines = ask('on_lines'), on_changedtick = ask('on_changedtick')})
end
vim.api.nvim_set_decoration_provider(vim.api.nvim_create_namespace('ask'), {on_win = ask('on_win'), on_line = ask('on_line'), on_end = ask('on_end')})
EOF
augroup ask
  autocmd TextYankPost * call Ask('TextYankPost')
  autocmd InsertCharPre * call Ask('InsertCharPre')
  autocmd TextChangedI * call Ask('TextChangedI')
  autocmd CursorMoved,CursorMovedI * call Ask('CursorMoved')
  autocmd InsertLeave * call Ask('InsertLeave')
augroup END
set statusline=%{Ask('statusline')}x
let g:text = ['xa a a a', 'a b a', '', 'bab  aAa', '  a', 'last a']
" The commands; Q() asks from the command itself.
func! Q(value)
  call Ask('expression')
  return a:value
endfunc
let g:commands = {
      \ 's': "%s/a/[&]/g", 's shorter': "%s/a//", 's by an expression': "%s/a/\\=Q('<a>')/g", 's lines': "%s/a /\\=Q(\"a\\r\")/g",
      \ 'g s': "g/a/s/a/&&/ | call Q(0)", 'g d': "g/b/d | call Q(0)", 'g normal': "g/a/normal! x\<Esc>i\<C-r>=Q('aa')\<CR>", 'v': "v/b/call Q(0) | s/$/ a/",
      \ 'move': "2move 0", 'copy': "1,2copy $", 'delete': "2,3d", 'join': "1,3join", 'sort': "%sort", 'retab': "set tabstop=3 | %retab! | set tabstop&", 'normal over': "%normal! 0ia",
      \ 'undo': "silent! 1d | undo", 'redo': "1s/a/bb/ | undo | redo", 'put': "1yank | 2put", 'left': "1,4>", 'read': "0read !echo a a",
      \ 'setline': "call setline(1, ['a', 'aa', 'aaa'])", 'append': "call append(1, ['aa', Q('a')])", 'deletebufline': "call deletebufline('%', 1, 2)",
      \ 'set_text': "call nvim_buf_set_text(0, 0, 1, 1, 1, ['a', 'aa'])", 'set_lines': "call nvim_buf_set_lines(0, 1, 3, v:false, ['a a a'])",
      \ }
let g:keys = {
      \ 's confirmed': ":%s/a/[&]/gc\<CR>yyny" .. "al", 's confirmed longer': ":%s/a/b&&/gc\<CR>yynyq", 's confirmed lines': ":%s/a /&\\r/gc\<CR>ynyy\<Esc>", 's confirmed last': ":%s/a//gc\<CR>nyl",
      \ 'macro': "qqxnq3@q", 'typed': "ggAa a\<CR>a\<Esc>", 'dw': "ggdw.", 'cw': "wcwaa\<Esc>.", 'J': "gg3J", 'p': "yyP2p", 'visual': "v$~gvd", 'block': "gg0\<C-v>jIa\<Esc>", 'dot': "x..", 'gn': "ggcgnaa\<Esc>..", 'dgn': "ggdgn.", 'filter': "gg=G", 'gq': "gggqG", 'number': "ggOa1\<Esc>\<C-a>", 'replace': "ggRaaaa\<Esc>", 'undo': "xxuu\<C-r>", 'n': "xnxNx",
      \ }
for g:hook in ['expression', 'statusline', 'on_bytes', 'on_lines', 'on_changedtick', 'on_win', 'on_line', 'on_end', 'TextYankPost', 'InsertCharPre', 'TextChangedI', 'CursorMoved', 'InsertLeave']
  for s:pattern in ['a', 'aa', 'a\+']
    for [s:kind, s:all] in [['commands', g:commands], ['keys', g:keys]]
      for s:name in sort(keys(s:all))
        let g:about = [g:hook, s:pattern, s:kind, s:name]
        let g:asking = 0
        silent! %bwipeout!
        enew
        lua attach()
        call setline(1, g:text)
        set nomodified
        let @/ = s:pattern
        call cursor(1, 2)
        redraw
        call searchcount({'recompute': 1, 'timeout': 0})
        let g:asking = 1
        if s:kind is 'commands'
          silent! execute s:all[s:name]
        else
          silent! call feedkeys(s:all[s:name], 'tx')
        endif
        let g:asking = g:hook =~# 'statusline\|on_win\|on_line$\|on_end'
        call Screen()
        let g:asking = 0
        call add(g:o, string([g:about, getline(1, '$')]))
      endfor
    endfor
  endfor
endfor
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
