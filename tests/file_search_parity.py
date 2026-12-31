#!/usr/bin/env python3
"""File names under the cursor, 'path', 'cdpath', 'includeexpr' and tagfiles() against Neovim 0.12.6.

The state of a search belongs to the search: an include expression that searches itself, changes the
line it was called for or sets its own option must not disturb the search it runs in.

    file_search_parity.py <editor binary>
"""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from _editor_env import editor_env, oracle_path

FILES = ("top.c", "a/one.c", "a/b/one.c", "a/b/c/one.c", "a/b/c/d/one.c", "a/two words.c", "a/b/two words.c", "inc/deep/x.h",
         "inc/x.h", "a/pct%d.c", "a/semi;colon.c", "tags", "a/tags", "a/b/tags", "a/b/tags2",
         "rt/doc/tags", "rt/doc/tags-ko", "rt2/doc/tags")
SCRIPT = r"""
let s:out = []
function! s:Add(name, value) abort
  call add(s:out, [a:name, a:value])
endfunction
function! s:Try(command) abort
  let v:errmsg = ''
  try
    let text = execute(a:command)
    call s:Add(a:command, [expand('%'), line('.'), trim(text), v:errmsg])
  catch
    call s:Add(a:command, [expand('%'), line('.'), v:exception])
  endtry
endfunction
function! Nested() abort
  call add(s:out, ['nested ' .. v:fname, findfile('x.h', 'inc/**', -1)])
  return substitute(v:fname, '^mod_', '', '')
endfunction
function! Rewrite() abort
  call setline(1, repeat('z', 3000))
  call setline(2, getline(1))
  setlocal includeexpr=
  return 'a/one.c'
endfunction
let s:paths = ['', '.', '**', 'a/**', 'a/**2', 'a/**0', 'a/**1/b', '**;.', '.;', './b;a', ';', 'a/b/c/d;' .. getcwd() .. '/a', 'a,a/b', 'a/b\,x,a', 'no', 'a/*', '**5foo', 'http://host/dir']
for s:from in ['top.c', 'a/b/one.c']
  execute 'edit!' s:from
  for s:path in s:paths
    for s:name in ['one.c', 'x.h', 'a', 'b', 'two words.c', 'one', './one.c', '../one.c', 'pct%d.c', 'semi;colon.c', '$NAMED/one.c', '', 'http://a/b', getcwd() .. '/top.c', 'one.c/', 'a/../a/one.c']
      for s:count in [1, 2, 0, -1]
        for s:finder in ['findfile', 'finddir']
          try
            call s:Add([s:from, s:finder, s:name, s:path, s:count], call(s:finder, [s:name, s:path, s:count]))
          catch
            call s:Add([s:from, s:finder, s:name, s:path, s:count], v:exception)
          endtry
        endfor
      endfor
    endfor
  endfor
  set suffixesadd=.c,.h
  call s:Add('suffixes', [findfile('one', 'a/**', -1), findfile('x', 'inc/**', -1), findfile('./one'), findfile('a/one')])
  set suffixesadd&
endfor
edit! top.c
for s:line in ['see one.c:12 there', 'one.c line 7', 'mod_one.c', 'two\ words.c', 'none.c', '(a/one.c)', 'file:/a/one.c', 'file:///tmp', 'http://a.b/x?k=1.', '   ', 'x é a/one.c.', 'pct%d.c', 'pct%s.c', 'one.c:', 'one.c:99999999999']
  for s:expr in ['', 'Nested()', "'x.h'", 'Undefined()', "''"]
    for s:keys in ['gf', 'gF', '2gf', '9gf', '$gf', 'v$hgf', 'viWgF', '0v3lgF', "\<C-W>f", "\<C-W>F"]
      silent %bwipeout!
      edit! top.c
      call setline(1, [s:line, 'second'])
      let &l:includeexpr = s:expr
      setlocal path=.,a/**,inc bufhidden=hide
      call cursor(1, 1)
      call s:Try('normal! ' .. s:keys)
      silent! only!
    endfor
    silent! edit! top.c
    call setline(1, s:line)
    call cursor(1, 1)
    let &l:includeexpr = s:expr
    call s:Add('cfile', [expand('<cfile>'), getline(1)])
  endfor
endfor
silent %bwipeout!
edit! top.c
call setline(1, ['gone.c', 'x'])
setlocal includeexpr=Rewrite() path=.,, bufhidden=hide
call s:Try('normal! gf')
call s:Try('normal! 3gf')
set path=.,a/**
for s:command in ['find one.c', '2find one.c', '9find one.c', 'find none.c', 'find a/one.c', 'find ./top.c', 'sfind one.c', 'find two\ words.c', 'find pct\%d.c']
  silent! edit! top.c
  call s:Try(s:command)
endfor
let s:here = getcwd()
set cdpath=,,a,a/b
for s:dir in ['b', 'c', 'nothing', 'inc', './a', 'deep']
  call s:Try('cd ' .. s:dir)
  call s:Add('cwd', fnamemodify(getcwd(), ':t'))
  execute 'cd' fnameescape(s:here)
endfor
for s:from in ['top.c', 'a/b/one.c']
  execute 'edit!' s:from
  for s:tags in ['./tags', 'tags', './tags;', 'tags;' .. s:here, './tags2,./tags;,a/**/tags', '**/tags', '', 'none', 'a/b/c/tags;a/b']
    let &tags = s:tags
    call s:Add(['tagfiles', s:from, s:tags], tagfiles())
    let &l:tags = 'a/tags'
    call s:Add(['local tagfiles', s:from, s:tags], tagfiles())
    setlocal tags<
  endfor
endfor
call s:Add('simplify', map(['./a', 'a/../b', '/../x', 'a//b/./c/', '', '.', '..', 'a/b/../../../c', './../a', 'é/../b'], 'simplify(v:val)'))
let &runtimepath = s:here .. '/rt,' .. s:here .. '/rt2'
for s:helpfile in [s:here .. '/rt/doc/help.txt', s:here .. '/other/help.txt', '']
  let &helpfile = s:helpfile
  setlocal buftype=help
  call s:Add('help tagfiles', tagfiles())
  setlocal buftype=
endfor
call writefile([substitute(json_encode(s:out), escape(s:here, '/.'), 'ROOT', 'g')], $RESULT)
qall!
"""


def run(binary, root, tag):
    work = root / tag
    for name in FILES:
        path = work / "tree" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("".join(f"line {n}\n" for n in range(1, 21)) if name.endswith((".c", ".h")) else "")
    script, result = work / "t.vim", work / "result.json"
    script.write_text(SCRIPT)
    home = work / "home"
    home.mkdir()
    done = subprocess.run([str(binary), "--clean", "--headless", "-n", "-S", str(script)], cwd=work / "tree", capture_output=True, timeout=300,
                          env=editor_env(binary, home, RESULT=str(result), NAMED="a"))
    if not result.exists():
        sys.exit(f"{tag}: no result, rc {done.returncode}\n{done.stderr.decode(errors='replace')[-2000:]}")
    return json.loads(result.read_text())


def main():
    with TemporaryDirectory(prefix="file-search-") as temporary:
        root = Path(temporary).resolve()
        ours, wanted = run(str(Path(sys.argv[1]).resolve()), root, "rvim"), run(oracle_path(), root, "nvim")
    differ = [(mine, theirs) for mine, theirs in zip(ours, wanted) if mine != theirs]
    for mine, theirs in differ[:20]:
        print(f"DIFF rvim {mine}\n     nvim {theirs}")
    if differ or len(ours) != len(wanted):
        sys.exit(f"file_search_parity: {len(differ)} of {len(wanted)} differ, {len(ours)} answers")
    print(f"file_search_parity: OK ({len(wanted)} answers)")


main()
