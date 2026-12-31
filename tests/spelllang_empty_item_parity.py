#!/usr/bin/env python3
"""An empty item in 'spelllang' asks for no spell file and is looked for as nvim 0.12.6 does.

Compares the SpellFileMissing events, the messages, the languages that are used and what an empty name
loads when a file for it exists. usage: spelllang_empty_item_parity.py [binary]
"""

import sys

from _same_answers import compare

SCRIPT = r"""
silent! au! nvim.spellfile
call mkdir('rt/spell', 'p')
call writefile(['foo'], 'words')
silent mkspell! rt/spell/xx words
let &rtp = getcwd() . '/rt,' . &rtp
let g:events = []
au SpellFileMissing * call add(g:events, [expand('<amatch>'), bufnr()])
func Check()
  try
    return map(['foo', 'fooo', 'bar'], 'spellbadword(v:val)')
  catch
    return v:exception
  endtry
endfunc
func Try(what)
  let g:events = []
  messages clear
  let l:error = ''
  try
    exe a:what
  catch
    let l:error = v:exception
  endtry
  let l:line = [a:what, l:error, g:events, &l:spelllang, &l:spell, execute('messages'), Check()]
  call add(g:o, substitute(string(l:line), getcwd(), 'W', 'g'))
  silent bwipe!
endfunc
func All()
  for l:list in [',xx', 'xx,,', 'xx,,xx', ',', ',,', '', 'xx,', 'xx, xx', ' ,xx', 'yy,,xx', ',yy', 'yy', '_us', ',_us', 'xx_us,,xx', '.spl', ',.spl', 'xx,cjk,,', ',cjk']
    call Try('setl spell | let &l:spelllang = ' . string(l:list))
    call Try('let &l:spelllang = ' . string(l:list) . ' | setl spell')
    call Try('setl spell | let &l:spelllang = ' . string(l:list) . ' | let &l:encoding = &encoding')
    call Try('setl spell | sil! let &l:spelllang = ' . string(l:list) . ' | exe "ownsyntax c" | setl spell')
  endfor
endfunc
call All()
au! SpellFileMissing
call All()
call writefile(readblob('rt/spell/xx.utf-8.spl'), 'rt/spell/.ascii.spl')
call All()
call writefile(readblob('rt/spell/xx.utf-8.spl'), 'rt/spell/.utf-8.spl')
call All()
call writefile(readblob('rt/spell/xx.utf-8.spl')[:20], 'rt/spell/.utf-8.spl')
call All()
call writefile(readblob('rt/spell/xx.utf-8.spl')[:20], 'rt/spell/yy.utf-8.spl')
au SpellFileMissing * call add(g:events, [expand('<amatch>'), bufnr()])
call All()
"""

if __name__ == "__main__":
    raise SystemExit(compare(sys.argv, SCRIPT))
