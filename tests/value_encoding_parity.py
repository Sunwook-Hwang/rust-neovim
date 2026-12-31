#!/usr/bin/env python3
# mode: headless (values as text, JSON, msgpack, API objects and Lua values)
"""Every way to write a value gives what nvim 0.12.6 gives.

string(), :echo, json_encode(), msgpackdump() to lines and to a Blob, nvim_eval(), luaeval(), join(),
match() on a list and :let, for plain values, Dictionaries that stand for msgpack values (whole and
malformed ones), functions, and containers inside themselves; the text of each error with the way to
the value; json_decode() and msgpackparse() of what was written; lines of systemlist() and of a job.

Usage: value_encoding_parity.py [rvi-binary]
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
let g:clipboard = {'name':'fake','copy':{'+':{l,t->0},'*':{l,t->0}},'paste':{'+':{->[]},'*':{->[]}},'cache_enabled':0}
let g:out = []
func Note(tag, text) abort
  call add(g:out, strtrans(a:tag .. ' = ' .. a:text))
endfunc
let s:T = v:msgpack_types
func Method() dict
endfunc
let s:owner = {'name': 'o', 'f': function('Method')}
lua function _G.lua_fn() end
let s:values = {
  \ 'number': 0, 'negative': -9223372036854775807 - 1, 'big': 9223372036854775807,
  \ 'numbers': [127, 128, 255, 256, 65535, 65536, 268435455, 268435456, -1, -32, -33, -128, -129, -32768, -32769, -2147483648, -2147483649],
  \ 'floats': [0.0, -0.0, 1.5, 1.0e100, -3.0e-7, 123456789.123456789], 'inf': 1.0 / 0, '-inf': -1.0 / 0, 'nan': 0.0 / 0,
  \ 'bools': [v:true, v:false, v:null], 'text': "a'b''c\"d\\e", 'empty text': '', 'null text': v:_null_string,
  \ 'controls': "\x01\x08\x09\x0a\x0c\x0d\x1b\x1f\x7f", 'wide': "한글 é 😀 \u200b \u2028 \ufeff \ue000",
  \ 'invalid': "ab\xffcd", 'invalid end': "ab\xe2\x82", 'surrogate': "x\xed\xa0\x80y", 'overlong': "a\xc0\x80b", 'overlong slash': "\xe0\x80\xaf|", 'overlong end': "z\xc1\xbf",
  \ 'lists': [[], [[]], [1, [2, [3, [4]]]], v:_null_list], 'null list': v:_null_list, 'null dict': v:_null_dict, 'null blob': v:_null_blob,
  \ 'dicts': {'a': 1, "k'q": {'b': {}}, 'c c': [{}]}, 'mixed': [1, 'x', 2.5, v:null, 0z01, [1], 'y', {'k': 'v'}, 3, 4],
  \ 'leaves then list': [1, 2, [3], 4, 5], 'list then leaves': [[1], 2, 3], 'blob': 0z, 'blobs': [0z00, 0z0123456789, 0zFF00FF00.FF00FF00, 0zFFFFFFFF],
  \ 'long blob': repeat(0z0AFF09, 200), 'long text': repeat('x', 300), 'long list': range(20), 'many': range(70000)[:3] + repeat([7], 65533),
  \ 'long keys': {repeat('k', 31): 1, repeat('m', 32): 2, repeat('n', 260): 3},
  \ 'funcref': function('len'), 'user func': function('Note'), 'partial': function('Note', [1, 'a']), 'method': s:owner.f, 'bound': function('Note', [1], {'d': [2]}),
  \ 'empty self': function('Note', [], {}), 'args only': function('Note', [[1], {}]), 'lambda': {-> 1}, 'lua': luaeval('lua_fn'), 'lambda in list': [{-> 2}],
  \ 'null partial': exists('*test_null_partial') ? test_null_partial() : 0, 'null func': exists('*test_null_function') ? test_null_function() : 0,
  \ 'S nil': {'_TYPE': s:T.nil, '_VAL': 0}, 'S true': {'_TYPE': s:T.boolean, '_VAL': 1}, 'S false': {'_TYPE': s:T.boolean, '_VAL': 0}, 'S bool text': {'_TYPE': s:T.boolean, '_VAL': 'x'},
  \ 'S int': {'_TYPE': s:T.integer, '_VAL': [1, 3, 2147483647, 2147483647]}, 'S negative': {'_TYPE': s:T.integer, '_VAL': [-1, 0, 0, 5]}, 'S int zero': {'_TYPE': s:T.integer, '_VAL': [0, 0, 0, 5]},
  \ 'S int short': {'_TYPE': s:T.integer, '_VAL': [1, 0, 0]}, 'S int text': {'_TYPE': s:T.integer, '_VAL': [1, 0, 'a', 5]}, 'S int minus': {'_TYPE': s:T.integer, '_VAL': [1, -1, 0, 5]}, 'S int null': {'_TYPE': s:T.integer, '_VAL': v:_null_list},
  \ 'S float': {'_TYPE': s:T.float, '_VAL': 1.25}, 'S float int': {'_TYPE': s:T.float, '_VAL': 1},
  \ 'S string': {'_TYPE': s:T.string, '_VAL': ['a', "b\nc", '']}, 'S string empty': {'_TYPE': s:T.string, '_VAL': []}, 'S string null': {'_TYPE': s:T.string, '_VAL': v:_null_list}, 'S string number': {'_TYPE': s:T.string, '_VAL': ['a', 1]}, 'S string text': {'_TYPE': s:T.string, '_VAL': 'a'},
  \ 'S array': {'_TYPE': s:T.array, '_VAL': [1, [2]]}, 'S array empty': {'_TYPE': s:T.array, '_VAL': []}, 'S array dict': {'_TYPE': s:T.array, '_VAL': {}},
  \ 'S map': {'_TYPE': s:T.map, '_VAL': [['a', 1], ['b', [2]], ['c', {'d': 3}]]}, 'S map empty': {'_TYPE': s:T.map, '_VAL': []}, 'S map null': {'_TYPE': s:T.map, '_VAL': v:_null_list}, 'S map number key': {'_TYPE': s:T.map, '_VAL': [[1, 2]]},
  \ 'S map list key': {'_TYPE': s:T.map, '_VAL': [[[1, 2], [3, 4]], ['z', 5]]}, 'S map short': {'_TYPE': s:T.map, '_VAL': [['a', 1], ['b']]}, 'S map string key': {'_TYPE': s:T.map, '_VAL': [[{'_TYPE': s:T.string, '_VAL': ["n\nl"]}, 1]]}, 'S map bad key': {'_TYPE': s:T.map, '_VAL': [[{'_TYPE': s:T.string, '_VAL': [1]}, 1]]},
  \ 'S map func': {'_TYPE': s:T.map, '_VAL': [['a', 1], ['b', function('len')]]}, 'S map func key': {'_TYPE': s:T.map, '_VAL': [[function('len'), 1]]}, 'S map first func': {'_TYPE': s:T.map, '_VAL': [['a', function('len')]]},
  \ 'S ext': {'_TYPE': s:T.ext, '_VAL': [5, ["a\nb"]]}, 'S ext two': {'_TYPE': s:T.ext, '_VAL': [-5, ['ab']]}, 'S ext long': {'_TYPE': s:T.ext, '_VAL': [5, [repeat('a', 300)]]}, 'S ext range': {'_TYPE': s:T.ext, '_VAL': [128, ['ab']]}, 'S ext low': {'_TYPE': s:T.ext, '_VAL': [-128, ['a']]}, 'S ext null': {'_TYPE': s:T.ext, '_VAL': v:_null_list}, 'S ext three': {'_TYPE': s:T.ext, '_VAL': [1, ['a'], 2]},
  \ 'S three keys': {'_TYPE': s:T.nil, '_VAL': 0, 'x': 1}, 'S other list': {'_TYPE': [], '_VAL': 0}, 'S no value': {'_TYPE': s:T.nil, 'x': 1}, 'S type text': {'_TYPE': 'nil', '_VAL': 1},
  \ 'S in list': [{'_TYPE': s:T.nil, '_VAL': 0}, {'_TYPE': s:T.array, '_VAL': [{'_TYPE': s:T.map, '_VAL': [['k', 0z01]]}]}],
  \ 'func in dict': {'a': [1, {'f': function('len')}]}, 'func in partial': function('Note', [1, {'f': [function('len')]}], {'g': function('len')}), 'nan in list': [1, 0.0 / 0, 2], 'invalid in dict': {'a': ["\xff"], 'b': 1}, 'invalid key': {"\xff": 1},
  \ 'twice': [s:owner, s:owner],
  \ }
let s:l = [1, 2] | call add(s:l, s:l) | let s:values['cycle list'] = s:l
let s:d = {'a': 1} | let s:d.d = s:d | let s:values['cycle dict'] = s:d
let s:m = [[], {}] | call add(s:m[0], s:m) | let s:m[1].up = s:m | call add(s:m, s:m[0]) | let s:values['cycle deep'] = [0, {'x': s:m}]
let s:p = [['a', 1]] | call add(s:p, ['b', s:p]) | let s:values['cycle pairs'] = {'_TYPE': s:T.map, '_VAL': s:p}
let s:pm = [['a', 1]] | call add(s:pm, ['b', {'_TYPE': s:T.map, '_VAL': s:pm}]) | let s:values['cycle map'] = {'_TYPE': s:T.map, '_VAL': s:pm}
let s:a = [] | call add(s:a, {'_TYPE': s:T.array, '_VAL': s:a}) | let s:values['cycle array'] = {'_TYPE': s:T.array, '_VAL': s:a}
let s:o = {} | let s:o.f = function('Note', [s:o], s:o) | let s:values['cycle partial'] = s:o | let s:values['cycle in partial'] = s:o.f

func s:Echo(v)
  return execute('echo a:v')
endfunc
func s:Let(v)
  let g:shown = a:v
  try
    return execute('let g:shown')
  finally
    unlet g:shown
  endtry
endfunc
lua function _G.show(v) return vim.inspect(v):gsub('0x%x+', 'PTR') end
let s:ways = {
  \ 'string': {v -> string(v)}, 'echo': {v -> s:Echo(v)}, 'let': {v -> s:Let(v)},
  \ 'json': {v -> json_encode(v)}, 'msgpack': {v -> string(msgpackdump([v]))}, 'blob': {v -> string(msgpackdump([0, v, 1], 'B'))},
  \ 'join': {v -> join([v, 'x', v], '|')}, 'match': {v -> string([match([v], 'a'), matchstr(['', v], '[a-z]\+'), matchlist([v], '\(.\)\(.\)')])},
  \ 'nvim_eval': {v -> s:Api(v)}, 'lua': {v -> luaeval('show(_A)', v)}, 'execute': {v -> execute('execute "echo" string(v)')},
  \ 'printf': {v -> printf('%s|%.5S', v, v)}, 'and back': {v -> string(json_decode(json_encode(v)))}, 'pack and back': {v -> string(msgpackparse(msgpackdump([v])))},
  \ }
func s:Api(v)
  let g:api = a:v
  return luaeval('show(vim.api.nvim_get_var("api"))') .. '/' .. string(nvim_eval('g:api'))
endfunc
let s:cyclic = '^cycle'
for s:name in sort(keys(s:values))
  for s:way in sort(keys(s:ways))
    " nvim ends at an empty special list and at a container as a key that go to Lua.
    if (s:name =~# s:cyclic || s:name =~# '^S array empty\|^S map .*key') && s:way =~# 'lua\|nvim_eval'
      continue
    endif
    let v:errmsg = ''
    let s:tag = s:name .. ' ' .. s:way
    try
      call Note(s:tag, substitute(s:ways[s:way](s:values[s:name]), '\(<lambda>\)\d\+', '\1N', 'g'))
    catch
      call Note(s:tag, 'caught ' .. substitute(v:exception, '\(<lambda>\)\d\+', '\1N', 'g'))
    endtry
    try
      silent! let s:text = s:ways[s:way](s:values[s:name])
      call Note(s:tag .. ' silent', type(s:text) .. ' ' .. len(s:text) .. ' ' .. v:errmsg)
    catch
      call Note(s:tag .. ' silent', 'caught ' .. v:exception)
    endtry
  endfor
endfor
lua << EOF
local function cyc()
  local v = vim.api.nvim_eval('g:cyc')
  return show(v)
end
_G.cyc = cyc
EOF
for s:name in filter(sort(keys(s:values)), 'v:val =~ s:cyclic && v:val !~ "partial"')
  let g:cyc = s:values[s:name]
  call Note('api ' .. s:name, luaeval('cyc()'))
  " nvim ends at a special map or array inside itself.
  if s:name =~# 'pairs\|map\|array'
    continue
  endif
  call Note('lua ' .. s:name, luaeval('(function(v) return show(v) end)(_A)', g:cyc))
endfor
call Note('msgpack error index', execute('silent! call msgpackdump([1, function("len")])') .. v:errmsg)
call Note('msgpack error keeps', string(msgpackdump([1, 2])))
try
  call Note('part', string(msgpackdump([1, {'a': [function('len')]}, 2])))
catch
  call Note('part', v:exception)
endtry
silent! let s:part = msgpackdump([1, 'ab', {'a': [function('len')]}, 2])
call Note('part kept', string(s:part))

for s:text in ['', 'a', "a\n", "a\nb", "\n", "\n\n", "a\n\nb\n", "\na"]
  call writefile(split(s:text, "\n", 1), g:result .. '.in', 'b')
  for s:keep in [0, 1]
    call Note('systemlist ' .. string(s:text) .. s:keep, string(systemlist(['cat', g:result .. '.in'], '', s:keep)))
  endfor
  let g:job = []
  let s:job = jobstart(['cat', g:result .. '.in'], {'on_stdout': {j, d, e -> add(g:job, d)}, 'stdout_buffered': 1})
  call jobwait([s:job], 5000)
  call Note('job ' .. string(s:text), string(g:job))
endfor
call writefile(["nul\nin", "\n", "end\n"], g:result .. '.in')
call Note('nul', string(systemlist(['cat', g:result .. '.in'])))
let g:job = []
call jobwait([jobstart(['cat', g:result .. '.in'], {'on_stdout': {j, d, e -> add(g:job, d)}, 'stdout_buffered': 1})], 5000)
call Note('nul job', string(g:job))
call Note('sort mixed', string(sort([3, 'b', 2.5, [1], {'a': 1}, 0z01, v:true, 'a', v:null, 10])))
call Note('sort numeric', string(sort([3, 'b', 2.5, [1], v:true, 'a', 10], 'n')))
call Note('uniq mixed', string(uniq([1, 1.0, '1', "'1'", [1], [1], 'x'])))
for s:name in sort(keys(s:values))
  if s:name =~# '^S \|cycle\|func\|text\|dicts'
    let v:errors = []
    call assert_equal(s:values[s:name], 'x', s:values[s:name])
    call assert_notequal(s:values[s:name], s:values[s:name])
    call Note('assert ' .. s:name, string(v:errors))
  endif
endfor
call writefile(g:out, g:result)
qa!
"""


def rows(binary: Path, directory: Path, tag: str) -> list[str]:
    home = directory / tag
    home.mkdir()
    script, result = home / "probe.vim", home / "rows"
    script.write_text(PROBE)
    run = subprocess.run(
        [binary, "--clean", "--headless", "--cmd", f"let g:result = '{result}'", "-S", script],
        cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=120, check=False,
    )
    if not result.exists():
        raise SystemExit(f"FAIL: {tag} wrote no rows: {run.stderr[-600:]!r}")
    text = result.read_text(errors="surrogateescape").replace(str(home), "HOME")
    return text.split("\n")


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory() as name:
        directory = Path(name).resolve()
        want, got = rows(Path(ORACLE), directory, "nvim"), rows(binary, directory, "rvim")
    bad = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in bad[:8]:
        print(f"nvim {a[:400]!r}\nrvim {b[:400]!r}")
    if bad or len(want) != len(got) or len(want) < 2500:
        print(f"FAIL: {len(bad)} rows differ; {len(want)} and {len(got)} rows")
        return 1
    print(f"PASS: {len(want)} rows")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
