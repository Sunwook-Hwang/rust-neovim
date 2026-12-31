" Which Ex command lines become @: (last_cmdline) and enter ':' history.
" Run by tests/cmdline_last_register_compare.py under Neovim and Rvi; the
" recorded log must be identical. $CMDLINE_LAST_OUT is the output file.
let s:log = []
func s:Snap(label)
  call add(s:log, a:label . ' @:[' . @: . '] hist[' . histget(':', -1) . ']')
endfunc

" Typed (feedkeys 't') and untyped command lines, top level and in a function.
call feedkeys(":let g:a = 1\<CR>", 'tx')
call s:Snap('typed-top')
call feedkeys(":let g:b = 1\<CR>", 'x')
call s:Snap('untyped-top')
func s:InFunc()
  call feedkeys(":let g:c = 1\<CR>", 'tx')
  call s:Snap('typed-func')
endfunc
call s:InFunc()

" Completion results reach @: (the failing test_options cases).
call feedkeys(":set di\<C-A>\<C-B>\"\<CR>", 'tx')
call s:Snap('set-complete')
call feedkeys(":set nodi\<C-A>\<C-B>\"\<CR>", 'tx')
call s:Snap('set-no-complete')
call feedkeys(":set noinv\<C-A>\<C-B>\"\<CR>", 'tx')
call s:Snap('set-noinv')

" Commands from a mapping, a <Cmd> mapping, :normal and a timer.
nnoremap <F2> :let g:m = 1<CR>
call feedkeys("\<F2>", 'tx')
call s:Snap('mapping')
nnoremap <F3> <Cmd>let g:cmd = 1<CR>
call feedkeys("\<F3>", 'tx')
call s:Snap('cmd-mapping')
execute "normal! :let g:n = 1\<CR>"
call s:Snap('normal')
call timer_start(0, {-> feedkeys(":let g:t = 1\<CR>", 'x')})
sleep 50m
call s:Snap('timer-feedkeys')
call timer_start(0, {-> execute('let g:te = 1')})
sleep 50m
call s:Snap('timer-execute')

" @: replays the last command line.
let g:a = 0
normal! @:
call add(s:log, 'replay g:a=' . g:a)
call add(s:log, 'vars ' . string([g:a, g:b, g:c, g:m, g:cmd, g:n, get(g:, 't'), get(g:, 'te')]))

call writefile(s:log, $CMDLINE_LAST_OUT)
qa!
