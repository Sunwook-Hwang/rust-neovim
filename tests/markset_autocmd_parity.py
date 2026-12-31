#!/usr/bin/env python3
"""MarkSet autocommands run for every way to set a mark.

The queue for deferred autocommands was never created at startup (autocmd_init had
become an empty function), so the first mark set with a MarkSet autocommand aborted the
editor. Records event data, order and buffer for each way to set or delete a mark.
Usage: markset_autocmd_parity.py [rvi-binary]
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
func Rec()
  call add(g:o, [expand('<amatch>'), expand('<afile>'), expand('<abuf>'), copy(v:event), mode(), line('.')])
endfunc
func Step(cmd)
  exe a:cmd
  call add(g:o, a:cmd)
  sleep 20m
endfunc
au MarkSet * call Rec()
au MarkSet x let g:x = get(g:, 'x', 0) + 1
call setline(1, range(1, 9))
call Step('normal! ma')
call Step('3k b')
call Step('4mark C')
call Step('call nvim_buf_set_mark(0, "d", 5, 0, {})')
call Step("call setpos(\"'e\", [0, 6, 1, 0])")
call Step('normal! mx')
call Step("call setpos(\"'[\", [0, 2, 1, 0])")
call Step("call setpos(\"'<\", [0, 2, 1, 0])")
call Step("normal! m'")
call Step('delmarks a')
call Step('call nvim_buf_del_mark(0, "b")')
call Step('normal! yyp')
call Step('normal! m[')
new
call Step('normal! mq')
call Step('noautocmd normal! mr')
call Step('exe "normal! ms" | bwipe!')
au! MarkSet
call Step('normal! mt')
call add(g:o, g:x)
call writefile(map(g:o, 'string(v:val)'), '{out}')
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
    print(f"markset_autocmd_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
