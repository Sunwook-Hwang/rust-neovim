"""Expressions that commands, options and callbacks evaluate match nvim 0.12.6.

The conditions of `:if`, `:elseif` and `:while`, `:eval`, `:throw` and `:cexpr`, skipped, wrong and
followed by a command; `v:val` and `v:key` in nested `filter()`, `map()` and `readdir()`; the count,
register and exception variables; `wait()`, `searchpair()` with a skip expression, 'indentexpr',
'formatexpr' and options that hold a function; every comparison of every pair of types; positions as
lists; `:breakadd expr`.

Usage: command_expression_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let g:out = []
func Note(tag, value) abort
  call add(g:out, strtrans(a:tag .. ' = ' .. string(a:value)))
endfunc
func Try(tag, lines) abort
  let v:errmsg = ''
  let g:ran = []
  try
    let l:shown = execute(a:lines)
    call Note(a:tag, [l:shown, v:errmsg, g:ran])
  catch
    call Note(a:tag, ['caught', v:exception, g:ran])
  endtry
endfunc
func Silent(tag, lines) abort
  let v:errmsg = ''
  let g:ran = []
  let l:shown = execute(a:lines, 'silent!')
  call Note(a:tag, [v:errmsg, g:ran])
endfunc
func Ran(what, value)
  call add(g:ran, a:what)
  return a:value
endfunc
let s:conditions = ['1', '0', '"0x1"', '""', '"a"', '1.5', '[]', '{}', 'v:true', 'v:null', 'nosuch',
      \ '1 +', ')', '', '1 2', 'Ran("c", 1)', 'Ran("c", [])', 'NoFunc()', '0z', 'function("len")', '1 | call Ran("bar", 0)',
      \ '1 || nosuch', '0 && nosuch', '1 || ) | call Ran("bar", 0)', "'a' . 'b'", '1 " comment', '0 ? 1 : 2 | call Ran("bar", 0)']
for s:c in s:conditions
  for s:way in ['Try', 'Silent']
    call call(s:way, ['if ' .. s:c, ['if ' .. s:c, 'call Ran("then", 0)', 'else', 'call Ran("else", 0)', 'endif']])
    call call(s:way, ['skipped if ' .. s:c, ['if 0', 'if ' .. s:c, 'call Ran("then", 0)', 'endif', 'endif', 'call Ran("end", 0)']])
    call call(s:way, ['elseif ' .. s:c, ['if 0', 'elseif ' .. s:c, 'call Ran("then", 0)', 'else', 'call Ran("else", 0)', 'endif']])
    call call(s:way, ['late elseif ' .. s:c, ['if 1', 'call Ran("then", 0)', 'elseif ' .. s:c, 'call Ran("no", 0)', 'endif']])
    call call(s:way, ['while ' .. s:c, ['while ' .. s:c, 'call Ran("in", 0)', 'break', 'endwhile', 'call Ran("end", 0)']])
    call call(s:way, ['skipped while ' .. s:c, ['if 0', 'while ' .. s:c, 'endwhile', 'endif', 'call Ran("end", 0)']])
    call call(s:way, ['eval ' .. s:c, ['eval ' .. s:c, 'call Ran("end", 0)']])
    call call(s:way, ['skipped eval ' .. s:c, ['if 0', 'eval ' .. s:c, 'endif', 'call Ran("end", 0)']])
    call call(s:way, ['throw ' .. s:c, ['throw ' .. s:c, 'call Ran("end", 0)']])
    call call(s:way, ['skipped throw ' .. s:c, ['if 0', 'throw ' .. s:c, 'endif', 'call Ran("end", 0)']])
    call call(s:way, ['cexpr ' .. s:c, ['cexpr ' .. s:c, 'call Ran("end", 0)']])
    call Note('list', map(getqflist(), 'v:val.text'))
    call call(s:way, ['lgetexpr ' .. s:c, ['lgetexpr ' .. s:c]])
    call Note('loclist', map(getloclist(0), 'v:val.text'))
  endfor
  let s:text = s:c
  func! InFunc() abort
    exe 'if ' .. s:text .. "\ncall Ran('then', 0)\nendif"
  endfunc
  call Try('in a function ' .. s:c, 'call InFunc()')
endfor
call Try('cexpr list', ['cexpr ["a", 1, "b"]', 'caddexpr "c"'])
call Note('list', map(getqflist(), 'v:val.text'))

call Note('no v:val', [exists('v:val'), exists('v:key')])
call Note('nested', map([1, 2], 'map([v:val * 10, v:key], "v:val + 1") + [v:val, v:key]'))
call Note('nested filter', filter([[1, 2], [3]], 'len(filter(copy(v:val), "v:val > 1")) > 0 && v:val[0] > 0'))
call Note('dict', map({'a': 1, 'b': 2}, 'v:key .. v:val .. len(filter({"c": 1}, "v:key == \"c\""))'))
call Try('after error', 'call map([1], "nosuch")')
call Note('no v:val', [exists('v:val'), exists('v:key')])
call Try('v:val outside', 'echo v:val')
call Try('lock v:val', 'call map([[1]], "execute(\"lockvar v:val\") .. islocked(\"v:val\")")')
call Note('indexof', [indexof([1, 5, 7], 'v:val > 4'), indexof([1], {i, v -> v > 4})])
call mkdir('dir')
for s:f in ['a1', 'b1', 'b2'] | call writefile([], 'dir/' .. s:f) | endfor
for s:e in ["v:val =~ '1'", '1', '0', '-1', "len(map([1], 'v:val')) && v:val != 'b1'", 'nosuch', '{n -> n[0] ==# "b"}', '[]']
  call Try('readdir ' .. s:e, 'call Ran(readdir("dir", ' .. (s:e[0] == '{' ? s:e : string(s:e)) .. '), 0)')
endfor
call Note('no v:val', [exists('v:val'), exists('v:key')])
call setline(1, ['if (', 'if (', ')', 'x )', ')', 'end'])
nnoremap <expr> Q Ran([v:count, v:count1, v:prevcount, v:register], '')
let g:ran = []
normal Q
normal 3Q
normal 12"aQ
normal Q
normal "_5Q
call Note('counts', g:ran)
call Note('count now', [v:count, v:count1, v:prevcount, v:register])
try
  throw 'one'
catch
  let s:seen = [v:exception, v:throwpoint != '']
  try
    throw 'two'
  catch
    call add(s:seen, v:exception)
  endtry
  call add(s:seen, v:exception)
endtry
call Note('exceptions', s:seen + [v:exception, v:throwpoint])
let @a = 'reg'
call setreg('"', 'unnamed')
call Note('getreg', [getreg(), getregtype(''), getreg('a')])
call system('exit 3')
call Note('has keeps shell_error', [has('nosuchfeature'), v:shell_error])

for s:e in ['1', '0', '"1"', 'nosuch', '[]', 'g:n > 2', '{-> 1}']
  let g:n = 3
  call Try('wait ' .. s:e, 'call Ran(wait(3, ' .. (s:e[0] == '{' ? s:e : string(s:e)) .. ', 1), 0)')
endfor
for s:skip in ['', '0', '1', 'getline(".") =~ "x"', 'nosuch', '[]', 'line(".") == 5']
  for s:at in [1, 2, 5]
    call cursor(s:at, 1)
    call Try('searchpair ' .. s:skip .. s:at, 'call Ran(searchpairpos("(", "", ")", "W", ' .. string(s:skip) .. '), 0)')
    call cursor(s:at, 1)
    call Try('back ' .. s:skip .. s:at, 'call Ran(searchpairpos("(", "", ")", "bW", {-> eval(' .. string(s:skip == '' ? '0' : s:skip) .. ')}), 0)')
    call Note('cursor', getcurpos()[1:2])
  endfor
endfor
func Indent()
  return v:lnum * 2
endfunc
for s:e in ['Indent()', 'v:lnum', '-1', 'nosuch', '"6"', '[]', 'v:lnum +', ' Indent() ', 's:']
  let &l:indentexpr = s:e
  call Try('indentexpr ' .. s:e, 'normal! 2G==')
  call Note('indent', indent(2))
endfor
func Format()
  call Ran([v:lnum, v:count, v:char], 0)
  return g:n
endfunc
for g:n in [0, 1, -1]
  for s:e in ['Format()', 'Format() + 0', 'nosuch', '[]']
    let &l:formatexpr = s:e
    call Try('formatexpr ' .. s:e .. g:n, 'normal! 2Ggqj')
  endfor
endfor
func Op(type)
  call Ran(a:type, 0)
endfunc
for s:f in ['Op', "function('Op')", "{t -> Ran('lambda ' .. t, 0)}", "funcref('Op')", "function('nosuch')", '{t -> ', 'function(', '', "function('Ran', ['partial'])"]
  call Try('opfunc ' .. s:f, ['let &opfunc = ' .. string(s:f), 'normal! g@l'])
  call Note('opfunc', &opfunc)
endfor

let s:d = {'a': 1}
let s:l = [1, 'a']
let s:P = function('Ran', ['x'], s:d)
let s:values = [1, 0, -3, 1.0, 0.5, 'a', 'A', 'b', '', "\u00e9", "\u00c9", '1', v:true, v:false, v:null, s:l, [1, 'a'], [1, 'A'], [], s:d, {'a': 1}, {'A': 1},
      \ 0z01, 0z01, 0z, function('len'), 'len', function('Ran'), s:P, function('Ran', ['x'], s:d), function('Ran', ['x']), function('Ran', ['x'], {'a': 1}), function('Ran', ['X'], s:d), v:_null_list, v:_null_dict, v:_null_string]
for s:op in ['==', '!=', '>', '>=', '<', '<=', '=~', '!~', 'is', 'isnot', '==?', '==#', '<?', '<#', '=~?', '=~#', '!~?', 'is?', 'isnot#']
  for s:i in range(len(s:values))
    let s:row = []
    for s:j in range(len(s:values))
      try
        call add(s:row, eval('s:values[s:i] ' .. s:op .. ' s:values[s:j]'))
      catch
        call add(s:row, matchstr(v:exception, 'E\d\+: .*'))
      endtry
    endfor
    call Note(s:op .. ' ' .. s:i, s:row)
  endfor
endfor
for s:ic in [0, 1]
  let &ignorecase = s:ic
  call Note('ignorecase', ['a' == 'A', ['a'] == ['A'], 'a' =~ 'A', 'a' is 'A', "\u00e9" == "\u00c9", index(['A'], 'a'), "a\u00e9b" < "A\u00c9c"])
endfor
set ignorecase&
let g:keep = [s:l == [1, 'a'], s:l, s:d]
call Note('operands stay', [g:keep, s:values[15] is s:l])

for s:t in ['a', '\d', '[', 'A']
  let v:errors = []
  call Try('assert_match ' .. s:t, ['call assert_match(' .. string(s:t) .. ', "xa1")', 'call assert_notmatch(' .. string(s:t) .. ', "xa1")'])
  call Note('errors', map(copy(v:errors), 'substitute(v:val, "^.*: ", "", "")'))
endfor
let v:errors = []
call assert_fails('nosuch', ['E492:', 'E492'])
call assert_fails('nosuch', 'E1:')
call assert_fails('call len()', 'E119:', '', 0, 'len')
call Note('assert_fails', map(copy(v:errors), 'substitute(v:val, "^.*line \\d\\+: ", "", "")'))
let v:errors = []

for s:p in [[0, 1, 1, 0], [0, 2, 3, 0], [1, 1, 1, 0], [9, 1, 1, 0], [0, 0, 1, 0], [0, 1], [], [0, -1, 1, 0], [0, 1, 2, 3], [0, 99, 1, 0], 'x', [0, 1, 1, 0, 4]]
  for s:q in [[0, 4, 2, 0], [0, 1, 1, 0], [1, 5, 1, 0], [2, 1, 1, 0], []]
    call Try('region ' .. string([s:p, s:q]), ['call Ran(getregion(s:p, s:q), 0)', 'call Ran(getregionpos(s:p, s:q, {"type": "V"}), 0)'])
  endfor
  call Try('cursor ' .. string(s:p), ['call Ran(setpos(".", s:p), 0)', 'call Ran(getcurpos(), 0)', 'call Ran(setcursorcharpos(s:p), 0)', 'call Ran(getcursorcharpos(), 0)'])
endfor
call settagstack(win_getid(), {'items': [{'tagname': 'one', 'from': [1, 2, 3, 0]}, {'tagname': 'two', 'from': [1]}, {'tagname': 'three', 'from': 'x'}, {'from': [1, 1, 1, 0]}]})
call Note('tagstack', gettagstack())

breakadd expr g:watched
call Note('breaklist', execute('breaklist'))
breakdel *
call writefile(g:out, g:result)
qa!
"""


def rows(binary: Path, directory: Path, tag: str) -> list[str]:
    home = directory / tag
    home.mkdir()
    script, result = home / "probe.vim", home / "rows"
    script.write_text(PROBE)
    subprocess.run(
        [binary, "--clean", "--headless", "--cmd", f"let g:result = '{result}'", "-S", script],
        cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=120, check=False,
    )
    text = result.read_text(errors="surrogateescape").replace(str(home), "HOME")
    return text.split("\n")


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory() as name:
        directory = Path(name).resolve()
        want, got = rows(Path(ORACLE), directory, "nvim"), rows(binary, directory, "rvim")
    bad = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in bad[:8]:
        print(f"nvim {a!r}\nrvim {b!r}")
    if bad or len(want) != len(got) or len(want) < 1000:
        print(f"FAIL: {len(bad)} rows differ; {len(want)} and {len(got)} rows")
        return 1
    print(f"PASS: {len(want)} rows")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
