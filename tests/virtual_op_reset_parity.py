#!/usr/bin/env python3
"""Virtual editing is off again after an operator or a block count.

g CTRL-G in blockwise Visual mode left `virtual_op` in a state that forced virtual
editing on, so the next x on a tab broke the tab into spaces. Every command that
sets `virtual_op` is followed here by edits that show whether it was reset.
Usage: virtual_op_reset_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

# Commands that set virtual_op, each run with 'virtualedit' empty, "block" and "all".
SETTERS = [
    r'exe "norm! w\<C-v>g\<C-g>\<Esc>"',
    r'exe "norm! w\<C-v>jg\<C-g>\<Esc>"',
    r'exe "norm! w\<C-v>j$g\<C-g>\<Esc>"',
    r'exe "norm! wvjg\<C-g>\<Esc>"',
    r'exe "norm! wVg\<C-g>\<Esc>"',
    r'exe "norm! g\<C-g>"',
    r'exe "norm! w\<C-v>j\<Esc>" | call wordcount()',
    r'exe "norm! w\<C-v>j" | call wordcount() | exe "norm! \<Esc>"',
    r'exe "norm! w\<C-v>jy"',
    r'exe "norm! w\<C-v>jd"',
    r'exe "norm! w\<C-v>jrx"',
    r'exe "norm! w\<C-v>j~"',
    r'exe "norm! w\<C-v>jIz\<Esc>"',
    r'exe "norm! w\<C-v>jAz\<Esc>"',
    r'exe "norm! yyp"',
    r"2delete",
    r"2yank",
    r"2>",
    r"call getregion([0,1,1,0], [0,2,3,0], {'type': \"\<C-v>\"})",
    r"call getregionpos([0,1,1,0], [0,2,3,0], {'type': \"\<C-v>\"})",
    r"call getregion([0,1,1,0], [0,99,3,0], {'type': 'v'})",
    r"set opfunc=Op | exe 'norm! g@l'",
]

# Edits whose result depends on virtual editing being off.
PROBES = [
    r'exe "norm! gg0x"',
    r'exe "norm! gg0rx"',
    r'exe "norm! gg0ix\<Esc>"',
    r'exe "norm! gg$l" | call add(g:o, string(getcurpos()[1:4]))',
    r'exe "norm! gg0vly" | call add(g:o, string([getreg(), getregtype()]))',
]

SCRIPT = r"""
func Op(type)
  call add(g:o, 'op ' . a:type)
endfunc
let g:o = []
for ve in ['', 'block', 'all']
  for s in {setters}
    for p in {probes}
      %bwipe!
      call setline(1, ["\tfoo bar", "a\tbc def", "last line"])
      call cursor(1, 1)
      let &ve = ve
      try
        silent exe s
      catch
        call add(g:o, v:exception)
      endtry
      set ve=
      try
        silent exe p
      catch
        call add(g:o, v:exception)
      endtry
      call add(g:o, ve . ' | ' . s . ' | ' . p . ' => ' . string(getline(1, '$')))
    endfor
  endfor
endfor
call writefile(g:o, '{out}')
qa!
"""


def vim_list(items: list[str]) -> str:
    return "[" + ", ".join("'" + s.replace("'", "''") + "'" for s in items) + "]"


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        script.write_text(SCRIPT.replace("{setters}", vim_list(SETTERS))
                          .replace("{probes}", vim_list(PROBES)).replace("{out}", str(out)))
        env = dict(os.environ, XDG_STATE_HOME=tmp, XDG_DATA_HOME=tmp, XDG_CONFIG_HOME=tmp)
        env.pop("VIMRUNTIME", None)
        try:
            subprocess.run([str(binary), "--clean", "--headless", "-n", "-S", str(script)], env=env,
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
    print(f"virtual_op_reset_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails or len(want) < len(SETTERS) * len(PROBES) * 3 else 0


if __name__ == "__main__":
    sys.exit(main())
