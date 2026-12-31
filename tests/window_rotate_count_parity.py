#!/usr/bin/env python3
"""A window rotation with a count gives the layout of nvim, and a great count takes no time.

rvim made every step of `2147483648<C-w>r`: minutes, where the windows are back in their places after as
many steps as there are windows.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

GREAT = [999999999, 2147483648, 99999999999]  # nvim takes all of them for 999999999
SCRIPT = r"""
set nomore belloff=all hidden noswapfile
let g:out = []
for [s:split, s:sizes, s:setup] in [
      \ ['split', 'resize 3', 'set laststatus=2'], ['split', '1resize 2', 'set laststatus=0'], ['split', 'resize 4 | set wfh', 'set laststatus=3'],
      \ ['split', '2resize 5', 'set laststatus=1 winbar=bar'], ['vsplit', 'vertical resize 9', 'set laststatus=2'],
      \ ['vsplit', 'vertical 1resize 30', 'set laststatus=3 winbar=%f'], ['vsplit', '2wincmd w | vertical resize 7 | set wfw', 'set laststatus=0']]
  for s:windows in range(2, 5)
    for s:key in ["\<C-w>r", "\<C-w>R"]
      for s:count in COUNTS
        silent! only! | set laststatus& winbar= nowfh nowfw
        exe s:setup
        edit w1
        for s:i in range(2, s:windows) | exe s:split 'w' .. s:i | endfor
        exe s:sizes
        redraw
        exe 'normal! ' .. s:count .. s:key
        redraw
        let s:state = map(range(1, winnr('$')), {_, w -> [bufname(winbufnr(w)), win_screenpos(w), winwidth(w), winheight(w), getwininfo(win_getid(w))[0].status_height]})
        call add(g:out, string([s:split, s:sizes, s:windows, keytrans(s:key), s:count, winnr(), winrestcmd(), winlayout(), s:state]))
      endfor
    endfor
  endfor
endfor
call writefile(map(g:out, {_, l -> substitute(l, '\<1\d\d\d\>', 'ID', 'g')}), 'out')
qa!
"""


def run(binary: str, counts: list[int]) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "t.vim").write_text(SCRIPT.replace("COUNTS", str(counts)))
        subprocess.run(
            [binary, "--clean", "-i", "NONE", "-n", "--headless", "-S", "t.vim"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
        )  # fmt: skip
        return (home / "out").read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    counts = [*range(1, 13), 23, 24, 25, 999]
    ours, theirs = run(rvim, counts), run(str(oracle_path()), counts)
    assert len(ours) == len(theirs) == 7 * 4 * 2 * len(counts), (len(ours), len(theirs))
    failures = [(o, t) for o, t in zip(ours, theirs) if o != t]
    # As 39 steps: 999999999 has the remainder of 39 by 2, 3, 4 and 5.
    same = [line.replace(", 39, ", ", N, ", 1) for line in run(str(oracle_path()), [39])]
    for count in GREAT:
        great = [line.replace(f", {count}, ", ", N, ", 1) for line in run(rvim, [count])]
        failures += [(f"{count}: {o}", t) for o, t in zip(great, same, strict=True) if o != t]
    for got, want in failures[:10]:
        print(f"FAIL\n  rvim {got}\n  nvim {want}")
    print(f"window rotations: {len(ours) + len(GREAT) * len(same)} cases, {len(failures)} differ")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
