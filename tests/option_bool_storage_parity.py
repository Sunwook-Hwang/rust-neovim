#!/usr/bin/env python3
"""Boolean options behave as in nvim 0.12.6 through every way to set and read them.

The global values live in typed `option_values::BoolOption` statics that the options
table, the buffer-option copies, the undo slots and all readers share. The probe walks
every boolean option through :set, :setlocal, :setglobal, the expression and API forms,
OptionSet, 'paste', :mksession and :mkexrc, then checks readers that act on a value.

Usage: option_bool_storage_parity.py [path/to/rvi]
"""
import sys

from option_storage_probe import main

PROBE = r"""
let g:opts = luaeval('(function() local r = {} for k, v in pairs(vim.api.nvim_get_all_options_info()) do if v.type == "boolean" then r[#r + 1] = k end end table.sort(r) return r end)()')
call Log('options ' .. string(g:opts))
new
call setline(1, ['one', 'two'])

augroup parity
  autocmd OptionSet * let g:ev += [join([expand('<amatch>'), string(v:option_old), string(v:option_new), string(v:option_oldlocal), string(v:option_oldglobal), v:option_command, v:option_type], ' ')]
augroup END

for s:o in g:opts
  let g:ev = []
  let s:info = luaeval('vim.api.nvim_get_option_info2(_A, {})', s:o)
  call Log(s:o .. ' ' .. string([s:info.default, s:info.scope, s:info.global_local]) .. ' ' .. Vals(s:o))
  for s:cmd in ['set no%s', 'set %s', 'set %s!', 'set inv%s', 'setlocal %s', 'setlocal no%s', 'setlocal %s!',
        \ 'setglobal no%s', 'setglobal %s', 'setglobal inv%s', 'setlocal %s<', 'set %s?', 'setlocal %s?',
        \ 'setglobal %s?', 'set %s&', 'set %s&vim', 'let &%s = 1', 'let &%s = 0', 'let &l:%s = 1', 'let &g:%s = 0',
        \ 'let &%s = 5', 'let &%s = "x"', 'let &%s = v:true', 'let &%s = v:null',
        \ 'set %s=1', 'set %s+=1', 'set no%s=1', 'set inv%s?', 'set no%s&']
    let s:c = substitute(s:cmd, '%s', s:o, '')
    call Log('  ' .. s:c .. ' -> ' .. Try(s:c) .. ' ' .. Vals(s:o))
  endfor
  for s:e in ['vim.api.nvim_set_option_value("%s", true, {})', 'vim.api.nvim_set_option_value("%s", false, {scope="local"})',
        \ 'vim.api.nvim_set_option_value("%s", false, {scope="global"})', 'vim.api.nvim_set_option_value("%s", 1, {})',
        \ 'vim.api.nvim_set_option_value("%s", true, {buf=0})', 'vim.api.nvim_set_option_value("%s", false, {win=0})',
        \ 'vim.api.nvim_get_option_value("%s", {})', 'vim.api.nvim_get_option_value("%s", {scope="local"})',
        \ 'vim.api.nvim_get_option_value("%s", {scope="global"})', 'vim.api.nvim_get_option_value("%s", {buf=0})',
        \ 'vim.api.nvim_get_option_value("%s", {win=0})', 'vim.api.nvim_get_option_value("%s", {filetype="c"})',
        \ 'vim.o.%s', 'vim.go.%s', 'vim.bo.%s', 'vim.wo.%s', 'vim.opt.%s:get()', 'vim.opt_global.%s:get()',
        \ '(pcall(function() vim.o.%s = true end))', '(pcall(function() vim.go.%s = false end))',
        \ '(pcall(function() vim.bo.%s = true end))', '(pcall(function() vim.wo.%s = true end))']
    let s:x = substitute(s:e, '%s', s:o, '')
    let s:r = substitute(Lua(s:x), 'table: 0x\x*', 'table', 'g')
    call Log('  ' .. s:x .. ' -> ' .. s:r .. ' ' .. Vals(s:o))
  endfor
  exe 'silent! set ' .. s:o .. '&'
  let g:out += map(g:ev, '"  ev " .. v:val')
endfor

" a new buffer copies the global values
let s:bufopts = filter(copy(g:opts), 'luaeval("vim.api.nvim_get_option_info2(_A, {}).scope", v:val) == "buf"')
for s:v in [1, 0]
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
let s:pasted = ['autoindent', 'expandtab', 'ruler', 'showmatch', 'smarttab', 'revins']
for s:v in [1, 0]
  for s:o in s:pasted
    exe 'let &' .. s:o .. ' = ' .. s:v
  endfor
  for s:step in ['set paste', 'set expandtab smarttab', 'set nopaste', 'set paste!', 'set invpaste']
    call Try(s:step)
    call Log('paste ' .. s:v .. ' ' .. s:step .. ' ' .. string(map(copy(s:pasted), 'v:val .. "=" .. Vals(v:val)')))
  endfor
endfor
for s:o in s:pasted
  exe 'set ' .. s:o .. '&'
endfor
set binary
call Log('binary ' .. Vals('expandtab') .. ' ' .. Vals('modeline'))
set nobinary
call Log('nobinary ' .. Vals('expandtab') .. ' ' .. Vals('modeline'))

" readers
for [s:a, s:b] in [['langremap', 'langnoremap'], ['langnoremap', 'langremap']]
  for s:v in ['', 'no']
    exe 'set ' .. s:v .. s:a
    call Log('pair ' .. s:v .. s:a .. ' ' .. Vals(s:a) .. ' ' .. Vals(s:b))
  endfor
endfor
set langremap& langnoremap&
call setline(1, ['Foo foo FOO', '  a.', 'b'])
for s:ic in [0, 1]
  for s:scs in [0, 1]
    let [&ignorecase, &smartcase] = [s:ic, s:scs]
    call Log('case ' .. s:ic .. s:scs .. ' ' .. string(map(['foo', 'Foo', '\Cfoo', '\cFOO'],
          \ '[execute("1s/" .. v:val .. "//gne"), searchcount(#{pattern: v:val}).total]')) .. (('a' == 'A') ? ' eq' : ' ne'))
  endfor
endfor
set ignorecase& smartcase&
for s:js in [0, 1]
  let &joinspaces = s:js
  call setline(1, ['Foo foo FOO', '  a.', 'b'])
  2join
  call Log('join ' .. string(getline(1, '$')))
endfor
set joinspaces&
for s:sr in [0, 1]
  let &shiftround = s:sr
  setlocal sw=4 et
  call setline(1, '      x')
  1>
  call Log('shiftround ' .. string(getline(1)))
endfor
set shiftround& sw& et&
for s:sol in [0, 1]
  let &startofline = s:sol
  call setline(1, ['    abc', '    def'])
  call cursor(1, 6)
  normal! G
  call Log('startofline ' .. string(getpos('.')))
endfor
set startofline&
for s:gd in [0, 1]
  let &gdefault = s:gd
  call setline(1, 'aaa')
  1s/a/b/
  call Log('gdefault ' .. getline(1))
endfor
set gdefault&
for s:mg in [0, 1]
  let &magic = s:mg
  call setline(1, ['a.c', 'abc'])
  call Log('magic ' .. execute('%s/a.c//gne'))
endfor
set magic&
for s:ea in [0, 1]
  for s:sb in [0, 1]
    let [&equalalways, &splitbelow, &splitright] = [s:ea, s:sb, s:sb]
    only!
    split | split | vsplit
    call Log('split ' .. s:ea .. s:sb .. ' ' .. string(map(range(1, winnr('$')), '[winheight(v:val), winwidth(v:val), win_screenpos(v:val)]')) .. winnr())
  endfor
endfor
set equalalways& splitbelow& splitright&
only!
for s:aw in ['write', 'nowrite', 'hidden', 'nohidden', 'fsync', 'nofsync', 'backup nowritebackup', 'nobackup writebackup', 'writeany', 'nowriteany', 'warn']
  exe 'set ' .. s:aw
  call setline(1, 'x' .. s:aw)
  call Log('file ' .. s:aw .. ' ' .. substitute(Try('write! f.txt'), '\d\+[LB]', 'N', 'g') .. ' ' .. Try('edit f.txt') .. ' ' .. string(sort(readdir('.'))))
  set write
  silent! enew! | silent! %bwipe!
endfor
set hidden& fsync& backup& writebackup& writeany& warn&
for s:wic in [0, 1]
  let &wildignorecase = s:wic
  let &fileignorecase = s:wic
  call Log('wic ' .. string([glob('F.TX*'), getcompletion('F.T', 'file'), fnamemodify('F.TXT', ':t') == 'f.txt', bufexists('F.TXT')]))
endfor
set wildignorecase& fileignorecase&

" 'wrapscan', 'ignorecase', 'smartcase' and 'lazyredraw' are switched for one command and put back
func Kept()
  return '[' .. join(map(['wrapscan', 'ignorecase', 'smartcase', 'lazyredraw', 'more'], 'eval("&" .. v:val)'), '') .. ']'
endfunc
call writefile(['Foobar' .. "\t" .. 'f.txt' .. "\t" .. '1', 'foobaz' .. "\t" .. 'f.txt' .. "\t" .. '1'], 'tags')
for s:ws in [0, 1]
  for s:ic in [0, 1]
    for s:scs in [0, 1]
      let [&wrapscan, &ignorecase, &smartcase, &infercase, &lazyredraw, &more] = [s:ws, s:ic, s:scs, s:ic, s:ws, s:scs]
      let s:tag = 'saved ' .. s:ws .. s:ic .. s:scs .. ' '
      call setline(1, ['foo one "a b" (x (y) z)', 'Foo two', 'foo three', 'Football', 'x'])
      for s:f in ['', 'w', 'W', 'b', 'bW', 'wn', 'zz']
        call cursor(3, 2)
        call Log(s:tag .. 'search ' .. s:f .. ' ' .. Try('echo search("Foo", ' .. string(s:f) .. ')') .. string(getpos('.')) .. Kept())
      endfor
      call cursor(1, 20)
      call Log(s:tag .. 'pair ' .. string([searchpair('(', '', ')', 'bW'), getpos('.'), searchpairpos('(', '', ')', 'rm')]) .. Kept())
      for s:keys in ['/two' .. "\<CR>", '?three' .. "\<CR>", 'n', 'N', '*', '#', 'g*', 'dgn', 'cgNq' .. "\<Esc>", 'di"', 'das', 'dip',
            \ "ofo\<C-N>\<Esc>", "ofo\<C-P>\<C-P>\<Esc>", "oFO\<C-X>\<C-N>\<Esc>", "ofoo\<C-X>\<C-L>\<Esc>", "oFoo\<C-X>\<C-]>\<Esc>", "ofoo\<C-X>\<C-]>\<Esc>"]
        call setline(1, ['foo one "a b" (x (y) z)', 'Foo two', 'foo three', 'Football', 'x'])
        call cursor(1, 10)
        call Log(s:tag .. strtrans(s:keys) .. ' ' .. Try('normal ' .. s:keys) .. string(getpos('.')) .. string(getline(1, '$')) .. Kept())
        silent %delete _
      endfor
      call Log(s:tag .. 'redraw ' .. Try('redraw') .. Try('redraw!') .. Try('redrawstatus!') .. Try('redrawtabline') .. Kept())
    endfor
  endfor
endfor
set wrapscan& ignorecase& smartcase& infercase& lazyredraw& more&
call delete('tags')

" written back by :mksession, :mkview and :mkexrc
for s:v in [1, 0]
  for s:o in g:opts
    if s:o !=# 'paste'
      call Try('let &' .. s:o .. ' = ' .. s:v)
    endif
  endfor
  set modifiable write noautochdir nocompatible
  set sessionoptions=options,localoptions viewoptions=options
  for s:c in ['mksession! s.vim', 'mkview! s.vim', 'mkexrc! s.vim', 'mkvimrc! s.vim']
    call Log(s:c .. ' ' .. Try(s:c))
    let g:out += filter(readfile('s.vim'), 'v:val =~ "^set\\%(local\\)\\= \\%(no\\)\\=\\a*$"')
  endfor
endfor
"""

if __name__ == "__main__":
    sys.exit(main("option_bool_storage_parity", PROBE))
