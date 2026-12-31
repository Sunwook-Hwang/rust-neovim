#!/usr/bin/env python3
"""Tab pages behave like nvim 0.12.6, also when an autocommand opens, closes or moves them.

Parts, each run in a fresh editor and compared line by line with the oracle:

closed     named cases of reentrant and moves in which windows closed by an autocommand are freed in
           the order of nvim; they need no luck with the sample
commands   :tabnext, :tabmove, :tabclose, :tabonly, :tabdo, :tab {cmd}, gt, gT and g<Tab> with
           counts, ranges and wrong arguments, from every tab page of one to five
reentrant  a tab page or window is opened, closed or moved inside TabNew, TabEnter, TabLeave,
           TabClosed, WinClosed, BufWinLeave, ... while one of those commands still works
values     tabpage functions and nvim_tabpage_* with valid, wrong and stale handles, the life of
           t: variables, :tcd, 'cmdheight', diff mode, 'showtabline' and :mksession per tab page
diff       :diffthis, :diffoff, :diffget, :diffput, ]c and 'diffopt' with two to eight buffers in
           several tab pages, while lines change, buffers and tab pages go away or an autocommand,
           'diffexpr', an anchor or the command-line window gets in between
variables  t: held by a variable, a lambda, a partial or itself while its tab page is closed, Lua
           functions in it, and expressions that close the tab page whose t: they use

moves      a window goes to another tab page with nvim_win_set_config(), one opens there with
           nvim_open_win(), a tab page opens with nvim_open_tabpage(), and win_execute(),
           nvim_win_call(), vim._with() and nvim_set_current_win() work on a window of another tab
           page, while an autocommand or the called code closes windows and tab pages
shown      one buffer in windows of three tab pages, while an autocommand closes, moves or refills one of
           them, and the cursors, folds and change lists of all of them when its text changes

By default a sample of the first two parts, of moves and of shown runs, picked with a fixed seed, so every run and both
editors see the same cases. TABPAGE_FULL=1 runs all: do that after changing tab page code.

Usage: [TABPAGE_FULL=1] tabpage_parity.py [rvi-binary]
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim, wrong_rows

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

COMMON = r"""
set nomore hidden noswapfile lines=30 columns=90
" writefile() waits for the disk otherwise, at every line of the log.
set nofsync
let g:cases = 0
let g:base = 0
" A help file and tags of our own: the binary under test may come without generated tags.
call mkdir($HOME .. '/own/doc', 'p')
call writefile(['*help.txt* own help', 'text'], $HOME .. '/own/doc/help.txt')
call writefile(["help.txt\thelp.txt\t/*help.txt*"], $HOME .. '/own/doc/tags')
let &runtimepath = $HOME .. '/own,' .. &runtimepath
let &helpfile = $HOME .. '/own/doc/help.txt'
let g:every = str2nr($PARITY_EVERY)
let g:seed = 20261224
let g:index = 0
func Log(what) abort
  call writefile([a:what], $PARITY_OUT, 'a')
endfunc
func Take() abort
  let g:index += 1
  let g:seed = (g:seed * 1103515245 + 12345) % 2147483648
  return g:index > str2nr($PARITY_SKIP) && (g:every <= 1 || (g:seed / 65536) % g:every == 0)
endfunc
func Tabs() abort
  let out = []
  for h in nvim_list_tabpages()
    let nr = nvim_tabpage_get_number(h)
    call add(out, gettabvar(nr, 'name', '?') .. ':' .. (h - g:base) .. ':' .. len(tabpagebuflist(nr))
          \ .. ':' .. tabpagewinnr(nr) .. ':' .. tabpagewinnr(nr, '#'))
  endfor
  return join(out) .. ' cur=' .. tabpagenr() .. ' last=' .. tabpagenr('$') .. ' alt=' .. tabpagenr('#')
        \ .. ' name=' .. get(t:, 'name', '?') .. ' win=' .. winnr('$')
endfunc
func Reset(count, cur) abort
  autocmd! Tp
  let g:trace = []
  set showtabline=1 tabclose= switchbuf=
  silent! tabnew
  silent! tabonly!
  silent! only!
  silent! enew!
  silent! %bwipeout!
  if tabpagenr('$') > 1 || winnr('$') > 1 || nvim_get_current_tabpage() <= g:base
    " Closing a window from its own WinLeave can leave one that nothing closes any more.
    call Log('restart ' .. (g:index - 1))
    qall!
  endif
  let t:name = 'a'
  for i in range(1, a:count - 1)
    exe 'silent tabnew f' .. i
    let t:name = nr2char(97 + i)
    if i % 2 | split | endif
  endfor
  exe 'tabnext' a:cur
  let g:base = max(nvim_list_tabpages())
endfunc
func Try(cmd) abort
  let err = ''
  try
    exe a:cmd
  catch
    let err = v:exception
  endtry
  return err
endfunc
augroup Tp
augroup END
"""

COMMANDS = r"""
let s:cmds = ['tabnext', 'tabnext 1', 'tabnext 3', 'tabnext 9', 'tabnext 0', 'tabnext +1', 'tabnext -1',
      \ 'tabnext -9', 'tabnext $', 'tabnext #', 'tabnext x', '2tabnext', '+tabnext', '-tabnext', '$tabnext',
      \ 'tabprevious', 'tabprevious 2', '3tabprevious', 'tabNext', 'tabprevious 0', 'tabfirst', 'tabrewind', 'tablast',
      \ 'tabfirst 2', 'normal! gt', 'normal! gT', 'normal! 2gt', 'normal! 9gt', 'normal! 2gT', 'normal! 9gT',
      \ "normal! g\<Tab>", "normal! \<C-PageDown>", "normal! 2\<C-PageUp>",
      \ 'tabmove', 'tabmove 0', 'tabmove 1', 'tabmove 2', 'tabmove 3', 'tabmove 4', 'tabmove 5', 'tabmove 9',
      \ 'tabmove +1', 'tabmove +2', 'tabmove -1', 'tabmove -2', 'tabmove +9', 'tabmove -9', 'tabmove $', 'tabmove #',
      \ 'tabmove x', 'tabmove +', 'tabmove -', '0tabmove', '2tabmove', '3tabmove', '$tabmove', '+tabmove', '-tabmove', '-2tabmove',
      \ 'tabclose', 'tabclose 1', 'tabclose 2', 'tabclose 9', 'tabclose 0', 'tabclose $', 'tabclose #', 'tabclose +1',
      \ 'tabclose -1', '2tabclose', '0tabclose', '$tabclose', '+tabclose', '-tabclose', 'tabclose x', 'tabclose!',
      \ 'tabonly', 'tabonly 1', 'tabonly 2', 'tabonly 9', 'tabonly #', '1tabonly', '$tabonly', '-tabonly', 'tabonly x', 'tabonly!',
      \ 'tabnew', '0tabnew', '1tabnew', '2tabnew', '9tabnew', '$tabnew', '+tabnew', '-tabnew', '.tabnew', '#tabnew', 'tabnew +let\ t:x=1 g',
      \ 'tabedit g', '0tabedit g', 'tabfind nosuchfile', 'tab split', '0tab split', '1tab split', '$tab split', '-tab split', '9tab split',
      \ 'tab help', 'tab sbuffer 1', 'tab new', '0tab new g', 'tab vsplit', 'tab ball', '1tab sbuffer 1', 'tab drop g h', 'tab all',
      \ 'tabdo let t:seen = tabpagenr()', '2,3tabdo let t:seen = tabpagenr()', '2tabdo let t:seen = 1', '.,$tabdo let t:seen = 1',
      \ 'tabdo tabmove 0', 'tabdo tabclose', 'tabdo tabnew', 'tabdo if tabpagenr() == 2 | tabclose | endif', 'tabdo quit', 'tabdo throw "x"',
      \ 'quit', 'only', 'close', 'wincmd T', 'wincmd gt', 'wincmd gT', "wincmd g\<Tab>", 'sbuffer 1', 'tabs', '3wincmd gt',
      \ 'argadd p q r | tab all', 'argadd p q | 2tab all', 'argadd p | tab all!', 'argadd p | all', 'qall', 'tabclose | tabclose | tabclose']
for s:tco in ['', 'left', 'uselast']
  for s:n in range(1, 5)
    for s:cur in range(1, s:n)
      for s:cmd in s:cmds
        if s:cmd ==# 'qall' || (s:n == 1 && s:cmd =~# '^\(quit\|tabdo quit\)') | continue | endif
        if s:tco !=# '' && s:cmd !~# 'close\|only\|quit' | continue | endif
        if !Take() | continue | endif
        call Reset(s:n, s:cur)
        let &tabclose = s:tco
        silent! argdelete *
        let s:shown = ''
        redir => s:shown
        let s:err = Try('silent ' .. s:cmd)
        redir END
        call Log(printf('%s %d/%d %s | %s | %s | seen=%s | %s', s:tco, s:cur, s:n, strtrans(s:cmd), s:err, Tabs(),
              \ join(map(range(1, tabpagenr('$')), 'gettabvar(v:val, "seen", "-")')), strtrans(s:shown)))
      endfor
    endfor
  endfor
endfor
"""

REENTER = r"""
func Act(act) abort
  if g:left <= 0 | return | endif
  let g:left -= 1
  call add(g:trace, expand('<amatch>') =~# '^\d\+$' ? expand('<amatch>') : '-')
  let err = Try(a:act)
  call add(g:trace, err ==# '' ? 'ok' : matchstr(err, 'E\d\+.*'))
endfunc
" From tab page 2 the event acts twice, from 3 once.
func Reenter(event, act, cmd, from) abort
  call Reset(4, a:from)
  silent! argdelete *
  let g:left = 4 - a:from
  exe 'autocmd Tp' a:event '* ++nested call Act(' .. string(a:act) .. ')'
  let err = Try('silent ' .. a:cmd)
  autocmd! Tp
  call Log(printf('%s [%s] %s from %d x%d | %s | %s | %s', a:event, a:act, strtrans(a:cmd), a:from, g:left, err, Tabs(), join(g:trace, ',')))
endfunc
"""

REENTRANT = REENTER + r"""
let s:events = ['TabNew', 'TabNewEntered', 'TabEnter', 'TabLeave', 'TabClosed', 'TabClosedPre', 'WinClosed',
      \ 'WinLeave', 'WinEnter', 'WinNew', 'BufWinLeave', 'BufLeave', 'BufEnter', 'BufHidden']
let s:acts = ['tabclose', 'tabclose!', 'tabclose 1', 'tabclose $', 'tabclose #', 'tabonly', 'tabnew', '0tabnew', '$tabnew',
      \ 'tabmove 0', 'tabmove $', 'tabmove +1', 'tabnext', 'tabfirst', 'tablast', 'split', 'close', 'only', 'bwipeout!', 'tabnext #',
      \ '1tabclose | tabmove 0', 'tabnew | tabmove 0', 'tabnew | tabprevious | tabclose']
let s:cmds = ['tabnext', 'tabprevious', 'tabfirst', "normal! g\<Tab>", 'tabclose', 'tabclose 1', 'tabclose $', 'tabonly',
      \ 'tabnew', '0tabnew', '$tabnew x', 'tabmove 0', 'tabmove $', 'tabdo let t:seen = 1', 'tabdo tabmove 0', 'tab split', 'quit', 'only',
      \ 'close', 'bwipeout!', '%bwipeout!', 'argadd p q | tab all', 'tab help', 'call win_execute(win_getid(1, 1), "close")', 'wincmd T',
      \ 'call nvim_win_close(win_getid(1, tabpagenr("$")), v:true)', 'call nvim_set_current_tabpage(nvim_list_tabpages()[0])']
for s:event in s:events
  for s:act in s:acts
    for s:cmd in s:cmds
      if !Take() | continue | endif
      call Reenter(s:event, s:act, s:cmd, 2 + g:cases % 2)
      let g:cases += 1
    endfor
  endfor
endfor
"""

VALUES = r"""
func Eval(expr) abort
  try
    return string(eval(a:expr))
  catch
    return v:exception
  endtry
endfunc
func Show(...) abort
  for expr in a:000
    call Log(expr .. ' = ' .. Eval(expr))
  endfor
endfunc
call Reset(4, 3)
let g:h = nvim_list_tabpages()
let g:dead = g:h[1]
call settabvar(2, 'keep', [1, 2])
let g:kept = gettabvar(2, '')
2tabclose
for s:arg in ['', '"$"', '"#"', '"x"', '1', '[]']
  call Show('tabpagenr(' .. s:arg .. ')')
endfor
for s:nr in ['0', '1', '3', '4', '-1', '"x"', '[]']
  call Show('tabpagebuflist(' .. s:nr .. ')', 'tabpagewinnr(' .. s:nr .. ')', 'tabpagewinnr(' .. s:nr .. ', "$")',
        \ 'tabpagewinnr(' .. s:nr .. ', "#")', 'tabpagewinnr(' .. s:nr .. ', "x")', 'gettabvar(' .. s:nr .. ', "name")',
        \ 'gettabvar(' .. s:nr .. ', "name", "def")', 'gettabvar(' .. s:nr .. ', "")', 'gettabvar(' .. s:nr .. ', "", 7)',
        \ 'settabvar(' .. s:nr .. ', "new", 5)', 'gettabvar(' .. s:nr .. ', "new")', 'gettabinfo(' .. s:nr .. ')',
        \ 'gettabwinvar(' .. s:nr .. ', 1, "&number")', 'settabwinvar(' .. s:nr .. ', 1, "&number", 1)',
        \ 'settabwinvar(' .. s:nr .. ', 1, "w", 1)', 'gettabwinvar(' .. s:nr .. ', 1, "w")', 'gettabwinvar(' .. s:nr .. ', 9, "w", "d")',
        \ 'win_getid(1, ' .. s:nr .. ')', 'getcwd(-1, ' .. s:nr .. ')', 'haslocaldir(-1, ' .. s:nr .. ')')
endfor
for s:h in ['0', 'g:h[0]', 'g:h[2]', 'g:dead', '999', '-1', '"x"', '[]', 'v:null']
  call Show('nvim_tabpage_is_valid(' .. s:h .. ')', 'nvim_tabpage_get_number(' .. s:h .. ')', 'nvim_tabpage_list_wins(' .. s:h .. ')',
        \ 'nvim_tabpage_get_win(' .. s:h .. ')', 'nvim_tabpage_set_var(' .. s:h .. ', "v", {"a": 1})', 'nvim_tabpage_get_var(' .. s:h .. ', "v")',
        \ 'nvim_tabpage_get_var(' .. s:h .. ', "none")', 'nvim_tabpage_del_var(' .. s:h .. ', "v")', 'nvim_tabpage_del_var(' .. s:h .. ', "v")',
        \ 'nvim_tabpage_set_win(' .. s:h .. ', nvim_get_current_win())', 'nvim_tabpage_set_win(' .. s:h .. ', 999)',
        \ 'nvim_set_current_tabpage(' .. s:h .. ')', 'nvim_get_current_tabpage()')
endfor
call Show('g:kept', 'gettabinfo()', 'nvim_list_tabpages()', 'nvim_open_tabpage(0, v:true, {})', 'exists("t:name")', 'exists("t:none")')

" a closed tab page: its handle stays invalid when a new tab page takes its place in memory
tabonly
let g:first = nvim_get_current_tabpage()
for s:round in range(1, 6)
  tabnew
  let t:mine = s:round
  let g:old = nvim_get_current_tabpage()
  augroup closed
    autocmd!
    autocmd TabClosed * call Show('nvim_tabpage_is_valid(g:old)', 'nvim_tabpage_get_var(g:old, "mine")', 'get(t:, "mine", "none")')
  augroup END
  call Log('close ' .. Try('tabclose') .. ' ' .. Try('tabnext #'))
  tabnew
  let g:new = nvim_get_current_tabpage()
  call Show('g:new - g:old', 'nvim_tabpage_is_valid(g:old)', 'nvim_tabpage_get_var(g:old, "mine")', 'nvim_tabpage_list_wins(g:old)',
        \ 'nvim_set_current_tabpage(g:old)', 'get(t:, "mine", "none")', 'tabpagenr("#")')
  tabfirst
  tabonly
endfor
autocmd! closed

" t: variables: scope dict, locks, closing with a reference left over
call Reset(3, 2)
call Show('t:', 'keys(t:)', 't:none')
for s:cmd in ['let t:a = 1', 'lockvar t:a', 'let t:a = 2', 'unlet t:a', 'unlockvar t:a', 'unlet t:a', 'unlet t:a', 'let t: = {}', 'unlet t:',
      \ 'let t:1 = 2', 'let t:self = t:', 'let t:F = {-> t:name}', 'let g:F = t:F', 'let g:scope = t:', 'let g:scope.via = 3', 'call remove(t:, "name")',
      \ 'call extend(t:, {"p": 1, "q": 2})', 'lockvar t:', 'let t:z = 1', 'unlockvar t:', 'let t:z = 1']
  call Log(s:cmd .. ' -> ' .. Try(s:cmd) .. ' ' .. join(sort(keys(t:))))
endfor
tabclose
call Show('g:F()', 'len(g:scope)', 't:name')
unlet g:scope g:F

" :tcd with :lcd and :cd
call Reset(3, 1)
call mkdir('d1/sub', 'p') | call mkdir('d2', 'p') | let g:top = getcwd()
let s:where = ['getcwd()', 'getcwd(-1)', 'getcwd(-1, 1)', 'getcwd(-1, 2)', 'getcwd(-1, -1)', 'getcwd(1, 2)', 'haslocaldir()', 'haslocaldir(-1)',
      \ 'haslocaldir(-1, 1)', 'haslocaldir(-1, 2)', 'haslocaldir(-1, -1)']
autocmd Tp DirChanged,DirChangedPre * call add(g:trace, expand('<amatch>') .. ':' .. get(v:event, 'scope', '') .. ':' .. fnamemodify(get(v:event, 'cwd', get(v:event, 'directory', '')), ':t') .. ':' .. string(v:event.changed_window))
for s:cmd in ['tcd d1', 'tcd sub', 'tcd -', 'tabnext', 'tcd d2', 'tabnew', 'tabprevious', 'lcd ' .. g:top .. '/d1', 'split', 'tcd nosuch', 'tabnext 1',
      \ 'pwd', 'verbose pwd', 'tcd -', 'cd ' .. g:top, 'tcd -', 'tcd', 'tcd ' .. g:top, 'tabclose', 'tcd -', 'tabnew', 'tcd d1', 'tabclose', 'tcd!', 'tchdir d2', 'chdir -', 'call chdir(g:top, "tabpage")', 'cd ' .. g:top]
  let s:shown = execute('let s:err = Try(s:cmd)')
  call Log(s:cmd .. ' -> ' .. s:err .. strtrans(s:shown) .. ' ' .. join(map(copy(s:where), 'Eval(v:val)')) .. ' ' .. join(g:trace))
  let g:trace = []
endfor

" options and sizes kept per tabpage
call Reset(3, 1)
for s:cmd in ['set cmdheight=3', 'tabnext', 'set cmdheight=5', 'tabnext', 'tabprevious', 'tabmove 0', 'set cmdheight=0', 'tabnext', 'tabnew', 'set cmdheight=1',
      \ 'tabonly', 'set showtabline=0', 'tabnew', 'set showtabline=2', 'tabclose', 'set showtabline=1', 'tabnew', 'tabclose', 'set lines=24', 'tabnew', 'set lines=30', 'tabprevious', 'set laststatus=3', 'tabnext', 'set laststatus=2']
  call Log(s:cmd .. ' -> ' .. Try(s:cmd) .. ' ch=' .. &cmdheight .. ' h=' .. winheight(0) .. ' ' .. string(winlayout()) .. ' ' .. Tabs())
endfor

" diff mode in two tabpages
call Reset(1, 1)
call writefile(['a', 'b', 'c', 'd'], 'one') | call writefile(['a', 'x', 'c', 'd', 'e'], 'two')
func DiffState() abort
  let out = []
  for nr in range(1, tabpagenr('$'))
    for w in range(1, tabpagewinnr(nr, '$'))
      call add(out, nr .. '.' .. w .. '=' .. gettabwinvar(nr, w, '&diff')
            \ .. string(map(range(1, 5), {_, l -> win_execute(win_getid(w, nr), 'echon diff_hlID(' .. l .. ', 1) > 0 diff_filler(' .. l .. ')')})))
    endfor
  endfor
  return join(out)
endfunc
for s:cmd in ['edit one', 'diffsplit two', 'tab split', 'tabnew one', 'vertical diffsplit two', 'call setline(2, "b")', 'tabnext 1', 'diffupdate', 'normal! ]c',
      \ 'diffget', 'undo', 'tabnext', 'diffoff', 'tabnext', 'diffoff!', 'tabfirst', 'set diffopt+=iwhite', 'tabdo diffupdate', 'tabclose', 'windo diffthis', 'tabonly', 'diffput']
  call Log(s:cmd .. ' -> ' .. Try('silent ' .. s:cmd) .. ' ' .. DiffState() .. ' ' .. line('.') .. ' ' .. Tabs())
endfor
diffoff! | set diffopt&

" sessions
for s:sop in ['blank,buffers,curdir,tabpages,winsize', 'tabpages,globals,localoptions,resize', 'buffers,curdir', 'tabpages,help,terminal,sesdir']
  for s:cur in [1, 3]
    call Reset(4, s:cur)
    exe 'tcd d1' | set cmdheight=2
    tabnext | vsplit g | tabprevious
    let &sessionoptions = s:sop
    call Log('mksession ' .. s:sop .. ' -> ' .. Try('mksession! s.vim'))
    call Log(join(map(readfile('s.vim'), 'strtrans(v:val)'), ' <> '))
    call Log('before ' .. Tabs() .. ' ' .. getcwd())
    exe 'cd' g:top
    call Reset(2, 2)
    call Log('source -> ' .. Try('silent source s.vim') .. ' ' .. Tabs() .. ' ' .. getcwd() .. ' ' .. string(gettabinfo()))
    call Log(string(map(range(1, tabpagenr('$')), 'map(tabpagebuflist(v:val), "bufname(v:val)")')))
    exe 'cd' g:top
    set cmdheight=1
  endfor
endfor
"""

# Directories of a tab page around events: re-entered :tcd, the autocommand window, sessions.
DIRECTORIES = r"""
let g:top = getcwd()
for s:dir in ['d1/sub', 'd2', 'sp ace', 'per%cent']
  call mkdir(s:dir, 'p')
endfor
func Where() abort
  let out = [fnamemodify(getcwd(), ':t')]
  for nr in range(1, tabpagenr('$'))
    call add(out, nr .. '=' .. fnamemodify(getcwd(-1, nr), ':t') .. haslocaldir(-1, nr))
  endfor
  return join(out) .. ' ' .. haslocaldir()
endfunc
func Nested(cmd) abort
  if g:left <= 0 | return | endif
  let g:left -= 1
  call add(g:trace, get(v:event, 'scope', '-') .. ' ' .. Try(a:cmd) .. ' ' .. Where())
endfunc
for s:event in ['DirChangedPre', 'DirChanged', 'TabLeave', 'TabEnter', 'TabNew', 'TabClosed', 'WinLeave', 'WinEnter']
  for s:act in ['tcd -', 'tcd d2', 'cd -', 'lcd d1', 'lcd -', 'tabclose', 'tabnew', 'tabnext', 'close']
    for s:cmd in ['tcd d1', 'tcd -', 'cd d1', 'lcd d1', 'tabnext', 'tabnew', 'tabclose', 'split']
      " nvim goes on with a freed directory when DirChangedPre replaces the stored one it enters.
      if s:event ==# 'DirChangedPre' && s:cmd =~# '^tcd -\|^tabnext\|^tabclose' | continue | endif
      call Reset(3, 2)
      exe 'cd' g:top
      silent! tcd d2
      exe 'silent! tcd' g:top
      let g:left = 2
      exe 'autocmd Tp' s:event '* ++nested call Nested(' .. string(s:act) .. ')'
      let s:err = Try('silent ' .. s:cmd)
      autocmd! Tp
      call Log(printf('%s [%s] %s | %s | %s | %s', s:event, s:act, s:cmd, s:err, Where(), join(g:trace, ', ')))
    endfor
  endfor
endfor
" A command for a buffer without a window runs in the autocommand window, without :tcd.
for s:cmd in ['pwd', 'tcd d1', 'tcd - | tcd -', 'cd d2', 'lcd d2', 'tabnew', 'tabnext', 'tabclose']
  for s:tcd in ['tcd d2', 'lcd d2', 'cd d2']
    call Reset(2, 1)
    exe 'cd' g:top
    edit hidden
    let s:buf = bufnr()
    enew
    call Log(s:tcd .. ' ' .. Try(s:tcd))
    exe 'autocmd Tp User Dir' 'call add(g:trace, Where()) |' s:cmd '| call add(g:trace, Where())'
    let s:shown = execute('let s:err = Try("call nvim_buf_call(s:buf, {-> execute(\"doautocmd User Dir\", \"\")})")')
    autocmd! Tp
    call Log(printf('hidden %s %s | %s | %s | %s', s:tcd, s:cmd, s:err, Where(), join(g:trace, ', ')))
  endfor
endfor
" Names that need escaping in a session.
for s:dir in ['sp ace', 'per%cent', 'd1/sub']
  for s:sop in ['curdir,tabpages', 'tabpages', 'curdir,tabpages,sesdir']
    call Reset(3, 2)
    exe 'cd' g:top
    call Log(Try('tcd ' .. fnameescape(s:dir)))
    let &sessionoptions = s:sop
    call Log(Try('exe "mksession!" fnameescape(g:top) .. "/s.vim"'))
    call Log(join(filter(readfile(g:top .. '/s.vim'), 'v:val =~# "cd "'), ' <> '))
    exe 'cd' g:top
    call Log(Try('exe "silent source" fnameescape(g:top) .. "/s.vim"') .. ' ' .. Where())
    set sessionoptions&
  endfor
endfor
"""

# :tabnew whose old tab page cannot be left: the new one must be gone with its handle.
# nvim keeps that handle pointing at freed memory, so only rvim's answers are checked ("own").
LEAVING = r"""
for s:event in ['TabLeave', 'WinLeave', 'BufLeave']
  for s:act in ['tabclose', 'tabnext', 'close', 'only', 'enew', 'bwipeout!', 'split', 'throw "x"', 'tabonly', 'tabnew', 'quit', 'let t:left = 1']
    for s:cmd in ['tabnew', '0tabnew g', 'tab split', 'tab help', 'wincmd T', 'tabedit g']
      call Reset(3, 2)
      let g:left = 1
      let g:known = nvim_list_tabpages()
      exe 'autocmd Tp' s:event '* ++nested if g:left | let g:left = 0 |' s:act '| endif'
      let s:err = Try('silent ' .. s:cmd)
      autocmd! Tp
      call Log(printf('%s [%s] %s | %s | %s', s:event, s:act, s:cmd, s:err, Tabs()))
      let s:gone = filter(range(g:base + 1, g:base + 3), 'index(nvim_list_tabpages(), v:val) < 0')
      call Log('own ' .. string(filter(s:gone, 'nvim_tabpage_is_valid(v:val)')))
      let s:err = Try('silent tabnew')
      call Log(printf('  then %s %d %s', s:err, nvim_get_current_tabpage() - g:base, string(map(copy(g:known), 'nvim_tabpage_is_valid(v:val)'))))
    endfor
  endfor
endfor
"""

VARIABLES = r"""
lua << EOF
-- Lua values in t: tell when they are freed, and look at the tab page they were in.
function _G.Watched(name)
  local tab, proxy = vim.api.nvim_get_current_tabpage(), newproxy(true)
  getmetatable(proxy).__gc = function()
    local ok, got = pcall(vim.api.nvim_tabpage_get_var, tab, 'name')
    _G.freed = (_G.freed or '') .. name .. ':' .. tostring(ok and got) .. ' '
  end
  vim.t['fn_' .. name] = function() return proxy and name end
end
function _G.Freed()
  collectgarbage() collectgarbage()
  local freed = _G.freed or '' _G.freed = nil
  return freed
end
EOF
let g:holds = {
      \ 'scope': 't:', 'copy': 'copy(t:)', 'lambda': '{-> t:}', 'partial': 'function({-> self.name}, t:)', 'list': '[t:, t:]',
      \ 'item': 't:list', 'keys': 'keys(t:)', 'winvar': 'gettabvar(tabpagenr(), "")', 'cycle': 'extend(t:, {"me": t:})', 'none': '0',
      \ }
let g:uses = [
      \ 'type(g:held)', 'string(g:held)', 'len(g:held)', 'g:held()', 'g:held.name', 'g:held.via', 'g:held.list', 'extend(g:held, {"via": 1})',
      \ 'remove(g:held, "via")', 'islocked("g:held.name")', 'map(copy(g:held), "v:key")', 'luaeval("vim.g.held")',
      \ ]
for s:kind in sort(keys(g:holds))
  for s:close in ['tabclose', '1tabclose', 'tabonly', 'tabnext | -tabonly', 'bwipeout!', 'quit']
    call Reset(3, 2)
    let t:list = [1, [2]]
    let t:Fn = {-> t:name}
    call v:lua.Watched(s:kind)
    exe 'let g:held =' g:holds[s:kind]
    call garbagecollect(1)
    let s:err = Try(s:close)
    call garbagecollect(1)
    sleep 1m
    call Log(printf('%s %s | %s | %s | %s', s:kind, s:close, s:err, Tabs(), v:lua.Freed()))
    for s:use in g:uses
      call Log('  ' .. s:use .. ' = ' .. Try('let g:got = string(' .. s:use .. ')') .. ' ' .. get(g:, 'got', '-'))
      unlet! g:got
    endfor
    unlet g:held
    call garbagecollect(1)
    sleep 1m
    call Log('  freed ' .. v:lua.Freed())
  endfor
endfor
for s:expr in ['[t:, execute("tabclose")]', '[execute("tabclose"), t:]', 't:[execute("tabclose") .. "name"]', 'len(t:) + len(execute("tabclose"))',
      \ 'extend(t:, {"x": execute("tabclose")})', 'get(t:, execute("tabclose"), 3)',
      \ 't: is t:', 't: == copy(t:)', 'gettabvar(1, "") is t:', 'gettabvar(tabpagenr(), "") is t:']
  call Reset(3, 1)
  let s:err = Try('let g:got = string(' .. s:expr .. ')')
  call Log(printf('%s | %s | %s | %s', s:expr, s:err, get(g:, 'got', '-'), Tabs()))
  unlet! g:got
endfor
"""

DIFF = r"""
let g:texts = [
      \ ['one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten', 'last'],
      \ ['one', 'TWO', 'three', 'extra a', 'extra b', 'four', 'six', 'seven', 'eigth', 'nine', 'ten', 'last'],
      \ ['zero', 'one', 'two', 'thre', 'four', 'five', 'six', 'sevn now', 'eight', 'ten', 'last'],
      \ ['one', 'two  words', 'three', 'four', 'fiVe', 'six', 'nine', 'ten', 'more', 'last', 'end']]
func Open(count) abort
  for i in range(a:count)
    if i | rightbelow vnew | else | enew! | endif
    call setline(1, g:texts[i % 4])
    setlocal buftype=nofile
    exe 'file d' .. i .. '_' .. nvim_get_current_tabpage() .. '_' .. g:step
  endfor
  windo diffthis
  1wincmd w
endfunc
func Shown(win) abort
  " The first question about a line lines its block up ('diffopt' "linematch"): the answer of
  " diff_filler() is from after that, so do not ask before looking.
  let out = []
  for l in range(1, line('$', a:win) + 1)
    let row = win_execute(a:win, 'echon diff_filler(' .. l .. ') . ":" . join(map([1, 3, 5], "diff_hlID(' .. l .. ', v:val)"), ",")')
    call add(out, row)
  endfor
  return join(out)
endfunc
func State(what) abort
  let out = [a:what .. ' cur=' .. tabpagenr() .. '/' .. tabpagenr('$') .. ' updates=' .. g:updates]
  for win in range(1, winnr('$'))
    let id = win_getid(win)
    call add(out, '  ' .. win .. (getwinvar(win, '&diff') ? ' diff ' : ' plain ') .. line('.', id) .. ' '
          \ .. line('w0', id) .. ' ' .. foldclosed(1) .. ' [' .. Shown(id) .. '] '
          \ .. join(getbufline(winbufnr(win), 1, '$'), '|'))
  endfor
  call Log(join(out, "\n"))
endfunc
func Start(count, opt) abort
  let g:step += 1
  autocmd! Tp
  autocmd Tp DiffUpdated * let g:updates += 1
  set diffexpr= diffanchors= diffopt=internal,filler,closeoff,indent-heuristic,inline:char,linematch:40
  silent! tabnew
  silent! tabonly!
  silent! only!
  silent! %bwipeout!
  let g:updates = 0
  exe 'set diffopt+=' .. a:opt
  call Open(a:count)
endfunc
func Run(cmds) abort
  for cmd in a:cmds
    let err = Try(cmd)
    call State(cmd .. ' -> ' .. err)
  endfor
endfunc
let g:step = 0
for opt in ['filler', 'inline:none', 'inline:simple', 'inline:word', 'linematch:0', 'context:0', 'icase', 'iwhite', 'iwhiteall',
      \ 'algorithm:patience', 'algorithm:histogram']
  for count in [2, 3, 4]
    call Start(count, opt)
    call State(opt .. ' ' .. count)
  endfor
  call Run(['normal! ]c', 'normal! 2]c', 'normal! [c', 'wincmd w', 'normal! 9]c', 'normal! 99[c'])
endfor
" Copy changes, with and without a range, with two and more buffers, and undo it.
for cmds in [['2diffget', 'undo', '%diffget', 'undo', '%diffput', '1,3diffput', 'normal! 5Gdo', 'normal! dp'],
      \ ['4,6diffget', '$diffget', 'normal! Gdo', 'diffupdate', 'undo', '0diffget', '12diffget', '2,99diffget']]
  call Start(2, 'filler')
  call Run(cmds)
  call Start(2, 'filler')
  2wincmd w
  call Run(cmds)
endfor
call Start(3, 'filler')
let g:third = winbufnr(3)
call Run(['diffget', 'diffput', 'diffget ' .. g:third, '%diffget d1', '%diffput d2', 'diffget nosuch', 'diffget 999',
      \ '%diffput ' .. g:third, 'diffput d'])
wincmd w
setlocal nomodifiable
1wincmd w
call Run(['diffput d1', '3wincmd c', 'diffput', '%diffget'])
" Lines come and go in one buffer, also without an update between the changes.
call Start(3, 'filler')
call Run(['2,4delete', 'call append(1, ["n1", "n2"])', '%delete', 'undo', '5,9move 1', '1wincmd w | 1delete | $delete',
      \ 'call setline(3, "changed")', 'call append("$", range(3))', '3wincmd w | 4,8delete | 1wincmd w', 'undo'])
call Start(2, 'filler')
exe "normal! ggOnew\<Esc>jddp"
call State('no update between')
" Each tab page compares its own buffers; a buffer can be in several.
call Start(2, 'filler')
let g:first = [winbufnr(1), winbufnr(2)]
tabnew
call Open(3)
exe 'rightbelow vert sbuffer' g:first[0] '| diffthis'
call State('second tab page')
call Run(['1wincmd w | 2delete', '4wincmd w | 3delete', 'tabprevious', 'set diffopt-=filler', 'tabnext', 'set diffopt+=filler,icase',
      \ 'diffoff', 'tabprevious', 'diffupdate', 'diffupdate!', 'tabnext', 'diffoff!', 'windo diffthis'])
call Run(['exe "bwipeout!" g:first[0]', 'tabprevious', 'tabnext', 'tabclose!', 'diffthis', 'diffoff!'])
" Without the closed windows, with 'closeoff' and 'hiddenoff'.
for opt in ['filler', 'hiddenoff', 'followwrap']
  for cmd in ['close', 'hide', 'quit!', 'enew!', 'bdelete!', 'bunload!', 'only!', 'wincmd T', 'tab split', 'split', 'new', 'diffsplit d1']
    call Start(3, opt)
    call Run([cmd, 'diffupdate'])
    if tabpagenr('$') > 1 | call Run(['tabprevious', 'tabonly!']) | endif
  endfor
endfor
" At most eight buffers.
call Start(8, 'filler')
vnew
call Run(['diffthis', 'wincmd p | diffoff | wincmd p | diffthis', 'diffoff!'])
" An autocommand works on the windows while the blocks are updated.
for body in ['silent! tabnew', 'silent! bwipeout! d1', 'diffoff!', 'close!', 'call setline(2, "au")', 'diffupdate', 'set diffopt=internal']
  call Start(3, 'filler')
  exe 'autocmd Tp DiffUpdated * ++once ' .. body
  call Run(['diffupdate', '3delete', 'diffupdate'])
endfor
" 'diffexpr' runs while the diff is computed.
func Expr() abort
  let g:seen += [diff_hlID(2, 1) .. '.' .. diff_filler(3)]
  let one = readfile(v:fname_in)
  let two = readfile(v:fname_new)
  call writefile(one ==# two ? [] : g:mode ? ['2c2'] : ['@@ -2 +2,2 @@', '@@ -5,2 +6 @@'], v:fname_out)
endfunc
for g:mode in [0, 1]
  let g:seen = []
  call Start(2, 'filler')
  set diffexpr=Expr()
  call Run(['diffupdate', '2delete', 'diffupdate', 'normal! ]c'])
  call Log(string(g:seen))
endfor
" Anchors split the buffers in sections.
for anchors in ['3', '3,7', '1/four/,/nine/', '9,2', '/nowhere/', '99', 'x']
  call Start(3, 'anchor')
  call Run(['let &diffanchors = ' .. string(anchors), 'diffupdate', 'normal! ]c', '2wincmd w', 'setlocal diffanchors=2', '4delete',
        \ 'diffupdate', 'normal! 3]c'])
endfor
" The first question after an update is already about the block lined up by 'diffopt' "linematch".
for [name, cmd] in items({
      \ 'diffthis': '', 'diffupdate': 'redraw | diffupdate', 'edit': 'redraw | call setline(3, "changed")',
      \ 'delete': 'redraw | 2delete', 'append': 'redraw | call append(3, ["n1", "n2"])',
      \ 'undo': 'call setline(3, "changed") | redraw | silent undo', 'get': 'redraw | 2diffget',
      \ 'other window': 'redraw | 2wincmd w | 4delete | 1wincmd w', 'icase': 'redraw | set diffopt+=icase',
      \ 'filler': 'redraw | set diffopt-=filler | set diffopt+=filler', 'limit': 'redraw | set diffopt+=linematch:20',
      \ 'anchors': 'redraw | set diffanchors=4', 'off': 'redraw | diffoff | diffthis'})
  for win in range(1, 3)
    let out = []
    for l in range(1, 8)
      call Start(3, 'anchor')
      set diffanchors=3
      silent! exe cmd
      call add(out, win_execute(win_getid(win), 'echon diff_filler(' .. l .. ') .. "/" .. diff_filler(' .. l .. ') .. "/" .. diff_hlID(' .. l .. ', 1)'))
    endfor
    call Log('first question after ' .. name .. ' ' .. win .. ' ' .. join(out))
  endfor
endfor
for arg in ['[]', '{}', '"x"', '0', '-1', '99', '"$"', 'function("tr")']
  messages clear
  silent! exe 'let r = diff_filler(' .. arg .. ')'
  call Log('diff_filler(' .. arg .. ') ' .. string(filter(split(execute('messages'), "\n"), 'v:val =~# "^E"')))
endfor
" The command-line window sits in front of a diff.
call Start(2, 'filler')
exe "normal! 2Gq:idiffupdate\<CR>"
call State('command-line window')
exe "normal! q::call State('inside')\<CR>\<CR>"
call feedkeys("q::call State('in it')\<CR>:diffthis\<CR>:quit\<CR>", 'xt')
call State('command-line window left')
" Folds and scrolling follow the blocks.
call Start(2, 'context:1')
for win in [1, 2]
  exe win .. 'wincmd w'
  silent! %delete
  call setline(1, map(range(1, 200), {_, v -> v % 40 == win * 3 ? 'x' .. win : 'line ' .. v}))
endfor
for cmd in ['diffupdate', 'normal! 50Gzt', 'normal! ]c', "normal! 3\<C-E>", 'normal! Gzb', 'normal! 99[c', '20,60delete', 'normal! ]czo']
  call Try(cmd)
  redraw
  call Log(cmd .. ' ' .. string(map([1, 2], {_, w -> [line('w0', win_getid(w)), line('w$', win_getid(w)), line('.', win_getid(w))]}))
        \ .. string(map(range(1, line('$')), 'foldclosed(v:val)')))
endfor
"""

MOVE = r"""
func Windows() abort
  let out = []
  for t in range(1, tabpagenr('$'))
    let wins = map(gettabinfo(t)[0].windows, {_, w -> (w - g:wbase) .. nvim_win_get_config(w).relative[:0]
          \ .. '/' .. nvim_win_get_width(w) .. '*' .. nvim_win_get_height(w) .. '/' .. (winbufnr(w) - g:bbase)})
    call add(out, gettabvar(t, 'name', '?') .. '[' .. join(wins) .. ']@' .. (win_getid(tabpagewinnr(t), t) - g:wbase)
          \ .. substitute(string(winlayout(t)), '\v\d{4,}', '\=submatch(0) - g:wbase', 'g'))
  endfor
  return join(out) .. ' in ' .. tabpagenr() .. '.' .. (win_getid() - g:wbase) .. ' at ' .. fnamemodify(getcwd(), ':t')
endfunc
" Tab page a has one window, b two and a float, c three in a row and column; b is shown.
func Open() abort
  call Reset(1, 1)
  let t:name = 'a'
  let g:one = win_getid()
  tabnew b1
  let t:name = 'b'
  let g:two = win_getid()
  split b2
  let g:here = win_getid()
  let g:float = nvim_open_win(0, 0, {'relative': 'editor', 'row': 1, 'col': 1, 'width': 9, 'height': 3})
  tabnew c1
  let t:name = 'c'
  let g:three = win_getid()
  vsplit c2
  split c3
  let g:deep = win_getid()
  tabnext 2
  let g:wbase = g:one
  let g:bbase = winbufnr(g:one)
  let g:trace = []
endfunc
let g:start = getcwd()
func Move(event, body, cmd) abort
  call Open()
  let g:in = ''
  if !empty(a:event)
    exe 'autocmd Tp ' .. a:event .. ' * ++once ' .. a:body
  endif
  let err = Try(a:cmd)
  autocmd! Tp
  call Log(a:event .. ' ' .. a:body .. ' | ' .. a:cmd .. ' => ' .. err .. ' | ' .. Windows() .. ' | ' .. g:in)
  exe 'cd' fnameescape(g:start)
endfunc
"""

MOVES = MOVE + r"""
let s:targets = ['one', 'two', 'here', 'float', 'three', 'deep']
let s:cmds = []
for s:win in s:targets
  for s:to in s:targets
    for s:how in ["'split': 'left'", "'split': 'below'", "'vertical': v:true", "'relative': 'win', 'row': 1, 'col': 2, 'width': 7, 'height': 2"]
      call add(s:cmds, 'call nvim_win_set_config(g:' .. s:win .. ', {' .. s:how .. ", 'win': g:" .. s:to .. '})')
    endfor
  endfor
  for s:how in ["'split': 'above', 'win': -1", "'split': 'right', 'win': 0", "'external': v:true", "'relative': 'editor', 'row': 1, 'col': 2, 'width': 7, 'height': 2"]
    call add(s:cmds, 'call nvim_win_set_config(g:' .. s:win .. ', {' .. s:how .. '})')
  endfor
  for s:enter in [0, 1]
    call add(s:cmds, 'call nvim_open_win(0, ' .. s:enter .. ", {'split': 'left', 'win': g:" .. s:win .. '})')
    call add(s:cmds, 'call nvim_open_win(bufnr("c1"), ' .. s:enter .. ", {'vertical': v:true, 'win': g:" .. s:win .. '})')
    call add(s:cmds, 'call nvim_open_win(0, ' .. s:enter .. ", {'relative': 'win', 'win': g:" .. s:win .. ", 'row': 0, 'col': 0, 'width': 4, 'height': 2})")
  endfor
  call add(s:cmds, 'call nvim_set_current_win(g:' .. s:win .. ')')
  call add(s:cmds, 'call win_gotoid(g:' .. s:win .. ')')
  for s:body in ['let g:in = Windows()', 'close', 'tabclose', 'tabonly', 'tabnew', 'lcd /', 'tcd /', 'only!', 'wincmd p']
    call add(s:cmds, 'call win_execute(g:' .. s:win .. ', ' .. string(s:body) .. ')')
    call add(s:cmds, 'call luaeval("vim.api.nvim_win_call(_A[1], function() vim.cmd(_A[2]) end)", [g:' .. s:win .. ', ' .. string(s:body) .. '])')
  endfor
  call add(s:cmds, 'call luaeval("vim._with({win = _A}, function() vim.g[\"in\"] = vim.fn.Windows() end)", g:' .. s:win .. ')')
endfor
for s:enter in [0, 1]
  for s:opt in ['{}', "{'after': 0}", "{'after': 1}", "{'after': 9}"]
    call add(s:cmds, 'call nvim_open_tabpage(0, ' .. s:enter .. ', ' .. s:opt .. ')')
    call add(s:cmds, 'call nvim_open_tabpage(bufnr("c1"), ' .. s:enter .. ', ' .. s:opt .. ')')
  endfor
endfor
let s:events = ['', 'WinNew', 'WinEnter', 'WinLeave', 'TabNew', 'TabEnter', 'BufWinEnter']
let s:bodies = ['silent! tabclose', 'silent! close!', 'silent! only!', 'silent! tabonly!', 'silent! call nvim_win_close(g:three, 1)',
      \ 'silent! 3tabclose', 'silent! tabnew',
      "\ The new tab page gets the memory of the closed one, and nvim goes on with it.
      \ 'silent! 1tabclose | silent! tabnew', 'silent! 3tabclose | silent! $tabnew', 'silent! tabclose | silent! 0tabnew']
for s:event in s:events
  for s:body in empty(s:event) ? [''] : s:bodies
    for s:cmd in s:cmds
      if !empty(s:event) && s:cmd =~# 'win_execute\|nvim_win_call\|_with' | continue | endif
      if !Take() && !empty(s:event) | continue | endif
      call Move(s:event, s:body, s:cmd)
    endfor
  endfor
endfor
"""

# Always run, sample or not. rvim must free what an autocommand closed newest first, as nvim: the next
# window then takes the place of the right one, and tabpagewinnr(1, '#') finds it. The sample misses that.
# The first case of a pair closes the windows, the second one shows whose place was taken, so keep the
# pairs and their order: with the oldest freed first every second case differs.
CLOSED = REENTER + MOVE + r"""
let s:pairs = [
      \ ['tabclose', "normal! g\<Tab>", 3], ['tabclose', 'tabclose', 2],
      \ ['tabclose!', 'tabnext', 3], ['tabclose!', 'tabclose', 3],
      \ ['tabclose 1', 'wincmd T', 2], ['tabclose 1', 'call nvim_win_close(win_getid(1, tabpagenr("$")), v:true)', 3],
      \ ['tabclose $', 'tabnext', 3], ['tabclose $', 'tabfirst', 3],
      \ ['tabclose #', 'tabdo tabmove 0', 2], ['tabclose #', 'tab split', 3],
      \ ['bwipeout!', "normal! g\<Tab>", 3], ['bwipeout!', 'tabclose', 2],
      \ ['tabnew | tabprevious | tabclose', "normal! g\<Tab>", 3], ['tabnew | tabprevious | tabclose', 'tabclose', 2]]
for s:case in s:pairs
  if Take() | call call('Reenter', ['WinEnter'] + s:case) | endif
endfor
" Of the moves one for each event, with a tab page closed and one opened in its place where nvim allows it.
let s:moves = [
      \ ['WinNew', 'silent! 3tabclose | silent! $tabnew', "call nvim_open_win(0, 1, {'split': 'left', 'win': g:here})"],
      \ ['WinEnter', 'silent! 1tabclose | silent! tabnew', 'call nvim_set_current_win(g:deep)'],
      \ ['WinLeave', 'silent! tabclose | silent! 0tabnew', 'call win_gotoid(g:three)'],
      \ ['TabNew', 'silent! 3tabclose | silent! $tabnew', "call nvim_open_tabpage(0, 1, {'after': 1})"],
      \ ['TabEnter', 'silent! tabonly!', 'call nvim_set_current_win(g:one)'],
      \ ['BufWinEnter', 'silent! close!', "call nvim_open_win(bufnr(\"c1\"), 1, {'vertical': v:true, 'win': g:two})"]]
for s:case in s:moves
  if Take() | call call('Move', s:case) | endif
endfor
" An autocommand opens windows on a file that :vimgrep reads and that has no match: :vimgrep closes them again,
" also behind windows that show another buffer.
call writefile(['none'], 'nomatch') | call writefile(['needle'], 'match')
for s:how in ['belowright sbuffer', 'topleft sbuffer', 'split | belowright vertical sbuffer', 'tab sbuffer', 'buffer']
  call Reset(1, 1)
  exe "autocmd Tp BufReadPost nomatch ++once exe '" .. s:how .. "' bufnr('nomatch')"
  let s:err = Try('silent vimgrep /needle/j nomatch match')
  autocmd! Tp
  call Log(s:how .. ' => ' .. s:err .. ' | ' .. Tabs() .. ' | ' .. string(map(range(1, winnr('$')), 'bufname(winbufnr(v:val))'))
        \ .. bufexists('nomatch') .. ' ' .. len(getqflist()))
endfor
"""

# One buffer in windows of three tab pages. The editor walks over the windows of a buffer at each autocommand
# and each change of its text; here the autocommand opens, closes, moves or refills one of them.
SHOWN = r"""
let s:start = getcwd()
func Fold() abort
  let at = index(g:wins, win_getid())
  if get(g:folds, -1, -1) != at | call add(g:folds, at) | endif
  return v:lnum % 5 == 0 ? '>1' : 1
endfunc
func Layout(folds) abort
  call Reset(1, 1)
  let t:name = 'a'
  silent file text
  call setline(1, range(1, 40))
  let g:text = bufnr()
  let g:wins = [win_getid()]
  tabnew other
  let t:name = 'b'
  call setline(1, range(1, 9))
  let g:other = bufnr()
  let g:wins += [win_getid()]
  exe 'split | buffer' g:text
  let g:wins += [win_getid(), nvim_open_win(g:text, 0, {'relative': 'editor', 'row': 2, 'col': 2, 'width': 9, 'height': 3})]
  exe 'tab sbuffer' g:text
  let t:name = 'c'
  let g:wins += [win_getid()]
  tabnext 2
  let g:folds = []
  for i in [0, 2, 3, 4]
    call win_execute(g:wins[i], 'normal! ' .. (8 * i + 3) .. 'Gzt')
    if a:folds | call win_execute(g:wins[i], 'setlocal foldexpr=Fold() foldmethod=expr') | endif
  endfor
endfunc
func Views() abort
  let out = []
  for i in range(len(g:wins))
    let w = g:wins[i]
    let nr = winbufnr(w)
    call add(out, nr < 0 ? '-' : (nr == g:text ? 'x' : nr == g:other ? 'y' : 'z') .. join(getcurpos(w)[1:2], ',') .. '/' .. line('w0', w)
          \ .. '/' .. line('$', w) .. '/' .. join(win_id2tabwin(w), '.'))
  endfor
  let info = bufexists(g:text) ? map(getbufinfo(g:text)[0].windows, 'index(g:wins, v:val)') : []
  return join(out) .. ' shown=' .. string(info) .. ' folds=' .. string(g:folds) .. ' ' .. Tabs()
endfunc
let s:acts = ['close', 'only!', 'split', 'tabnew', 'wincmd T', 'tabclose 3', 'tabmove 0', 'silent %delete _', 'silent 10,$delete _',
      \ 'call deletebufline(g:text, 5, 30)', 'call win_execute(g:wins[2], "close")', 'call nvim_win_close(g:wins[4], 1)',
      \ 'call nvim_win_close(g:wins[3], 1)', "call nvim_win_set_config(g:wins[4], {'split': 'left', 'win': g:wins[1]})",
      \ "call nvim_win_set_config(g:wins[2], {'relative': 'editor', 'row': 1, 'col': 1, 'width': 9, 'height': 3})",
      \ 'call nvim_win_set_buf(g:wins[1], g:text)', 'call nvim_win_set_buf(g:wins[4], g:other)', 'exe "buffer" g:other', 'enew',
      \ 'call luaeval("vim.api.nvim_buf_call(_A, function() vim.cmd([[normal! ggdd]]) end)", g:other)', 'call getregion([g:other, 1, 1, 0], [g:other, 2, 1, 0])',
      \ 'exe "bwipeout!" g:text', 'exe "bdelete!" g:text', 'exe "bunload!" g:text']
let s:cmds = ['doautocmd User Walk', 'close', 'exe "buffer" g:other', 'edit third', 'tabnext', 'exe "bwipeout!" g:text', 'exe "bdelete!" g:text',
      \ 'call nvim_win_set_buf(g:wins[4], g:other)', 'call nvim_win_close(g:wins[0], 1)', 'exe "drop" fnameescape(bufname(g:other))']
for s:event in ['User', 'WinClosed', 'WinLeave', 'WinEnter', 'BufWinLeave', 'BufLeave', 'BufEnter', 'BufHidden']
  for s:act in s:acts
    for s:cmd in s:cmds
      if (s:event ==# 'User') != (s:cmd =~# 'User') || !Take() | continue | endif
      call Layout(0)
      exe 'autocmd Tp' s:event '* ++once ++nested call add(g:trace, Views()) | call add(g:trace, Try(' .. string(s:act) .. ')) | call add(g:trace, Views())'
      let s:err = Try('silent ' .. s:cmd)
      autocmd! Tp
      call Log(s:event .. ' [' .. s:act .. '] ' .. s:cmd .. ' | ' .. s:err .. ' | ' .. Views() .. ' | ' .. join(g:trace, ' ; '))
    endfor
  endfor
endfor
" Changes of the text move the cursor, the folds and the change list of each window, in the order of the tab pages.
for s:cmd in ['silent 3delete _', 'silent 20,$delete _', 'silent 2move 30', 'silent 30move 2', 'silent 1copy $', 'silent undo', 'silent edit!',
      \ 'call nvim_buf_set_lines(g:text, 1, 6, 0, ["new"])', 'call nvim_buf_set_lines(g:text, 0, 0, 0, ["a", "b"])', 'call nvim_buf_set_text(g:text, 2, 0, 9, 1, ["t", "u"])',
      \ 'call appendbufline(g:text, 1, ["a", "b"])', 'call deletebufline(g:text, 2, 20)', 'call setbufline(g:text, 5, "new")', 'normal! 5Gx20Gxg;g;',
      \ 'silent write! | setlocal autoread | call writefile(map(range(45), "string(v:val)"), "text") | silent checktime',
      \ 'silent %bwipeout!', 'silent file other', 'silent saveas! third | silent edit!']
  for s:folds in [0, 1]
    for s:from in [1, 2, 3]
      if !Take() | continue | endif
      call Layout(s:folds)
      exe 'tabnext' s:from
      let s:err = Try(s:cmd)
      redraw
      call Log(s:cmd .. ' folds=' .. s:folds .. ' from ' .. s:from .. ' | ' .. s:err .. ' | ' .. Views())
    endfor
  endfor
endfor
"""

PARTS = {
    "closed": CLOSED,
    "commands": COMMANDS,
    "reentrant": REENTRANT,
    "values": VALUES,
    "directories": DIRECTORIES,
    "leaving": LEAVING,
    "diff": DIFF,
    "variables": VARIABLES,
    "moves": MOVES,
    "shown": SHOWN,
}
SAMPLE = {"closed": "1", "commands": "8", "reentrant": "12", "values": "1", "directories": "1", "leaving": "1", "diff": "1", "variables": "1", "moves": "40", "shown": "8"}


def run(binary: Path, tmp: Path, tag: str, part: str) -> list[str]:
    work = tmp / f"{tag}-{part}"
    work.mkdir()
    home = tmp / f"{tag}-{part}-home"
    home.mkdir()
    probe = tmp / f"{tag}-{part}.vim"
    probe.write_text(COMMON + PARTS[part] + "\ncall Log('done')\nqall!\n", encoding="utf-8")
    out = tmp / f"{tag}-{part}.out"
    skip = "0"
    while skip:
        subprocess.run(
            [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
            env=editor_env(
                binary, home, PARITY_OUT=str(out), PARITY_SKIP=skip,
                PARITY_EVERY="1" if os.environ.get("TABPAGE_FULL") else SAMPLE[part],
            ),
            cwd=work, timeout=600 if os.environ.get("TABPAGE_FULL") else 60, check=False, stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        if not out.exists():
            return ["<no output>"]
        last = out.read_text(encoding="utf-8", errors="replace").rstrip().rsplit("\n", 1)[-1]
        skip = last.removeprefix("restart ") if last.startswith("restart ") else ""
    text = out.read_text(encoding="utf-8", errors="replace").replace(str(work), "DIR").replace(f"{tag}-{part}", "PROBE")
    # Function and list addresses differ between two editors.
    return re.sub(r"0x[0-9a-f]+", "0xADDR", text).splitlines()


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"tabpage_parity: missing binary {rvi}")
        return 1
    failed = 0
    with tempfile.TemporaryDirectory() as name, ThreadPoolExecutor(2) as pool:
        tmp = Path(name).resolve()
        for part in PARTS:
            oracle = pool.submit(run, ORACLE, tmp, "nvim", part)
            got = run(rvi, tmp, "rvim", part)
            want = oracle.result()
            own = [line for line in got if line.startswith("own ")]
            failed += any(line != "own []" for line in own)
            for line in sorted(set(own) - {"own []"}):
                print(f"  a tab page that was never opened has a valid handle: {line}")
            want, got = ([line for line in lines if not line.startswith("own ")] for lines in (want, got))
            if want[-1] != "done":
                print(f"tabpage_parity: oracle probe did not finish {part}: {want[-1]}")
                return 1

            why = "nvim reads freed memory there, in which glibc leaves something else each time"
            if len(want) != len(got) or os.environ.get("TABPAGE_FULL"):
                bad = [(w, g) for w, g in zip(want, got) if w != g]
            else:
                bad = [(want[row], got[row]) for row in wrong_rows(f"tabpage_parity {part}", want, got, why, None)]
            for w, g in bad[:10]:
                print(f"  nvim: {w}\n  rvim: {g}")
            if len(want) != len(got):
                print(f"  {len(got)} of {len(want)} lines; last: {got[-1]}")
            print(f"tabpage_parity {part}: {len(want) - len(bad)}/{len(want)} match")
            failed += bool(bad) or len(want) != len(got)
    return int(failed != 0)


if __name__ == "__main__":
    sys.exit(main())
