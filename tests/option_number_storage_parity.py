#!/usr/bin/env python3
"""Number options behave as in nvim 0.12.6 through every way to set and read them.

The global values live in typed `option_values::NumberOption` statics that the options
table, the buffer-option copies and all readers share. The probe walks every number option
through :set and its operators, :setlocal, :setglobal, the expression and API forms with
values in and out of range, OptionSet, 'paste', modelines, the sandbox, :mksession and
:mkexrc, then checks readers that act on a value.

Usage: option_number_storage_parity.py [path/to/rvi]
"""
import sys

from option_storage_probe import main

PROBE = r"""
let g:opts = luaeval('(function() local r = {} for k, v in pairs(vim.api.nvim_get_all_options_info()) do if v.type == "number" then r[#r + 1] = k end end table.sort(r) return r end)()')
call Log('options ' .. string(g:opts))
new
call setline(1, ['one', 'two'])

augroup parity
  autocmd OptionSet * let g:ev += [join([expand('<amatch>'), string(v:option_old), string(v:option_new), string(v:option_oldlocal), string(v:option_oldglobal), v:option_command, v:option_type], ' ')]
augroup END

" 'verbose' logs and 'writedelay' sleeps in proportion to the value
let s:slow = {'verbose': 1, 'writedelay': 1}
" small values of these stop the probe itself (E132, E363); 'depth' and 'modeline' below set them
for s:o in ['maxfuncdepth', 'maxmempattern']
  for s:c in ['=100', '=1000', '+=5', '-=3', '^=2', '=x', '=', '?', '&']
    call Log('  ' .. s:o .. s:c .. ' -> ' .. Try('set ' .. s:o .. s:c) .. ' ' .. Vals(s:o))
  endfor
  for s:x in ['vim.api.nvim_set_option_value("' .. s:o .. '", 300, {})', 'vim.o.' .. s:o, 'vim.bo.' .. s:o, 'vim.api.nvim_get_option_value("' .. s:o .. '", {scope="local"})']
    call Log('  ' .. s:x .. ' -> ' .. Lua(s:x) .. ' ' .. Vals(s:o))
  endfor
  exe 'set ' .. s:o .. '&'
endfor
for s:o in filter(copy(g:opts), 'v:val !~ "^max\\(funcdepth\\|mempattern\\)$"')
  let g:ev = []
  let s:info = luaeval('vim.api.nvim_get_option_info2(_A, {})', s:o)
  call Log(s:o .. ' ' .. string([s:info.default, s:info.scope, s:info.global_local]) .. ' ' .. Vals(s:o))
  let s:cmds = ['set %s=0', 'set %s=1', 'set %s=-1', 'set %s=-2', 'set %s&', 'set %s+=1', 'set %s-=1', 'set %s^=2', 'set %s?', 'set %s&vim',
        \ 'set %s=', 'set %s=x', 'set %s=1x', 'set %s=0x1', 'set %s=01', 'set %s=1 nosuch', 'set no%s', 'set inv%s', 'set %s!', 'set %s=-', 'set %s=0o1',
        \ 'setlocal %s=1', 'setglobal %s=0', 'setlocal %s?', 'setglobal %s?', 'setlocal %s<', 'setglobal %s&', 'setlocal %s&', 'set %s<',
        \ 'let &%s = 1', 'let &%s = -1', 'let &l:%s = 0', 'let &g:%s = 1', 'let &%s = "1"', 'let &%s = "x"', 'let &%s = v:true', 'let &%s = v:null',
        \ 'let &%s = 1.5', 'let &%s = []', 'let &%s += 1', 'let &%s -= 1', 'let &%s *= 2', 'let &%s .= 1', 'sandbox set %s=1']
  if !has_key(s:slow, s:o)
    let s:cmds += ['set %s=7', 'set %s=12', 'set %s+=5', 'set %s-=3', 'set %s^=2', 'set %s=100', 'set %s=101', 'set %s=1000', 'set %s=10001', 'set %s=0x10', 'set %s=010', 'set %s=-0x3',
          \ 'set %s=2147483647', 'set %s=2147483648', 'set %s=-2147483649', 'set %s=9223372036854775807', 'set %s=9223372036854775808', 'set %s+=9223372036854775807', 'set %s&',
          \ 'let &%s = 50', 'let &%s = 4294967296', 'let &g:%s = 33']
  endif
  if s:o =~ '^win\%(height\|width\)$'
    " INT_MAX plus the window border overflows C's int
    call filter(s:cmds, 'v:val !~ "=2147483647"')
  endif
  for s:cmd in s:cmds
    let s:c = substitute(s:cmd, '%s', s:o, '')
    call Log('  ' .. s:c .. ' -> ' .. Try(s:c) .. ' ' .. Vals(s:o))
  endfor
  exe 'silent! set ' .. s:o .. '&'
  for s:e in ['vim.api.nvim_set_option_value("%s", 1, {})', 'vim.api.nvim_set_option_value("%s", 0, {scope="local"})',
        \ 'vim.api.nvim_set_option_value("%s", 2, {scope="global"})', 'vim.api.nvim_set_option_value("%s", true, {})',
        \ 'vim.api.nvim_set_option_value("%s", "1", {})', 'vim.api.nvim_set_option_value("%s", 1.5, {})', 'vim.api.nvim_set_option_value("%s", -1, {})',
        \ 'vim.api.nvim_set_option_value("%s", 1, {buf=0})', 'vim.api.nvim_set_option_value("%s", 1, {win=0})',
        \ 'vim.api.nvim_get_option_value("%s", {})', 'vim.api.nvim_get_option_value("%s", {scope="local"})',
        \ 'vim.api.nvim_get_option_value("%s", {scope="global"})', 'vim.api.nvim_get_option_value("%s", {buf=0})',
        \ 'vim.api.nvim_get_option_value("%s", {win=0})', 'vim.api.nvim_get_option_value("%s", {filetype="c"})',
        \ 'vim.o.%s', 'vim.go.%s', 'vim.bo.%s', 'vim.wo.%s', 'vim.opt.%s:get()', 'vim.opt_global.%s:get()',
        \ '(pcall(function() vim.o.%s = 1 end))', '(pcall(function() vim.go.%s = 0 end))', '(select(2, pcall(function() vim.o.%s = "a" end)))',
        \ '(pcall(function() vim.bo.%s = 1 end))', '(pcall(function() vim.wo.%s = 1 end))',
        \ '(pcall(function() vim.opt.%s = vim.opt.%s + 1 end))', '(pcall(function() vim.opt.%s = vim.opt.%s - 1 end))',
        \ '(pcall(function() vim.opt_local.%s = nil end))', '(function() local i = vim.api.nvim_get_option_info2("%s", {}) i.last_set_sid = nil return vim.inspect(i) end)()']
    let s:x = substitute(s:e, '%s', s:o, 'g')
    let s:r = substitute(Lua(s:x), 'table: 0x\x*', 'table', 'g')
    call Log('  ' .. s:x .. ' -> ' .. s:r .. ' ' .. Vals(s:o))
  endfor
  exe 'silent! set ' .. s:o .. '&'
  let g:out += map(g:ev, '"  ev " .. v:val')
endfor
autocmd! parity
only!

" a new buffer copies the global values
let s:bufopts = filter(copy(g:opts), 'luaeval("vim.api.nvim_get_option_info2(_A, {}).scope", v:val) == "buf"')
for s:v in [3, 1]
  for s:o in s:bufopts
    call Try('let &g:' .. s:o .. ' = ' .. s:v)
  endfor
  new
  call Log('new buffer ' .. s:v .. ' ' .. string(map(copy(s:bufopts), 'v:val .. "=" .. eval("&l:" .. v:val)')))
  bwipe!
  for s:o in s:bufopts
    call Try('set ' .. s:o .. '&')
  endfor
endfor

" 'paste' saves and restores these
let s:pasted = ['softtabstop', 'textwidth', 'wrapmargin']
for s:v in [0, 6]
  for s:o in s:pasted
    exe 'let &' .. s:o .. ' = ' .. s:v
  endfor
  for s:step in ['set paste', 'set sts=2 tw=9 wm=1', 'set nopaste', 'set paste!', 'set invpaste']
    call Try(s:step)
    call Log('paste ' .. s:v .. ' ' .. s:step .. ' ' .. string(map(copy(s:pasted), 'v:val .. "=" .. Vals(v:val)')))
  endfor
endfor
set sts& tw& wm&

" key names, and values that depend on each other
for s:c in ['wc=<Tab>', 'wc=^I', 'wc=9', 'wc=<C-E>', 'wc=<F5>', 'wc=a', 'wc=ab', 'wcm=<C-Z>', 'wcm=26', 'wcm=<nosuch>', 'wc+=1', 'wc=']
  call Log('key ' .. s:c .. ' ' .. Try('set ' .. s:c) .. Try('set wc? wcm?') .. Vals('wildchar') .. Vals('wildcharm'))
endfor
set wc& wcm&
for s:c in ['wh=5 wmh=6', 'wh=20 wmh=6', 'wh=3', 'wmh=0 wh=0', 'wiw=5 wmw=6', 'wiw=30 wmw=6', 'wiw=3', 'wmw=0 wiw=0', 'hh=-1', 'hh=0', 'lines=1', 'lines=5', 'columns=11', 'columns=50',
      \ 'ch=0', 'ch=30', 'ch=2 ls=0', 'ls=3', 'ls=4', 'stal=2', 'stal=3', 'window=0', 'window=1', 'window=200', 'so=999', 'siso=999', 'sj=-50', 'sj=-101', 'sj=200',
      \ 'lines& columns& wh& wmh& wiw& wmw& ch& ls& stal& window& so& siso& sj& hh&']
  call Log('size ' .. s:c .. ' ' .. Try('set ' .. s:c) .. string(map(['lines', 'columns', 'wh', 'wmh', 'wiw', 'wmw', 'ch', 'ls', 'stal', 'window', 'so', 'siso', 'sj', 'hh', 'scroll'], 'eval("&" .. v:val)')))
endfor

" readers
for [s:wh, s:wmh, s:wiw, s:wmw] in [[1, 1, 20, 1], [12, 3, 50, 8], [5, 0, 1, 0]]
  let [&wmh, &wmw] = [0, 0]
  let [&wh, &wiw, &wmh, &wmw] = [s:wh, s:wiw, s:wmh, s:wmw]
  for s:ls in [0, 1, 2, 3]
    for s:stal in [0, 1, 2]
      let [&ls, &stal, &ch] = [s:ls, s:stal, s:ls]
      split | split | vsplit
      call Log('layout ' .. string([s:wh, s:wiw, s:ls, s:stal, map(range(1, winnr('$')), '[winheight(v:val), winwidth(v:val), win_screenpos(v:val)]')]))
      resize 1 | vertical resize 1
      wincmd p
      call Log('  ' .. string(map(range(1, winnr('$')), '[winheight(v:val), winwidth(v:val)]')))
      only!
    endfor
  endfor
endfor
set wh& wmh& wiw& wmw& ls& stal& ch&
call setline(1, map(range(1, 200), '"line " .. v:val .. " " .. repeat("x", v:val)'))
set nowrap
for s:so in [0, 3, 999]
  for s:sj in [1, 5, -50]
    let [&so, &sj, &siso, &ss, &window] = [s:so, s:sj, s:so, s:sj < 0 ? 0 : s:sj, 10 + s:sj]
    for s:keys in ['1G', '30G', '60G', 'zt', 'zb', "\<C-F>", "\<C-B>", "\<C-D>", '180G$', '0', 'M', 'H', 'L', '100|', 'zs', 'ze']
      exe 'normal! ' .. s:keys
      redraw
      call Log('view ' .. string([s:so, s:sj, strtrans(s:keys), line('w0'), line('.'), winsaveview().leftcol]))
    endfor
  endfor
endfor
set so& sj& siso& ss& window& wrap&
silent %delete _
for s:n in [0, 1, 3, 200]
  let &report = s:n
  call setline(1, ['a', 'a', 'a', 'a'])
  call Log('report ' .. s:n .. ' ' .. Try('%s/a/b/') .. Try('2,4delete') .. Try('undo') .. Try('%yank') .. Try('1,2>') .. Try('1,3move $'))
endfor
set report&
for s:n in [0, 2, 5]
  let &history = s:n
  for s:i in range(6)
    call histadd(':', 'cmd' .. s:i)
  endfor
  call Log('history ' .. s:n .. ' ' .. histnr(':') .. ' ' .. string(map(range(1, 6), 'histget(":", -v:val)')))
endfor
set history&
for s:n in [-1, 0, 1, 3]
  let &undolevels = s:n
  enew!
  for s:i in range(6)
    exe "normal! a" .. s:i .. "\<C-G>u"
    let &undolevels = s:n
  endfor
  call Log('undolevels ' .. s:n .. ' ' .. Try('undo') .. Try('undo') .. Try('undo') .. Try('undo') .. getline(1) .. undotree().seq_cur)
endfor
set undolevels&
enew!
func Deep(n)
  return a:n == 0 ? 0 : 1 + Deep(a:n - 1)
endfunc
map Q0 Q1
for s:i in range(1, 30)
  exe 'map Q' .. s:i .. ' Q' .. (s:i + 1) .. 'x'
endfor
for s:n in [10, 20, 40]
  let [&maxfuncdepth, &maxmapdepth] = [s:n, s:n]
  call Log('depth ' .. s:n .. ' ' .. Eval('Deep(8)') .. ' ' .. Eval('Deep(25)')->matchstr('E\d\+.*\|^\d\+$') .. ' ' .. Try('normal Q0')->matchstr('E\d\+.*\|ok'))
endfor
set maxfuncdepth& maxmapdepth&
for s:n in [1, 2, 9]
  let &chistory = s:n
  let &lhistory = s:n
  for s:i in range(4)
    call setqflist([], ' ', #{title: 'q' .. s:i})
    call setloclist(0, [], ' ', #{title: 'l' .. s:i})
  endfor
  call Log('chistory ' .. s:n .. ' ' .. Try('chistory') .. Try('lhistory') .. Try('colder') .. Try('lolder'))
endfor
set chistory& lhistory&
for s:n in [0, 1, 3]
  let &tabpagemax = s:n
  call Log('tabpagemax ' .. s:n .. ' ' .. Try('tab ball') .. tabpagenr('$'))
  silent! tabonly!
endfor
set tabpagemax&
call writefile(['fooba' .. "\t" .. 'f.txt' .. "\t" .. '1', 'fooxx' .. "\t" .. 'f.txt' .. "\t" .. '1'], 'tags')
for s:n in [0, 3, 4, 20]
  let &taglength = s:n
  call Log('taglength ' .. s:n .. ' ' .. string(map(['fooba', 'foob', 'fooxyz', 'foo'], 'map(taglist("^" .. v:val .. "$"), "v:val.name")')) .. Try('tag fooxyz'))
  silent! enew!
endfor
set taglength&
for s:n in [0, 1, 2, 3]
  let &regexpengine = s:n
  call setline(1, 'abcabc')
  call Log('regexpengine ' .. s:n .. ' ' .. Try('echo matchstr("abcabc", "\\(abc\\)\\1")') .. Try('%s/\(abc\)\1/<&>/') .. getline(1))
endfor
set regexpengine&
call writefile(['a', 'vim: set ts=3 tw=5 so=2 ul=7:', 'b', 'vim: set sts=2 history=5 updatetime=9:'], 'm1.txt')
call writefile(['vim: set verbose=1 modelines=2:', 'b', 'c', 'vim: set sw=-1:'], 'm2.txt')
call writefile(['vim: set maxmempattern=1 undoreload=5 lines=9 sw=6:'], 'm3.txt')
set modeline
for s:n in [0, 1, 2, 5]
  for s:f in ['m1.txt', 'm2.txt', 'm3.txt']
    let &modelines = s:n
    call Log('modeline ' .. s:n .. s:f .. ' ' .. Try('edit! ' .. s:f)->substitute('\S*m\d', 'm', 'g') .. string([&ts, &tw, &so, &l:ul, &sts, &sw, &history, &ut, &verbose, &mls, &mmp, &ur, &lines])
          \ .. Try('verbose set ts? sw? sts?')->substitute('\S*/', '', 'g'))
    silent! bwipe! | set history& updatetime& verbose& maxmempattern& undoreload& lines& scrolloff&
  endfor
endfor
set modelines& modeline&
for s:n in [-1, 0, 2]
  let &foldlevelstart = s:n
  edit! m1.txt
  call Log('foldlevelstart ' .. s:n .. ' ' .. &foldlevel)
  bwipe!
endfor
set foldlevelstart&
for s:n in [0, 1, 2, 9]
  let &verbose = s:n
  let s:msg = execute('silent! edit! m1.txt | let g:x = 1 | set tw=4')
  let s:seen = [&verbose, s:msg =~# 'autocommand', execute('echo &verbose'), execute('3verbose echo &verbose'), execute('0verbose echo &verbose'), execute('verbose echo &verbose')]
  set verbose=0
  call Log('verbose ' .. s:n .. ' ' .. string(s:seen))
  silent! bwipe!
endfor
for s:n in [1, 7, 30]
  let [&previewheight, &helpheight, &cmdwinheight] = [s:n, s:n, s:n]
  call Log('pedit ' .. s:n .. ' ' .. Try('pedit m1.txt') .. string(map(range(1, winnr('$')), 'winheight(v:val)')))
  pclose
  silent! help
  call Log('help ' .. string(map(range(1, winnr('$')), 'winheight(v:val)')))
  silent! helpclose
  only!
  let g:cw = 0
  autocmd CmdwinEnter * ++once let g:cw = winheight(0) | quit
  call feedkeys("q:", 'xt')
  call Log('cmdwin ' .. g:cw)
endfor
set previewheight& helpheight& cmdwinheight&
for [s:ts, s:sw, s:sts, s:tw, s:wm] in [[8, 8, 0, 0, 0], [4, 2, 3, 10, 0], [3, 0, -1, 0, 60], [5, 4, 8, 7, 3]]
  enew!
  let [&ts, &sw, &sts, &tw, &wm] = [s:ts, s:sw, s:sts, s:tw, s:wm]
  exe "normal! ia\<Tab>b\<Tab>cc\<BS>\<BS> word word word word\<Esc>>>o\<C-T>x\<C-T>\<C-D>\<Esc>"
  call Log('indent ' .. string([s:ts, s:sw, s:sts, s:tw, s:wm, getline(1, '$'), virtcol('$'), shiftwidth(), indent(1)]))
endfor
set ts& sw& sts& tw& wm&

" written back by :mksession, :mkview and :mkexrc
for s:v in [1, 2]
  for s:o in g:opts
    if index(['verbose', 'writedelay', 'modelines', 'lines', 'columns', 'maxfuncdepth', 'maxmempattern'], s:o) < 0
      call Try('let &' .. s:o .. ' = ' .. s:v)
    endif
  endfor
  set sessionoptions=options,localoptions viewoptions=options
  for s:c in ['mksession! s.vim', 'mkview! s.vim', 'mkexrc! s.vim', 'mkvimrc! s.vim']
    call Log(s:c .. ' ' .. Try(s:c))
    let g:out += filter(readfile('s.vim'), 'v:val =~ "^set\\%(local\\)\\= \\a*=-\\=\\%(\\d\\|<\\)"')
  endfor
endfor
"""

if __name__ == "__main__":
    sys.exit(main("option_number_storage_parity", PROBE))
