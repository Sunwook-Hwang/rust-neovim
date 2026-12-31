" Redo state across autocmds: printed lines must match nvim. Run with -S after -c 'let g:out=...'.
let s:log = []
" 1. An autocmd that writes to the redo buffer must not replace the outer redo.
call setline(1, ['one', 'two', 'three'])
augroup redo_probe
  autocmd!
  autocmd InsertLeave * ++once normal! A!
augroup END
call feedkeys("ifoo\<Esc>j0.", 'tx')
call add(s:log, '1 ' .. join(getline(1, '$'), '|'))
" 2. `.` run inside an autocmd repeats the change made before the event.
%delete _
call setline(1, ['abc', 'def'])
augroup redo_probe
  autocmd!
  autocmd InsertLeave * ++once normal! j0.
augroup END
call feedkeys("0ix\<Esc>", 'tx')
call add(s:log, '2 ' .. join(getline(1, '$'), '|'))
" 3. A function that edits from inside an autocmd, then `.` outside.
%delete _
call setline(1, ['p1', 'p2', 'p3', 'p4'])
function! s:Edit() abort
  normal! G$x
endfunction
augroup redo_probe
  autocmd!
  autocmd InsertLeave * ++once call s:Edit()
augroup END
call feedkeys("ggAq\<Esc>j.", 'tx')
call add(s:log, '3 ' .. join(getline(1, '$'), '|'))
" 4. Untouched redo: plain autocmd on every typed char, then `.` twice.
%delete _
call setline(1, ['r1', 'r2', 'r3'])
let g:hits = 0
augroup redo_probe
  autocmd!
  autocmd InsertCharPre * let g:hits += 1
augroup END
call feedkeys("ggAxyz\<Esc>j.j.", 'tx')
call add(s:log, '4 ' .. g:hits .. ' ' .. join(getline(1, '$'), '|'))
" 5. CTRL-A count redo with an autocmd that cancels nothing.
%delete _
call setline(1, ['5', '7'])
call feedkeys("3\<C-a>j.", 'tx')
call add(s:log, '5 ' .. join(getline(1, '$'), '|'))
call writefile(s:log, g:out)
qa!
