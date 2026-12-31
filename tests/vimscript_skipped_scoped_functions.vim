" The parser reads these declarations without defining either function.
if 0
  function! s:SkippedScriptFunction() abort
  endfunction
  function! g:SkippedGlobalFunction() abort
  endfunction
endif

call assert_false(exists('*s:SkippedScriptFunction'))
call assert_false(exists('*g:SkippedGlobalFunction'))

function! s:ActiveScriptFunction() abort
  return 17
endfunction
function! g:ActiveGlobalFunction() abort
  return 23
endfunction

call assert_equal(17, s:ActiveScriptFunction())
call assert_equal(23, g:ActiveGlobalFunction())
if !empty(v:errors)
  echoerr join(v:errors, "\n")
  cquit!
endif
