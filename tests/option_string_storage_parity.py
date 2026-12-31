#!/usr/bin/env python3
"""String options behave as in nvim 0.12.6 through every way to set and read them.

The global values live in `option_values::StringOption` statics that own their text; a reader
keeps the text it started with when the option is set under it. The probe walks every string
option through :set and its operators, :setlocal, :setglobal, the expression and API forms with
valid, invalid, multibyte and escaped values, then checks 'last_set' data, an OptionSet
autocommand that sets the same option again, modelines, :mksession and :mkexrc, and the code
that runs while an option is temporarily empty ('cpoptions') or is being walked.

Usage: option_string_storage_parity.py [path/to/rvi]
"""
import sys
import tempfile
from pathlib import Path

from option_storage_probe import main, run, tested_binary

PROBE = r"""
let g:opts = luaeval('(function() local r = {} for k, v in pairs(vim.api.nvim_get_all_options_info()) do if v.type == "string" then r[#r + 1] = k end end table.sort(r) return r end)()')
call Log('options ' .. string(g:opts))
new
call setline(1, ['one', 'two'])
let g:ev = []
augroup parity
  autocmd OptionSet * let g:ev += [join([expand('<amatch>'), string(v:option_old), string(v:option_new), string(v:option_oldlocal), string(v:option_oldglobal), v:option_command, v:option_type], ' ')]
augroup END

" the probe itself needs these: other values stop it, start a program or redirect its output
let s:skip = {'eventignore': 1, 'eventignorewin': 1, 'verbosefile': 1, 'encoding': 1}
let s:cmds = ['set %s?', 'set %s=', 'set %s+=a', 'set %s+=b', 'set %s+=a', 'set %s^=c', 'set %s-=b', 'set %s-=nosuch', 'set %s&', 'set %s&vim', 'set %s&vi',
      \ 'setlocal %s=a', 'setglobal %s=b', 'setlocal %s?', 'setglobal %s?', 'set %s<', 'setlocal %s<', 'setglobal %s<', 'setlocal %s=', 'setglobal %s&', 'setlocal %s&',
      \ 'set %s=a,b', 'set %s+=c,d', 'set %s-=b,c', 'set %s=a:1,b:2', 'set %s+=a:3', 'set %s^=b:2', 'set %s=nosuch:x', 'set %s=1', 'set %s=1,2',
      \ 'set %s=한글', 'set %s+=é', 'set %s-=é', 'set %s=x\ y', 'set %s=x\\y', 'set %s=x\\\\,y', 'set %s=x\|y', 'set %s=\"q', 'set %s=%%#Foo#%%t', 'set %s=%%{', 'set %s=$HOME/x', 'set %s=~/x',
      \ 'set %s', 'set no%s', 'set inv%s', 'set %s!', 'set %s=x nosuch', 'set %s:colon',
      \ 'let &%s = "a,b"', 'let &l:%s = "l"', 'let &g:%s = "g"', 'let &%s .= "z"', 'let &%s += 1', 'let &%s = 5', 'let &%s = []', 'let &%s = v:null', 'let &%s = v:true', 'let &%s = "한,\\,|"', 'let &%s = ""',
      \ 'sandbox set %s=a', 'set %s&']
for s:o in g:opts
  let g:ev = []
  let s:info = luaeval('vim.api.nvim_get_option_info2(_A, {})', s:o)
  call Log(s:o .. ' ' .. string([s:info.default, s:info.scope, s:info.global_local, s:info.commalist, s:info.flaglist, s:info.allows_duplicates]) .. ' ' .. Vals(s:o))
  if has_key(s:skip, s:o) | continue | endif
  for s:cmd in s:cmds
    let s:c = substitute(substitute(s:cmd, '%s', s:o, ''), '%%', '%', 'g')
    call Log('  ' .. s:c .. ' -> ' .. Try(s:c) .. ' ' .. Vals(s:o))
  endfor
  for s:v in ['"a"', '""', '"a,b"', '"한|\\\\,"', '"nosuch"', '5', 'true', 'vim.NIL']
    for s:s in ['{}', '{scope="local"}', '{scope="global"}', '{buf=0}', '{win=0}']
      let s:x = 'vim.api.nvim_set_option_value("' .. s:o .. '", ' .. s:v .. ', ' .. s:s .. ')'
      call Log('  ' .. s:x .. ' -> ' .. Lua(s:x) .. ' ' .. Vals(s:o))
    endfor
  endfor
  for s:s in ['{}', '{scope="local"}', '{scope="global"}', '{buf=0}', '{win=0}']
    call Log('  get ' .. s:s .. ' ' .. Lua('vim.api.nvim_get_option_value("' .. s:o .. '", ' .. s:s .. ')'))
  endfor
  exe 'silent! set ' .. s:o .. '&'
  let s:info = luaeval('vim.api.nvim_get_option_info2(_A, {})', s:o)
  call Log('  info ' .. string([s:info.was_set, s:info.last_set_sid > 0, s:info.last_set_linenr, s:info.last_set_chan]))
  call Log('  verbose ' .. substitute(Try('verbose set ' .. s:o .. '?'), ' \S*probe.vim', ' PROBE', ''))
  for s:e in g:ev | call Log('  ev ' .. s:e) | endfor
endfor
call Log('eventignore ' .. Try('set eventignore=nosuch') .. Try('set eventignore=BufEnter,한') .. Try('set eventignore+=BufLeave') .. &eventignore)
set eventignore&
call Log('encoding ' .. Try('set encoding=latin1') .. &encoding .. Try('set encoding=UTF8') .. &encoding .. Try('set encoding=') .. &encoding)

" an OptionSet autocommand that sets the option it reports
augroup again
  autocmd OptionSet * let g:ev += ['before ' .. expand('<amatch>') .. ' ' .. string(v:option_new)] | if g:left > 0 | let g:left -= 1 | call Again(expand('<amatch>')) | endif
augroup END
func Again(o)
  exe 'noautocmd set ' .. a:o .. '=' .. g:again[a:o]
  let g:ev += ['after ' .. eval('&' .. a:o) .. ' ' .. string(v:option_new)]
endfunc
let g:again = {'cpoptions': 'aABceFs_', 'path': 'p2', 'tags': 't2', 'wildignore': 'w2', 'statusline': 's2', 'listchars': 'tab:<>', 'background': 'light', 'guicursor': 'a:block', 'complete': '.', 'isfname': '@', 'makeprg': 'm2', 'suffixes': '.b'}
for [s:o, s:v] in items({'cpoptions': 'aABceFsJ', 'path': 'p1', 'tags': 't1', 'wildignore': 'w1', 'statusline': 's1', 'listchars': 'tab:>-', 'background': 'dark', 'guicursor': '', 'complete': '.,w', 'isfname': '@,48-57', 'makeprg': 'm1', 'suffixes': '.a'})
  for s:c in ['set ' .. s:o .. '=' .. s:v, 'setglobal ' .. s:o .. '=' .. s:v, 'let &' .. s:o .. ' = ' .. string(s:v)]
    let g:ev = []
    let g:left = 1
    call Log('again ' .. s:c .. ' -> ' .. Try(s:c) .. ' ' .. Vals(s:o) .. ' ' .. string(g:ev))
  endfor
  exe 'noautocmd set ' .. s:o .. '&'
endfor
autocmd! again
autocmd! parity

" code that empties 'cpoptions' while an expression runs that sets it
func SetCpo(v)
  let &cpoptions = a:v
  return 'x'
endfunc
for s:v in ['aABceFs', 'aAB', '', 'M']
  set cpoptions&
  call Log('substitute ' .. string(s:v) .. ' ' .. Eval('substitute("abc", "b", "\\=SetCpo(' .. string(s:v) .. ')", "")') .. ' ' .. &cpoptions)
  set cpoptions&
  call cursor(1, 1)
  call Log('searchpair ' .. string(s:v) .. ' ' .. Eval('searchpair("o", "", "w", "W", "SetCpo(' .. string(s:v) .. ') is 1")') .. ' ' .. &cpoptions)
endfor
set cpoptions&
call Log('match ' .. string([match('a\tb', '[\t]'), 'ab' =~ 'a\zsb', matchstr("x\ty", '[\t]')]))
set cpoptions+=l
call Log('match l ' .. string([match('a\tb', '[\t]'), split('a\tb', '[\t]')]))
set cpoptions&

" walks of an option whose items set the option
func SetOpt(o, v)
  call setbufvar('%', '&' .. a:o, a:v)
  exe 'let &g:' .. a:o .. ' = a:v'
  return 'S'
endfunc
for s:o in ['statusline', 'tabline', 'winbar', 'titlestring', 'iconstring', 'rulerformat']
  exe 'let &' .. s:o .. " = '%{SetOpt(\"" .. s:o .. "\", \"new\")}%t'"
  set title icon ruler laststatus=2 showtabline=2
  call Log('walk ' .. s:o .. ' ' .. Try('redraw!') .. ' ' .. Vals(s:o))
  exe 'set ' .. s:o .. '&'
endfor
set title& icon& ruler& laststatus& showtabline&

" values that reach code outside the option setters
call writefile(['one', ' vim: set tw=33 cms=/*%s*/ :'], 'ml.txt')
call writefile(['one', ' vim: set statusline=%{x} ft=c :'], 'ml2.txt')
call writefile(['one', '/* vim: set path=a\:b,c tags=x\ y com=b\:#: */'], 'ml3.txt')
for s:f in ['ml.txt', 'ml2.txt', 'ml3.txt']
  call Log('modeline ' .. s:f .. ' ' .. Try('edit! ' .. s:f) .. ' ' .. string([&tw, &cms, &path, &tags, &com, &ft, &stl]))
endfor
set path=a\\\ b,c\|d,한 wildignore=*.o,*\\,v listchars=tab:»·,trail:~ fillchars=vert:│ makeprg=x\ \"y\"\ \| grepformat=%f:%l showbreak=↪\  suffixes+=.zz viewoptions=cursor sessionoptions=options,localoptions,buffers
setlocal comments=b:#,:\| commentstring=#%s omnifunc=v:lua.f formatprg=a\ \|b
mkexrc! ex.vim
mksession! se.vim
let s:drop = '^\%(cd \|badd\|balt\|edit \|file \|\$argadd\|let s:so_save\|silent! source\|set runtimepath\|set packpath\|set helplang\|set window=\)'
for s:f in ['ex.vim', 'se.vim']
  for s:l in filter(readfile(s:f), 'v:val !~ s:drop')
    call Log(s:f .. ': ' .. s:l)
  endfor
endfor
set path& wildignore& listchars& fillchars& makeprg& grepformat& showbreak& suffixes& viewoptions&
for [s:v, s:e] in items({'aAB': 'M', 'aABceFs_': 'W', 'I': 'n'})
  let &cpoptions = s:v
  let &shortmess = s:e
  call Log('flags ' .. string([&cpoptions, &shortmess]) .. Try('verbose set cpoptions? shortmess?')[0:20])
endfor
set cpoptions& shortmess&
for s:v in ['exclusive', 'inclusive', 'old']
  let &selection = s:v
  call setline(1, 'abcdef')
  exe "normal! 0lvlly"
  call Log('selection ' .. s:v .. ' ' .. @")
endfor
set selection&
call Log('spellsuggest ' .. Try('set spellsuggest=best,3') .. &sps .. Try('set spellsuggest=file:$HOME/x') .. (&sps =~ '\$') .. Try('set spellsuggest=x') .. Try('set sps&'))
" where backups, patch files and swap files go
call mkdir('bak/deep', 'p')
call mkdir('swp')
for [s:dir, s:ext, s:pat] in [['.', '~', ''], ['bak', '.b', '.orig'], ['none,bak', '', '.o r'], ['bak/deep//', '.한', ''], ['none', '.b', '.pat'], ['', '.x', '.y'], ['.', '.same', '.same'], ['>bak', '~', '']]
  exe 'let r = Try("let &backupdir = ' .. string(s:dir) .. '") .. Try("let &backupext = ' .. string(s:ext) .. '") .. Try("let &patchmode = ' .. string(s:pat) .. '")'
  set backup writebackup backupcopy=yes
  call writefile(['old'], 'w.txt')
  silent edit! w.txt
  call setline(1, 'new')
  call Log('backup ' .. string([s:dir, s:ext, s:pat]) .. r .. ' ' .. Try('silent write!') .. string(sort(map(globpath('.,bak,bak/deep', '*w.txt*', 1, 1) + glob('.*w.txt*', 1, 1) , 'substitute(v:val, "%.*%", "%..%", "g") .. ":" .. join(readfile(v:val))'))))
  for s:f in globpath('.,bak,bak/deep', '*w.txt*', 1, 1)
    call delete(s:f)
  endfor
  set backupdir& backupext& patchmode& backup& writebackup& backupcopy&
endfor
set swapfile
for s:dir in ['.', 'swp', 'none,swp', 'swp//', 'none', '', '.,swp', 'a\\,b,swp']
  let &directory = s:dir
  enew!
  silent! edit! s.txt
  call Log('swap ' .. s:dir .. ' ' .. string([substitute(swapname('%'), '%.*%', '%..%', 'g'), v:errmsg]) .. Try('recover s.txt'))
  let v:errmsg = ''
  silent! bwipe!
endfor
set swapfile& directory&
new
call Log('titleold ' .. Try('set titleold=a\ b titleold?') .. Try('set titleold& titleold?'))
call Log('undodir ' .. Try('set undodir=~/u,/tmp//') .. (&undodir) .. Try('set undodir&'))
call writefile(["\xe9a"], 'latin.txt', 'b')
" Conv() must not set 'fileencodings' here, see FREED_WALK
func Conv()
  return 1
endfunc
set fileencodings=ucs-bom,utf-8,cp949x,latin1 charconvert=Conv()
call Log('fencs ' .. Try('edit! latin.txt') .. ' ' .. string([&fenc, getline(1), &fencs]))
set charconvert& fileencodings&
" programs run with text from the options
let s:cwd = getcwd()
call mkdir('p/q', 'p')
call mkdir('rt/plugin', 'p')
call mkdir('pp/pack/x/opt/one/plugin', 'p')
call mkdir('views')
call writefile(['a.c:3:bad', 'b.c:4:worse'], 'errs')
call writefile(['one', 'two bad'], 'p/q/deep.txt')
call writefile(['x'], 'p/note.zz')
call writefile(['x'], 'p/note.o')
func Clean(s)
  return substitute(substitute(a:s, '\V' .. escape(getcwd(), '\'), 'CWD', 'g'), 'errors_\d\+_', 'errors_PID_', 'g')
endfunc
set shell=/bin/sh shellcmdflag=-c
for [s:mp, s:sp, s:shq, s:ef, s:efm, s:menc] in [['cat errs', '>', '', 'mef', '%f:%l:%m', ''], ['cat errs;echo $*', '2>&1\|tee', '', 'errors_##_file', '%f:%l:%m', ''], ['echo', '>%s 2>&1', '"', 'mef', '%m', 'latin1'], ['cat errs', '', '', 'mef', '%-G%.%#', 'utf-8']]
  let [&makeprg, &shellpipe, &shellquote, &makeef, &errorformat, &makeencoding] = [s:mp, s:sp, s:shq, s:ef, s:efm, s:menc]
  let r = Try('silent make! x')
  call Log('make ' .. string([s:mp, s:sp, s:shq]) .. ' ' .. Clean(r) .. ' ' .. string(map(getqflist(), '[bufname(v:val.bufnr), v:val.lnum, v:val.text, v:val.valid]')))
endfor
" the value a command started with stays in use when an autocommand sets the option
autocmd QuickFixCmdPre * let &makeencoding = 'utf-8' | let &errorformat = '%m' | let &makeef = 'other'
set makeencoding=latin1 errorformat=%f:%l:%m makeprg=cat\ errs shellpipe=> makeef=mef
call Log('make set ' .. Clean(Try('silent make!')) .. string([len(getqflist()), &menc, &efm, &mef]))
autocmd! QuickFixCmdPre
for [s:gp, s:gfm] in [['cat errs;:', '%f:%l:%m'], ['internal', ''], ['cat errs;: $*', '%m,%f']]
  let [&grepprg, &grepformat] = [s:gp, s:gfm]
  call Log('grep ' .. s:gp .. ' ' .. Clean(Try('silent grep! /bad/ p/q/deep.txt')) .. ' ' .. string(map(getqflist(), '[bufname(v:val.bufnr), v:val.lnum, v:val.text]')))
endfor
set errorfile=errs errorformat=%f:%l:%m
call Log('cfile ' .. Try('silent cfile! ') .. len(getqflist()) .. Try('silent cfile! nosuch') .. &errorfile)
set makeprg& shellpipe& shellquote& makeef& errorformat& makeencoding& grepprg& grepformat& errorfile&
" 'path', 'cdpath', 'suffixes', 'suffixesadd', 'wildignore'
for s:p in ['p/q', '.,p/**', '', ',,', 'nosuch,p/q', 'p/q;', 'a\ b,p/q']
  let &path = s:p
  let &cdpath = s:p
  call Log('path ' .. s:p .. ' ' .. Clean(string([findfile('deep.txt'), finddir('q'), findfile('deep', '')]) .. Try('silent find! deep.txt') .. bufname('%') .. Try('cd q') .. Try('cd -') .. string(getcompletion('find de', 'cmdline'))))
  silent! exe 'cd ' .. s:cwd
endfor
set path& cdpath&
for [s:wig, s:su] in [['', ''], ['*.o', ''], ['', '.zz'], ['*.zz,*.o', '.o'], ['*/p/*', ''], ['NOTE.*', '']]
  let [&wildignore, &suffixes] = [s:wig, s:su]
  for s:ic in ['fileignorecase', 'nofileignorecase']
    exe 'set ' .. s:ic
    call Log('glob ' .. string([s:wig, s:su, s:ic, glob('p/note.*', 0, 1), expand('p/note.*', 0, 1), getcompletion('e p/n', 'cmdline'), fnamemodify('P', ':p') ==? fnamemodify('p', ':p')]))
  endfor
endfor
set wildignore& suffixes& fileignorecase&
" 'runtimepath', 'packpath', set by a script they are being walked for
call writefile(['let g:src += ["rt"]', 'set runtimepath=nosuch'], 'rt/plugin/a.vim')
call writefile(['let g:src += ["pp"]', 'set packpath=nosuch'], 'pp/pack/x/opt/one/plugin/b.vim')
let s:save = [&rtp, &pp]
let g:src = []
let &runtimepath = getcwd() .. '/rt,' .. getcwd() .. '/none'
let &packpath = getcwd() .. '/pp'
call Log('runtime ' .. Try('runtime! plugin/a.vim') .. Try('runtime nosuch.vim') .. Clean(Try('packadd one')) .. Try('packadd one') .. string([g:src, &rtp, &pp]))
let [&rtp, &pp] = s:save
" 'shada' empty for one command, 'viewdir', 'helpfile', 'helplang'
for s:v in ['', "'5,f0", "'5,/1"]
  let &shada = s:v
  call Log('shada ' .. s:v .. ' ' .. Try('silent wshada! out.shada') .. Try('silent rshada! out.shada') .. &shada)
endfor
set shada&
let &viewdir = getcwd() .. '/views'
silent! edit! p/note.zz
call Log('view ' .. Try('mkview 3') .. Try('loadview 3') .. len(glob('views/*', 0, 1)))
let &viewdir = getcwd() .. '/made'
call Log('view ' .. Try('mkview') .. isdirectory('made'))
set viewdir&
for s:hf in ['nosuch.txt', '']
  let &helpfile = s:hf
  call Log('helpfile ' .. s:hf .. ' ' .. Try('silent help'))
endfor
set helpfile& helplang=de,en
call Log('helplang ' .. Try('set helplang=d') .. &hlg .. Try('set helplang&') .. (&hlg != ''))
silent! only!
enew!
" 'keywordprg', 'equalprg', 'formatprg', 'diffexpr', 'patchexpr'
call setline(1, ['bb aa', 'aa bb'])
for s:kp in [':echo', ':let g:k =', 'echo', '']
  let &keywordprg = s:kp
  call Log('K ' .. s:kp .. ' ' .. (s:kp =~ ':' ? Try('silent normal! ggK') : '') .. &kp)
endfor
set keywordprg&
for s:prg in ['sort', 'tr a z', '']
  let [&equalprg, &formatprg] = [s:prg, s:prg]
  call setline(1, ['bb aa', 'aa bb'])
  call Log('= ' .. s:prg .. ' ' .. Try('silent normal! gg=G') .. string(getline(1, '$')) .. Try('silent normal! gggqG') .. string(getline(1, '$')))
  silent %delete _
endfor
set equalprg& formatprg&
func Diff()
  set diffexpr=
  call writefile(['1c1', '< a', '---', '> b'], v:fname_out)
endfunc
func Patch()
  set patchexpr=
  call writefile(['patched'], v:fname_out)
endfunc
call writefile(['a', 'c'], 'd1')
call writefile(['b', 'c'], 'd2')
set diffexpr=Diff() patchexpr=Patch()
call Log('diff ' .. Try('silent edit d1') .. Try('silent diffsplit d2') .. string([diff_hlID(1, 1) > 0, diff_hlID(2, 1), &dex]) .. Try('silent diffpatch d1') .. string([getline(1, '$'), &pex]))
set diffexpr& patchexpr&
silent! only!
silent! diffoff!
enew!
" 'verbosefile'
for s:v in ['v.log', 'nosuchdir/v.log', '']
  call Log('verbosefile ' .. s:v .. ' ' .. (s:v == 'v.log' ? '' : Try('let &verbosefile = ' .. string(s:v)) .. &verbosefile))
endfor
let &verbosefile = 'v.log'
echo 'to the file'
silent echomsg 'and this'
set verbosefile=
call Log('verbosefile ' .. string([readfile('v.log'), &verbosefile]) .. Try('set verbosefile+=x') .. Try('set verbosefile&') .. Try('set verbosefile?') .. Try('setlocal verbosefile<'))
" 'regexpengine' and the switch from the NFA to the backtracking engine
call setline(1, ['foobar', 'xay'])
for s:re in [0, 1, 2]
  let &regexpengine = s:re
  call Log('re ' .. s:re .. ' ' .. string([search('\v(a|b)+r', 'cnw'), search('x\{-}\%[ay]$', 'cnw'), matchstr('foobar', '\(o\)\1\zs.*'), &re]))
endfor
set regexpengine& maxmempattern=1
call Log('mmp ' .. string(match(repeat('ab', 3000), '\(ab\)*c')) .. Try('set maxmempattern&'))

" A quickfix jump that has to split empties 'switchbuf' while it runs and restores it, unless an
" autocommand gave it another value (also an empty one) meanwhile.
call writefile(['one', 'two'], 'qf1.txt')
for s:swb in ['useopen', '', 'split,uselast', 'usetab,newtab']
  for s:during in ['', 'set switchbuf=vsplit', 'set switchbuf=', 'let &switchbuf = "foo"', 'cc 2']
    silent! %bwipe!
    let &switchbuf = s:swb
    call setqflist([{'filename': 'qf1.txt', 'lnum': 1}, {'filename': 'qf1.txt', 'lnum': 2}])
    copen
    only
    let g:seen = []
    augroup Swb
      autocmd!
      exe 'autocmd BufReadPost qf1.txt ++once ++nested call add(g:seen, &switchbuf) | ' .. (s:during ==# '' ? 'let g:seen += [1]' : 'silent! ' .. s:during)
    augroup END
    let s:err = Try('cc 1')
    call Log('swb ' .. string([s:swb, s:during, g:seen, &switchbuf, winnr('$'), tabpagenr('$'), s:err]))
    silent! tabonly
    silent! only
  endfor
endfor
autocmd! Swb
set switchbuf&

" 'background' set back to the user's value after a colour scheme changed it, 'keymodel' parts, sections.
for s:v in ['light', 'dark', 'lig', '']
  let s:err = Try('let &background = s:v')
  call Log('bg ' .. string([s:v, &background, s:err, synIDattr(hlID('Visual'), 'bg#')]))
endfor
set background&
call setline(1, ['a', '.SH x', 'b', '.PP', 'c', '.XY', 'd'])
for [s:sect, s:para] in [['SHNHH HUnhsh', 'IPLPPPQPP TPHPLIPpLpItpplpipbp'], ['', ''], ['XY', 'SH'], ['X', 'P']]
  let &sections = s:sect
  let &paragraphs = s:para
  let s:at = []
  for s:key in [']]', '}', '}', '[[', '{']
    call cursor(s:key[0] ==# '[' || s:key ==# '{' ? 7 : 1, 1)
    exe 'normal! ' .. s:key
    let s:at += [line('.')]
  endfor
  call Log('sect ' .. string([s:sect, s:para, s:at]))
endfor
set sections& paragraphs&

" Options that are asked for single letters: every way to set them has to refresh the parsed letters.
%delete _
call setline(1, ['ab', 'cd', 'ef'])
for s:v in ['', 'b,s', 'h,l', '<,>,~,[,]', 'l', 'x', 'b,,s', 'b,s,h,l,<,>,~,[,]']
  let s:err = Try('let &whichwrap = s:v')
  let s:at = []
  for [s:key, s:l, s:c] in [["\<BS>", 2, 1], ['1 ', 1, 2], ['h', 2, 1], ['l', 1, 2], ["\<Left>", 2, 1], ["\<Right>", 1, 2], ['~', 1, 2], ["i\<Left>\<Esc>", 2, 1], ["A\<Right>\<Esc>", 1, 2]]
    call cursor(s:l, s:c)
    exe 'normal! ' .. s:key
    let s:at += [getpos('.')[1:2]]
  endfor
  call Log('ww ' .. string([s:v, &whichwrap, s:err, s:at]))
endfor
set whichwrap=b whichwrap+=h whichwrap^=l whichwrap-=b
call cursor(2, 1) | exe 'normal! h' | call Log('ww op ' .. string([&whichwrap, getpos('.')[1:2]]))
set whichwrap&
for s:v in ['', '2', '1', '3', 'indent', 'eol', 'start', 'nostop', 'eol,nostop', 'indent,eol,start', 'bad']
  let s:err = Try('let &backspace = s:v')
  let s:got = []
  for s:keys in ["A\<BS>\<BS>\<BS>", "ccx\<BS>\<BS>\<BS>", "0i\<BS>", "A yz\<C-W>\<C-W>\<C-W>", "A yz\<C-U>\<C-U>", "o\<Tab>\<BS>\<BS>"]
    %delete _
    setlocal autoindent
    call setline(1, ['one', '  two'])
    call cursor(2, 1)
    call feedkeys(s:keys .. "\<Esc>", 'xt')
    let s:got += [getline(1, '$')]
  endfor
  setlocal autoindent&
  call Log('bs ' .. string([s:v, &backspace, s:err, s:got]))
endfor
set backspace&
for s:v in ['', 'a', 'S', 's', 'aoOtTIcCF', 'rm', 'filnxtToOS', 'W', 'aWS', 'zz']
  let s:err = Try('let &shortmess = s:v')
  %delete _
  call setline(1, ['foo', 'bar', 'foo'])
  call cursor(3, 1)
  call Log('shm ' .. string([s:v, &shortmess, s:err, execute('normal! /foo' .. "\<CR>"), execute('normal! g' .. "\<C-G>"), execute('file'), execute('write! shm.txt'), execute('edit! shm.txt'), &shortmess]))
endfor
set shortmess=at shortmess+=s shortmess-=a
call Log('shm op ' .. string([&shortmess, execute('write! shm.txt')]))
set shortmess&
for s:v in ['', 'a', 'nv', 'h', 'nvi', 'r', 'bad']
  let s:err = Try('let &mouse = s:v')
  call Log('mouse ' .. string([s:v, &mouse, s:err]))
endfor
set mouse&

" Texts in front of wrapped lines, characters to wrap after, virtual columns, drawn characters.
%delete _
set columns=40
vsplit | vertical resize 12
call setline(1, ["aaa bbb-ccc,ddd eee.fff ggg", "\tx  y \u3000z", 'end'])
setlocal wrap linebreak list nonumber
func Screen()
  redraw
  return map(range(1, 8), {_, r -> join(map(range(1, 13), {_, c -> screenstring(r, c)}), '')})
endfunc
for [s:g, s:l] in [['', ''], ['> ', ''], ['> ', 'NONE'], ['> ', '+'], ['', 'NONE'], ['', 'NONEX'], ["\t", '']]
  let s:err = Try('let &g:showbreak = s:g') .. Try('let &l:showbreak = s:l')
  call cursor(1, 20)
  call Log('sbr ' .. string([s:g, s:l, &showbreak, s:err, Screen(), virtcol('.'), wincol(), winline(), strdisplaywidth(getline(1))]))
  call feedkeys("gg0lg$\<C-V>jg0\<C-G>\<Esc>", 'xt')
  call Log('sbr block ' .. string([getpos("'<"), getpos("'>"), virtcol("'>"), &g:showbreak, &l:showbreak]))
endfor
set showbreak=
for s:v in [" \t!@*-+;:,./?", '', '-', ',.', 'b']
  let s:err = Try('let &breakat = s:v')
  call Log('breakat ' .. string([s:v, &breakat, s:err, Screen()]))
endfor
set breakat&
for [s:g, s:l] in [['', ''], ['all', ''], ['block', 'onemore'], ['onemore', 'NONE'], ['onemore', 'none'], ['insert,block', ''], ['bad', ''], ['', 'bad']]
  let s:err = Try('let &g:virtualedit = s:g') .. Try('let &l:virtualedit = s:l')
  call cursor(3, 1)
  exe 'normal! $5l'
  call Log('ve ' .. string([s:g, s:l, &g:virtualedit, &l:virtualedit, s:err, getpos('.'), virtcol('.')]))
endfor
set virtualedit&
for s:v in ['eol:$', 'tab:>-', 'tab:<->', 'tab:a', 'tab:abcd', 'eol:', 'eol:ab', 'eol', 'foo:x', ',eol:$', 'eol:,', 'eol:$,', 'space:.,nbsp:_', 'multispace:abc,tab:>-', 'multispace:,', 'multispace:', 'multispace:ab,multispace:xyz', 'leadmultispace:12', 'leadtab:<->', 'leadtab:<->,tab:>-', 'lead:l,trail:t', 'eol:\x24', 'eol:\u2500', 'eol:\U0001f600', 'eol:\xzz', 'eol:' .. "\u3042", 'multispace:a' .. "\u3042", 'precedes:<,extends:>', 'conceal:c', '']
  let s:err = Try('let &g:listchars = s:v') .. '|' .. Try('let &l:listchars = s:v')
  call Log('lcs ' .. string([s:v, &g:listchars, &l:listchars, s:err, Screen()]))
endfor
set listchars&
for s:v in ['eob:x', 'vert:|,eob: ', 'vert:ab', 'vert:', 'vertical:x', 'eob:\x25', 'lastline:#', "eob:\u3042", 'fold:,', 'stl:a,stlnc:b', '']
  let s:err = Try('let &g:fillchars = s:v') .. '|' .. Try('let &l:fillchars = s:v')
  call Log('fcs ' .. string([s:v, &g:fillchars, &l:fillchars, s:err, Screen()]))
endfor
set fillchars&
call Log('names ' .. string([getcompletion('set listchars=', 'cmdline'), getcompletion('set fillchars=', 'cmdline')]))
setlocal listchars=eol:$ fillchars=eob:!
call Log('ambiwidth ' .. string([Try('set ambiwidth=double'), &ambiwidth, Try("call setcellwidths([[0x24, 0x24, 2]])"), Screen()]))
set ambiwidth& listchars& fillchars&
for s:v in ['menu', 'menuone,noselect', '', 'popup,fuzzy', 'bad', 'menu,,longest', 'preinsert']
  let s:err = Try('let &completeopt = s:v') .. '|' .. Try('let &l:completeopt = s:v')
  %delete _
  call setline(1, ['alpha', 'alpine', 'al'])
  call cursor(3, 2)
  call feedkeys("A\<C-N>\<C-R>=string(complete_info(['mode', 'selected']))\<CR>\<C-E>\<Esc>", 'xt')
  call Log('cot ' .. string([s:v, &g:completeopt, &l:completeopt, s:err, getline(1, '$')]))
endfor
set completeopt&
only
" SHORT: a short value lies in the option itself, a longer one or one with other characters beside it
for [s:o, s:vs] in [['formatoptions', ['', 't', 'tcqj', 'tcroqlw', 'tcroqlwa', 'tcroqlwan', 'tcroqlwan2vbj']], ['cpoptions', ['aABceF', 'aABceFs', 'aABceFs_', 'aABceFs_M', 'aABceFsJKLMn']], ['shortmess', ['aoO', 'filnxto', 'filnxtoO', 'filnxtoOS', 'filnxtoOSCF']], ['nrformats', ['hex', 'bin,hex', 'octal', 'alpha,hex', 'bin,octal,hex', 'unsigned']]]
  for s:v in s:vs
    exe 'let &' .. s:o .. ' = s:v'
    let s:add = {'nrformats': 'blank', 'formatoptions': 'M'}->get(s:o, 'I')
    call Log('short ' .. s:o .. ' ' .. eval('&' .. s:o) .. Try('set ' .. s:o .. '+=' .. s:add) .. eval('&' .. s:o) .. Try('set ' .. s:o .. '-=' .. s:add) .. eval('&' .. s:o))
    call setline(1, ['-- a 07 0x1f 0b11 z', '-- b'])
    call cursor(1, 1)
    exe "normal! 3w\<C-A>w\<C-A>w\<C-A>"
    exe "normal! ox\<Esc>kJ"
    call Log('  ' .. string(getline(1, '$')))
    silent %delete _
  endfor
  exe 'set ' .. s:o .. '&'
endfor
for s:v in ['1234567', '12345678', '123456789', "\x7f\x01", 'é', 'aé', '1234567é', "\xff\x80", repeat('x', 300), repeat('é', 40)]
  let &titlestring = s:v
  let &l:makeprg = s:v
  call Log('length ' .. string([&titlestring, len(&titlestring), &l:makeprg ==# s:v, &g:makeprg]) .. Try('set titlestring?') .. Try('set titlestring+=z') .. len(&titlestring))
endfor
set titlestring& makeprg& makeprg<
" a value with a NUL inside comes through the API; one value goes to several options, and is joined
for s:l in range(0, 34)
  let s:v = repeat('v', s:l)
  call v:lua.vim.api.nvim_set_option_value('titlestring', s:v, {})
  let s:seen = [&titlestring, nvim_get_option_value('titlestring', {}), eval('&g:titlestring')]
  let &iconstring = &titlestring
  let &titlestring ..= 'xy'
  let &titlestring .= &titlestring
  call Log('sized ' .. string([s:l, s:seen ==# [s:v, s:v, s:v], &iconstring, &titlestring]))
endfor
for s:v in ['ab\0cd', '\0', 'a much longer text than fits\0 and more']
  call Log('nul ' .. string(luaeval('(function(v) local ok, e = pcall(vim.api.nvim_set_option_value, "titlestring", v, {}) return { ok, tostring(e), vim.o.titlestring, #vim.api.nvim_get_option_value("titlestring", {}) } end)("' .. s:v .. '")')))
endfor
set titlestring& iconstring&
" a text that is made for a value, a register or an undo step, around the longest one without memory
for s:l in [0, 1, 8, 28, 29, 30, 31, 200]
  let s:v = repeat("a\n", s:l)[:max([s:l - 1, 0])]
  let s:v = s:l ? s:v : ''
  call setreg('a', s:v)
  call setreg('A', s:v)
  call Log('made ' .. string([s:l, getreg('a'), getreg('a', 1, 1), keytrans(s:v .. "\<C-A>"), matchstr(s:v, '.*'), substitute(s:v, 'a', '\=submatch(0) .. "b"', 'g'), s:v .. s:v]))
  silent %delete _
  call setline(1, [repeat("\n", s:l), repeat('b', s:l), repeat("c\n", s:l), 'last'])
  let &undolevels = &undolevels
  call nvim_buf_set_text(0, 0, 0, 0, min([s:l, 2]), ['new', 'text'])
  let &undolevels = &undolevels
  silent 2,4delete _
  let &undolevels = &undolevels
  call setline(1, 'changed')
  for s:from in ['memory', 'file']
    let s:seen = [getline(1, '$')]
    for s:do in ['undo', 'undo', 'undo', 'redo', 'redo', 'redo']
      let s:r = Try('silent ' .. s:do)
      let s:seen += [s:r, getline(1, '$')]
    endfor
    call Log('  undone from ' .. s:from .. ' ' .. string(s:seen))
    call Log('  ' .. Try('silent wundo! undone') .. Try('silent rundo undone'))
  endfor
endfor
silent! %delete _
" the option that changes while its own setter runs, short to long and back
func Other(o, v)
  exe 'let &' .. a:o .. ' = a:v'
endfunc
for [s:a, s:b] in [['ab', 'a longer value'], ['a longer value', 'ab'], ['a longer value', 'another long value'], ['ab', ''], ['', 'ab']]
  let g:ev = []
  exe 'autocmd OptionSet titlestring ++once let g:ev += [v:option_old, v:option_new] | noautocmd call Other("titlestring", ' .. string(s:b) .. ') | let g:ev += [v:option_old, v:option_new, &titlestring]'
  let &titlestring = s:a
  call Log('changed ' .. string([s:a, s:b, g:ev, &titlestring]))
  autocmd! OptionSet
endfor
set titlestring&
" 'eventignore' takes every event, 'eventignorewin' those of windows
for s:v in ['BufEnter', 'WinEnter', 'all', 'all,-WinEnter', 'WinScrolled,CursorMoved', 'ColorScheme', 'BufEnter,VimLeave', '-BufEnter', 'nosuch', '']
  call Log('events ' .. s:v .. ' ' .. Try('set eventignore=' .. s:v) .. &eventignore .. ' ' .. Try('set eventignorewin=' .. s:v) .. &eventignorewin .. ' ' .. Try('setlocal eventignorewin=' .. s:v) .. &l:eventignorewin)
  set eventignore& eventignorewin&
endfor
" a name that an autocommand gives the buffer again while the file is read
call writefile(['one'], 'nm')
call writefile(['one'], 'a_longer_file_name.txt')
for s:f in ['nm', 'a_longer_file_name.txt']
  for s:do in ['', 'file other', 'silent! keepalt file ' .. s:f, 'file a_very_long_other_name.txt']
    for s:e in ['BufReadPre', 'BufNewFile', 'BufReadPost']
      silent! %bwipe!
      augroup Name
        autocmd!
        exe 'autocmd ' .. s:e .. ' * ++once ' .. (s:do ==# '' ? 'let g:x = 1' : s:do)
      augroup END
      let s:r = Try('silent edit ' .. s:f)
      call Log('renamed ' .. string([s:f, s:do, s:e, s:r, bufname('%'), getline(1, '$')]))
      let s:r = Try('silent edit!') .. Try('silent 0read')
      call Log('  again ' .. string([s:r, bufname('%'), getline(1, '$')]))
    endfor
  endfor
endfor
autocmd! Name
"""

# A 'charconvert' function that sets 'fileencodings' while a read walks its value. nvim 0.12.6 walks
# the freed value: with "foo,utf-8,latin1" v:charconvert_from of the next try is random bytes that
# differ in each of 5 runs, with "ucs-bom,utf-8,foo,latin1" the freed text happens to read as empty
# and the file is opened as "caf? na?ve", read-only. There is nothing to match, so only rvim runs: the
# read goes on with the value it started with.
FREED_WALK = r"""
call writefile(["caf\xe9 na\xefve", 'line2'], 'latin.txt', 'b')
func Conv()
  let g:tried += [v:charconvert_from]
  let &fileencodings = s:new
  return 1
endfunc
for s:start in ['ucs-bom,utf-8,foo,latin1', 'foo,utf-8,latin1', 'foo,bar,latin1']
  for s:new in ['utf-8,latin1', '', 'sjis,cp1252,koi8-r,euc-jp,big5,gb18030,ucs-2le']
    let g:tried = []
    let &fileencodings = s:start
    set charconvert=Conv()
    silent! edit! latin.txt
    call Log(string([g:tried, getline(1, '$'), &fenc, &ro, &fencs ==# s:new]))
  endfor
endfor
"""


def freed_walk() -> int:
    with tempfile.TemporaryDirectory() as directory:
        got = run(tested_binary(), Path(directory).resolve(), "rvi", FREED_WALK)
    want = [
        f"[{tried}, ['café naïve', 'line2'], 'latin1', 0, 1]"
        for tried in ("['foo']", "['foo']", "['foo', 'bar']")
        for _ in range(3)
    ] + ["done"]
    if got != want:
        print(f"option_string_storage_parity: 'fileencodings' set during a read: {got}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main("option_string_storage_parity", PROBE) or freed_walk())
