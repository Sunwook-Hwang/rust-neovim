#!/usr/bin/env python3
"""Values that builtins, commands and callbacks store, by kind and content, against nvim 0.12.6.

Each row is an expression whose result a typed writer stores (`Value::set_payload`): the kind and the payload go
in together, so a result never shows one kind with the payload of another. Error paths that leave an empty result
are in the list too, because the kind has to survive them.

usage: value_writer_parity.py <binary>
"""
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROWS = r"""
getcwd() ==# $PWD
chdir('sub') ==# $PWD
chdir('..') =~# 'sub$'
chdir('/nonexistent-dir')
delete('none')
delete('')
resolve('link')
resolve('loop1')
resolve('none/x/..')
simplify('a//b/../c')
glob('*.txt')
glob('*.txt', 0, 1)
glob('*.txt', [])
glob([], 0, 1)
globpath('.,sub', '*.txt')
globpath('.,sub', '*.txt', 0, 1)
globpath('.', [])
findfile('in.txt', 'sub')
findfile('none')
findfile('in.txt', '.,sub', -1)
finddir('sub')
readfile('a.txt')
readfile('none')
readfile('a.txt', 'B')
readblob('a.txt')
readblob('a.txt', 1, 2)
readblob('a.txt', 99)
readblob('none')
writefile(0z0102, 'b.out')
writefile(['x'], 'c.out')
writefile({}, 'c.out')
mkdir('made')
mkdir('made')
mkdir('made', 'p')
mkdir('made/x/y', 'p')
isdirectory('made/x/y')
filereadable('a.txt')
argv()
argv(0)
argv(9)
argv(-1)
argc()
maparg('Q1', 'n')
maparg('Q2', 'n')
maparg('Q3', 'n')
maparg('Q1', 'n', 0, 1).rhs
maparg('Qx', 'n', 0, 1)
maparg('Qx', 'n')
mapcheck('Q', 'n') != ''
digraph_get('e:')
digraph_get('zz')
digraph_set('zz', 'x')
digraph_get('zz')
digraph_setlist([['aa', 'A'], ['bb', 'B']])
digraph_setlist([])
digraph_setlist(v:_null_list)
digraph_setlist(1)
len(digraph_getlist(1)) > 1000
getcmdtype()
getcmdline()
getcmdpos()
getcmdscreenpos()
getcmdcompltype()
getcmdcomplpat()
getcmdprompt()
fullcommand('sub')
fullcommand('zzzz')
fullcommand('')
foldtext()
foldtextresult(1)
foldtextresult(99)
synstack(1, 1)
synstack(99, 1)
synconcealed(1, 1)
system('printf "a\\nb"')
systemlist('printf "a\\nb"')
systemlist('true')
systemlist(['/nonexistent-program'])
system('exit 3') .. v:shell_error
jobstart(['/nonexistent-program'])
jobstart([])
jobstart(['true'], {'pty': v:true, 'rpc': v:true})
jobstop(9999)
jobstop('x')
rpcstart('/nonexistent-program')
rpcstop(9999)
chanclose(9999)
has('python3') + v:shell_error
getpid() > 0
localtime() > 0
reltimefloat([0, 0])
reltimefloat([1, 500000000])
reltimefloat('x')
reltimestr([0, 0])
reltimestr([])
getenv('NOT_SET_ANYWHERE')
getenv('HOME') == $HOME
get(P, 'name')
get(P, 'func')
get(P, 'dict')
get(P, 'args')
get(F, 'name')
get(F, 'func')
get(F, 'dict')
get(F, 'args')
get(F, 'none')
funcref('Add', [1])(2)
function('Add', [1], D)
function('Self', D)()
D.self()
D.bound()
deepcopy(CYCLE) is CYCLE
deepcopy(CYCLE)[1] is CYCLE
len(deepcopy(CYCLE))
deepcopy(DCYCLE).me is DCYCLE
deepcopy([[1], {'a': [2]}], 1)
deepcopy([SHARED, SHARED])
deepcopy(SHARED, 1)
copy({'a': 1.5, 'b': v:null, 'c': v:true, 'd': 0z11})
copy(v:_null_list)
copy(v:_null_dict)
copy(v:_null_blob)
copy(v:_null_string)
extendnew([1], [2])
extendnew({'a': 1}, {'b': 2})
extend([1], [2], 0)
flattennew([1, [2, [3]]])
reverse('abc')
reverse([1, 2])
submatch(0)
substitute('abc', 'b', '\=submatch(0) .. string(submatch(0, 1))', '')
substitute('abc', 'b', {m -> string(m)}, '')
strtrans("\x01a")
tr('abc', 'ab', 'xy')
tr('abc', 'ab', 'x')
tr([], 'a', 'b')
trim('  a ')
trim([])
uniq([1, 1, 2, 2, 1])
uniq(sort([3, 1, 3, 2], 'n'))
uniq(['a', 'A', 1], 'i')
sort([1.5, 'a', 0, v:true])
sort([1.5, 'a', 0, v:true, -3, 10, 9, '7', 1.4999999, v:null, -0.5], 'n')
sort([9007199254740993, 9007199254740992, 9223372036854775807, -9223372036854775807, 1.0e19, 1.0e-3], 'n')
sort([3, [1], {'a': 1}, 0z01, -1, 'z', F, 2], 'n')
sort([1/0.0, -1/0.0, 0/0.0, 1, 0], 'n')
uniq([1, 1.0, '1', 0, 'a', v:false], 'n')
sort([10, 9, 'b', 'a', 1.5])
sort([10, 9, 'b', 'A', 'a', 1.5], 'i')
sort([10, 9, 'b', 'a', 1.5], 'l')
map([1, 2], 'v:key .. v:val')
map({'a': 1}, 'v:key .. v:val')
map('ab', 'v:key .. v:val')
map(0z0102, 'v:key + v:val')
filter([1, 2, 3], {k, v -> v > 1})
reduce([1, 2, 3], {a, v -> a + v}, 0)
reduce('abc', {a, v -> v .. a})
indexof([1, 2], 'v:val == 2')
json_decode('[1, 1.5, "a", null, true, false, {"b": []}]')
json_decode('{"a": 1, "a": 2}')
json_decode('{"": 1}')
json_decode('[')
json_encode([1, 1.5, 'a', v:null, v:true, {}, []])
msgpackparse(msgpackdump([1, -1, 1.5, 'a', v:null, v:true, {'b': [2]}]))
msgpackparse(0zc1)
msgpackdump([1, 'a'], 'B')
nvim_eval('[1, 2.5, "x", v:null, v:true]')
nvim_get_option_value('tabstop', {})
nvim_get_option_value('list', {})
nvim_get_option_value('path', {})
nvim_exec2('echo 1', {'output': 1})
nvim_get_var('none')
luaeval('1')
luaeval('1.5')
luaeval('"s"')
luaeval('nil')
luaeval('true')
luaeval('{1, {a = "b"}}')
luaeval('{}')
luaeval('vim.empty_dict()')
luaeval('vim.NIL')
luaeval('_A[1] + _A[2]', [1, 2])
luaeval('function() return 7 end')()
v:lua.type(1)
v:lua.type(1.5)
v:lua.type(v:true)
v:lua.type(v:null)
v:lua.tonumber('0x10')
v:lua.vim.fn.len([1])
getbufvar(1, '')
getbufvar(1, '&')->has_key('tabstop')
getbufvar(1, '&tabstop')
getbufvar(1, '&list')
getbufvar(1, '&path')
getbufvar(1, 'none')
getbufvar(1, 'none', 'default')
getwinvar(1, '&number')
gettabvar(1, 'none', [1])
getbufvar(1, 'changedtick') > 0
bufname(1)
bufname('')
bufnr('$')
bufexists('none')
getreg('a')
getreg('a', 1, 1)
getreg('z', 1, 1)
getreginfo('a')
getreginfo('z')
sign_getdefined()
sign_getdefined('none')
sign_define('S1', {'text': 'x'})
sign_define([{'name': 'S2'}, {'name': 'S3', 'text': 'toolong'}])
sign_place(1, 'g', 'S1', '%', {'lnum': 1})
sign_place(1, 'g', 'none', '%', {'lnum': 1})
sign_unplace('g', {'id': 1})
sign_unplace('g', {'id': 9})
sign_jump(1, 'g', '%')
sign_undefine('S1')
sign_undefine('none')
taglist('none')
gettagstack()
settagstack(1, {'items': []})
settagstack(1, 1)
shiftwidth()
cindent(1)
lispindent(1)
indent(99)
diff_filler(1)
diff_hlID(1, 1)
matchfuzzy(['abc', 'xbz'], 'b')
matchfuzzypos(['abc', 'xbz'], 'b')
matchadd('Error', 'x') > 0
matchdelete(9999)
wordcount().chars
str2float('1.5')
abs(-1)
abs(-1.5)
and(5, 'x')
eval('[1,')
eval('')
execute('echo 1')
""".strip().split("\n")

SETUP = r"""
let g:out = []
let g:last = 0
func Add(a, b) abort
  return a:a + a:b
endfunc
func Self() dict
  return self.v
endfunc
func Va(...)
  return [a:0, a:000, a:]
endfunc
func Row(text)
  let v:errmsg = ''
  let value = 'NONE'
  let what = ''
  try
    let value = eval(a:text)
  catch
    let what = v:exception
  endtry
  let text = type(value) .. ' ' .. string(value)
  call add(g:out, a:text .. ' => ' .. text .. ' | ' .. what .. ' | ' .. v:errmsg)
endfunc
func Command(text)
  let v:errmsg = ''
  let what = ''
  try
    exe a:text
  catch
    let what = v:exception
  endtry
  call add(g:out, a:text .. ' => ' .. what .. ' | ' .. string([v:errmsg, v:searchforward, v:hlsearch, g:last, v:errors]))
endfunc
let D = {'v': 5, 'Add': function('Add'), 'self': function('Self')}
let D.bound = function('Self', {'v': 6})
let P = function('Add', [1], D)
let F = function('Add')
let CYCLE = [1]
call add(CYCLE, CYCLE)
let DCYCLE = {}
let DCYCLE.me = DCYCLE
let SHARED = [1]
call mkdir('sub')
call writefile(['one', 'two'], 'a.txt')
call writefile(['in'], 'sub/in.txt')
call system('ln -s a.txt link; ln -s loop2 loop1; ln -s loop1 loop2')
nnoremap Q1 :echo 1<CR>
nnoremap Q2 <Nop>
lua vim.keymap.set('n', 'Q3', function() end, {desc = 'described'})
args a.txt sub/in.txt
let @a = "one\ntwo\n"
"""

COMMANDS = r"""
let v:errmsg = 5
let v:errmsg = []
let v:errmsg = {}
let v:errmsg = 'text' .. v:errmsg
let v:searchforward = 0
let v:searchforward = 'x'
let v:searchforward = []
let v:searchforward = 1
let v:hlsearch = 1
let v:hlsearch = 0
let v:hlsearch = {}
let v:val = 3
call map([1, 2], 'map([v:val], "v:val + v:key")')
call assert_fails('nosuchcommand', 'E492', '', 9, 'context')
call assert_fails('nosuchcommand', 'E492', '', -1)
call assert_equal({'a': 1, 'b': 2}, {'a': 1, 'b': 3})
call assert_equal([1], {'a': 1})
let v:errors = 5
call assert_true(0)
let v:errors = []
let g:last = Va(1, 'a', [])
let g:last = Va()
for [a, b] in [[1, 'x'], [2, []]] | let g:last = [a, b] | endfor
for c in 'añb' | let g:last = c | endfor
for c in 0z0102 | let g:last = c | endfor
let [q; g:last] = [1, 2, 3]
let str = 'a' | let str ..= 1.5 | let g:last = str
let str = 'a' | let str ..= []
unlet v:errmsg
""".strip().split("\n")


def probe() -> str:
    lines = [SETUP]
    lines += [f"call Row({quoted(row)})" for row in ROWS]
    lines += [f"call Command({quoted(row)})" for row in COMMANDS]
    lines += ["call Row('get(v:, \"errors\")')", "call writefile(g:out, $OUT)", "qall!"]
    return "\n".join(lines) + "\n"


def quoted(text: str) -> str:
    return "'" + text.replace("'", "''") + "'"


def run(binary: Path, home: Path) -> list[str]:
    work = home / "work"
    work.mkdir(parents=True)
    script, out = home / "probe.vim", home / "out"
    script.write_text(probe())
    result = subprocess.run(
        [binary, "--clean", "--headless", "-n", "-S", script],
        env=editor_env(binary, home, OUT=str(out)), cwd=work, capture_output=True, timeout=120, check=False,
    )
    if not out.exists():
        raise SystemExit(f"FAIL: {binary} wrote nothing: {result.stderr[-600:]!r}")
    text = out.read_text(errors="replace").replace(str(home), "HOME")
    # The number of a Lua mapping is a registry slot, which nvim and rvim count differently.
    return re.sub(r"<Lua \d+", "<Lua N", text).split("\n")


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="writer-") as directory:
        tmp = Path(directory).resolve()
        want, got = run(pinned_nvim(), tmp / "nvim"), run(binary, tmp / "rvim")
    failed = [(nvim, rvim) for nvim, rvim in zip(want, got) if nvim != rvim]
    for nvim, rvim in failed[:20]:
        print(f"nvim {nvim[:300]}\nrvim {rvim[:300]}")
    if len(want) < len(ROWS) + len(COMMANDS):
        raise SystemExit(f"FAIL: the probe stopped early, {len(want)} rows")
    if failed or len(want) != len(got):
        raise SystemExit(f"FAIL: {len(failed)} of {len(want)} rows differ (rvim made {len(got)})")
    print(f"PASS: {len(want)} rows are the same")


if __name__ == "__main__":
    main()
