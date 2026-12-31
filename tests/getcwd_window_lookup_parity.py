#!/usr/bin/env python3
"""getcwd(), haslocaldir() and chdir resolve windows of the current tab page.

The lookup walked the window list saved in the current tab page. That list is only
brought up to date when the tab page is left, so after a split that made a new first
window, numbers were off by one and the new window was "E5002: Cannot find window number".

Usage: getcwd_window_lookup_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

# Layouts: commands run from one window before the queries.
CASES = [
    "split | lcd @/sub1",
    "vsplit | lcd @/sub1",
    "split | lcd @/sub1 | split | lcd @/sub2",
    "split | wincmd j | lcd @/sub1 | vsplit | wincmd l",
    "belowright split | lcd @/sub1",
    "topleft vsplit | lcd @/sub1 | wincmd p",
    "split | lcd @/sub1 | wincmd x",
    "split | lcd @/sub1 | wincmd R",
    "split | lcd @/sub1 | wincmd j | close",
    "split | lcd @/sub1 | wincmd k | wincmd H",
    "tcd @/sub1 | split | lcd @/sub2 | split",
    "tabnew | tcd @/sub1 | split | lcd @/sub2",
    "tabnew | split | lcd @/sub1 | tabprevious | split | lcd @/sub2",
    "tabnew | split | lcd @/sub1 | tabprevious | split | tabnext | split | lcd @/sub2",
    "split | lcd @/sub1 | tab split | split | tabprevious | split",
    "split | lcd @/sub1 | tabnew | tabclose | split",
    "call nvim_open_win(0, v:false, #{relative: 'editor', row: 1, col: 1, width: 5, height: 2}) | split",
]

SCRIPT = r"""
let s:root = getcwd()
let s:out = []
func s:Try(expr)
  try
    return string(eval(a:expr))
  catch
    return v:exception
  endtry
endfunc
for s:case in {cases}
  silent! tabonly!
  silent! only!
  exe 'cd ' . s:root
  tabnew | tabonly
  exe substitute(s:case, '@', s:root, 'g')
  let s:res = []
  for s:nr in range(-1, 5)
    for s:fn in ['getcwd', 'haslocaldir']
      call add(s:res, s:Try(s:fn . '(' . s:nr . ')'))
      for s:tab in range(-1, 3)
        call add(s:res, s:Try(s:fn . '(' . s:nr . ',' . s:tab . ')'))
      endfor
    endfor
  endfor
  for s:info in getwininfo()
    for s:fn in ['getcwd', 'haslocaldir']
      call add(s:res, s:Try(s:fn . '(' . s:info.winid . ')'))
      call add(s:res, s:Try(s:fn . '(' . s:info.winid . ',' . s:info.tabnr . ')'))
      call add(s:res, s:Try(s:fn . '(' . s:info.winid . ', 1)'))
    endfor
  endfor
  for s:bad in ["'x'", '1.5', '[]', '-2', '99', '1,-2', '-1,0', '0,-1', '9999']
    call add(s:res, s:Try('getcwd(' . s:bad . ')'))
    call add(s:res, s:Try('haslocaldir(' . s:bad . ')'))
  endfor
  for s:i in range(len(s:res))
    call add(s:out, s:case . ' #' . s:i . ' => ' . s:res[s:i])
  endfor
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
        for name in ("sub1", "sub2"):
            (tmp / name).mkdir()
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
    print(f"getcwd_window_lookup_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails or want[-1] != "END" else 0


if __name__ == "__main__":
    sys.exit(main())
