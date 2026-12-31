#!/usr/bin/env python3
"""'cindent' reads a "}", ";" or "," that ends a line comment like nvim.

nvim's scan for the end of a statement steps back to the last byte of the line when only a
comment is left, so `if (x) { // }` counts as closed. rvim stopped before that byte and
indented the next line one level deeper. Indents every combination with == and cindent().
Usage: cindent_trailing_comment_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

SCRIPT = r"""
let g:o = []
let second = ['if (x) { // }', '{ // }', 'x { // }', 'while (x) { // }', 'else { // }', '} else { // }',
      \ 'foo(); { // }', 'do { // }', 'if (x) { // }}', 'if (x) { // } {', 'if (x) { "}"', 'if (x) // }',
      \ 'a = { // }', 'if (x) { //}', '{ a; // }', 'if (x) { /* } */', 'if (x) { // {', 'case 1: { // }',
      \ 'int a[] = { // }', 'x = 1 + // ;', 'x = 1 + // ,', 'foo(a, // )', 'foo(a, // ;', 'x // }', "x '}'",
      \ 'if (x) // ;', 'switch (x) { // }', '// }', 'x = R"(})"', 'x = "}']
let third = ['y;', '}', '{', 'if (y)', 'else', 'int b;', '// c', ', z', 'case 2:']
for cino in ['', '#1', '(0,W2', 'j1,J1', '+4,{2,}2,^2']
  exe 'setl cindent sw=2 et cino=' . cino
  for two in second
    for three in third
      %d _
      call setline(1, ['f() {', '  ' . two, three, 'z;', '}'])
      let r = map(range(1, 5), 'cindent(v:val)')
      normal! gg=G
      call add(g:o, cino . ' ' . two . ' ' . three . ' ' . string(r) . string(map(getline(1, '$'), 'indent(v:key + 1)')))
    endfor
  endfor
endfor
call writefile(g:o, '{out}')
qa!
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        script.write_text(SCRIPT.replace("{out}", str(out)))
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
    print(f"cindent_trailing_comment_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
