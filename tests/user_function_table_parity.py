#!/usr/bin/env python3
"""User functions come, go and are replaced as in nvim: also while they run.

Covers the table of functions (order, listing, completion, `getscriptinfo()`), `:delfunction` and
`:function!` in the body of the function itself, functions of dictionaries and lambdas that lose their
last reference while they run, Funcrefs to replaced functions, calls that fail in their arguments,
recursion to 'maxfuncdepth', `<SID>` and autoload names, functions with a range that move lines,
closures, the call stack and the profiler.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

SCRIPT = r"""
let g:out = []
func Note(name, value)
  call add(g:out, [a:name, a:value])
endfunc
func Try(name, command)
  let v:errmsg = ''
  try
    call Note(a:name, execute(a:command))
  catch
    call Note(a:name, 'caught ' .. v:exception)
  endtry
endfunc

" In the body of the function itself.
func Delete()
  delfunc Delete
  return 1
endfunc
call Try('delete itself', 'echo Delete()')
call Note('delete itself, after', exists('*Delete'))
func Replace()
  func! Replace()
    return 2
  endfunc
  return 1
endfunc
call Try('replace itself', 'echo Replace()')
call Try('replace itself, again', 'echo Replace()')
func DeleteOther()
  delfunc Caller
endfunc
func Caller()
  call DeleteOther()
  return 'end'
endfunc
call Try('delete the caller', 'echo Caller()')

" Functions of a dictionary.
let g:d = {'n': 0}
func g:d.gone()
  let self.n += 1
  unlet g:d.gone
  let after = 'line after'
  return [after, self.n, has_key(g:d, 'gone')]
endfunc
call Try('unlet in its body', 'echo g:d.gone()')
call Try('unlet in its body, again', 'echo g:d.gone()')
func g:d.new()
  func! g:d.new()
    return 'second'
  endfunc
  return 'first'
endfunc
call Try('new entry in its body', 'echo g:d.new() g:d.new()')
func g:d.del()
  delfunc g:d.del
  return 'still here'
endfunc
call Try('delfunc entry in its body', 'echo g:d.del()')
delfunc g:d.del
call Note('entries', sort(keys(g:d)))
call Try('entry exists', "func g:d.new()\nendfunc")
let g:Keep = g:d.new
delfunc g:d.new
call Try('kept entry', 'echo call(g:Keep, [], {})')
unlet g:Keep
call Try('entry of a locked dictionary', "lockvar 1 g:d\nfunc g:d.locked()\nendfunc")
unlockvar g:d
call Try('not a function', 'delfunc g:d.n')
call Try('number', 'delfunc 1')

" Lambdas and closures.
let g:L = {-> [execute('unlet g:L'), 'result'][1]}
call Try('lambda without a name', 'echo g:L()')
func Counter()
  let n = 0
  func! Step() closure
    let n += 1
    return n
  endfunc
  return {-> n * 100}
endfunc
let g:Hundred = Counter()
call Note('closure', [Step(), Step(), g:Hundred()])
call Counter()
call Note('closure of the next call', [Step(), g:Hundred()])
delfunc Step
call garbagecollect(1)
call Note('closure without the other', g:Hundred())
func Ring()
  let ring = {}
  let ring.f = {-> ring}
  return ring
endfunc
call Ring()
let g:ring = Ring()
call Note('ring', g:ring.f() is g:ring)
unlet g:ring
call Try('delete a lambda', "let g:L = {-> 7}\nexe 'delfunc' get(g:L, 'name')\necho g:L()")
unlet! g:L

" Funcrefs.
func Old()
  return 'old'
endfunc
let g:Named = function('Old')
let g:Bound = funcref('Old')
func! Old()
  return 'new'
endfunc
call Note('replaced', [g:Named(), g:Bound(), string(g:Named), string(g:Bound)])
delfunc Old
call Try('deleted, by name', 'echo g:Named()')
call Try('deleted, bound', 'echo g:Bound()')
func Old()
  return 'third'
endfunc
call Try('third', 'echo g:Named() g:Bound()')
func Many()
  return 'many'
endfunc
let g:refs = [funcref('Many'), funcref('Many'), funcref('Many')]
call Try('delete with references', 'delfunc Many')
call Try('delete with references, call', 'echo g:refs[0]() exists("*Many")')
unlet g:refs
call Try('delete without references', 'delfunc Many')

" Calls that fail.
func Two(a, b, ...)
  return [a:a, a:b, a:0, a:000]
endfunc
for args in ['', '1', '1, 2', '1, 2, 3, 4', '1, Missing(), 3', '1, [2, 3', '1 2', '1,, 2', '[1][3], 2',
      \ join(range(20), ','), join(range(21), ',')]
  call Try('arguments ' .. args, 'echo Two(' .. args .. ')')
  call Try(':call ' .. args, 'call Two(' .. args .. ') | echo "next"')
endfor
func Default(a, b = a:a + 1, c = Missing())
  return [a:a, a:b, a:c]
endfunc
call Try('defaults', 'echo Default(1, 2, 3)')
call Try('defaults, error', 'echo Default(1)')
call Try('defaults, none', 'echo Default(1, v:none, 3)')
func Deep(n)
  let g:deepest = a:n
  return Deep(a:n + 1)
endfunc
set maxfuncdepth=30
call Try('depth', 'call Deep(1)')
call Note('depth reached', g:deepest)
let g:Self = {n -> n > 1000 ? 0 : g:Self(n + 1)}
call Try('depth of a lambda', 'echo g:Self(1)')
set maxfuncdepth&
func TryIt()
  for i in range(3)
    try
      return 'try ' .. i
    finally
      let g:finally = i
      if i == 0
        continue
      endif
    endtry
  endfor
  return 'end'
endfunc
call Note('return in :try', [TryIt(), g:finally])

" Names.
func s:local(x)
  return a:x .. expand('<sfile>')[-10:]
endfunc
func <SID>other()
  return s:local('other ')
endfunc
call Note('script names', [substitute(string(function('s:local')), '\d\+', 'N', ''), <SID>other(), s:other()])
call Note('script functions', getscriptinfo({'sid': expand('<SID>')[5:-2]})[0].functions
      \ ->map({_, v -> substitute(v, '\d\+', 'N', '')})->filter({_, v -> v !~ 'lambda'}))
call Try('listed', 'func s:local')
delfunc s:local
call Try('script name gone', 'echo s:other()')
call Try('autoload name', "func some#name()\nendfunc")
call Try('autoload missing', 'echo some#name()')
call Try('autoload file', 'echo tab#one(1) tab#two()')
call Try('autoload file, missing', 'echo tab#three()')
call Try('lower case', "func lower()\nendfunc")
call Try('builtin', 'delfunc strlen')
call Try('unknown', 'delfunc Unknown')
call Try('unknown!', 'delfunc! Unknown')
call Try('trailing', 'delfunc Two x')
call Try('exists', "func Two()\nendfunc")
let g:Conflict = 1
call Try('conflict', "let g:Var = function('Two')\nfunc g:Var()\nendfunc")
augroup undefined
  au FuncUndefined LateMulti exe "func LateMulti(x)\nreturn 'late ' .. a:x\nendfunc"
augroup END
call Try('FuncUndefined', 'echo LateMulti(3)')
au! undefined

" The table: its order after many changes.
for i in range(70)
  exe "func Fun" .. i .. "()\nendfunc"
endfor
for i in range(0, 69, 3)
  exe 'delfunc Fun' .. i
endfor
for i in range(0, 69, 6)
  exe "func Fun" .. i .. "(x, y = 1, ...) range abort dict\nendfunc"
endfor
call Try('all', 'func')
call Try('pattern', 'func /Fun[1-3]\d$')
call Note('completion', getcompletion('Fun', 'function')[:200])
call Note('completion of :delfunc', getcompletion('delfunc Fun', 'cmdline'))

" Bodies: what ends a function, and the lines that look like it.
let g:bodies = {
      \ 'heredoc': ['let x =<< trim END', '  endfunc', '    two', 'END', 'return x'],
      \ 'heredoc, targets': ['let [a, b] =<< END', 'endfunc', 'x', 'END', 'return [a, b]'],
      \ 'heredoc, eval': ['let x =<< trim eval END', '  {1 + 1}', 'END', 'return x'],
      \ 'const heredoc': ['const x =<< END', 'let y = 1', 'END', 'return x'],
      \ 'not a heredoc': ['let x = 1 << 2', 'return x'],
      \ 'lua': ['lua << EOF', 'endfunc', 'EOF', 'return 1'],
      \ 'lua, dot': ['lua <<', 'local x = 1', '.', 'return 2'],
      \ 'lua, trim': ['  lua << trim EOF', '    endfunc', '  EOF', 'return 3'],
      \ 'append': ['append', 'endfunc', '.', 'return 4'],
      \ 'range append': ['1,2 append', 'endfunc', '.', 'return 4'],
      \ 'nested': ['func! Inner()', 'return 5', 'endfunc', 'return Inner()'],
      \ 'nested, <SID>': ['  :func! <SID>inner(a, b)', 'if 1', 'return a:a', 'endif', 'endfunction', 'return s:inner(6, 1)'],
      \ 'nested, white': ["func!\t s:tab ()", 'return 8', ':: endfu', 'return s:tab()'],
      \ 'nested, list': ['let r = 1', 'func Inner', 'return r'],
      \ 'indent': ['if 1', 'for i in [1]', 'while 0', 'endwhile', 'endfor', 'elseif 1', 'try', 'finally', 'endtry', 'endif'],
      \ 'empty': [], 'blank': ['', '  ', '" endfunc', 'return 9'],
      \ 'bars': ['let x = 1 | return x'], 'name only': ['endfunctio', 'return 1'], 'other end': ['endfor'],
      \ }
for [g:name, g:lines] in items(g:bodies)
  for g:end in ['endfunc', '  :endfunction', 'endfunc | let g:after = 1', 'endfunc " comment', 'endfunc! x', 'endf']
    let g:after = 0
    call Try('body ' .. g:name .. ', ' .. g:end, join(['func! Body()'] + g:lines + [g:end, 'let g:after += 2'], "\n"))
    call Note('after it', g:after)
    call Try('it reads', 'func Body')
    call Try('it gives', 'echo Body()')
    silent! delfunc Body
  endfor
endfor
let g:deep = map(range(52), '"func! D" .. v:val .. "()"')
call Try('nested too deep', join(g:deep + repeat(['endfunc'], 52), "\n"))
let g:long = map(range(3000), '"let x" .. v:val .. " = " .. v:val')
call Try('long body', join(['func! Long()'] + g:long + ['return x2999', 'endfunc'], "\n") .. "\necho Long()")

" Ranges.
call setline(1, range(1, 12))
func Each()
  call add(g:lines, [line('.'), getline('.'), a:firstline, a:lastline])
  if getline('.') % 2
    delete
  endif
endfunc
let g:lines = []
call Try('range, each line', '3,7call Each()')
call Note('range, each line', [g:lines, getline(1, '$')])
func Whole() range
  call add(g:lines, [line('.'), a:firstline, a:lastline])
  exe a:firstline .. ',' .. a:lastline .. 'move $'
endfunc
let g:lines = []
call Try('range', '2,4call Whole()')
call Note('range', [g:lines, getline(1, '$'), line('.')])
let g:lines = []
call Try('range behind the end', '1,$call Each() | 1,$call Each()')
call Note('range behind the end', [g:lines, getline(1, '$')])

" The stack and :defer.
func Stack()
  return [substitute(expand('<stack>'), '\S*/', '', 'g'), len(getstacktrace())]
endfunc
func s:stack()
  return Stack()
endfunc
call Note('stack', map(s:stack(), {_, v -> substitute(v, '<SNR>\d\+', '<SNR>N', '')}))
func Deferred(x)
  call add(g:lines, a:x)
endfunc
func WithDefer()
  defer Deferred(1)
  defer Deferred(2)
  defer Deferred()
  return 'x'
endfunc
let g:lines = []
call Try('defer', 'echo WithDefer()')
func WithGone()
  defer Deferred(3)
  delfunc Deferred
endfunc
call Try('defer a deleted one', 'call WithGone()')
call Note('deferred', g:lines)

" The profiler.
exe 'profile start' g:profile
profile func Prof*
func Profiled(n)
  let x = a:n

  if x > 1
    return Profiled2(x)
  endif
endfunc
func Profiled2(n)
  let y = a:n +
        \ 1
endfunc
func Unseen()
  call Profiled(5)
endfunc
call Profiled(1)
call Unseen()
func! Profiled2(n)
  return 3
endfunc
call Profiled(2)
delfunc Profiled
profile dump
call writefile([json_encode(g:out)], g:result)
qa!
"""

AUTOLOAD = """
func tab#one(x)
  return a:x + 1
endfunc
func tab#two()
  return 'two'
endfunc
func other#name()
endfunc
"""


def without_times(report: str) -> list[str]:
    """The report with only the counts: a time has a fraction."""
    lines = []
    for line in report.splitlines():
        words = [word for word in line.split() if not word.replace(".", "").isdigit() or "." not in word]
        lines.append(" ".join(words))
    # The two sorted tables are in the order of the times.
    return sorted(lines)


def run(binary: str) -> tuple[list, list[str], str]:
    with tempfile.TemporaryDirectory(prefix="user-function-table-") as root:
        base = Path(root).resolve()
        root = str(base)
        (base / "rt" / "autoload").mkdir(parents=True)
        (base / "rt" / "autoload" / "tab.vim").write_text(AUTOLOAD)
        script = base / "functions.vim"
        script.write_text(SCRIPT)
        result, profile = base / "result.json", base / "profile.txt"
        done = subprocess.run(
            [binary, "--headless", "-u", "NONE", "-i", "NONE", "-n",
             "--cmd", "set nomore columns=200 lines=60",
             "--cmd", f"set rtp^={base / 'rt'}",
             "--cmd", f"let g:result = '{result}' | let g:profile = '{profile}'",
             "-S", str(script)],
            env=editor_env(binary, base), cwd=base, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120, check=False,
        )
        messages = (done.stderr + done.stdout).replace(root, "ROOT")
        if not result.exists():
            raise SystemExit(f"{binary}: no result, exit {done.returncode}\n{messages[-2000:]}")
        values = json.loads(result.read_text().replace(root, "ROOT"))
        return values, without_times(profile.read_text().replace(root, "ROOT")), messages


def main() -> int:
    binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    expected, actual = run(str(oracle_path())), run(binary)
    failures = 0
    for want, got in zip(expected[0], actual[0]):
        if want != got:
            failures += 1
            print(f"DIFF {want[0]}\n  nvim {want[1]!r}\n  rvim {got[1]!r}")
    if len(expected[0]) != len(actual[0]):
        failures += 1
        print(f"DIFF: nvim has {len(expected[0])} results, rvim {len(actual[0])}")
    if expected[1] != actual[1]:
        failures += 1
        print(f"DIFF profile\n  nvim {expected[1]}\n  rvim {actual[1]}")
    if expected[2] != actual[2]:
        failures += 1
        print(f"DIFF messages\n  nvim {expected[2]!r}\n  rvim {actual[2]!r}")
    print(f"user functions: {len(expected[0])} results, {failures} differences")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
