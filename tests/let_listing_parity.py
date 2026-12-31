"""`:let` without a value and the `v:` variables the editor sets give nvim 0.12.6's results.

Every scope is listed with values of every type, a String that was never set, `:filter` and odd
names. The second half reads `v:` variables where the editor stores them: `v:option_*`, `v:char`,
`v:lnum`, `v:count`, `v:shell_error`, `v:event`, and lambdas that use a local variable.

Usage: let_listing_parity.py [rvi-binary]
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
func Show(tag, text) abort
  for line in split(a:text, "\n", 1)
    if line !~# '^v:\(progpath\|progname\|argv\|servername\|starttime\|stderr\|windowid\|scrollstart\|testing\|lua\)\>'
      call add(g:out, a:tag .. ' | ' .. strtrans(line))
    endif
  endfor
endfunc
func Named() abort
endfunc
let s:values = [0, -7, 1.5, 1.0e30, '', 'text', "tab\there", '한글', "\x01\x80", [], [1, [2, 'x']], {}, {'k': {'n': []}},
      \ 0z, 0z0102FF, v:true, v:null, function('Named'), function('Named', [1]), {-> 1}, repeat('long ', 60)]
let s:n = 0
for s:value in s:values
  for s:scope in ['g', 'b', 'w', 't', 's']
    exe 'let ' .. s:scope .. ':' .. s:scope .. '_' .. s:n .. ' = s:value'
  endfor
  let s:n += 1
endfor
unlet s:value
let g:['odd name'] = 1
let g:[''] = 'empty key'
let g:['name%d'] = '%s'
let g:a_very_long_variable_name_past_column_22 = 1
func Locals(arg, ...) abort
  let number = 4
  let text = 'x'
  let l:['odd key'] = [1]
  let l:list = [a:arg]
  call Show('l:', execute('let l:'))
  call Show('mixed', execute('let number text a:arg g:g_1 l:list a:000'))
  call Show('filter l', execute('filter /te/ let l:'))
endfunc
call Locals('argument', 2)
for s:cmd in ['let g:', 'let b:', 'let w:', 'let t:', 'let s:', 'let v:', 'let', 'let l:', 'let a:', 'let x:', 'let g: b:',
      \ 'let b: | let g:g_1', 'filter /g_1/ let g:', 'filter! /_/ let g:', 'filter /b:b_[12]$/ let b:', 'filter /^v:t_/ let v:',
      \ 'let g:g_1', 'let g:g_9 g:g_12 g:g_17', 'let g:none', 'let g:g_1 g:none g:g_2', 'let g:g_10[1]', 'let g:{"g_1"}',
      \ 'let g:g_1 !', 'let v:none_here', 'let v:count v:char', 'let g:g_12.k', 'let g:', 'silent let b:']
  try
    call Show(s:cmd, execute(s:cmd))
  catch
    call add(g:out, s:cmd .. ' => ' .. v:exception)
  endtry
endfor

let s:names = ['new', 'old', 'oldlocal', 'oldglobal', 'command', 'type']
func Options() abort
  return map(copy(s:names), 'eval("v:option_" .. v:val)')
endfunc
autocmd OptionSet * call add(g:out, 'OptionSet ' .. expand('<amatch>') .. ' ' .. string(Options()))
set tabstop=3
setlocal shiftwidth=5 nowrap
setglobal textwidth=44
set number&
autocmd! OptionSet
call add(g:out, 'after ' .. string(Options()))

autocmd InsertCharPre * call add(g:out, 'char ' .. string(v:char)) | let v:char = v:char ==# 'x' ? 'YZ' : v:char ==# 'q' ? '' : v:char
exe "normal! iaxqé\<C-v>u20ac한\<Esc>"
autocmd! InsertCharPre
call add(g:out, string(getline(1, '$')) .. string(v:char))
func Format() abort
  call add(g:out, 'format ' .. v:lnum .. ' ' .. v:count .. ' ' .. string(v:char))
  return 0
endfunc
func Indent() abort
  call add(g:out, 'indent ' .. v:lnum)
  return v:lnum
endfunc
call setline(1, ['one two', 'three', 'four'])
set formatexpr=Format() indentexpr=Indent()
normal! gggqG
normal! 2Ggqj
normal! gg=G
call add(g:out, string(getline(1, '$')) .. v:lnum .. string(v:char))
autocmd TextYankPost * call add(g:out, 'yank ' .. string(v:event))
normal! ggyy
autocmd! TextYankPost
call add(g:out, 'event ' .. string(v:event))
call system('exit 3')
call add(g:out, 'shell ' .. v:shell_error)
call system('true')
call add(g:out, 'shell ' .. v:shell_error)
func Closures(arg) abort
  let local = 5
  return [map([1, 2], {_, v -> v + local}), map([1], {-> a:arg}), string({-> local})[:8], map([3], {_, local -> local}),
        \ call({-> l:local}, [])]
endfunc
call add(g:out, string(Closures('argument')))
call writefile(g:out, g:result)
qall!
"""


def rows(binary: Path, directory: Path, tag: str) -> list[str]:
    script, result = directory / "probe.vim", directory / tag
    script.write_text(PROBE)
    subprocess.run(
        [binary, "--clean", "--headless", "--cmd", f"let g:result = '{result}'", "-S", script],
        cwd=directory, env=editor_env(binary, directory), stdin=subprocess.DEVNULL, capture_output=True, timeout=120, check=False,
    )
    lines = result.read_text(errors="surrogateescape").split("\n")
    return [line for line in lines if "g:result" not in line and " result " not in line]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory() as name:
        directory = Path(name).resolve()
        want, got = rows(Path(ORACLE), directory, "nvim"), rows(binary, directory, "rvim")
    bad = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in bad[:8]:
        print(f"nvim {a!r}\nrvim {b!r}")
    if bad or len(want) != len(got) or len(want) < 558:
        print(f"FAIL: {len(bad)} rows differ; {len(want)} and {len(got)} rows")
        return 1
    print(f"PASS: {len(want)} rows")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
