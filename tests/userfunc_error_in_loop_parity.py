#!/usr/bin/env python3
"""An error inside a `:while` in a user function without `abort` matches nvim.

`F()` has an `:if` left open inside a `:while`. nvim reports `E171` on every `:endwhile` and keeps
looping (returns 3). rvi recognises a function body by comparing getter addresses; when that
comparison failed, the body ran like a sourced script and the loop stopped after the first error.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _mode_harness import lua_env  # noqa: E402
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = r"""
function! F()
  let i = 0
  while i < 3
    let i += 1
    if 1
  endwhile
  endif
  return i
endfunction
let s:out = execute('let g:v = F()')
call writefile([string(len(split(s:out, 'E171'))-1), string(g:v)], $PROBE_OUT)
qa!
"""


def run(binary: str, td: Path, tag: str, vimruntime: str | None) -> list[str]:
    probe = td / "p.vim"
    probe.write_text(SCRIPT, encoding="utf-8")
    out = td / f"{tag}.txt"
    env = lua_env(editor_env(binary, PROBE_OUT=str(out)))
    if vimruntime:
        env["VIMRUNTIME"] = vimruntime
    subprocess.run([binary, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-S", str(probe)],
                   env=env, capture_output=True, text=True, timeout=15)
    return out.read_text(encoding="utf-8").split() if out.exists() else ["NO_OUTPUT"]


def main() -> int:
    rvi = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "build/reovim/bin/nvim")
    ref = oracle_path()
    if not ref:
        print("FAIL: official nvim not found in PATH", file=sys.stderr)
        return 1
    with tempfile.TemporaryDirectory(prefix="userfunc-loop-err-") as tmp:
        td = Path(tmp)
        got = run(rvi, td, "rvi", str(ROOT / "runtime"))
        want = run(ref, td, "nvim", None)
    if got != want:
        print(f"FAIL userfunc_error_in_loop_parity: rvi={got} nvim={want}", file=sys.stderr)
        return 1
    print(f"PASS userfunc_error_in_loop_parity (E171 count, return) = {got}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
