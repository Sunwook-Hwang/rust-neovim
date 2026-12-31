#!/usr/bin/env python3
"""Commands that do not move the cursor keep the previous context mark.

:ball, :buffer, :bdelete and CTRL-W gf set the mark the way "m'" does instead of the way
a jump does, so the mark was kept at the cursor even when the cursor did not move.

Usage: previous_context_mark_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

# Keys typed after "G" in a three line buffer; then the '' mark and jump list are read.
CASES = [
    ":ball<CR>", ":sball<CR>", ":vert ball<CR>", ":tab ball<CR>", ":unhide<CR>", ":ball 1<CR>",
    ":badd b.txt | ball<CR>", ":badd b.txt | ball<CR><C-w>j", ":badd b.txt | tab ball<CR>",
    ":split | ball<CR>", ":buffer<CR>", ":buffer %<CR>", ":e b.txt<CR>", ":e b.txt<CR><C-^>",
    ":e b.txt<CR>:b a.txt<CR>", ":e b.txt<CR>:bdelete<CR>", ":e b.txt | bwipe<CR>", ":e b.txt<CR>:bunload<CR>",
    ":bdelete!<CR>", ":bwipe!<CR>", ":enew!<CR>", ":new<CR>:q<CR>", ":split<CR>", ":all<CR>",
    ":keepjumps ball<CR>", ":ball<CR>k", ":ball<CR>gg", ":ball<CR>``", ":ball<CR>''", ":ball<CR><C-o>",
    ":2<CR>:ball<CR>``", "m'", "m'k``", "<C-w>gf", "<C-w>gf:q<CR>", "<C-w>f:q<CR>", "gf", "gf<C-^>",
    ":g/a/ball<CR>", ":set jumpoptions=stack<CR>gg:ball<CR>", ":<CR>", "<C-e>", "<C-y>",
]

SCRIPT = r"""
let s:out = []
func s:Marks()
  let jumps = map(copy(getjumplist()[0]), {_, j -> [fnamemodify(bufname(j.bufnr), ':t'), j.lnum, j.col]})
  return string([winnr('$'), tabpagenr('$'), fnamemodify(bufname(), ':t'), getpos("''")[1:2]] + [getcurpos()[1:2], jumps, getjumplist()[1]])
endfunc
for s:case in {cases}
  silent! tabonly!
  silent! only!
  silent! %bwipe!
  set jumpoptions& nohidden
  exe 'edit! a.txt'
  clearjumps
  call cursor(1, 1)
  let v:errmsg = ''
  try
    call feedkeys(nvim_replace_termcodes('G' . s:case, v:true, v:true, v:true), 'tx')
  catch
    call add(s:out, s:case . ' => ' . v:exception)
  endtry
  call add(s:out, s:case . ' => ' . s:Marks() . ' ' . v:errmsg)
endfor
call writefile(s:out + ['END'], '{out}')
qa!
"""


def vim_list(items: list[str]) -> str:
    return "[" + ", ".join("'" + s.replace("'", "''") + "'" for s in items) + "]"


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as directory:
        tmp = Path(directory).resolve()
        out, script = tmp / "out.txt", tmp / "s.vim"
        (tmp / "a.txt").write_text("a\nb\nb.txt\n")
        (tmp / "b.txt").write_text("one\ntwo\nthree\n")
        script.write_text(SCRIPT.replace("{cases}", vim_list(CASES)).replace("{out}", str(out)))
        env = dict(os.environ, XDG_STATE_HOME=str(tmp), XDG_DATA_HOME=str(tmp),
                   XDG_CONFIG_HOME=str(tmp))
        env.pop("VIMRUNTIME", None)
        try:
            subprocess.run([str(binary), "--clean", "-i", "NONE", "--headless", "-S", str(script)],
                           env=env, cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
        except subprocess.TimeoutExpired:
            return ["TIMEOUT"]
        lines = out.read_text().splitlines() if out.exists() else ["NO OUTPUT"]
        return [line.replace(str(tmp), "TMP") for line in lines]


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
    print(f"previous_context_mark_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails or want[-1] != "END" else 0


if __name__ == "__main__":
    sys.exit(main())
