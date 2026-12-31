#!/usr/bin/env python3
# make-test: skip (shared by the option_*_storage_parity.py tests, which are registered)
"""Runs one Vim script probe on nvim 0.12.6 and on rvim and compares what it logs.

Both sides get the oracle's runtime, so the result does not depend on the runtime files that
the tree of the tested binary happens to have.
"""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import without_time

ROOT = Path(__file__).resolve().parent.parent
ORACLE = Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"
RUNTIME = ORACLE.parent.parent / "share/nvim/runtime"

HELPERS = r"""
let g:out = []
func Log(s)
  let g:out += [a:s]
endfunc
func Try(cmd)
  try
    let r = substitute(execute(a:cmd), '\n', '|', 'g')
    return 'ok' .. r
  catch
    return v:exception
  endtry
endfunc
func Eval(expr)
  try
    return string(eval(a:expr))
  catch
    return v:exception
  endtry
endfunc
func Lua(expr)
  return Eval('luaeval(' .. string(a:expr) .. ')')
endfunc
func Vals(o)
  return join(map(['&' .. a:o, '&l:' .. a:o, '&g:' .. a:o], 'Eval(v:val)'), ',')
endfunc
"""

FINISH = r"""
let g:out += ['done']
call writefile(g:out, $PARITY_OUT)
qa!
"""


def run(binary: Path, tmp: Path, tag: str, body: str) -> list[str]:
    work = tmp / tag
    work.mkdir()
    probe = tmp / "probe.vim"
    probe.write_text(HELPERS + body + FINISH, encoding="utf-8")
    # OptionSet does not fire during startup, so the probe runs from VimEnter.
    entry = f"autocmd VimEnter * ++nested source {probe}"
    out = tmp / f"{tag}.out"
    subprocess.run(
        [str(binary), "--clean", "--headless", "-i", "NONE", "-n", "--cmd", entry],
        env={
            "PATH": "/usr/bin:/bin", "HOME": str(tmp), "PARITY_OUT": str(out),
            "VIMRUNTIME": str(RUNTIME), "NVIM_APPNAME": "nvim",
        },
        cwd=work, timeout=300, check=False, stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    if not out.exists():
        return ["<no output>"]
    text = without_time(out.read_text(encoding="utf-8", errors="backslashreplace")).replace(str(work), "DIR")
    # 'runtimepath' and 'packpath' hold <prefix>/lib/nvim of the binary, when that exists.
    return re.sub(r"[^,'= ]*/lib/nvim,", "", text).splitlines()


def tested_binary() -> Path:
    return (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()


def main(name: str, body: str) -> int:
    rvi = tested_binary()
    if not rvi.is_file():
        print(f"{name}: missing binary {rvi}")
        return 1
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory).resolve()
        want = run(ORACLE, tmp, "nvim", body)
        got = run(rvi, tmp, "rvi", body)
    if want[-1] != "done":
        print(f"{name}: oracle probe did not finish: {want[-3:]}")
        return 1
    bad = [(w, g) for w, g in zip(want, got) if w != g]
    if len(want) != len(got):
        bad.append((f"{len(want)} lines", f"{len(got)} lines, last {got[-1]!r}"))
    for w, g in bad[:20]:
        print(f"  nvim: {w}\n  rvim: {g}")
    print(f"{name}: {len(want) - len(bad)}/{len(want)} match")
    return 1 if bad else 0
