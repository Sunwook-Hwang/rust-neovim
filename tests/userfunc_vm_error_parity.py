#!/usr/bin/env python3
"""Error and exception paths of Vimscript user functions match official Neovim (RS-044).

A compiled user-function body must keep do_cmdline's error semantics:
1. An `:if` whose condition fails to evaluate skips its `:else` branch too.
2. An error inside a function called from a `:try` aborts the rest of the body
   (it becomes an exception), with the same `v:exception`.
3. An error inside the function's own `:try`/`:finally` skips the rest of the try
   body, runs the finally clause, and rethrows to the caller.
4. Same through a nested call, as in runtime `GetLuaIndent()` (outer try/finally
   around `return Inner()`), and for a function marked `abort`.
5. Errors outside any try keep running the next line (no `abort` flag), and the
   displayed messages are the same.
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

PROBE = r"""
let g:t = {}
function! IfErr()
  let r = []
  if UndefIf
    call add(r, 'then')
  else
    call add(r, 'else')
  endif
  call add(r, 'end')
  return r
endfunction
function! ElseifErr()
  let r = []
  if 0
    call add(r, 'a')
  elseif UndefElseif
    call add(r, 'b')
  else
    call add(r, 'c')
  endif
  call add(r, 'end')
  return r
endfunction
function! BodyErr()
  let g:t.body = ['start']
  let x = UndefBody
  call add(g:t.body, 'after')
  return 1
endfunction
function! TryErr()
  let g:t.tryerr = []
  try
    call add(g:t.tryerr, 1)
    let x = UndefTry
    call add(g:t.tryerr, 2)
  finally
    call add(g:t.tryerr, 'fin')
  endtry
  call add(g:t.tryerr, 'after')
  return 1
endfunction
function! Inner()
  call add(g:t.nested, 'i1')
  let x = UndefInner
  call add(g:t.nested, 'i2')
  return 5
endfunction
function! Outer()
  let g:t.nested = []
  try
    return Inner()
  finally
    call add(g:t.nested, 'fin')
  endtry
endfunction
function! AbortErr() abort
  let g:t.abort = ['start']
  let x = UndefAbort
  call add(g:t.abort, 'after')
endfunction
function! NoTryErr()
  let g:t.notry = ['start']
  let x = UndefNoTry
  call add(g:t.notry, 'after')
  return 'ret'
endfunction

let g:t.if = IfErr()
let g:t.elseif = ElseifErr()
for s:f in ['BodyErr', 'TryErr', 'Outer']
  try
    let g:t[s:f . '_ret'] = call(s:f, [])
  catch
    let g:t[s:f . '_exc'] = v:exception
  endtry
endfor
let g:t.abort_ret = AbortErr()
let g:t.notry_ret = NoTryErr()
let g:t.notry_msgs = split(execute('silent! call NoTryErr()'), "\n")
call writefile([json_encode(g:t)], $PROBE_OUT)
qa!
"""


def run(binary: str, td: Path, tag: str, vimruntime: str | None) -> dict:
    probe = td / "probe.vim"
    probe.write_text(PROBE, encoding="utf-8")
    out = td / f"out_{tag}.json"
    env = editor_env(binary)
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    env["PROBE_OUT"] = str(out)
    p = subprocess.run(
        [binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-S", str(probe)],
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    if not out.exists():
        raise SystemExit(f"FAIL {tag}: no output rc={p.returncode}\n{p.stderr}")
    return json.loads(out.read_text(encoding="utf-8"))


def main() -> int:
    rvi = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "build/reovim/bin/nvim")
    ref = oracle_path()
    if not ref:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="userfunc-err-") as td_str:
        td = Path(td_str)
        got = run(rvi, td, "rvi", str(ROOT / "runtime"))
        want = run(ref, td, "nvim", None)
    bad = sorted(k for k in set(got) | set(want) if got.get(k) != want.get(k))
    if bad:
        for k in bad:
            print(f"FAIL userfunc_vm_error_parity {k}: rvi={got.get(k)!r} nvim={want.get(k)!r}", file=sys.stderr)
        return 1
    print(f"PASS userfunc_vm_error_parity ({len(want)} keys identical to nvim)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
