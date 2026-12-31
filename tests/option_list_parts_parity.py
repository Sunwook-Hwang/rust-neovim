#!/usr/bin/env python3
r"""List options read part by part behave as in nvim 0.12.6.

'directory', 'backupdir', 'runtimepath' (:helpgrep), 'spellsuggest', 'spellfile' and the path of
globpath() are split at commas: "\," is a comma of the name, spaces after a comma and empty parts
are skipped or used as nvim does, a part ending in "//" gives percent names, the last directory
of 'backupdir' is made when it is missing. 'makeef' names the errorfile of :make as nvim does.
"""
import sys

from option_storage_probe import main

PROBE = r"""
set updatecount=200 noundofile
delfunc Log
let w = getcwd()
call mkdir(w .. '/a,b/doc', 'p')
call mkdir(w .. '/plain/doc', 'p')
call mkdir(w .. '/sp ace', 'p')
" The work directory has another name on each side; percent names hold it too.
func Log(s)
  let percent = substitute(getcwd(), '/', '%', 'g')
  let line = substitute(a:s, '\V' .. percent, 'PERCENTDIR', 'g')
  let g:out += [substitute(line, '\V' .. fnamemodify(getcwd(), ':~') .. '/', 'DIR/', 'g')]
endfunc
func Files()
  return join(sort(glob('**/*.sw?', 1, 1) + glob('**/.*.sw?', 1, 1) + glob('**/*~', 1, 1) + glob('**/*.bak', 1, 1)), ' ')
endfunc
func Clean()
  for f in glob('**/*~', 1, 1) + glob('**/*.bak', 1, 1)
    call delete(f)
  endfor
  call delete('made', 'rf')
endfunc

let lists = ['.', 'plain', 'plain//', 'a\,b', 'a\,b//', 'nodir,plain', 'nodir,,plain', ',plain', 'plain,', 'sp\ ace//,.', 'sp ace,.', './plain', 'nodir,  a\,b//', '\,x,plain', 'nodir', w .. '/plain//', w .. '/a\,b']

for d in lists
  let &directory = d
  call writefile(['x'], 'f.txt')
  let r = Try('edit f.txt')
  call Log('dir ' .. d .. ' => ' .. r .. ' [' .. Files() .. '] ' .. swapname('%'))
  let r = Try('file g.txt')
  call Log('  renamed [' .. Files() .. '] ' .. swapname('%'))
  bwipe!
endfor
let &directory = 'nodir'
edit f.txt
let &directory = 'plain'
call Log('dir set later ' .. Try('setlocal noswapfile') .. Try('setlocal swapfile') .. swapname('%'))
bwipe!

" A swap file of the other file stops :w other.
set directory=a\\,b//,plain
call writefile(['one'], 'other.txt')
let swap = 'a,b/' .. substitute(w .. '/other.txt', '/', '%', 'g') .. '.swp'
call writefile(['b0VIM'], swap)
enew
call setline(1, 'text')
call Log(Try('write! other.txt'))
call Log(Try('write other.txt'))
call delete(swap)
call Log(Try('write! other.txt') .. string(readfile('other.txt')))
bwipe!

" The backup file.
set directory=.
for copy in ['yes', 'no', 'auto']
  for d in lists + ['made', 'made/deep//', 'nodir,made\,x']
    for [backup, ext] in [[1, '~'], [1, '.bak'], [0, '~']]
      let &backupcopy = copy
      let &backupdir = d
      let &backup = backup
      let &backupext = ext
      call writefile(['old'], 'b.txt')
      edit! b.txt
      call setline(1, 'new')
      let r = Try('write!')
      call Log(join(['bdir', copy, d, backup, ext, '=>', r, '[' .. Files() .. ']', string(readfile('b.txt')), isdirectory('made')], ' '))
      bwipe!
      call Clean()
      call delete('made,x', 'rf')
    endfor
  endfor
endfor
set backupdir& backupcopy& backup& backupext& directory&

" globpath() and :helpgrep.
call writefile(['*one.txt*', 'needle one'], 'a,b/doc/one.txt')
call writefile(['*two.txt*', 'needle two', 'needle three'], 'plain/doc/two.txt')
for p in ['plain', 'a\,b', 'plain,a\,b', 'plain/,,a\,b/', ',plain', 'nodir,  plain', '.', '', ',', 'a,b', repeat('x', 5000) .. ',plain']
  for f in ['doc/*.txt', '*', '', 'doc/one.txt', '/doc']
    call Log('globpath ' .. p[:30] .. ' ' .. f .. ' ' .. string(globpath(p, f, 1, 1)) .. string(globpath(p, f)))
  endfor
endfor
for p in ['plain,a\,b', 'a\,b/,  plain', ',plain', 'nodir', repeat('y', 5000) .. ',plain']
  let &runtimepath = p
  call Log('helpgrep ' .. p[:30] .. ' ' .. Try('silent helpgrep needle') .. string(map(getqflist(), '[bufname(v:val.bufnr), v:val.lnum, v:val.text]')))
  call setqflist([])
endfor
let &runtimepath = $VIMRUNTIME

" 'spellfile' entries and 'spellsuggest' items.
call writefile(['wrd/word'], 'sug,1.txt')
enew!
setlocal spell spelllang=en
let &l:spellfile = w .. '/one.utf-8.add,' .. w .. '/a\,b/two.utf-8.add'
call setline(1, 'wrd zzyzx')
for c in ['1spellgood', '2spellgood', '3spellgood', '2spellwrong', '2spellundo']
  call Log(c .. ' ' .. Try('silent ' .. c .. ' zzyzx'))
endfor
for f in ['one.utf-8.add', 'a,b/two.utf-8.add']
  call Log(f .. ' ' .. (filereadable(f) ? string(readfile(f)) : 'none'))
endfor
func Suggest()
  return [['fromexpr', 10], ['other', 20]]
endfunc
for s in ['best', 'fast,5', 'file:sug\,1.txt', 'file:sug\,1.txt,best,3', 'expr:Suggest()', 'expr:Suggest(),file:sug\,1.txt,2', 'double,4', 'timeout:9000,fast', 'file:nofile', 'best,,3']
  call Log('sps ' .. s .. ' ' .. Try('let &spellsuggest = ' .. string(s)) .. Eval("spellsuggest('wrd', 4)"))
endfor
set spellsuggest& nospell

" 'makeef': "##" is a number, cut in a short name; a directory that is missing is an error.
call writefile(['int x;'], 'src.c')
set makeprg=echo\ src.c:1:\ hi errorformat=%f:%l:%m shellpipe=2>&1\|\ tee nomodified
call writefile([], 'x.err')
func Digits(s)
  let s = substitute(a:s, '/nvim\.[^/]*/[^/]*/\d\+', '/TEMP', 'g')
  return substitute(s, '\d\+', {m -> len(m[0]) > 5 ? 'N' : 'D' .. len(m[0])}, 'g')
endfunc
for m in ['', 'm##', '##', 'ab##', '##.x', 'abc##', 'err.txt', 'e##.txt', 'x.err', 'nodir/none##', 'longname##tail', 'abcdefg##x', 'a#b', '%:r.e##', '%', '$HOME/h##', '~/t##', 'a\ b##', '##abcdefghi', 'a##b##cdefgh']
  call Log('mef ' .. m .. ' ' .. Try('set makeef=' .. m) .. Vals('makeef') .. Try('set makeef?'))
  call Log('  make ' .. Digits(Try('silent make')) .. ' ' .. len(getqflist()))
  call setqflist([])
endfor
set makeef& makeprg& errorformat& shellpipe&

" A path list longer than one path is written one part per line.
let &path = join(map(range(300), '"/dir\\,nr/" .. v:val .. "/x\\ y"'), ',')
set sessionoptions=options
call Log(Try('mksession! s.vim'))
call Log(string(filter(readfile('s.vim'), 'v:val =~ "path"')))
call Log(Try('mkexrc! e.vim') .. len(filter(readfile('e.vim'), 'v:val =~ "path"')))
bwipe!
"""

if __name__ == "__main__":
    sys.exit(main("option_list_parts_parity", PROBE))
