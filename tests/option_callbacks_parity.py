#!/usr/bin/env python3
"""The functions that options and prompt buffers name are called, kept and dropped as in Neovim 0.12.6.

'completefunc', 'omnifunc', 'thesaurusfunc', 'tagfunc', 'findfunc', 'operatorfunc', 'quickfixtextfunc',
the F entries of 'complete' and prompt_setcallback() get a function name, a funcref, a partial, a lambda
and a Lua function, with :set, :setlocal and :setglobal, from a script with <SID> and s: names, and
values that are refused. Functions set their own option, delete themselves, wipe their buffer out, throw
and collect garbage while they run.
"""
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parent.parent
from _editor_env import editor_env, oracle_path  # noqa: E402

PROBE = r"""
let g:out = []
let g:log = []
let v:testing = 1
set complete=. completeopt=menuone,noselect shortmess+=c nomore
func Add(name, value)
  call add(g:out, [a:name, substitute(string(a:value), '<SNR>\d\+_\|<lambda>\d\+\|<Lua \d\+[^>]*>', '#', 'g'), v:errmsg])
  let v:errmsg = ''
endfunc
func Try(name, code)
  let v:errmsg = ''
  try
    let l:r = execute(a:code)
  catch
    let l:r = v:exception
  endtry
  call Add(a:name .. ' ' .. a:code, l:r)
endfunc
func Fill(findstart, base)
  call add(g:log, ['Fill', a:findstart, a:base])
  return a:findstart ? 0 : [a:base .. 'one', a:base .. 'two']
endfunc
func More(extra, findstart, base) dict
  call add(g:log, ['More', a:extra, a:findstart, a:base, get(self, 'k', '')])
  return a:findstart ? 0 : [a:extra .. 'x', a:extra .. 'y']
endfunc
func Tags(pattern, flags, info)
  call add(g:log, ['Tags', a:pattern, a:flags, sort(keys(a:info))])
  return [#{name: a:pattern, filename: 'Xtags.txt', cmd: '1'}]
endfunc
func Find(arg, complete)
  call add(g:log, ['Find', a:arg, a:complete])
  return ['Xone.txt', 'Xtwo.txt']
endfunc
func Op(type)
  call add(g:log, ['Op', a:type, line("'["), line("']")])
endfunc
func Qf(info)
  call add(g:log, ['Qf', a:info.quickfix, a:info.start_idx, a:info.end_idx])
  return map(range(a:info.start_idx, a:info.end_idx), '"line " .. v:val')
endfunc
func Prompt(text)
  call add(g:log, ['Prompt', a:text])
endfunc
let g:dict = {'k': 'self', 'More': function('More')}
lua function LuaFill(s, b) return s == 1 and 0 or { 'lua' .. b } end
lua function LuaOne(a) vim.g.lua_seen = type(a) == 'table' and 'table' or tostring(a); return {} end
let g:uses = [['completefunc', "\<C-X>\<C-U>"], ['omnifunc', "\<C-X>\<C-O>"], ['thesaurusfunc', "\<C-X>\<C-T>"], ['complete', "\<C-N>"]]
let g:fills = ['Fill', 'function("Fill")', 'funcref("Fill")', 'function("More", ["p"], g:dict)', 'function("More", ["q"], {"k": "own"})',
      \ '{a, b -> a ? 0 : ["lam" .. b]}', '{a, b -> Fill(a, b)}', 'v:lua.LuaFill']
func Run(what)
  let g:log = []
  try
    if a:what =~# '\C^\%(completefunc\|omnifunc\|thesaurusfunc\|complete\)$'
      let l:key = g:uses[index(map(copy(g:uses), 'v:val[0]'), a:what)][1]
      call feedkeys("ofo" .. l:key .. "\<C-N>\<C-Y>\<Esc>", 'xt')
      let l:r = getline('.')
    elseif a:what ==# 'tagfunc'
      let l:r = map(taglist('some'), 'v:val.name')
    elseif a:what ==# 'findfunc'
      let l:r = getcompletion('find X', 'cmdline')
    elseif a:what ==# 'operatorfunc'
      call feedkeys('g@l', 'xt')
      let l:r = line('.')
    else
      call setqflist([#{bufnr: bufnr(), lnum: 1, text: 'a'}, #{bufnr: bufnr(), lnum: 1, text: 'b'}])
      copen
      let l:r = getline(1, '$')
      cclose
    endif
  catch
    let l:r = v:exception
  endtry
  call Add('run ' .. a:what, [l:r, g:log])
endfunc
func Set(command, option, value)
  let l:v = a:option ==# 'complete' && a:value !=# '' ? 'F' .. a:value : a:value
  call Try('set', a:command .. ' ' .. a:option .. '=' .. escape(l:v, " |\"\\") .. '')
endfunc
"--- every kind
for g:use in g:uses
  for g:f in g:fills
    " A comma ends an entry of 'complete'.
    if g:use[0] ==# 'complete' && g:f =~# ','
      let g:f = substitute(g:f, ',', '\\,', 'g')
    endif
    enew!
    call Set('set', g:use[0], g:f)
    call Run(g:use[0])
    call garbagecollect(1)
    call test_garbagecollect_now()
    call Run(g:use[0])
  endfor
  call Set('set', g:use[0], g:use[0] ==# 'complete' ? '' : '')
  call Run(g:use[0])
endfor
let g:others = [['tagfunc', 'Tags', '{p, f, i -> Tags(p, f, i)}', 'v:lua.LuaOne'], ['findfunc', 'Find', '{a, c -> Find(a, c)}', 'v:lua.LuaOne'],
      \ ['operatorfunc', 'Op', '{t -> Op(t)}', 'v:lua.LuaOne'], ['quickfixtextfunc', 'Qf', '{i -> Qf(i)}', 'v:lua.LuaOne']]
for [g:o, g:name; g:rest] in g:others
  for g:f in [g:name, 'function("' .. g:name .. '")', 'funcref("' .. g:name .. '")', 'function("' .. g:name .. '", [], g:dict)'] + g:rest + ['']
    enew!
    call Set('set', g:o, g:f)
    call Run(g:o)
    call test_garbagecollect_now()
    call Run(g:o)
    call Add('seen', get(g:, 'lua_seen', ''))
  endfor
endfor
"--- values that are refused
for g:o in ['completefunc', 'omnifunc', 'thesaurusfunc', 'complete', 'tagfunc', 'findfunc', 'operatorfunc', 'quickfixtextfunc']
  for g:command in ['set', 'setlocal', 'setglobal']
    enew!
    exe 'set ' .. g:o .. '&'
    call Set('set', g:o, 'Fill')
    for g:f in ['NoSuch', 's:Fill', '<SID>Fill', '1', '12', 'function("NoSuch")', 'function(', 'function(1)', 'funcref("len")', 'funcref("NoSuch")', '{', '{}', '{a}', '{a ->', '{a -> b', '{-> NoSuch()}', '[]', 'a b', 'v:lua', 'v:lua.', 'v:lua.none', 'len', 'a.b', '#x', 'x#y']
      call Set(g:command, g:o, g:f)
      call Add('value', [eval('&' .. g:o), eval('&l:' .. g:o), eval('&g:' .. g:o)])
    endfor
    if index(['completefunc', 'omnifunc', 'thesaurusfunc', 'complete'], g:o) >= 0
      call Run(g:o)
    endif
    enew!
    call Add('value', [eval('&' .. g:o), eval('&l:' .. g:o), eval('&g:' .. g:o)])
    exe 'set ' .. g:o .. '&'
  endfor
endfor
"--- local and global
func FillA(a, b)
  return a:a ? 0 : ['A' .. a:b]
endfunc
func FillB(a, b)
  return a:a ? 0 : ['B' .. a:b]
endfunc
func TagsA(...)
  return [#{name: 'A', filename: 'x', cmd: '1'}]
endfunc
func TagsB(...)
  return [#{name: 'B', filename: 'x', cmd: '1'}]
endfunc
func FindA(...)
  return ['A']
endfunc
func FindB(...)
  return ['B']
endfunc
for g:o in ['completefunc', 'omnifunc', 'thesaurusfunc', 'complete', 'tagfunc', 'findfunc']
  let g:base = g:o ==# 'tagfunc' ? 'Tags' : g:o ==# 'findfunc' ? 'Find' : 'Fill'
  for g:first in ['set', 'setlocal', 'setglobal']
    for g:second in ['set', 'setlocal', 'setglobal']
      for g:value in ['B', '']
        silent! %bwipe!
        enew!
        let g:one = bufnr()
        call Set(g:first, g:o, g:base .. 'A')
        call Run(g:o)
        new
        call Run(g:o)
        call Set(g:second, g:o, g:value ==# '' ? '' : g:base .. g:value)
        call Run(g:o)
        new
        call Run(g:o)
        exe 'buffer! ' .. g:one
        call Run(g:o)
        exe 'setlocal ' .. g:o .. '<'
        call Run(g:o)
        call setbufvar(g:one, '&' .. g:o, (g:o ==# 'complete' ? 'F' : '') .. g:base .. 'B')
        call Run(g:o)
        silent! only!
        exe 'set ' .. g:o .. '&'
      endfor
    endfor
  endfor
endfor
"--- names of a script
call writefile(['func s:Fill(a, b)', '  return a:a ? 0 : ["script" .. a:b]', 'endfunc',
      \ 'func s:Any(...)', '  call add(g:log, a:000)', '  return []', 'endfunc',
      \ 'func UseScript(o, how)', '  let l:n = a:o =~# "func$" && a:o !~# "^\\%(comp\\|omni\\|thes\\)" ? "Any" : "Fill"', '  let l:p = a:o ==# "complete" ? "F" : ""',
      \ '  let l:v = [l:p .. "s:" .. l:n, l:p .. "<SID>" .. l:n, l:p .. "function(''s:" .. l:n .. "'')", l:p .. "function(\"<SID>" .. l:n .. "\")", l:p .. "{... -> s:" .. l:n .. "()}"][a:how]',
      \ '  exe "set " .. a:o .. "=" .. escape(l:v, " \"\\")', 'endfunc',
      \ 'func UseLet(o, how)', '  let l:F = [function("s:Fill"), funcref("s:Fill"), {a, b -> s:Fill(a, b)}, "s:Fill"][a:how]', '  exe "let &" .. a:o .. " = l:F"', 'endfunc',
      \ 'func NameOf(n)', '  return expand("<SID>") .. a:n', 'endfunc'], 'Xscript.vim')
source Xscript.vim
for g:o in ['completefunc', 'omnifunc', 'thesaurusfunc', 'complete', 'tagfunc', 'findfunc', 'operatorfunc', 'quickfixtextfunc']
  for g:i in range(5)
    enew!
    call Try('script', 'call UseScript("' .. g:o .. '", ' .. g:i .. ')')
    call Add('value', substitute(eval('&' .. g:o), '\d\+', 'N', 'g'))
    call Run(g:o)
    exe 'set ' .. g:o .. '&'
  endfor
  if g:o !=# 'complete'
    for g:i in range(4)
      enew!
      call Try('let', 'call UseLet("' .. g:o .. '", ' .. g:i .. ')')
      call Add('value', substitute(eval('&' .. g:o), '\d\+', 'N', 'g'))
      call Run(g:o)
      exe 'set ' .. g:o .. '&'
    endfor
  endif
endfor
"--- while it runs
let g:deed = ''
func Deed(...)
  call add(g:log, ['Deed', g:deed, a:0])
  let l:held = a:000
  exe g:deed
  call garbagecollect(1)
  sleep 1m
  call add(g:log, ['after', len(l:held)])
  return get(a:000, 0) is 1 ? 0 : ['deed']
endfunc
func Other(...)
  call add(g:log, ['Other', a:0])
  return get(a:000, 0) is 1 ? 0 : ['other']
endfunc
for g:o in ['completefunc', 'omnifunc', 'thesaurusfunc', 'complete', 'tagfunc', 'findfunc', 'operatorfunc', 'quickfixtextfunc']
  let g:p = g:o ==# 'complete' ? 'F' : ''
  for g:deed in ['set ' .. g:o .. '=' .. g:p .. 'Other', 'set ' .. g:o .. '=', 'setlocal ' .. g:o .. '=' .. g:p .. '{...->Other()}',
        \ 'delfunc! Own', 'throw "stop"', 'call NoSuch()', 'unlet! g:part', 'enew!', 'bwipe!', 'setlocal ' .. g:o .. '<', 'let g:again = Deep()']
    for g:kind in ['Own', '{...->Deed(get(a:000, 0))}', 'function("Deed", [], g:part)']
      silent! %bwipe!
      enew!
      let g:part = {'x': [1, 2]}
      let g:part.self = g:part
      func! Own(...)
        return call('Deed', a:000)
      endfunc
      let g:depth = 0
      func! Deep()
        return 1
      endfunc
      call Set('set', g:o, g:o ==# 'complete' ? substitute(g:kind, ',', '\\,', 'g') : g:kind)
      call Run(g:o)
      call Run(g:o)
      call Add('state', [eval('&' .. g:o)[:9], bufnr('$') > 0, exists('*Own')])
      exe 'set ' .. g:o .. '&'
    endfor
  endfor
endfor
"--- prompt buffers and many buffers
func PromptRun(text)
  let g:log = []
  try
    call feedkeys('i' .. a:text .. "\<CR>\<Esc>", 'xt')
    let l:r = getline(1, '$')
  catch
    let l:r = v:exception
  endtry
  call Add('prompt', [l:r, g:log])
endfunc
func Again(text)
  call add(g:log, ['Again', a:text])
  call prompt_setcallback(bufnr(), 'Prompt')
  call test_garbagecollect_now()
endfunc
func Wipe(text)
  call add(g:log, ['Wipe', a:text])
  bwipe!
endfunc
for g:cb in ['"Prompt"', 'function("Prompt")', 'function("Prompt", [], {"a": 1})', '{t -> Prompt(t)}', '"Again"', '"Wipe"', '""', '"NoSuch"', 'v:null', '0', '1', '[]']
  silent! %bwipe!
  enew!
  set buftype=prompt
  call Try('prompt', 'call prompt_setcallback(bufnr(), ' .. g:cb .. ')')
  call Try('prompt', 'call prompt_setinterrupt(bufnr(), ' .. g:cb .. ')')
  call PromptRun('hello')
  call test_garbagecollect_now()
  call PromptRun('again')
  call Try('prompt', 'call prompt_setcallback(bufnr(), "")')
  call PromptRun('last')
  set buftype=
endfor
for g:cb in ['9999, "Prompt"', '"nofile", "Prompt"', '[], "Prompt"']
  call Try('prompt', 'call prompt_setcallback(' .. g:cb .. ')')
endfor
silent! %bwipe!
let g:bufs = []
for g:i in range(40)
  enew!
  call setline(1, 'b' .. g:i)
  exe 'setlocal completefunc=function(\"More\",[' .. g:i .. '],g:dict) tagfunc={a,b,c->[{\"name\":\"t' .. g:i .. '\",\"filename\":\"x\",\"cmd\":\"1\"}]}'
  set hidden
  call add(g:bufs, bufnr())
endfor
for g:i in range(0, 39, 3)
  exe 'bwipe! ' .. g:bufs[g:i]
endfor
call test_garbagecollect_now()
for g:i in range(40)
  if bufexists(g:bufs[g:i])
    exe 'buffer! ' .. g:bufs[g:i]
    call Run('completefunc')
    call Run('tagfunc')
  endif
endfor
for g:i in range(1, 39, 3)
  exe 'bunload! ' .. g:bufs[g:i]
  exe 'buffer! ' .. g:bufs[g:i]
  call Add('unloaded', [&completefunc, &tagfunc])
  call Run('completefunc')
  call Run('tagfunc')
endfor
"""
END = r"""
call writefile(map(g:out, 'json_encode(map(v:val, "strtrans(v:val)"))'), $PARITY_OUT)
qa!
"""


def run(binary: Path, cwd: Path, script: str) -> list:
    cwd.mkdir()
    probe = cwd / "probe.vim"
    probe.write_text(script, encoding="utf-8")
    out = cwd / "out.json"
    command = [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)]
    with subprocess.Popen(
        command, env=editor_env(binary, cwd, PARITY_OUT=str(out)), cwd=cwd, stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    ) as editor:
        try:
            editor.wait(timeout=240)
        except subprocess.TimeoutExpired:
            editor.kill()
            editor.wait()
    if not out.exists():
        return [["no output", editor.returncode, ""]]
    return [json.loads(line) for line in out.read_text(encoding="utf-8").splitlines()]


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    start, *parts = PROBE.split('"--- ')
    answers = failures = 0

    def both(part: str) -> tuple:
        script = f'{start}"{part}{END}'
        with TemporaryDirectory(prefix="option-callbacks-") as directory:
            got = run(binary, Path(directory) / "rvim", script)
            return part.split("\n", 1)[0], got, run(Path(oracle_path()), Path(directory) / "nvim", script)

    # Each part has its own two editors and its own directory.
    with ThreadPoolExecutor(3) as pool:
        results = list(pool.map(both, parts))
    for name, got, want in results:
        bad = [(a, b) for a, b in zip(got, want) if a != b]
        for a, b in bad[:8]:
            print(f"{a[0]}\n  rvim {str(a[1:])[:400]}\n  nvim {str(b[1:])[:400]}")
        if len(got) != len(want) or bad or len(want) < 10:
            print(f"FAIL {name}: {len(bad)} answers differ, {len(got)} of {len(want)} answers")
            failures += 1
        answers += len(want)
    print(f"{'FAIL' if failures else 'PASS'} option_callbacks_parity: {answers} answers")
    return int(failures > 0)


if __name__ == "__main__":
    raise SystemExit(main())
