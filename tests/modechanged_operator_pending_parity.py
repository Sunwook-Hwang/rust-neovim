#!/usr/bin/env python3
"""ModeChanged fires once per mode change when an operator is typed key by key.

The mode name of operator-pending mode without a forced motion carried a trailing NUL,
so it never compared equal to the stored last mode and "no>no" events were fired.
Each key is fed by a timer, so the editor is waiting for input between two keys.
Usage: modechanged_operator_pending_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))

# One timer tick per item. Keys read by a nested getchar() (counts, registers, text
# objects, "g" and "f" commands) stay together: no timer runs while that waits.
CASES = [
    ["d", "w"], ["d", "d"], ["y", "y"], ["2d", "d"], ["d", "2w"],
    ["d", "v", "j"], ["d", "V", "w"], ["d", "<C-v>", "j"], ["d", "v", "V", "j"],
    ["d", "<Esc>"], ["d", "iw"], ["gU", "iw"], ["g~", "~"], ["gq", "q"],
    [">", ">"], ["=", "="], ["zf", "j"], ["g@", "l"], ["\"ay", "y"],
    ["c", "w", "x", "<Esc>"], ["c", "c", "<Esc>"], ["v", "l", "d"], ["V", "<Esc>"],
    ["<C-v>", "j", "y"], ["gh", "<Esc>"], ["R", "x", "<Esc>"], ["gR", "x", "<Esc>"],
    ["i", "<C-o>", "d", "w", "<Esc>"], ["R", "<C-o>", "y", "y", "<Esc>"],
    ["i", "<C-o>", "v", "l", "<Esc>", "<Esc>"], ["d", "/", "b", "<CR>"], [":", "<Esc>"],
    ["d", "fb"], ["d", "x"],
]

SCRIPT = r"""
set opfunc=Op noswapfile
func Op(type)
endfunc
let g:cases = json_decode('{cases}')
let g:out = []
let g:log = []
let g:case = 0
let g:key = 0
au ModeChanged * call add(g:log, [v:event.old_mode, v:event.new_mode, expand('<amatch>'), mode(1)])
func Step(timer)
  if g:key == 0
    %delete _
    call setline(1, ['foo bar baz', 'bar qux', 'last'])
    call cursor(1, 1)
    let g:log = []
  endif
  if g:key < len(g:cases[g:case])
    call add(g:log, mode(1))
    call feedkeys(nvim_replace_termcodes(g:cases[g:case][g:key], v:true, v:true, v:true), 't')
    let g:key += 1
  else
    call add(g:out, string(g:cases[g:case]) . ' => ' . string(g:log) . ' ' . string(getline(1, '$')))
    let g:key = 0
    let g:case += 1
    if g:case == len(g:cases)
      call writefile(g:out, '{out}')
      qa!
    endif
  endif
  call timer_start(15, 'Step')
endfunc
call timer_start(15, 'Step')
"""


def run(binary: Path) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        out, script = Path(tmp) / "out.txt", Path(tmp) / "s.vim"
        script.write_text(SCRIPT.replace("{cases}", json.dumps(CASES)).replace("{out}", str(out)))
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
    print(f"modechanged_operator_pending_parity: {len(want) - fails}/{len(want)} pass")
    return 1 if fails or len(want) != len(CASES) else 0


if __name__ == "__main__":
    sys.exit(main())
