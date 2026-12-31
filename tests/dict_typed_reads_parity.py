#!/usr/bin/env python3
"""What a builtin function reads from its dictionary of options, against nvim 0.12.6.

Each key of each function gets no value and every kind of value: a number given as a string, a
string given as a number, a float, v:true, v:null, a list, a dictionary, a function, a blob. A case
runs under `:try`, where the first error is the result, and under `:silent!`, where the function goes
on after an error; the answer, the state it leaves behind and all messages are compared.
usage: dict_typed_reads_parity.py [binary]
"""

import json
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, without_time

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
VALUES = "0 1 5 -1 1.5 '' '0' '1' '7x' 'x' 'zv' v:true v:false v:null [] [1,2] {} {'a':{'b':1}} function('len') 0z01".split(" ")
MAP = "{'lhs':'zv','lhsraw':'zv','rhs':'x','mode':'n','sid':1,'lnum':3,'abbr':0}"
QF = "{'bufnr':1,'lnum':2,'text':'t','valid':1}"
# What runs, with `g:d` as the dictionary; the dictionary before the change; the keys to change.
CALLS = [
    ("[mapset(g:d), maparg('zv', 'n', 0, 1), maparg('zv', 'i', 0, 1)]", MAP,
     "lhs lhsraw lhsrawalt rhs mode abbr noremap script expr silent nowait buffer sid scriptversion lnum desc callback replace_keycodes mode_bits"),
    ("[mapset('n', 0, g:d), maparg('zv', 'n', 0, 1), maparg('5', 'n', 0, 1)]", MAP, "lhs lhsraw rhs sid buffer desc"),
    ("[mapset('i', 1, g:d), maparg('zv', 'i', 1, 1)]", MAP, "lhs lhsraw rhs abbr"),
    ("Typed('a', {-> getchar(0, g:d)})", "{}", "number simplify cursor other"),
    ("Typed('a', {-> getcharstr(-1, g:d)})", "{}", "number simplify cursor"),
    ("Typed(\"ab\\<CR>\", {-> input(g:d)})", "{'prompt':'p'}", "prompt default completion cancelreturn highlight"),
    ("Typed(\"\\<Esc>\", {-> input(g:d)})", "{'prompt':'p','default':'q'}", "prompt default completion cancelreturn"),
    ("Typed(\"ab\\<CR>\", {-> inputdialog(g:d)})", "{}", "prompt default cancelreturn"),
    ("[setqflist([g:d]), getqflist()]", QF,
     "bufnr filename module lnum end_lnum col end_col vcol nr type pattern text user_data valid"),
    ("[setqflist([{'text':'k'}, g:d], 'a'), getqflist()]", "{}", "filename bufnr text valid"),
    ("[setqflist([], 'r', g:d), getqflist({'all':1})]", "{'title':'q'}",
     "title nr id idx context items lines efm quickfixtextfunc"),
    ("[setloclist(0, [], ' ', g:d), getloclist(0, {'title':1,'context':1,'size':1})]", "{}", "title nr items lines"),
    ("getqflist(g:d)", "{}", "title nr id idx context items lines efm size winid qfbufnr"),
    ("map(filter(getscriptinfo(g:d), {_, s -> s.name =~ 'run.vim'}), {_, s -> s.sid > 0})", "{}", "name sid"),
    ("Job(['true'], g:d)", "{}",
     "cwd clear_env detach pty rpc width height stdin stdout_buffered stderr_buffered overlapped env on_exit on_stdout"),
    ("Job(['true'], g:d)", "{'pty':1}", "width height rpc stdin TERM"),
    ("Job(['sh', '-c', 'printf \"%s,%s\" \"$FOO\" \"$BAR\"'], {'env':g:d,'stdout_buffered':1,'on_stdout':'Heard'})", "{'BAR':'b'}", "FOO BAR"),
    ("sockconnect('pipe', '/nonexistent', g:d)", "{}", "rpc data_buffered on_data"),
    ("matchfuzzy([g:d, {'t':'x'}], 'x', {'key':'t'})", "{}", "t u"),
    ("matchfuzzypos([{'t':'0'}, g:d], '1', {'key':'t'})", "{}", "t"),
    ("matchfuzzy([{'t':'abc','x':'ax'}, {'t':'xa','zv':'a'}, 'a'], 'a', g:d)", "{'key':'t'}", "key limit camelcase text_cb matchseq"),
    ("matchfuzzy(['Abc', 'xaB'], 'ab', g:d)", "{}", "limit camelcase"),
    ("Insert({-> [complete(1, [g:d]), complete_info(['items','selected'])]})", "{'word':'w'}",
     "word abbr menu kind info icase dup empty equal user_data abbr_hlgroup kind_hlgroup preselect"),
    ("Insert({-> [complete(1, ['a', g:d]), complete_info(['items'])]})", "{}", "word abbr empty"),
    ("Function({-> complete_add(g:d)})", "{'word':'w'}", "word abbr menu info icase dup empty user_data"),
    ("Function({-> g:d})", "{'words':['w1','w2']}", "words refresh"),
    ("[sign_define('two', g:d), sign_getdefined('two')]", "{'text':'>>'}", "text texthl linehl numhl culhl icon priority"),
    ("[sign_define('one', g:d), sign_getdefined('one')]", "{}", "text texthl linehl numhl culhl icon priority"),
    ("[sign_define([g:d]), sign_getdefined('two')]", "{'name':'two'}", "name text priority"),
    ("[sign_place(3, 'g', 'one', 1, g:d), sign_getplaced(1, {'group':'*'})]", "{'lnum':1}", "lnum priority"),
    ("[sign_placelist([g:d]), sign_getplaced(1, {'group':'*'})]", "{'buffer':1,'name':'one','lnum':1,'id':4}", "id group name buffer lnum priority"),
    ("[sign_place(3, 'zv', 'one', 1, {'lnum':1}), sign_getplaced(1, g:d)]", "{}", "id group lnum"),
    ("[sign_place(3, '', 'one', 1, {'lnum':1}), sign_unplace('', g:d), sign_getplaced(1)]", "{}", "id buffer"),
    ("[matchadd('Search', 'x', 10, 77, g:d), getmatches()]", "{}", "conceal window"),
    ("[matchaddpos('Search', [1], 10, 78, g:d), getmatches()]", "{}", "conceal window"),
    ("[setmatches([g:d]), getmatches()]", "{'group':'Search','pattern':'x','priority':1,'id':7}", "group pattern priority id conceal pos1"),
    ("getregion([0,1,1,0], [0,2,2,0], g:d)", "{}", "type exclusive"),
    ("getregionpos([0,1,1,0], [0,2,2,0], g:d)", "{}", "type exclusive eol"),
    ("searchcount(g:d)", "{'pattern':'x'}", "recompute pattern timeout maxcount pos"),
    ("[setcharsearch(g:d), getcharsearch()]", "{'char':'c'}", "char forward until"),
    ("[setcharsearch({'char':g:d.a . 'z'}), getcharsearch().char, setcharsearch({'char':'q'}), getcharsearch().char]", "{'a':'\u00e9'}", "a"),
    ("[winrestview(g:d), winsaveview()]", "{}", "lnum col coladd curswant topline topfill leftcol skipcol"),
    ("[settagstack(1, g:d), gettagstack(1)]", "{}", "items curidx"),
    ("[settagstack(1, {'items':[g:d]}), gettagstack(1).items]", "{'tagname':'t','from':[1,1,1,0]}", "tagname from bufnr matchnr user_data"),
    ("len(getbufinfo(g:d))", "{}", "buflisted bufloaded bufmodified"),
    ("Timer(g:d)", "{}", "repeat"),
    ("expandcmd('a%', g:d)", "{}", "errmsg"),
    ("[setreg('a', g:d), getreginfo('a')]", "{'regcontents':['r']}", "regcontents regtype isunnamed points_to"),
    ("extendnew({'a':1}, g:d)", "{'b':2}", "a b"),
]
CASES = [
    (call, base, change)
    for call, base, keys in CALLS
    for change in ["", *(f"call remove(g:d, '{key}')" for key in keys.split(" ") if f"'{key}':" in base),
                   *(f"let g:d['{key}'] = {value}" for key in keys.split(" ") for value in VALUES)]
    # nvim writes the third cell of a sign text over the highlight that follows it.
    if not ("sign_define(" in call and change.startswith("let g:d['text']") and change.endswith(("1.5", "true", "false", "null")))
]
SCRIPT = r"""
let g:mapleader = ' '
func Typed(keys, Call)
  call feedkeys(a:keys, 'L')
  return a:Call()
endfunc
func Heard(id, data, event)
  let g:heard = a:data
endfunc
func Job(command, options)
  let g:heard = 'nothing'
  let id = jobstart(a:command, a:options)
  return id > 0 ? ['started', jobwait([id], 5000), g:heard] : id
endfunc
func Timer(options)
  let id = timer_start(100000, 'len', a:options)
  let info = map(timer_info(id), {_, t -> t.repeat})
  call timer_stop(id)
  return info
endfunc
" In Insert mode, and in the function that finds the matches of CTRL-X CTRL-U.
func Inside()
  try
    let g:inside = g:Call()
  catch
    let g:inside = v:exception
  endtry
  return ''
endfunc
func Insert(Call)
  let g:Call = a:Call
  let g:inside = 'not reached'
  call feedkeys("S\<C-R>=Inside()\<CR>\<Esc>", 'xt')
  return [g:inside, getline(1)]
endfunc
func Found(findstart, base)
  if a:findstart
    return 0
  endif
  call Inside()
  return type(g:inside) == v:t_dict ? g:inside : []
endfunc
func Matches()
  let g:shown = complete_info(['items'])
  return ''
endfunc
func Function(Call)
  let g:Call = a:Call
  let g:inside = 'not reached'
  let g:shown = 'not reached'
  call feedkeys("S\<C-X>\<C-U>\<C-R>=Matches()\<CR>\<Esc>", 'xt')
  return [g:inside, g:shown, getline(1)]
endfunc
func Fresh()
  for _ in range(4)
    call getchar(0)
  endfor
  silent! nunmap zv
  silent! mapclear
  silent! mapclear!
  silent! mapclear <buffer>
  silent! iabclear
  call setqflist([], 'f')
  call setloclist(0, [], 'f')
  call sign_unplace('*')
  silent! call sign_undefine()
  call sign_define('one', {'text': '1', 'icon': 'i', 'linehl': 'Search', 'texthl': 'Search'})
  call clearmatches()
  call settagstack(1, {'items': []})
  call setreg('a', '')
  silent! only!
  silent! buffer 1
  silent %delete _
  call setline(1, ['x one', 'two x', 'three'])
  call cursor(1, 1)
  messages clear
  let v:errmsg = ''
endfunc
set completefunc=Found completeopt=menuone,noinsert nomore hidden
let s:lines = []
for [s:call, s:base, s:change] in json_decode(join(readfile($CASES)))
  for s:way in ['try', 'silent!']
    call Fresh()
    let g:d = eval(s:base)
    execute s:change
    let g:got = 'nothing'
    if s:way ==# 'try'
      try
        execute 'let g:got = ' . s:call
      catch
        let g:got = v:exception
      endtry
    else
      execute 'silent! let g:got = ' . s:call
    endif
    let s:line = join([s:way, s:call, s:base, s:change, '=>', string(g:got), v:errmsg, execute('messages')], ' ')
    call add(s:lines, substitute(s:line, "\n", '|', 'g'))
  endfor
  " A write for each line would take ten times as long as all the cases.
  if len(s:lines) >= 100
    call writefile(remove(s:lines, 0, -1), $RESULT, 'aS')
  endif
endfor
call writefile(s:lines, $RESULT, 'aS')
qall!
"""


def results(binary: Path, home: Path, cases: list) -> list[str]:
    home.mkdir()
    (home / "cases").write_text(json.dumps(cases))
    (home / "run.vim").write_text(SCRIPT)
    env = editor_env(binary, str(home)) | {"CASES": str(home / "cases"), "RESULT": str(home / "result")}
    argv = [str(binary), "--clean", "-u", "NONE", "--headless", "-i", "NONE", "-n", "-S", str(home / "run.vim")]
    result = home / "result"
    try:
        done = subprocess.run(argv, env=env, cwd=home, capture_output=True, text=True, timeout=120)
    except subprocess.TimeoutExpired:
        last = result.read_text(errors="replace").splitlines()[-1:] if result.exists() else []
        raise SystemExit(f"FAIL: {binary} hangs in one of the 100 results after {last}") from None
    if not result.exists():
        raise SystemExit(f"FAIL: {binary} wrote no result (exit {done.returncode}): {done.stderr[-2000:]}")
    return without_time(result.read_bytes().decode(errors="replace")).replace(str(home), "HOME").split("\n")[:-1]


def compare(cases: list) -> int:
    """Runs the cases on nvim and on the binary of the command line; 1 when an answer differs."""
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    with tempfile.TemporaryDirectory(prefix="dict-typed-reads-") as home:
        with ThreadPoolExecutor() as pool:
            runs = [pool.submit(results, b, Path(home) / n, cases) for n, b in (("nvim", ORACLE), ("rvim", binary))]
            want, got = (run.result() for run in runs)
    different = [(w, g) for w, g in zip(want, got) if w != g]
    for w, g in different[:20]:
        print(f"nvim: {w}\nrvim: {g}")
    failed = bool(different) or not len(want) == len(got) == 2 * len(cases)
    print(f"FAIL ({len(different)} of {len(want)}, {len(got)} results)" if failed else f"PASS ({len(want)} results)")
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(compare(CASES))
