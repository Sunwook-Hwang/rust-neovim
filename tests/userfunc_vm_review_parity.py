#!/usr/bin/env python3
"""RS-044 review: compiled user-function bodies keep do_cmdline's semantics.

Each case below is one defect the independent review of #1118/#1131/#1133 found;
its key is the review item number. Every case runs in its own process (an endless
loop must not hang the suite) and its `g:r` must match the pinned nvim 0.12.6.

Item 8 (garbage collection while slot locals hold Lists/Dicts) also needs the
compiled path itself: with `v:testing` set the call must still run with slot
locals (RVI_USERFUNC_STATS_PATH) and its values must survive
test_garbagecollect_now().
"""

from __future__ import annotations

# mode: bare --clean (Lua defaults)

import json
import subprocess
import sys
import tempfile
from pathlib import Path
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]

CASES: dict[str, str] = {
    "1_return_failed_expr": r"""
function! F()
  return g:nope
  return 1
endfunction
let g:r = [execute('let g:v = F()'), g:v]
""",
    "2_error_in_finally": r"""
function! F()
  try
    let g:a = 1
  finally
    let x = Undef
    let g:b = 2
  endtry
  let g:c = 3
endfunction
" The uncaught exception ends this script; the result is read when the probe finishes.
let g:R = {-> [v:errmsg, exists('g:a'), exists('g:b'), exists('g:c')]}
call F()
""",
    "3_return_in_finally_discards": r"""
function! F()
  try
    call Nope()
  finally
    return 'fin'
  endtry
endfunction
let g:r = []
try
  call add(g:r, F())
catch
  call add(g:r, 'C:' . v:exception)
endtry
""",
    "4_condition_error_command": r"""
function! A()
  if 0
  elseif UndefElseif
  endif
endfunction
function! B()
  while UndefWhile
  endwhile
endfunction
let g:r = []
for s:f in ['A', 'B']
  try
    call call(s:f, [])
  catch
    call add(g:r, v:exception)
  endtry
endfor
""",
    "5_ret_is_retab": r"""
set tabstop=8 noexpandtab
function! F()
  ret 4
  return &tabstop
endfunction
let g:r = [F(), &tabstop]
""",
    "6_string_eval_builtins": r"""
function! F(l)
  let w = 3
  return indexof(a:l, 'v:val == w')
endfunction
function! G()
  let w = 7
  return nvim_eval('w')
endfunction
function! H()
  let w = 1
  return wait(50, 'w == 1')
endfunction
let g:r = [execute('let g:f = F([1, 2, 3])'), g:f, execute('let g:g = G()'), g:g,
      \ execute('let g:h = H()'), g:h]
""",
    "7_closure_writes_outer": r"""
function! O()
  let n = 0
  function! I() closure
    let n = 5
    return n
  endfunction
  call I()
  return n
endfunction
function! P()
  let n = 2
  function! Q() closure
    return n + 1
  endfunction
  return Q()
endfunction
let g:r = [O(), P()]
""",
    "8_gc_marks_slots": r"""
let v:testing = 1
function! MkDict()
  return {'a': [4, 5]}
endfunction
function! Fill()
  let g:junk = []
  for i in range(3000)
    call add(g:junk, [i, 'x' . i, {'k': i}])
  endfor
endfunction
function! F()
  let l = range(3)
  let d = MkDict()
  call test_garbagecollect_now()
  call Fill()
  return string(l) .. string(d)
endfunction
let g:r = F()
""",
    "8_gc_timer_getchar": r"""
set updatetime=20
let g:r = 'unset'
function! MkDict()
  return {'a': [4, 5]}
endfunction
function! Fill()
  let g:junk = []
  for i in range(3000)
    call add(g:junk, [i, 'x' . i, {'k': i}])
  endfor
endfunction
function! Store(s)
  let g:r = a:s
endfunction
function! Work(t)
  let l = range(3)
  let d = MkDict()
  call garbagecollect()
  let c = getchar()
  call Fill()
  call Store(string(l) .. string(d))
endfunction
call timer_start(300, {-> feedkeys('x', 't')})
call timer_start(50, 'Work')
""",
    "9_let_self_readonly": r"""
function! D() dict
  let self = 1
  return 2
endfunction
function! R() range
  let firstline = 3
  return 4
endfunction
let g:d = {'f': function('D')}
let g:r = [execute('let g:v = g:d.f()'), g:v, execute('let g:w = R()'), g:w]
""",
    "10_return_trailing_chars": r"""
function! F()
  return 1 2
endfunction
let g:r = [execute('let g:v = F()'), g:v]
""",
    "11_misnested_blocks": r"""
function! F()
  let i = 0
  while i < 3
    let i += 1
    if 1
  endwhile
  endif
  return i
endfunction
let g:r = [execute('let g:v = F()'), g:v]
""",
    "A_testing_call_args": r"""
let v:testing = 1
function! MkList()
  return ['xa', 'xb', 'c']
endfunction
function! Cb(s)
  call test_garbagecollect_now()
  let g:junk = []
  for i in range(2000)
    call add(g:junk, ['y' . i, 'z' . i])
  endfor
  return a:s
endfunction
function! Opts()
  return {'text_cb': function('Cb')}
endfunction
function! F()
  let m = matchfuzzy(MkList(), 'x', Opts())
  return string(m)
endfunction
let g:r = F()
""",
    "B_only_pure_builtins": r"""
function! F()
  let w = 1
  call nvim_feedkeys(":let w = 9\r", 'x', 0)
  return w
endfunction
let g:r = F()
""",
    "C_call_is_ex_call": r"""
function! G()
  return 1
endfunction
function! A()
  call 1
endfunction
function! B()
  call G() + 1
endfunction
function! C()
  call G
endfunction
let g:r = [execute('call A()'), execute('call B()'), execute('call C()')]
""",
}


PROLOGUE = r"""
function! FinishProbe(...)
  call writefile([json_encode(exists('g:R') ? g:R() : g:r)], $PROBE_OUT)
  qa!
endfunction
call timer_start(str2nr($PROBE_WAIT), 'FinishProbe')
"""

# Cases whose result is ready only after timers ran.
WAIT_MS = {"8_gc_timer_getchar": 700}


def run(binary: str, td: Path, name: str, tag: str, vimruntime: str | None) -> tuple[object, dict]:
    probe = td / f"{name}.vim"
    probe.write_text(PROLOGUE + CASES[name], encoding="utf-8")
    out = td / f"{name}_{tag}.json"
    stats = td / f"{name}_{tag}.stats"
    env = editor_env(binary)
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    env["PROBE_OUT"] = str(out)
    env["PROBE_WAIT"] = str(WAIT_MS.get(name, 0))
    env["RVI_USERFUNC_STATS_PATH"] = str(stats)
    try:
        subprocess.run(
            [binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-S", str(probe)],
            env=env,
            capture_output=True,
            text=True,
            timeout=15,
        )
    except subprocess.TimeoutExpired:
        return "TIMEOUT", {}
    got = json.loads(out.read_text(encoding="utf-8")) if out.exists() else "NO_OUTPUT"
    st = json.loads(stats.read_text(encoding="utf-8")) if stats.exists() else {}
    return got, st


def main() -> int:
    rvi = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "build/reovim/bin/nvim")
    ref = oracle_path()
    if not ref:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    failed = 0
    with tempfile.TemporaryDirectory(prefix="userfunc-review-") as td_str:
        td = Path(td_str)
        for name in CASES:
            got, st = run(rvi, td, name, "rvi", str(ROOT / "runtime"))
            want, _ = run(ref, td, name, "nvim", None)
            if got != want:
                failed += 1
                print(f"FAIL userfunc_vm_review_parity {name}: rvi={got!r} nvim={want!r}", file=sys.stderr)
            # A use-after-free is not observable without a sanitizer: a builtin that calls
            # back into script code (matchfuzzy text_cb) must keep the l: dict path.
            if name == "A_testing_call_args" and st.get("slot_calls", 1) != 0:
                failed += 1
                print(f"FAIL userfunc_vm_review_parity {name}: ran with slot locals: {st!r}", file=sys.stderr)
            if name == "8_gc_marks_slots" and st.get("slot_calls", 0) < 1:
                failed += 1
                print(f"FAIL userfunc_vm_review_parity {name}: no slot-local call ran: {st!r}", file=sys.stderr)
    if failed:
        return 1
    print(f"PASS userfunc_vm_review_parity ({len(CASES)} cases identical to nvim)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
