#!/usr/bin/env python3
"""Builtin error messages name the right argument and check in C order.

reduce(string) reported its 3rd argument as "argument 2", remove(list|blob) evaluated
the end argument before range-checking the start index (E745/E805 instead of E684/E979),
and "%d" in E1023 printed a full 64-bit Number where C prints its low 32 bits.
Usage: builtin_error_text_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

CASES = [
    "reduce('abc', {a,b->a}, [1])",
    "reduce('ab', {a,b->a})",
    "reduce('', {a,b->a})",
    "reduce('', {a,b->a}, 'x')",
    "reduce([1], {a,b->a}, 'x')",
    "reduce(0z, {a,b->a})",
    "reduce(0z01, {a,b->a}, 'x')",
    "reduce([], {a,b->a})",
    "remove([], '0b101', [])",
    "remove([1,2], 0, 1.5)",
    "remove([1,2], '1', 'x')",
    "remove([1], 5)",
    "remove([1,2,3], 2, 0)",
    "remove([1,2,3], 0, 5)",
    "remove([1,2,3], -2, -1)",
    "remove(0z, 0, 1.5)",
    "remove(0z01, 3)",
    "remove(0z0102, 1, 0)",
    "remove(0z010203, -2, -1)",
    "remove(0z0102, 0, [])",
    "remove(0z0102, 'x')",
    "remove({}, [])",
    "strchars('x', 4294967296)",
    "strchars('x', 4294967297)",
    "strchars('x', -1)",
]

SCRIPT = r"""
let s:o = []
for e in {cases}
  try
    call add(s:o, e . ' => ' . string(eval(e)))
  catch
    call add(s:o, e . ' => ' . v:exception)
  endtry
endfor
call writefile(s:o, '{out}')
qa!
"""


def vim_list(items: list[str]) -> str:
    return "[" + ", ".join("'" + s.replace("'", "''") + "'" for s in items) + "]"


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        script.write_text(SCRIPT.replace("{cases}", vim_list(CASES)).replace("{out}", str(out)))
        env = dict(os.environ, XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        try:
            subprocess.run([str(binary), "--clean", "--headless", "-S", str(script)], env=env,
                           cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        return out.read_text().splitlines() if out.exists() else ["NO OUTPUT"]


def main() -> int:
    # make passes a path relative to the repo root; the binary runs with cwd=tmp.
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    if not ORACLE.is_file():
        print(f"SKIP: oracle {ORACLE} missing")
        return 0
    got, want = run(rvi), run(ORACLE)
    fails = 0
    for i in range(max(len(got), len(want))):
        g = got[i] if i < len(got) else "<missing>"
        w = want[i] if i < len(want) else "<missing>"
        if g != w:
            fails += 1
            print(f"FAIL rvi={g!r} nvim={w!r}")
    print(f"builtin_error_text_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
