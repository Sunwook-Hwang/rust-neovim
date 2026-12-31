#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity of builtins with every number and type of their arguments: the assertions, execute() and the
other captures of messages, input(), rpcstart(), termopen(), expand(), strftime() and setcharsearch().

A builtin gets the arguments that are there, and no value that ends them. A NULL Dictionary, List or String counts as an
empty one, but not in the text of an assertion, and no assertion changes the values that it compares.

usage: builtin_missing_args_parity.py <binary>
"""

from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

ROWS = r"""
assert_fails("echoerr 1", "")
assert_fails("call foo()", v:_null_string)
assert_fails("call foo()", [])
assert_fails("call foo()", v:_null_list)
assert_fails("call foo()", ["E117"])
assert_fails("call foo()", ["E117","x"])
assert_fails("call foo()", ["x"])
assert_fails("call foo()", [{}])
assert_fails("call foo()", ["E117",{}])
assert_fails("call foo()", ["a","b","c"])
assert_fails("call foo()", "E117", "m", 9)
assert_fails("call foo()", "E117", "m", -1, "ctx")
assert_fails("call foo()", "E117", "m", -1, v:_null_string)
assert_fails("call foo()", "E117", "", 9)
assert_fails("call foo()", 5)
assert_fails("call foo()", "E1", "m", "x")
assert_fails(12, "E9")
assert_fails(12)
assert_fails([])
assert_fails("call foo()","E9","","q")
assert_equal(g:d1,g:d2)
assert_equal(g:d1,g:d2,"")
assert_equal(g:d1,g:d2,v:_null_string)
assert_equal(g:d1,v:_null_dict)
assert_equal({},{"a":1},[1])
assert_notequal(g:d1,g:d1,"q")
assert_match("a","b","m")
assert_match([],"b")
assert_match({},[])
assert_notmatch("a","a")
assert_match(12,3)
assert_exception("x")
assert_beeps("norm! \<esc>")
assert_nobeep("norm! \<esc>")
assert_beeps("echo 1")
assert_beeps([])
assert_nobeep([])
assert_beeps(12)
assert_inrange(1,2,3)
assert_inrange(1.5,2,3,"m")
assert_inrange(1,2,"x")
assert_inrange(1,2,3,4)
assert_inrange(5,1,3)
assert_report([])
assert_report(12)
assert_report("x")
assert_true(0)
assert_true(1.0,"m")
assert_false("x")
assert_equalfile("a",[])
assert_equalfile("/nonex","b","m")
test_garbagecollect_now()
test_write_list_log([])
test_write_list_log("x")
strftime("%Y",0)
strftime([])
expand([])
expand("%",0,1)
tagfiles()
windowsversion()
setcharsearch([])
setcharsearch({"char":"x","forward":1,"until":0})
setcharsearch(v:_null_dict)
getcharsearch()
execute("echo 1")
execute([])
execute(["echo 1","echo 2"],"silent!")
execute("echo 1",[])
execute({})
execute(v:_null_list)
inputsave()
inputrestore()
ctxpop()
timer_stopall()
last_buffer_nr()
rpcstart(1)
rpcstart("x",[1])
rpcstart("x",3)
rpcstop("x")
rpcstop(99)
termopen("x",3)
termopen([])
input([])
input("a","b",[])
inputdialog({"prompt":[]})
input("a","b","zz")
keys(api_info())
strptime("%Y",[])
strptime([], "x")
strptime("%Y","x")
input({"prompt":"p"}, 1)
input({"completion":[]})
input({"completion":"zz"})
input({"highlight":[]})
execute(["echo 1", "echo execute(\"echon 2\")"])
execute("echon 1")
execute("echo 1", "")
execute("echoerr 1", "silent!")
win_execute(win_getid(), "echo 7")
win_execute(win_getid(), ["echo 7", "echo 8"], "silent")
win_execute(0, "echo 7")
nvim_exec2("echo 1", {"output":1})
nvim_exec2("echon 1", {"output":1})
nvim_exec2("echon 12", {"output":1})
nvim_exec2("echo 1 | echo execute(\"echo 2\") | echo 3", {"output":1})
nvim_exec2("echo 1", {})
nvim_exec2("echo 1 | throw 5", {"output":1})
nvim_cmd({"cmd":"echo","args":["5"]}, {"output":1})
nvim_cmd({"cmd":"echo","args":["nvim_exec2(\"echo 6\", {\"output\":1})"]}, {"output":1})
nvim_cmd({"cmd":"echo","args":["5"]}, {})
execute("call nvim_exec2(\"throw 1\", {\"output\":1})", "silent!")
execute("echo \"after\"")
expand("%",[])
expand("%",0,[])
expand("*.none",1,1)
expand("*.none",0)
"""

SCRIPT = r"""
set nomore
let g:d1 = {'a': 1, 'b': 2} | let g:d2 = {'a': 1, 'c': 3}
let g:out = []
func Row(row)
  let v:errors = []
  let result = 'no result'
  try
    let result = eval(a:row)
  catch
    let result = v:exception
  endtry
  let errors = map(copy(v:errors), {_, text -> substitute(text, '^.\{-}\zeline \d', '', '')})
  call add(g:out, a:row .. ' => ' .. string(result) .. ' ' .. string(errors))
endfunc
for row in readfile($ROWS_IN)
  call Row(row)
endfor
call add(g:out, string([g:d1, g:d2]))
try
  throw 'abc'
catch
  for row in ['assert_exception("b")', 'assert_exception("x", "m")', 'assert_exception([])', 'assert_exception({"a":1})']
    call Row(row)
  endfor
endtry

" The lines of standard input answer the prompts, one each.
func Asked(row)
  call add(g:out, a:row .. ' => ' .. string(eval(a:row)))
endfunc
call Asked('input(v:_null_dict)')
call Asked('input({})')
call Asked('input({"prompt": "a\nb", "default": "d", "cancelreturn": [1]})')
call Asked('input("p", "d")')
call Asked('inputsecret("p")')
call Asked('inputdialog("p", "d", "c")')
call writefile(g:out, $ROWS_OUT)
qall!
"""


def run(binary, directory, name):
    script, rows, out = directory / "rows.vim", directory / "rows", directory / f"{name}.out"
    script.write_text(SCRIPT)
    rows.write_text(ROWS.strip() + "\n")
    env = editor_env(binary) | {"ROWS_IN": str(rows), "ROWS_OUT": str(out), "NVIM_LOG_FILE": str(directory / "log")}
    done = subprocess.run([binary, "-es", "-u", "NONE", "-i", "NONE", "-n", "-S", str(script)], cwd=directory, env=env,
                          capture_output=True, text=True, timeout=60, input="one\ntwo\nthree\nfour\nfive\nsix\n")
    assert out.exists(), f"{name} rc={done.returncode}\n{done.stderr}"
    return out.read_text().splitlines()


def main():
    with tempfile.TemporaryDirectory() as directory:
        directory = Path(directory)
        want = run(str(pinned_nvim()), directory, "nvim")
        got = run(str(Path(sys.argv[1]).resolve()), directory, "rvim")
    print("\n".join(want)) if "-v" in sys.argv else None
    assert len(want) > 116, want
    wrong = [f" nvim {a}\n rvim {b}" for a, b in zip(want, got, strict=False) if a != b]
    assert not wrong and len(want) == len(got), "\n".join(wrong)
    print(f"builtin_missing_args_parity: OK ({len(want)} rows)")


if __name__ == "__main__":
    main()
