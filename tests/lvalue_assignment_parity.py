#!/usr/bin/env python3
"""Every way to name a target of :let, :const, :unlet, :lockvar, :unlockvar and :for, with every
assignment operator, value type and malformed form: message, v:errmsg, exception and the variables
afterwards are those of nvim 0.12.6.

Each statement runs twice from the same state: under :try, where the first message ends it, and
under :silent!, where it goes on after a message. The whole product takes minutes, so one run takes
a seeded sample of it: --share 1 runs everything.
"""
from __future__ import annotations

import argparse
import random
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _editor_env import editor_env, pinned_nvim  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

PRELUDE = r"""
set nocompatible
function! Watch(d, k, v) abort
  call add(g:seen, [a:k, a:v])
endfunction
function! Reset() abort
  silent! redir END
  " :delfunction may have taken it.
  execute "function! F(...) abort\nreturn 1\nendfunction"
  " :const and :lockvar outlive a statement.
  silent! unlockvar! g:
  for name in ['n', 'f', 's', 'l', 'd', 'z', 'w', 'P', 'nd', 'nl', 'nb', 'locked', 'lockitem', 'fixeddict', 'x', 'newvar', 'a', 'b', 'c', 'rest', 'i']
    silent! execute 'unlockvar! g:' .. name
    silent! execute 'unlet! g:' .. name
  endfor
  let g:seen = []
  let g:n = 5
  let g:f = 1.5
  let g:s = 'str'
  let g:l = [1, 'two', [3, 4], {'k': 5}, 0z0102]
  let g:d = {'a': 1, 'l': [1, 2, 3], 'd': {'x': 1}, 'b': 0z010203, 's': 'dstr', 'F': function('F')}
  let g:z = 0z00112233
  let g:w = {'old': 1, 'str': 's'}
  call dictwatcheradd(g:w, '*', 'Watch')
  let g:P = function('F', [1])
  let g:nd = v:_null_dict
  let g:nl = v:_null_list
  let g:nb = v:_null_blob
  let g:locked = [1, [2], {'q': 1}]
  lockvar! g:locked
  let g:lockitem = {'free': 1, 'held': 2}
  lockvar g:lockitem.held
  let g:fixeddict = {'q': 1}
  lockvar 1 g:fixeddict
  let g:x = 'n'
  let g:i = 1
  let $LVP = 'env'
  let @q = 'reg'
  set tabstop=8 textwidth=0 noignorecase comments=:b
endfunction
function! State() abort
  let out = []
  for name in ['n', 'f', 's', 'l', 'd', 'z', 'w', 'P', 'nd', 'nl', 'nb', 'locked', 'lockitem', 'fixeddict', 'newvar', 'a', 'b', 'c', 'rest', 'i', 'seen']
    call add(out, name .. '=' .. (has_key(g:, name) ? string(g:[name]) .. islocked('g:' .. name) : '-'))
  endfor
  call add(out, 'held' .. (has_key(g:, 'lockitem') && type(g:lockitem) == 4 && has_key(g:lockitem, 'held') ? islocked('g:lockitem.held') : '-'))
  call add(out, 'item' .. (has_key(g:, 'l') && type(g:l) == 3 && len(g:l) > 2 ? islocked('g:l[0]') .. islocked('g:l[2]') : '-'))
  call add(out, 'dl' .. (has_key(g:, 'd') && type(g:d) == 4 && has_key(g:d, 'l') ? islocked('g:d.l') : '-'))
  return join(out + [$LVP, string(exists('$LVP')), @q, &ts, &tw, &ic, &com], ' ')
endfunction
let s:out = []
function! Try(command) abort
  call Reset()
  let v:errmsg = ''
  let e = ''
  try
    execute a:command
  catch
    let e = v:exception
  endtry
  call add(s:out, substitute('try ' .. a:command .. ' => ' .. e .. ' | ' .. v:errmsg .. ' | ' .. State(), '\n', '<NL>', 'g'))
endfunction
function! Quiet(command)
  call Reset()
  let v:errmsg = ''
  let shown = execute(a:command .. " | let g:n += 100", 'silent!')
  call add(s:out, substitute('sil ' .. a:command .. ' => ' .. shown .. ' | ' .. v:errmsg .. ' | ' .. State(), '\n', '<NL>', 'g'))
endfunction
"""

TARGETS = r"""
g:n
g:f
g:s
g:l
g:d
g:z
g:P
g:newvar
g:l[0]
g:l[1]
g:l[-1]
g:l[ 1 ]
g:l[9]
g:l[-9]
g:l['1']
g:l['x']
g:l[[]]
g:l[1.5]
g:l[2][0]
g:l[2][5]
g:l[3].k
g:l[3].new
g:l[3]['k']
g:l[4][0]
g:l[4][2]
g:l[4][3]
g:l[0][0]
g:l[1][0]
g:l.a
g:l[0:1]
g:l[1:]
g:l[:1]
g:l[:]
g:l[ 1 : 2 ]
g:l[3:1]
g:l[9:]
g:l[0:99]
g:l[-2:-1]
g:l[0:1][0]
g:l[0:1].a
g:l[0
g:l[
g:l[]
g:l[0:
g:l[0:1
g:l[nope]
g:l[0][nope]
g:l[(]
g:d.a
g:d['a']
g:d["a"]
g:d.new
g:d['new']
g:d['']
g:d[1]
g:d[1.5]
g:d[[]]
g:d[{}]
g:d[F()]
g:d.l[1]
g:d.l[0:1]
g:d.l[7]
g:d.d.x
g:d.d.y
g:d.d.y.z
g:d.new.z
g:d.new[0]
g:d.b[1]
g:d.b[0:1]
g:d.a.b
g:d.s[0]
g:d.F
g:d.F.x
g:d.
g:d.-
g:d[0:1]
g:d[:]
g:d['a'
g:d.a-b
g:z[0]
g:z[3]
g:z[4]
g:z[5]
g:z[-1]
g:z[0:1]
g:z[2:]
g:z[:1]
g:z[3:1]
g:z[0:9]
g:z[0][0]
g:z.a
g:w.old
g:w.str
g:w.new
g:w['old']
g:nd.a
g:nd['a'].b
g:nl[0]
g:nl[0:1]
g:nb[0]
g:nb[1]
g:locked
g:locked[0]
g:locked[1][0]
g:locked[2].q
g:locked[2].z
g:locked[0:1]
g:lockitem.free
g:lockitem.held
g:lockitem.new
g:fixeddict.q
g:fixeddict.new
g:{g:x}
g:{g:x}ew
g:{'d'}.a
g:{'d'}.new
g:{'l'}[1]
g:{'l'}[1:2]
g:{'z'}[1]
g:{'n'
g:{nope}
g:{}
g:{'d'}[nope]
g:nope[0]
g:nope.a
nope[0]
g:n[0]
g:n.a
g:f[0]
g:s[0]
g:s[0:1]
g:P[0]
g:P.a
g:1x
g:
g:['n']
g:['newvar']
g:.n
g:.newvar
v:count
v:count.a
v:errmsg
v:version
v:lua
v:lua.x
v:true
v:nope
v:['count']
v:['nope']
v:.nope
v:oldfiles[0]
b:changedtick
b:
b:lv
w:lv
t:lv
s:lv
l:lv
l:
l:.lv
a:lv
a:0
a:000[0]
a:.lv
lower
Upper
g:Upper
g:d.Upper
1x
x:y
g:a:b
g:a#b
g:a#b.c
$LVP
$LVPNEW
$
$LVP.x
@q
@Q
@"
@
@q.x
&ts
&tabstop
&g:ts
&l:ts
&tw
&ic
&com
&nope
&
&ts.x
[g:a]
[g:a, g:b]
[g:a, g:b, g:c]
[g:a; g:rest]
[g:a, g:b; g:rest]
[g:a, g:b, g:c; g:rest]
[g:l[0], g:d.new]
[g:l[9], g:d.new]
[g:d.new, g:l[9]]
[ g:a , g:b ; g:rest ]
[$LVP, @q]
[$LVP, &com]
[g:a g:b]
[g:a, ]
[g:a,, g:b]
[]
[; g:rest]
[g:a; g:b; g:c]
[g:a; g:b, g:c]
[g:a
[g:a, g:b] x
""".strip("\n").split("\n")

PART = 1000  # statements for one editor
TIMEOUT = 120

VALUES = ["7", "'v'", "[8, 9]", "0zAABB", "{'n': 1}", "1.25", "v:null", "function('F')", "nope"]
# Values that matter for a target only with a plain `=`.
MORE_VALUES = ["v:true", "''", "[]", "0z", "[8, 9, 10]", "300", "-1", "'0x1f'", "'g'", "v:_null_list", "v:_null_dict", "g:P", "copy(g:l)"]
OPERATORS = ["+=", "-=", "*=", "/=", "%=", ".=", "..="]
SPACED = ["let {t}=7", "let {t}  =  7", "let {t} x = 7", "let {t}", "let {t} =", "let {t} += ", "let {t}, g:b = [1, 2]", "let {t} | let g:b = 2"]
COMMANDS = ["unlet {t}", "unlet! {t}", "unlet {t} g:s", "unlet {t}x", "unlet g:s {t} | let g:b = 1",
            "lockvar {t}", "lockvar! {t}", "lockvar 0 {t}", "lockvar 2 {t}", "unlockvar {t}", "unlockvar! {t}",
            "const {t} = 7", "const {t} = [1, 2]", "const {t} += 1", "if 0 | let {t} = 7 | unlet {t} | endif",
            "for {t} in [1, 2] | let g:c = 3 | endfor", "for {t} in [[1, 2], [3, 4]] | endfor", "for {t} in [] | endfor",
            "for {t} in 0z0102 | endfor", "for {t} in 'xy' | endfor", "for {t} in {{}} | endfor", "for {t} in", "for {t}",
            "let g:b = islocked(\"{q}\")", "redir => {t} | echo 'hi' | redir END", "redir =>> {t} | echo 'hi' | redir END",
            "call {t}()", "delfunction {t}", "delfunction! {t}", "function {t}",
            "let g:b = exists(\"{q}\")"]
EXTRA = r"""
let g:l[1 || nope] = 5
let g:l[g:l[0]] = 5
let g:l[remove(g:l, 0)] = 5
let g:l[1:1] = [7, 8]
let g:l[1:2] = [7]
let g:l[1:] = [7, 8, 9, 10, 11, 12]
let g:l[0:1] += [1, 2]
let g:l[0:1] += [1, []]
let g:z[0:1] = 0z01
let g:z[0:1] = 0z010203
let g:z[4] = 256
let g:d.l += [4]
let g:d.new += 1
let g:nope += 1
let g:nope .= 'x'
let [g:a, g:b] += [1, 2]
let [g:n, g:s] .= ['1', '2']
let [g:n, g:f] += [1, 2]
let [g:a, g:b] = [1]
let [g:a, g:b] = [1, 2, 3]
let [g:a; g:rest] = [1]
let [g:a, g:b; g:rest] = [1, 2]
let [g:a] = {}
let [g:a, g:b] = v:_null_list
let g:['lower'] = function('F')
let g:lower = {-> 1}
let g:d.lower = {-> 1}
let g:n = g:n + (
let $LVP = 1 | let $LVP .= 2
let $LVP .= 'x' | let @q .= 'y'
let $LVP += 1
let @q += 1
let &ts += 2
let &ts .= 2
let &com .= ',:d'
let &com += 1
let &ic = 'x'
let &ts = 'abc'
let &ts = []
let &tw = 1.5
let &g:tw = 3 | let &l:tw = 4 | let g:n = &g:tw .. &l:tw
let $LVP = []
let @q = []
let @q = ['a', 'b']
let @q = {}
unlet g:l[0] g:l[0]
unlet g:l[0:1] g:d.a $LVP
unlet g:d.a g:d.a
unlet g:d.a g:nope g:d.l
unlet! g:nope g:nope.x g:d.a
unlet g:n[0] g:s
unlet g:w.old
unlet g:l[3:1]
unlet g:l[1:99]
unlet g:z[0]
unlet @q
unlet &ts
unlet $LVPNOPE
unlet
lockvar g:l[0:1] | let g:l[0] = 7
lockvar g:l[0] | unlockvar g:l[0] | let g:l[0] = 7
lockvar 1 g:l | let g:l[0] = 7
lockvar 1 g:l | call add(g:l, 1)
lockvar 3 g:d | let g:d.d.x = 2
lockvar $LVP
lockvar @q
unlockvar g:locked[1] | let g:locked[1][0] = 3
for [g:a, g:b] in [[1, 2], [3]] | endfor
for [g:a; g:rest] in [[1, 2, 3]] | endfor
for g:d[g:n] in [1, 2] | let g:n += 1 | endfor
for g:l[g:i] in [1, 2] | let g:i += 1 | endfor
for $LVP in ['p', 'r'] | endfor
for @q in ['p', 'r'] | endfor
for &ts in [2, 4] | endfor
for g:a, in [1] | endfor
unlet $
unlet $ g:s
unlet $LVP g:s | let g:b = 1
unlet $LVP[0]
lockvar $LVP g:s | let g:s = 1
unlet g:l[0 | let g:b = 1
unlet g:l[nope] g:s | let g:b = 1
unlet {g:nope}x g:s | let g:b = 1
unlet! {g:nope}x g:s | let g:b = 1
unlet g:{'s'} g:{'n'} | let g:b = 1
unlet g:{'s'}= g:n
if 0 | unlet g:l[0] $LVP g:{'s'} | let g:b = 1 | endif
let v:lua.x = 1
let v:lua .= 'x'
let v:lua.='x'
let v:lua = 1
let v:['lua'] = 1
unlet v:['lua']
unlet v:lua.x
let g:['a b'] = 1
let g:['1x'] = 1
let g:[''] = 1
let g:l[0] = g:l | let g:l[0] += g:l | let g:n = len(g:l) | let g:l[0] = 0
let g:l[0] = g:l | let g:l[0] .= 'x' | let g:l[0] = 0
let g:d.me = g:d | let g:d.me += 1 | unlet g:d.me
let g:d.l = g:l | let g:d.l += g:d.l
let g:l[0] = v:_null_list | let g:l[0] += [3] | let g:l[0] += v:_null_list
let g:d.b = v:_null_blob | let g:d.b += 0z01
let g:w.s = 'a' | let g:w.s .= 'b' | let g:w.s += 2 | let g:w.s .= [1]
let g:w.f = 1.5 | let g:w.f .= 'x' | let g:w.f *= 2
let g:w.l = [1] | let g:w.l += [2] | let g:w.l += 2 | unlet g:w.l
let g:['lower'] .= 'x'
let v:['nope'] = 1
let g:d[''] = 1
unlet g:d['']
redir => g:s | echo 1 | redir => g:t | echo 2 | redir END
redir => g:s | echo 1 | redir =>> g:s | echo 2 | redir END
redir => g:d.new | echo 1 | unlet g:d | redir END
redir => g:s | echo 1 | let g:s = [1] | redir END
redir => g:s | echo 1 | lockvar g:s | redir END | unlockvar g:s
redir => {g:nope}x | redir END
redir => {g:nope}x extra | redir END
redir => 1x | redir END
redir => g:s x | redir END
""".strip("\n").split("\n")


# nvim 0.12.6 takes a Blob or the text of :redir for a List here and crashes; rvi reports E709.
LIST_RANGES = ["g:l[0:1]", "g:l[1:]", "g:l[:1]", "g:l[:]", "g:l[ 1 : 2 ]", "g:l[3:1]", "g:l[0:99]", "g:l[-2:-1]", "g:d.l[0:1]",
               "g:{'l'}[1:2]"]
# nvim takes the length of an expanded name from two unrelated addresses here; rvi answers as for g:z[1].
EXPANDED_BLOB = {"unlet g:{'z'}[1]": "Vim(unlet):E108: No such variable: \"g:z\"", "unlet! g:{'z'}[1]": "", "lockvar g:{'z'}[1]": "",
                 "unlockvar! g:{'z'}[1]": "", "let g:b = islocked(\"g:{'z'}[1]\")": ""}


def undefined_in_nvim(command: str) -> bool:
    if command.startswith(("delfunction", "function", "call")) and "g:{" in command:
        return True  # whether E884 comes depends on the order of two allocations
    if "g:{'z'}" in command and not command.startswith(("let g:{", "const", "for")):
        return True
    return any(target in command for target in LIST_RANGES) and (" 0z" in command or command.startswith("redir"))


def rvi_alone(binary: Path) -> list[str]:
    """The statements that crash nvim, against what rvi is to answer."""
    ranges = [f"let {t} {op} 0zAABB" for t in LIST_RANGES if t != "g:l[3:1]" for op in ["=", *OPERATORS]]
    ranges += ["redir => g:l[:1] | echo 'hi' | redir END", "let [g:a, g:l[0:1]] = [1, 0zAA]", "for g:l[0:1] in [0zAA] | endfor"]
    want = {**{command: "E709: [:] requires a List or Blob value" for command in ranges}, **EXPANDED_BLOB}
    got = run(binary, list(want))
    if len(got) != 2 * len(want):
        return [f"rvi answered {len(got)} of {2 * len(want)}: {got[-1:]}"]
    fails = []
    for i, (command, error) in enumerate(want.items()):
        shown = got[2 * i].split(" => ", 1)[1].split(" | n=")[0].rsplit(" | ", 1)[0]
        kept = "l=[1, 'two', [3, 4], {'k': 5}, 0z0102]0 " in got[2 * i] and "z=0z001122330 " in got[2 * i]
        if not kept or (not shown.endswith(error) if error else shown != ""):
            fails.append(f"{command!r}: {got[2 * i][:300]!r}")
    return fails


def quote(text: str) -> str:
    return "'" + text.replace("'", "''") + "'"


def statements() -> list[str]:
    out = []
    for target in TARGETS:
        fields = {"t": target, "q": target.replace("\\", "\\\\").replace('"', '\\"')}
        out += [f"let {target} = {value}" for value in VALUES + MORE_VALUES]
        out += [f"let {target} {op} {value}" for op in OPERATORS for value in VALUES]
        closed = target.count("[") == target.count("]") and target.count("{") == target.count("}")
        # An open bracket swallows the :endif or :endfor after it.
        out += [form.format(**fields) for form in SPACED + COMMANDS if closed or "| end" not in form]
    return [command for command in out if not undefined_in_nvim(command)]


def run(binary: Path, todo: list[str]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        lines = [PRELUDE]
        for command in todo:
            lines += [f"call Try({quote(command)})", f"silent! call Quiet({quote(command)})"]
        lines += [f"call writefile(s:out, {quote(str(out))})", "qa!"]
        script.write_text("\n".join(lines) + "\n")
        env = editor_env(binary, tmp, LC_ALL="en_US.UTF-8")
        try:
            done = subprocess.run([str(binary), "-u", "NONE", "-i", "NONE", "--headless", "-S", str(script)], env=env,
                                  cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=TIMEOUT)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        if not out.exists():
            return [f"NO OUTPUT rc={done.returncode} {done.stderr[-400:]!r}"]
        return out.read_text(errors="replace").splitlines()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", nargs="?", default=str(ROOT / "rvim"))
    parser.add_argument("--seed", type=int, default=20261224)
    parser.add_argument("--share", type=int, default=8, help="run one in SHARE of the generated statements")
    args = parser.parse_args()
    rvi = Path(args.binary).resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    everything = statements()
    todo = random.Random(args.seed).sample(everything, len(everything) // args.share) + EXTRA
    parts = [todo[i:i + PART] for i in range(0, len(todo), PART)]
    got, want = ([line for part in parts for line in run(binary, part)] for binary in (rvi, ORACLE))
    if len(want) != 2 * len(todo):
        print(f"FAIL the oracle answered {len(want)} of {2 * len(todo)} cases: {want[-1:]}")
        return 1
    fails = 0
    for i, w in enumerate(want):
        g = got[i] if i < len(got) else "<missing>"
        if g != w:
            fails += 1
            if fails <= 15:
                at = next((k for k, (x, y) in enumerate(zip(g, w)) if x != y), min(len(g), len(w)))
                at = max(at - 40, 0)
                print(f"FAIL {todo[i // 2]!r}\n     rvi ={g[at:at + 200]!r}\n     nvim={w[at:at + 200]!r}")
    for alone in rvi_alone(rvi):
        fails += 1
        print(f"FAIL {alone}")
    print(f"lvalue_assignment_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
