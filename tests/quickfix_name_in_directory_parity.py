#!/usr/bin/env python3
"""The file of a quickfix entry that names a buffer, or no file, in a directory of 'errorformat', as in nvim 0.12.6 (#712).

nvim takes the empty name of such a line as a name as soon as `%D` entered a directory: an entry of a buffer (`%b`)
shows the directory that the editor runs in, and so does one that gets its file from a later line, when the window has
an alternate file with another name. usage: quickfix_name_in_directory_parity.py [binary]
"""

import sys

from _same_answers import compare

SCRIPT = r"""
call mkdir('sub/deep', 'p')
call mkdir('one')
for s:name in ['zz.txt', 'sub/a.c', 'sub/deep/b.c', 'one/c.c']
  call writefile(['1', '2', '3', '4'], s:name)
endfor
edit zz.txt
let g:b = bufnr()
let g:top = getcwd()
badd nofile.txt
badd sub/a.c
let g:n = 0
func Show(what)
  let shown = split(execute(a:what .. 'list!'), "\n")
  let entries = map(a:what == 'c' ? getqflist() : getloclist(0), {_, v -> [v.bufnr > 0 ? bufname(v.bufnr) : '', v.lnum, v.valid, v.module, v.text]})
  exe a:what .. 'open'
  let window = getline(1, '$')
  exe a:what .. 'close'
  call add(g:o, substitute(string([shown, entries, window]), escape(g:top, '.\'), 'CWD', 'g'))
endfunc
func Try(efm, lines)
  let g:n += 1
  call add(g:o, g:n .. ' ' .. a:efm .. ' ' .. string(a:lines))
  try
    call setqflist([], ' ', {'efm': a:efm, 'lines': a:lines})
    call Show('c')
    call setloclist(0, [], ' ', {'efm': a:efm, 'lines': a:lines})
    call Show('l')
    let &efm = a:efm
    cgetexpr a:lines
    caddexpr a:lines
    call Show('c')
  catch
    call add(g:o, v:exception .. ' ' .. v:throwpoint)
  endtry
endfunc
let s:in = '%DEnter %f,%XLeave %f,'
for s:lines in [
      \ [g:b .. ':3:msg'],
      \ ['Enter /tmp', g:b .. ':3:msg'],
      \ ['Enter sub', g:b .. ':3:msg', (g:b + 1) .. ':1:other', (g:b + 2) .. ':1:third', '99:1:gone', '0:1:none'],
      \ ['Enter sub', 'Leave sub', g:b .. ':3:msg'],
      \ ['Enter sub', 'Enter deep', 'Leave deep', g:b .. ':3:msg'],
      \ ['Enter sub', 'no match at all', g:b .. ':3:msg'],
      \ ['Enter gone', g:b .. ':3:msg'],
      \ ]
  call Try(s:in .. '%b:%l:%m', s:lines)
  call Try(s:in .. '%b:%l:%m,%-G%.%#', s:lines)
  call Try(s:in .. '%o:%b:%l:%m', map(copy(s:lines), {_, v -> v =~ '^\d' ? 'mod:' .. v : v}))
endfor
for s:lines in [
      \ ['Enter sub', 'line 3 msg', 'a.c:2:named', 'zz.txt:1:not here'],
      \ ['Enter sub', '[zz.txt]', 'line 3 msg', 'Leave sub', 'line 4 msg', '[]', 'line 5 msg'],
      \ ['[sub/a.c]', 'line 3 msg', 'Enter sub', 'line 4 msg', 'Leave sub', 'line 4 msg'],
      \ ['Enter sub', 'E start', 'C 3', 'Z a.c', 'E start', 'Z ', 'E start', 'Z zz.txt'],
      \ ['[sub/a.c]', 'E start', 'C 3', 'Z ', 'E start', 'Z zz.txt'],
      \ ]
  call Try(s:in .. '%P[%f],%Q[],line %l %m,%EE %m,%CC %l,%ZZ %f,%ZZ %m,%f:%l:%m', s:lines)
endfor
for s:item in [
      \ {'bufnr': g:b, 'lnum': 1, 'text': 't'},
      \ {'bufnr': g:b, 'filename': '', 'lnum': 1, 'text': 't'},
      \ {'bufnr': g:b, 'filename': 'sub/a.c', 'lnum': 1, 'text': 't'},
      \ {'filename': '', 'lnum': 1, 'text': 't'},
      \ {'filename': 'sub/a.c', 'lnum': 1, 'text': 't'},
      \ ]
  call setqflist([s:item])
  call Show('c')
endfor
edit nofile.txt
call Try(s:in .. '%EE %m,%ZZ %f', ['E start', 'Z a.c', 'Enter sub', 'E start', 'Z a.c'])
bwipe zz.txt
call Try(s:in .. '%EE %m,%ZZ %f', ['Enter sub', 'E start', 'Z a.c'])
cd sub
call Try(s:in .. '%b:%l:%m', ['Enter deep', g:b .. ':3:msg'])
cd ..
"""

if __name__ == "__main__":
    sys.exit(compare(sys.argv, SCRIPT))
