#!/usr/bin/env python3
"""Scripts and functions end, stop at breakpoints and report errors as in nvim.

What a running script or function is asked about (`:finish`, `:return`, its next breakpoint, its nesting
level, whether an error ends it) is shared by the line loop, the line readers and the commands that
change it; commands that read lines of their own (`:append`, `:function`, here-documents) read them from
the script, function, loop, autocommand or text they are in. Each case sources a script and types the keys below into debug mode; the messages with their
call stacks and line numbers, and what the script left in g:log, must be the ones of nvim.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

LOG = "func Log(...)\n  let g:log += [copy(a:000)]\nendfunc\n"
LOOP = "func F() %s\n  let i = 0\n  while i < 4\n    let i += 1\n    %s\n    call Log(i)\n  endwhile\n  call Log('end')\n  return i\nendfunc\n"
# name: (script, other files, keys typed in debug mode)
CASES: dict[str, tuple[str, dict[str, str], str]] = {
    "finish": ("call Log(1)\nfinish\ncall Log(2)", {}, ""),
    "finish in loop": ("for i in range(3)\ncall Log(i)\nif i == 1\nfinish\nendif\nendfor\ncall Log('no')", {}, ""),
    "finish in try": ("try\ncall Log(1)\nfinish\nfinally\ncall Log('fin')\nendtry\ncall Log('no')", {}, ""),
    "finish undone": ("for i in [1, 2]\ntry\nfinish\nfinally\ncall Log(i)\ncontinue\nendtry\nendfor\ncall Log('on')", {}, ""),
    "finish in execute": ("execute 'call Log(1) | finish'\ncall Log('no')", {}, ""),
    "finish in execute in loop": ("while 1\ncall Log(1)\nexecute 'finish'\ncall Log('no')\nendwhile", {}, ""),
    "finish in nested source": ("source b.vim\ncall Log('outer')", {"b.vim": "call Log('b')\nfinish\ncall Log('no')"}, ""),
    "finish with missing endif": ("if 1\ncall Log(1)\nfinish", {}, ""),
    "finish outside": ("func F()\nfinish\nendfunc\ncall F()\ncall Log(1)", {}, ""),
    "missing endif": ("if 1\ncall Log(1)", {}, ""),
    "missing endwhile": ("while len(g:log) < 2\ncall Log(1)", {}, ""),
    "missing endfor": ("for i in [1, 2]\ncall Log(i)", {}, ""),
    "missing endtry": ("try\ncall Log(1)", {}, ""),
    "missing endif in execute": ("execute 'if 1'\ncall Log(1)", {}, ""),
    "return in loop": (LOOP % ("", "if i == 2 | return 'r' | endif") + "call Log(F())", {}, ""),
    "return undone": ("func F()\nfor i in [1, 2]\ntry\nreturn i\nfinally\ncall Log(i)\ncontinue\nendtry\nendfor\ncall Log('on')\nreturn 9\nendfunc\ncall Log(F())", {}, ""),
    "return in execute": ("func F()\nexecute 'return 5'\ncall Log('no')\nendfunc\ncall Log(F())", {}, ""),
    "return in execute in loop": ("func F()\nwhile 1\nexecute 'return 5'\ncall Log('no')\nendwhile\nendfunc\ncall Log(F())", {}, ""),
    "return outside": ("return 1\ncall Log(1)", {}, ""),
    "return in sourced file": ("func F()\nsource b.vim\ncall Log('on')\nreturn 3\nendfunc\ncall Log(F())", {"b.vim": "return 1\ncall Log('b')"}, ""),
    "abort": (LOOP % ("abort", "call Undefined()") + "call Log(F())\ncall Log('after')", {}, ""),
    "no abort": (LOOP % ("", "call Undefined()") + "call Log(F())\ncall Log('after')", {}, ""),
    "abort in execute": (LOOP % ("abort", "execute 'call Undefined()'") + "call Log(F())", {}, ""),
    "abort in try": (LOOP % ("abort", "try | call Undefined() | catch | call Log(v:exception, v:throwpoint) | endtry") + "call Log(F())", {}, ""),
    "abort calls no abort": ("func G()\ncall Undefined()\ncall Log('G')\nendfunc\n" + LOOP % ("abort", "call G()") + "call Log(F())", {}, ""),
    "no abort calls abort": ("func G() abort\ncall Undefined()\ncall Log('no')\nendfunc\n" + LOOP % ("", "call G()") + "call Log(F())", {}, ""),
    "missing in function": ("func F()\nif 1\ncall Log(1)\nendfunc\ncall Log(F())", {}, ""),
    "function line numbers": ("func F()\n\n\" c\nlet x = 1\n\\ + 1\ncall Log(expand('<sflnum>'), expand('<slnum>'), expand('<stack>'))\nfor i in [1, 2]\ncall Log(expand('<slnum>'))\nendfor\nendfunc\ncall F()", {}, ""),
    "script line numbers": ("call Log(expand('<sflnum>'), expand('<slnum>'))\nlet x = [\n\\ 1,\n\\ 2]\nfor i in x\ncall Log(expand('<slnum>'), expand('<sfile>:t'))\nexecute 'call Log(expand(\"<slnum>\"))'\ncall Undefined()\nendfor", {}, ""),
    "error in nested source": ("let x = 1\nsource b.vim\ncall Log(expand('<slnum>'))", {"b.vim": "\n\ncall Undefined()\nfor i in [1, 2]\nlet y = nope\nendfor"}, ""),
    "error in autocommand": ("func F()\nlet a = 1\ndoautocmd User X\ncall Log(expand('<slnum>'))\nendfunc\nautocmd User X call Undefined() | call Log(expand('<slnum>'))\nautocmd User X source b.vim\ncall F()", {"b.vim": "\ncall Undefined2()\nfinish\ncall Log('no')"}, ""),
    "recursive function": ("func F(n)\ncall F(a:n + 1)\nendfunc\ntry\ncall F(1)\ncatch\ncall Log(v:exception)\nendtry", {}, ""),
    "recursive source": ("let g:n = get(g:, 'n') + 1\ntry\nsource b.vim\ncatch\ncall Log(v:exception)\nendtry", {"b.vim": "let g:n += 1\nsource b.vim"}, ""),
    "break in function": (LOOP % ("", "let g:x = i") + "breakadd func 4 F\ncall Log(F())\nbreakdel *", {}, "echo i\nbt\nstep\nnext\ncont\ncont\ncont\ncont\n"),
    "break in function moved": (LOOP % ("", "let g:x = i") + "breakadd func 4 F\ncall Log(F())\nbreakdel *", {}, "breakdel *\nbreakadd func 6 F\ncont\necho i\nbreakdel *\ncont\n"),
    "break added in a loop": (LOOP % ("", "if i == 2 | execute 'breakadd func 6 F' | endif") + "call Log(F())\nbreakdel *", {}, "echo i\ncont\necho i\ncont\ncont\n"),
    "break at end of function": (LOOP % ("", "let g:x = i") + "breakadd func 8 F\ncall Log(F())\nbreakdel *", {}, "next\nnext\nnext\ncont\n"),
    "break in s: function": ("func s:G()\nlet g:x = 1\nlet g:x = 2\nendfunc\nbreakadd func 2 <SID>G\nexecute 'breakadd func 2 <SNR>' .. expand('<SID>')[5:] .. 'G'\ncall s:G()\nbreakdel *", {}, "bt\ncont\ncont\n"),
    "break in script": ("breakadd file 3 b.vim\nsource b.vim\nbreakdel *\ncall Log('end')", {"b.vim": "let i = 0\nwhile i < 3\nlet i += 1\ncall Log(i)\nendwhile"}, "echo i\nstep\nnext\nbt\ncont\ncont\ncont\n"),
    "break in script moved": ("breakadd file 3 b.vim\nsource b.vim\nbreakdel *\ncall Log('end')", {"b.vim": "let i = 0\nwhile i < 3\nlet i += 1\ncall Log(i)\nendwhile\ncall Log('b')"}, "breakdel *\nbreakadd file 6 b.vim\ncont\necho i\ncont\n"),
    "break here": ("edit b.vim\n2\nbreakadd here\nsource b.vim\nbreakdel *", {"b.vim": "for i in [1, 2]\ncall Log(i)\nendfor"}, "bt\ncont\ncont\n"),
    "debug": ("func F()\nlet g:x = 1\nreturn 2\nendfunc\ndebug call Log(F())\ncall Log('end')", {}, "step\nstep\nstep\nbt\nup\ndown\nframe 1\nfinish\ncont\ncont\n"),
    "debug nested": ("func F()\nlet g:x = 1\nsource b.vim\nreturn 2\nendfunc\ndebug call Log(F())\ncall Log('end')", {"b.vim": "let g:y = 1\nlet g:y = 2"}, "step\nstep\nstep\nstep\nfinish\nnext\nnext\nnext\ncont\n"),
    "quit in debug": ("func F()\nlet g:x = 1\nreturn 2\nendfunc\ndebug call Log(F())\ncall Log('end')", {}, "step\nquit\n"),
    "finish of the script in debug": ("breakadd file 2 b.vim\nsource b.vim\nbreakdel *\ncall Log('end')", {"b.vim": "call Log(1)\ncall Log(2)\ncall Log(3)"}, "finish\ncont\n"),
    "string": ("call nvim_exec2(\"call Log(1)\\nfor i in [1, 2]\\ncall Log(expand('<slnum>'), expand('<sfile>'))\\ncall Undefined()\\nendfor\\nfinish\\ncall Log('no')\", {})", {}, ""),
    "append in script": ("append\nx\n  y\n.\ncall Log(getline(1, '$'), expand('<slnum>'))", {}, ""),
    "append in loop": ("for i in [1, 2]\n$append\nx\nendfor\n.\ncall Log(i, getline(1, '$'), expand('<slnum>'))\nendfor\ncall Undefined()", {}, ""),
    "append in function": ("func F()\nwhile line('$') < 6\n0insert\na\nb\n.\nendwhile\ncall Log(getline(1, '$'))\ncall Undefined()\nendfunc\ncall F()", {}, ""),
    "append without end": ("source b.vim\ncall Log(getline(1, '$'))", {"b.vim": "for i in [1]\nappend\nx\nendfor"}, ""),
    "append in execute": ("execute \"append\\nx\\ny\\n.\\ncall Log(1)\"\ncall Log(getline(1, '$'))", {}, ""),
    "append through a command": ("command A append\nfor i in [1, 2]\nA\nx\n.\nendfor\ncall Log(getline(1, '$'), expand('<slnum>'))", {}, ""),
    "append through execute in loop": ("for i in [1, 2]\nexecute 'append'\nx\n.\ncall Log(getline(1, '$'), expand('<slnum>'))\nendfor", {}, ""),
    "here-document in loop": ("for i in [1, 2]\nlet a =<< trim eval END\n  x{i}\n    \\ y\nEND\ncall Log(a, expand('<slnum>'))\nendfor\ncall Undefined()", {}, ""),
    "here-document in function": ("func F()\nfor i in [1, 2]\nlet a =<< END\nx\nEND\ncall Log(a, i)\nendfor\ncall Undefined()\nendfunc\ncall F()", {}, ""),
    "here-document without end": ("source b.vim\ncall Log('on')", {"b.vim": "while 1\nlet a =<< END\nx"}, ""),
    "function defined in loop": ("\nfor i in [1, 2]\nfunc! G()\ncall Undefined()\nendfunc\ncall G()\nendfor\ncall Log(execute('verbose func G'))", {}, ""),
    "function defined after continuation": ("let a = [1,\n\\ 2]\nfunc G()\nlet b = [1,\n\\ 2]\ncall Undefined()\nendfunc\ncall G()\ncall Log(execute('verbose func G'))", {}, ""),
    "function defined in function": ("func F()\nlet a = 1\nfunc! G()\ncall Undefined()\nendfunc\ncall G()\nendfunc\ncall F()\ncall Log(execute('verbose func G'))", {}, ""),
    "function defined in execute": ("\nexecute \"func G()\\ncall Undefined()\\nendfunc\"\ncall G()\ncall Log(execute('verbose func G'))", {}, ""),
    "loop in autocommand": ("autocmd User X for i in [1, 2] | call Log(i) | endfor | call Undefined()\nautocmd User X call Log('second')\nfor j in [1, 2]\ndoautocmd User X\nendfor", {}, ""),
    "source a range": ("call setline(1, ['call Undefined()', 'let g:a = [1,', '\\\\ 2]', 'for i in [1, 2]', 'call Log(i, expand(\"<slnum>\"))', 'call Undefined()', 'endfor', 'finish', 'call Log(0)'])\n4,9source\ncall Log(expand('<slnum>'))\n2,5source", {}, ""),
    "function defined in a range": ("call setline(1, ['', '', 'func G()', 'call Undefined()', 'endfunc', 'call G()'])\n3,6source\ncall Log(execute('verbose func G'))", {}, ""),
    "loop in list of lines": ("call Log(execute(['for i in [1, 2]', 'echo i', 'call Undefined()', 'endfor', 'append', 'x', '.', 'echo getline(1, 2)']))", {}, ""),
    "scriptencoding in loop": ("scriptencoding latin1\nfor i in [1]\nscriptencoding utf-8\nendfor\ncall Log(1)", {}, ""),
    "scriptencoding and finish outside": ("call feedkeys(\":finish\\n:scriptencoding utf-8\\n:loadkeymap\\n\", 'x')\ncall Log(1)", {}, ""),
    "break in loop of function": ("func F()\nfor i in [1, 2, 3]\nif i == 2\ncontinue\nendif\ncall Log(i)\nendfor\nendfunc\nbreakadd func 6 F\ncall F()\nbreakdel *", {}, "echo i\nnext\nnext\ncont\necho i\ncont\n"),
    "byte order mark": ("source b.vim\ncall Log(expand('<slnum>'))", {"b.vim": "\ufefflet g:u = 'é'\nfor i in [1, 2]\ncall Log(g:u, i, expand('<slnum>'))\nendfor\ncall Undefined()"}, ""),
    "byte order mark before a continued line": ("source b.vim", {"b.vim": "\ufeffcall Log('a',\n\\ 'ü')\nscriptencoding latin1\ncall Log('é')\nfinish\ncall Log('no')"}, ""),
    "byte order mark alone": ("source b.vim\ncall Log(1)", {"b.vim": "\ufeff"}, ""),
    "function that ends in continued lines": ("func F()\ncall Log(1)\ncall Log([2,\n\\ 3,\n\\ 4])\nendfunc\ncall F()\ncall F()\nbreakadd func 9 F\ncall F()\nbreakdel *", {}, ""),
    "handlers of all kinds": ("autocmd User X ++once call Log('once')\nautocmd User X append\nlua vim.api.nvim_create_autocmd('User', { pattern = 'X', callback = function(a) vim.fn.Log(a.event); return true end })\nautocmd User X ++nested doautocmd User Y\nautocmd User Y call Log('Y', expand('<slnum>'), expand('<amatch>'))\ndoautocmd User X\ndoautocmd User X\ncall Log(getline(1, '$'))", {}, ""),
    "return in a called command": ("func A(cmd)\ntry\ncall execute(a:cmd)\ncall Log('A')\nfinally\ncall Log('finally')\nendtry\nreturn 6\nendfunc\nfunc B()\nlet x = execute(['return 5'])\ncall Log('B')\nendfunc\nfunc C()\nif execute('return [7]') == ''\ncall Log('C')\nendif\nendfunc\nfunc D()\ncall nvim_command('return 8')\nreturn 6\nendfunc\nfunc E()\ncall win_execute(win_getid(), 'return')\nreturn 6\nendfunc\nfunc F()\nreturn execute('return 9') .. 'F'\nendfunc\nfunc G()\ntry\ntry\nthrow 1\nfinally\ncall execute('return 3')\ncall Log('G')\nendtry\ncatch\ncall Log(v:exception)\nendtry\nreturn 6\nendfunc\ncall Log(A('return 5'), A(''), B(), C(), D(), E(), F(), G())\ncall Log(A('return Nope()'))", {}, ""),
    "Ex mode": ("call feedkeys(\"gQcall Log(1, mode(1))\\nfor i in [1, 2]\\ncall Log(i)\\nendfor\\ncall Undefined()\\nappend\\nx\\n  y\\n.\\ncall Log(getline(1, '$'))\\nvisual\\n\", 'xt')\ncall Log(mode(1))", {}, ""),
    "Ex mode finish and return": ("call feedkeys(\"gQfinish\\nreturn 1\\nscriptencoding utf-8\\ncall Log(1)\\nvisual\\n\", 'xt')\ncall Log(2)", {}, ""),
    "Ex mode without end": ("call feedkeys(\"gQfor i in [1, 2]\\ncall Log(i)\\n\", 'xt')\ncall Log(2)", {}, ""),
    "Ex mode here-document and function": ("call feedkeys(\"gQlet a =<< trim END\\n  x\\n  \\\\ y\\nEND\\ncall Log(a)\\nfunc G()\\nlet b = 1\\ncall Undefined()\\nendfunc\\ncall G()\\nvisual\\n\", 'xt')\ncall Log(execute('verbose func G'))", {}, ""),
    "Ex mode nested": ("call feedkeys(\"gQexecute 'for i in [1, 2]'\\ncall Log(i)\\nendfor\\nexecute \\\"normal! ix\\\\<Esc>:call Log('normal')\\\\<CR>\\\"\\nglobal/x/call Log(getline('.'))\\nexecute ['call Log(3)', 'nope']\\ntry\\nthrow 'e'\\ncatch\\ncall Log(v:exception)\\nendtry\\nvisual\\n\", 'xt')", {}, ""),
    "Ex mode interrupted": ("call feedkeys(\"gQtry\\ncall interrupt()\\ncall Log('no')\\ncatch\\ncall Log(v:exception)\\nendtry\\nvisual\\n\", 'xt')\ncall Log(1)", {}, ""),
    "Ex mode in a function": ("func F()\nfor i in [1, 2]\nexecute \"normal! gQcall Log(1)\\<CR>return 4\\<CR>call Undefined()\\<CR>\"\nendfor\nreturn 2\nendfunc\ncall Log(F(), mode(1))", {}, ""),
    "typed loop": ("call feedkeys(\":for i in [1, 2]\\ncall Log(i)\\ncall Undefined()\\nendfor\\n:append\\nx\\n.\\n:call Log(getline(1, '$'))\\n\", 'xt')", {}, ""),
    "normal": ("for i in [1, 2]\nexecute \"normal! :call Log(1) | call Undefined()\\<CR>:call Log('no')\\<CR>\"\nendfor\nexecute \"normal! :if 1\\<CR>call Log(2)\\<CR>endif\\<CR>\"\nexecute \"normal! :while 1\\<CR>call Log(3)\\<CR>\"\ncall Log(4)", {}, ""),
    "normal with finish and return": ("func F()\nexecute \"normal! :return 5\\<CR>:call Log(1)\\<CR>\"\nreturn 6\nendfunc\ncall Log(F())\nexecute \"normal! :finish\\<CR>:call Log(2)\\<CR>\"\ncall Log(3)", {}, ""),
    "normal nested": ("func F(n)\ncall Log(a:n)\nif a:n < 3\nexecute \"normal! :call F(\" .. (a:n + 1) .. \")\\<CR>:call Log('after \" .. a:n .. \"')\\<CR>\"\nendif\nendfunc\ncall F(1)\ntry\nexecute \"normal! :throw 'x'\\<CR>:call Log('no')\\<CR>\"\ncatch\ncall Log(v:exception, v:throwpoint)\nendtry", {}, ""),
    "global": ("call setline(1, ['a', 'b', 'a'])\nglobal/a/call Log(line('.')) | execute 'normal! Ax' | call Undefined()\nglobal/a/for i in [1, 2] | call Log(i, line('.')) | endfor\nglobal/a/append\\\nnew\\\n\\\n.\ncall Log(getline(1, '$'))", {}, ""),
    "global with finish and return": ("func F()\nglobal/a/call Log(line('.')) | return 3\ncall Log('no')\nendfunc\ncall setline(1, ['a', 'b', 'a'])\ncall Log(F())\nglobal/a/call Log(line('.')) | finish\ncall Log('no')", {}, ""),
    "global nested": ("call setline(1, ['a', 'b', 'a'])\nglobal/a/global/b/call Log('no')\nglobal/a/execute \"normal! :call Log(line('.'))\\<CR>\"\nglobal/a/execute ['call Log(1)', 'call Undefined()']\nglobal/a/source b.vim\ntry\nglobal/a/throw line('.')\ncatch\ncall Log(v:exception)\nendtry", {"b.vim": "call Log(expand('<slnum>'))\nfinish\ncall Log('no')"}, ""),
    "global interrupted": ("call setline(1, ['a', 'b', 'a'])\ntry\nglobal/a/call Log(line('.')) | call interrupt()\ncatch\ncall Log(v:exception)\nendtry\ncall Log(1)", {}, ""),
    "register": ("let @a = \"call Log(1)\\n:call Log(2)\\nfor i in [1, 2]\\ncall Log(i)\\nendfor\\ncall Undefined()\\ncall Log(3)\"\n@a\ncall Log(4)\nlet @b = \"append\\nx\\n.\\nfinish\\ncall Log(getline(1, '$'))\\nif 1\\ncall Log(5)\"\n@b\n@@\ncall Log(6)", {}, ""),
    "Cmd mapping": ("nnoremap x <Cmd>call Log(mode(1)) \\| call Undefined()<CR>\ninoremap x <Cmd>call Log(mode(1)) \\| finish<CR>\ncnoremap x <Cmd>call Log(mode(1), getcmdline()) \\| call Undefined()<CR>\nvnoremap x <Cmd>call Log(mode(1))<CR>\ncall feedkeys(\"xvx\\<Esc>iaxb\\<Esc>:axb\\<Esc>\", 'xt')\ncall Log(getline(1, '$'))", {}, ""),
    "Cmd mapping of more lines": ("nnoremap x <Cmd>for i in [1, 2]<CR>call Log(i)<CR>endfor<CR>\ninoremap x <Cmd>if 1<CR>call Log(mode(1))<CR>endif<CR>\nnnoremap y <Cmd>append<CR>new<CR>.<CR>\ncall feedkeys(\"xix\\<Esc>y\", 'xt')\ncall Log(getline(1, '$'))", {}, ""),
    "Cmd mapping without end": ("nnoremap x <Cmd>call Log(1)\nnnoremap y <Cmd>call Log(2)<Cmd>call Log(3)<CR>\nnnoremap z <Cmd>while 1<CR>\ncall feedkeys('x', 'xt')\ncall feedkeys('y', 'xt')\ncall feedkeys('z', 'xt')\ncall Log(4)", {}, ""),
    "list": ("call Log(execute(['call Log(1)', 5, 'call setline(1, [\"a\", \"b\"])', 'let a =<< END', 'x', '\\ y', 'END', 'call Log(a, expand(\"<slnum>\"))', 'func G()', 'call Undefined()', 'endfunc', 'call G()', 'finish', 'return 1', 'call Log(2)']))\ncall Log(execute([]), execute(['if 1']))", {}, ""),
    "list with return and errors": ("func F()\ncall execute(['call Log(1)', 'return 5', 'call Log(2)'])\nreturn 6\nendfunc\ncall Log(F())\ncall execute(['call Log(3)', [1], 'call Log(4)'])\ncall execute(['call Log(5)', {}, 'call Log(6)'], '')\ntry\ncall execute(['call Log(7)', 'throw 8', 'call Log(9)'])\ncatch\ncall Log(v:exception, v:throwpoint)\nendtry", {}, ""),
    "list that changes": ("let l = ['call add(l, \"call Log(9)\")', 'call Log(1)', 'call remove(l, 0)', 'call Log(2)', 'call insert(l, \"call Log(3)\", 0)', 'call Log(4)']\ncall execute(l)\ncall Log(l)\nlet l = ['call Log(1)', 'let l = 0', 'call Log(2)']\ncall execute(l)\ncall Log(l)", {}, ""),
    "list nested and interrupted": ("call Log(execute(['for i in [1, 2]', 'echo execute([\"echo i\", \"nope\"])', 'endfor', 'execute \"normal! :call Log(1)\\<CR>\"', 'global/^/call Log(2)']))\ntry\ncall execute(['call interrupt()', 'call Log(\"no\")'])\ncatch\ncall Log(v:exception)\nendtry\ncall Log(3)", {}, ""),
    "string with CRLF and a byte order mark": ("call nvim_exec2(\"\\ufeffcall Log(1)\\ncall Log([2,\\n\\\\ 3])\", {})\ncall nvim_exec2(\"call Log(1)\\r\\ncall Log(2)\\r\\n\", {})\ncall Log(3)", {}, ""),
    "string interrupted and finished": ("try\ncall nvim_exec2(\"call Log(1)\\ncall interrupt()\\ncall Log('no')\", {})\ncatch\ncall Log(v:exception)\nendtry\ncall nvim_exec2(\"execute 'finish'\\ncall Log('no')\", {})\nfunc F()\ncall nvim_exec2(\"call Log(2)\\nreturn 1\\ncall Log('on')\", {})\nreturn 3\nendfunc\ncall Log(F())", {}, ""),
    "commands of all buffers": ("call setline(1, 'a')\nset hidden\nnew\ncall setline(1, 'b')\nbufdo append\nx\n.\ny\n.\ncall Log(getbufline(1, 1, '$'), getbufline(2, 1, '$'))\nbufdo call Log(bufnr()) | call Undefined()\nwindo call Log(winnr()) | finish\ncall Log('no')", {}, ""),
    "key map lines": ("source b.vim\ncall Log(execute('lmap <buffer>'))\nloadkeymap", {"b.vim": "let b:keymap_name = 'k'\nloadkeymap\nx \u00e9 \" c\n\n\" c\ny z\nbad"}, ""),
    "lines typed in debug mode": ("debug call Log(1)\ncall Log(getline(1, '$'))", {}, "for i in [1, 2]\necho i\nendfor\nappend\nx\n.\nfinish\ncont\n"),
}  # fmt: skip

# Left over in Normal mode these do nothing.
SPARE = "cont\n" * 8
RUNNER = r"""
vim.o.more, vim.o.lines, vim.o.columns, vim.o.cmdheight, vim.o.maxfuncdepth = false, 60, 200, 40, 30
vim.cmd('debuggreedy')
vim.g.log = {}
vim.cmd('source log.vim')
for key in ('cont'):gmatch('.') do vim.keymap.set('n', key, '<Nop>') end
vim.cmd('messages clear')
vim.api.nvim_feedkeys(':source a.vim\n' .. io.open('keys'):read('*a'), 'xt', false)
local out = { vim.g.log, vim.fn.execute('messages'), vim.fn.mode(1), vim.fn.execute('breaklist') }
vim.fn.writefile({ vim.json.encode(out) }, 'out')
vim.cmd('qa!')
"""


def run(binary: str, case: tuple[str, dict[str, str], str]) -> object:
    script, files, keys = case
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve() / "w"
        home.mkdir()
        for name, text in {"a.vim": script + "\n", "log.vim": LOG, "keys": keys and keys + SPARE, "r.lua": RUNNER, **files}.items():
            (home / name).write_text(text)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "r.lua"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=20,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return json.loads(out.read_text().replace(str(home), "<home>"))


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    bad = 0
    for name, case in CASES.items():
        want, got = run(str(oracle_path()), case), run(rvim, case)
        assert want[0] or want[1].strip(), f"{name}: nothing happened in nvim"
        if case[2]:
            assert "Entering Debug mode" in want[1], f"{name}: nvim did not stop: {want}"
        if "-v" in sys.argv:
            print(name, want)
        if want != got:
            bad += 1
            print(f"FAIL {name}\n  rvim {got}\n  nvim {want}")
    print(f"scripts and functions that run: {len(CASES)} cases, {bad} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
