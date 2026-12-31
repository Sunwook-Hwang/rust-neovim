#!/usr/bin/env python3
"""filter(), map(), mapnew(), foreach(), extend(), extendnew(), string(), strwidth(), byteidx() and the
functions of the command line give the values, errors, locks and list identities of nvim for every
kind of argument."""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
let g:out = []
func Try(what)
  let v:errmsg = ''
  try
    let r = eval(a:what)
    call add(g:out, a:what . ' = ' . string(r) . ' ' . v:errmsg)
  catch
    call add(g:out, a:what . ' ! ' . substitute(v:exception, '^Vim[^:]*:', '', ''))
  endtry
endfunc
func Both(what)
  call Try(a:what)
  let g:v = 0
  silent! let g:v = eval(a:what)
  call add(g:out, '  silent! ' . string(g:v) . ' ' . v:errmsg)
endfunc

let kinds = ['[]', '[1, 2, 3]', 'v:_null_list', '{}', '{"a": 1}', 'v:_null_dict', '0z', '0z0102', 'v:_null_blob',
      \ '""', '"abc"', 'v:_null_string', '1', '1.5', 'v:true', 'v:null', 'function("len")', 'function("len", [[1]])',
      \ '[[1], {"a": [0z01]}]']
let g:third = ['', ', 0', ', 1', ', 3', ', 4', ', -1', ', -3', ', -4', ', "1"', ', "x"', ', []', ', v:true', ', 1.5',
      \ ', 4294967296', ', "keep"', ', "error"', ', "force"', ', ""']
for a in kinds
  call Both('string(' . a . ')')
  for f in ['strwidth', 'strcharlen']
    call Both(f . '(' . a . ')')
  endfor
  for e in ['1', '"v:val"', '"v:key"', '{k, v -> k}', '{k, v -> v}', '{k, v -> [k, v]}', '""', '"nosuch"', '[]', 'v:null']
    for f in ['filter', 'map', 'mapnew', 'foreach']
      call Both(f . '(' . a . ', ' . e . ')')
    endfor
  endfor
  for b in kinds
    for c in g:third
      call Try('extend(' . a . ', ' . b . c . ')')
      call Try('extendnew(' . a . ', ' . b . c . ')')
    endfor
    call Try('byteidx(' . a . ', ' . b . ')')
    call Try('byteidxcomp("a' . "\u0301" . 'b", ' . b . ', ' . a . ')')
  endfor
endfor

" The command line and its completion. A function that completes sees the state of a nested one.
func Names(lead, line, pos)
  call add(g:out, string([a:lead, a:line, a:pos, getcompletiontype('e '), cmdcomplete_info()]))
  return ['one', 'two', 'twelve']
endfunc
func Text(lead, line, pos)
  return "one\ntwo\ntwelve"
endfunc
func NoList(...)
  return 3
endfunc
command -nargs=* -complete=customlist,Names Mine echo
menu Alpha.beta :echo<CR>
menu Alpha.gamma :echo<CR>
let types = ['', 'nothing', 'cmdline', 'command', 'option', 'function', 'expression', 'event', 'augroup', 'menu',
      \ 'mapping', 'sign', 'syntax', 'highlight', 'var', 'file', 'dir', 'file_in_path', 'buffer', 'arglist', 'tag',
      \ 'shellcmdline', 'runtime', 'filetype', 'filetypecmd', 'compiler', 'color', 'packadd', 'breakpoint', 'history',
      \ 'syntime', 'lua', 'retab', 'messages', 'mapclear', 'keymap', 'custom', 'customlist', 'custom,',
      \ 'customlist,', 'custom,Text', 'customlist,Names', 'customlist,NoList', 'custom,Nosuch', 'customlist,Nosuch',
      \ 'customlist,Names,x', 'user_var', 'cmd', 'File']
for file in ['plugin/a.vim', 'colors/tint.vim', 'compiler/tcc.vim', 'keymap/a_1.vim', 'pack/p/opt/add/plugin/b.vim']
  call mkdir(fnamemodify(file, ':h'), 'p')
  call writefile([], file)
endfor
let runtime = [&runtimepath, &packpath]
for type in types
  if index(['runtime', 'compiler', 'color', 'packadd', 'keymap'], type) >= 0
    let [&runtimepath, &packpath] = ['.', '.']
  endif
  for pattern in ['', 'a', 't', 'e s', 'Alpha.', 'vim.a', 'vim.api.nvim_get_c', 'plugin/', 'place ', '*', 's.v', './s', '!',
        \ 'set wild', 'Mine t', 'sign place ', 'menu Alpha.', 'runtime plugin/m', 'lua vim.f', 'é', '~', '$H', 'x[', '\']
    for rest in ['', ', 1', ', 0', ', "x"', ', []']
      call Both('getcompletion(' . string(pattern) . ', ' . string(type) . rest . ')')
    endfor
  endfor
  call Both('getcompletiontype(' . string(type . ' a') . ')')
  let [&runtimepath, &packpath] = runtime
endfor
for a in kinds
  " A null String crashes nvim here.
  for f in (a == 'v:_null_string' ? [] : ['getcompletiontype']) + ['setcmdline', 'setcmdpos']
    call Both(f . '(' . a . ')')
  endfor
  for b in kinds
    call Both('getcompletion(' . a . ', ' . b . ')')
    call Both('setcmdline(' . a . ', ' . b . ')')
  endfor
endfor
let g:asked = ['getcmdline()', 'getcmdpos()', 'getcmdscreenpos()', 'getcmdtype()', 'getcmdprompt()', 'getcmdcompltype()',
      \ 'getcmdcomplpat()', 'cmdcomplete_info()', 'wildtrigger()']
func State()
  call add(g:out, string(map(copy(g:asked), 'eval(v:val)')))
  return ''
endfunc
call State()
cnoremap <expr> <F2> State()
cnoremap <expr> <F3> Set()
func Set()
  let [text; at] = remove(g:sets, 0)
  call add(g:out, string([text, at, call('setcmdline', [text] + at)]))
  return "\<F2>"
endfunc
let g:sets = []
for text in ['', 'abc', 'é…x', "a\tb"]
  let g:sets += [[text], [text, 1], [text, 2], [text, 4], [text, 99], [text, 4294967297], [text, '3']]
endfor
let all = repeat("\<F3>", len(g:sets))
for start in [':', '/', '?', ":call input('ask ', 'pre', 'command')\<CR>", ":call inputsecret('ask ')\<CR>", ":\<C-R>="]
  for typed in ['', 'e s', 'set wild', 'Mine t', 'nosuch x', all]
    let keep = deepcopy(g:sets)
    call feedkeys(start . typed . "\<F2>\<C-B>\<F2>\<C-C>\<C-C>", 'xt')
    let g:sets = keep
  endfor
endfor

" The new list is another one, with the same values in it.
let inner = [1]
let g:s = [inner, 2]
for at in ['', ', 0', ', 1', ', 2']
  let new = eval('extendnew(g:s, g:s' . at . ')')
  call add(g:out, string([new, new is g:s, new[0] is inner, g:s]))
  call add(new, 'x')
  call add(g:out, string([new, g:s]))
endfor
lockvar 1 g:s
call Try('extendnew(g:s, [1])')
for f in ['extend(g:s, [1])', 'filter(g:s, 1)', 'map(g:s, 1)', 'mapnew(g:s, 1)', 'foreach(g:s, "")']
  call Try(f)
endfor
call add(g:out, string(islocked('g:s')))
unlockvar g:s
lockvar 2 g:s
call Try('map(g:s, 1)')
call Try('islocked("g:s[0]")')
unlockvar 2 g:s

" What the body of a walk sees and may do.
let g:l = [1, 2, 3, 4]
func Body(what, key, val)
  let locked = islocked('g:l')
  try
    exe a:what
  catch
    call add(g:out, '  in: ' . substitute(v:exception, '^Vim[^:]*:', '', ''))
  endtry
  call add(g:out, '  ' . a:key . ' ' . string(a:val) . ' ' . locked . ' ' . islocked('g:l'))
  return a:val % 2
endfunc
for what in ['', 'call add(g:l, 9)', 'call remove(g:l, 0)', 'let g:l[0] = 7', 'let g:l = [5]', 'call map(g:l, 0)',
      \ 'call filter(g:l, 0)', 'unlockvar g:l', 'lockvar 1 g:l', 'throw "stop"', 'call extend(g:l, [8])',
      \ 'call extendnew(g:l, [8])', 'call mapnew(g:l, 0)', 'echo nosuch']
  for f in ['filter', 'map', 'mapnew', 'foreach']
    for lock in ['', 'lockvar 1 g:l']
      unlet! g:l
      let g:l = [1, 2, 3, 4]
      exe lock
      call add(g:out, f . ' ' . what . ' ' . lock)
      call Try(f . '(g:l, function("Body", [' . string(what) . ']))')
      call add(g:out, '  after ' . string(g:l) . ' ' . islocked('g:l'))
      unlockvar g:l
    endfor
  endfor
endfor

" The options and tables that give a character its width.
let texts = ['', 'abc', "\t\x01\x7f", "e\u0301", "\u2026\u00a1", "\u3042\u30ab\u3099", "\U1f600", "\U1f469\u200d\U1f4bb",
      \ "\u2764\ufe0f", "\u0627\u0644\u0627", "\x80\xff", "\u200b", "\u00a0", 'x' . "\u0300\u0301\u0302\u0303"]
for amb in ['single', 'double']
  for emoji in ['emoji', 'noemoji']
    for arabic in ['noarabicshape', 'arabicshape']
      for cells in [[], [[0x2026, 0x2026, 2], [0x3042, 0x3042, 1]]]
        call setcellwidths([])
        exe 'set ambiwidth=' . amb . ' ' . emoji . ' ' . arabic
        silent! call setcellwidths(cells)
        call add(g:out, join([amb, emoji, arabic, string(cells)] + map(copy(texts), 'strwidth(v:val)')))
      endfor
    endfor
  endfor
endfor
call writefile(g:out, 'out')
qa!
"""


def run(binary: str) -> list[bytes]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "s.vim").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.vim"],
            cwd=home,
            env=editor_env(Path(binary), home),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=120,
        )
        out = home / "out"
        if not out.exists():
            raise SystemExit(f"{binary} wrote no result: {done.stderr[-600:]!r}")
        return out.read_bytes().replace(str(home).encode(), b"HOME").split(b"\n")


def main() -> None:
    rows = {binary: run(binary) for binary in (str(oracle_path()), str(Path(sys.argv[1]).resolve()))}
    nvim, rvim = rows.values()
    wrong = [(a, b) for a, b in zip(nvim, rvim) if a != b]
    for a, b in wrong[:12]:
        print(f"nvim {a[:200]!r}\nrvim {b[:200]!r}")
    if wrong or len(nvim) != len(rvim):
        raise SystemExit(f"{len(wrong)} of {len(nvim)} rows differ (rvim has {len(rvim)})")
    print(f"ok: {len(nvim)} rows")


if __name__ == "__main__":
    main()
