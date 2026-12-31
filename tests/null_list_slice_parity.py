#!/usr/bin/env python3
"""Slicing a NULL list (v:_null_list[:], [a:b], slice()) and the rest of the null List/Dict/Blob
builtins behave like nvim 0.12.6 (NULL Dict cases too).

rvim segfaulted: list_slice_index dereferenced the NULL list ((*list).slice) instead of
treating it as an empty list. Found by Vim oldtest test_listdict Test_null_list.

Usage: null_list_slice_parity.py [rvi-binary]
"""


from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _nvim_oracle import pinned_nvim
from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()
PROBE = r"""
let g:out = []
func Case(e) abort
  try
    let g:out += [a:e .. ' = ' .. string(eval(a:e))]
  catch
    let g:out += [a:e .. ' !! ' .. v:exception]
  endtry
  call writefile(g:out, $PARITY_OUT)
endfunc
let l = v:_null_list
for s:e in ['l[:]', 'l[:2]', 'l[0:0]', 'l[1:]', 'l[-1:]', 'l[0:-1]', 'l[2:1]', 'slice(l, 0, 2)', 'slice(l, 1)',
      \ 'l[:]->len()', 'l[0]', 'v:_null_blob[:2]', 'v:_null_string[:2]', 'join(l)', 'len(l)', '[] == l', 'l + []',
      \ 'copy(l)', 'deepcopy(l)', 'get(l, 2, 5)', 'index(l, 2, 5)', 'min(l)', 'max(l)', 'repeat(l, 2)',
      \ 'flatten(copy(l))', 'reduce(l, {a, b -> a + b}, 0)', 'string(v:_null_dict)', 'items(v:_null_dict)',
      \ 'keys(v:_null_dict)', 'values(v:_null_dict)', 'len(v:_null_dict)', 'copy(v:_null_dict)',
      \ 'deepcopy(v:_null_dict)', 'get(v:_null_dict, "a", 5)', 'has_key(v:_null_dict, "a")', '{} == v:_null_dict',
      \ 'extend({"a": 1}, v:_null_dict)', 'filter(copy(v:_null_dict), 1)', 'map(copy(v:_null_dict), 1)',
      \ 'v:_null_dict["a"]', 'v:_null_dict->count(1)', 'empty(v:_null_dict)', 'max(v:_null_dict)',
      \ 'v:_null_list[:]->add(1)', 'copy(l)[:]', 'deepcopy(l)[0:0]', 'sort(copy(l))', 'uniq(copy(l))',
      \ 'reverse(copy(l))', 'l[:] is l', 'type(l[:])', 'v:_null_blob[:]', 'slice(v:_null_blob, 0, 2)',
      \ 'slice(v:_null_string, 0, 2)', 'range(0)[:]', '[1, 2, 3][5:]', '[1, 2, 3][-5:-4]']
  call Case(s:e)
endfor
func Stmt(e) abort
  let v:errmsg = ''
  try
    exe a:e
    let g:out += [a:e .. ' ok ' .. v:errmsg]
  catch
    let g:out += [a:e .. ' !! ' .. v:exception]
  endtry
  call writefile(g:out, $PARITY_OUT)
endfunc
for s:e in ['let d = v:_null_dict | let d.a = 1', 'let d = v:_null_dict | let d["a"] = 1',
      \ 'let l = v:_null_list | let l[0] = 1', 'let l = v:_null_list | let l[0:0] = [1]', 'let l = v:_null_list | let l += [1]',
      \ 'let d = v:_null_dict | unlet d.a', 'let l = v:_null_list | unlet l[0]', 'let l = v:_null_list | unlet l[:]',
      \ 'lua x = vim.fn.slice(vim.v._null_list, 0, 2)', 'call luaeval("#_A", v:_null_list)', 'call luaeval("_A", v:_null_dict)',
      \ 'call v:_null_list->sort({a, b -> a - b})', 'call v:_null_dict->filter("1")', 'call extend(v:_null_list, [1])',
      \ 'call insert(v:_null_list, 1)', 'call remove(v:_null_list, 0)', 'call remove(v:_null_dict, "a")',
      \ 'call add(v:_null_list, 1)', 'call json_encode(v:_null_list)', 'call msgpackdump([v:_null_list, v:_null_dict])',
      \ 'call function("len", v:_null_list)', 'call function("len", [[]], v:_null_dict)', 'call setqflist(v:_null_list)',
      \ 'call matchaddpos("Error", v:_null_list)', 'call setline(1, v:_null_list)', 'call string(v:_null_list[0:-1])',
      \ 'call join(v:_null_list[:], ",")', 'call list2str(v:_null_list)', 'call get(v:_null_dict, "a")']
  call Stmt(s:e)
endfor
" A NULL List/Dict used as a callback is not a Lua table. nvim 0.12.6 segfaults here
" (nlua_is_table_from_lua dereferences it), so the oracle runs the same calls on an
" empty container and rvim must behave the same with the NULL one.
let s:nd = empty($NULL_AS_EMPTY) ? v:_null_dict : {}
let s:nl = empty($NULL_AS_EMPTY) ? v:_null_list : []
for s:e in ['call call(s:nd, [])', 'call call(s:nl, [])', 'call timer_start(1, s:nd)', 'call timer_start(1, s:nl)']
  call Stmt(s:e)
endfor
for x in l[:]
endfor
for x in v:_null_list[0:0]
endfor
for [k, v] in items(v:_null_dict)
endfor
let g:out += ['done']
call writefile(g:out, $PARITY_OUT)
qa!
"""


def run(binary: Path, tmp: Path, tag: str, null_as_empty: bool = False) -> list[str]:
    probe = tmp / "probe.vim"
    probe.write_text(PROBE, encoding="utf-8")
    out = tmp / f"{tag}.out"
    env = editor_env(binary, tmp, PARITY_OUT=str(out))
    if null_as_empty:
        env["NULL_AS_EMPTY"] = "1"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "-S", str(probe)],
        env=env,
        cwd=tmp, timeout=60, check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    return out.read_text(encoding="utf-8").splitlines() if out.exists() else ["<no output>"]


def main() -> int:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    with tempfile.TemporaryDirectory(prefix="nullslice-") as d:
        tmp = Path(d)
        got, want = run(rvi, tmp, "rvi"), run(ORACLE, tmp, "nvim", null_as_empty=True)
    bad = [(g, w) for g, w in zip(got, want) if g != w]
    if len(got) != len(want):
        bad.append((f"{len(got)} lines", f"{len(want)} lines"))
    for g, w in bad:
        print(f"FAIL\n  rvi:  {g}\n  nvim: {w}")
    print(f"null_list_slice_parity: {sum(g == w for g, w in zip(got, want))}/{len(want)} match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
