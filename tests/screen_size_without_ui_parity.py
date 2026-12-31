#!/usr/bin/env python3
"""Scripts without a screen (-l, -es) change 'lines' and 'columns', split and redraw like nvim 0.12.6 (#767).

There the grids keep their old size: a window that began right of the grid ended rvim at the next redraw, a message grid
with fewer rows than the screen at the next scrolled message. Each script runs with -l, -es and --headless; the exit code,
the sizes and the places of the windows and every cell, also those behind the grid, are compared with nvim. The random scripts run in rvim alone: nvim writes behind
its grid there and ends now and then.

usage: screen_size_without_ui_parity.py <binary>
"""

import os
import random
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env

ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))
FLOAT = "call nvim_open_win(0,v:false,#{relative:'editor',row:%d,col:%d,width:%d,height:%d,border:'%s'})"
CASES = [
    ["set columns=200", "split", "wincmd L", "redraw"],
    ["winsize 40 10", "set lines=50 columns=200", "split", "wincmd L", "redraw"],
    ["set lines=100", "split", "wincmd J", "redraw!", "echo 'x'"],
    ["set columns=300", "vsplit", "vsplit", "set winbar=%f%=x laststatus=3", "redraw", "set columns=20", "redraw!", "redrawstatus!"],
    ["set lines=100 columns=300", "split", "wincmd L", "set lines=5 columns=20", "redraw!", "wincmd J", "redraw"],
    ["set columns=120", "split", "wincmd L", "set showtabline=2", "tabnew", "redrawtabline", "call setline(1,repeat(['é漢 text'],90))", "normal! G", "redraw"],
    ["set lines=60 columns=250", FLOAT % (50, 200, 40, 5, "rounded"), "redraw", "fclose!", "redraw!"],
    ["set lines=30 cmdheight=25", "set lines=3", "echomsg 'a'", "echo repeat('x',200)", "redraw"],
]
# nvim ends in these, or not: it reads outside of its grids.
ALONE = [
    ["set cmdheight=20", "set lines=5", "redraw", "echo 'x'", "redraw!"],
    ["resize 1", "set lines=5", "call feedkeys(\"ix\\<C-n>\\<Esc>\",'xt')", "echomsg 'a'", "call screenstring(3,30)"],
    ["set lines=100 columns=300", "set cmdheight=0", "echo repeat('x',900)", "redraw", "echo 'y'"],
]
STATE = (
    "[&lines,&columns,&cmdheight,tabpagenr(),"
    "map(filter(getwininfo(),'v:val.tabnr==tabpagenr()'),'[v:val.winrow,v:val.wincol,v:val.width,v:val.height]')]"
)
CELLS = "map(range(1,&lines+2),'join(map(range(1,&columns+2),\"screenchar(\".v:val.\",v:val)\"))')"
RANDOM = 250


def random_script(seed: int) -> list[str]:
    r = random.Random(seed)

    def size() -> str:
        lines, columns = r.choice([2, 3, 5, 10, 23, 25, 60, 150]), r.choice([12, 20, 40, 79, 81, 120, 200, 400])
        return r.choice([f"set columns={columns}", f"set lines={lines}", f"set lines={lines} columns={columns}"])

    pool = [
        size, size, size, size,
        lambda: r.choice(["split", "vnew", "botright vsplit", "topleft split", "botright split", "tabnew", "tabnext", "only", "close", "copen", "cclose"]),
        lambda: "wincmd " + r.choice("HJKLT=_|xrRwtb"),
        lambda: r.choice(["", "vertical "]) + f"resize {r.choice([1, 5, 50, 300])}",
        lambda: r.choice(["redraw", "redraw!", "redrawstatus!", "redrawtabline", "fclose!"]),
        lambda: f"winsize {r.choice([20, 90, 250])} {r.choice([8, 30, 90])}",
        lambda: r.choice([f"set cmdheight={r.choice([0, 1, 3, 20])}", f"set laststatus={r.randint(0, 3)}", f"set showtabline={r.randint(0, 2)}"]),
        lambda: r.choice(["set winbar=%f%=x", "set winbar=", "set number! wrap!", "set rightleft!", "set list! signcolumn=yes:3", "set colorcolumn=10,250 cursorcolumn!"]),
        lambda: FLOAT % (r.choice([0, 40, 140]), r.choice([0, 190, 390]), r.choice([3, 60, 250]), r.choice([1, 12, 90]), r.choice(["none", "rounded"])),
        lambda: r.choice(["echo repeat('x',5)", "echo repeat('x',900)", "echomsg 'a'", "call feedkeys(\"ix\\<C-n>\\<Esc>\",'xt')", "call screenstring(3,30)"]),
        lambda: r.choice(["call setline(1, map(range(120),'repeat(v:val.\" é漢\",v:val)'))", "normal! G", "normal! ztj", "diffthis"]),
    ]
    return [r.choice(pool)() for _ in range(r.randint(4, 25))]


def run(editor: Path, mode: str, commands: list[str]) -> tuple[int, str, str]:
    """Exit code, sizes of the windows, and the last output."""
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(os.path.realpath(scratch))
        script, starter, result = home / "size.vim", home / "size.lua", home / "result"
        body = "set shortmess+=I\n" + "".join("try|exe '" + command.replace("'", "''") + "'|catch|endtry\n" for command in commands)
        script.write_text(f"{body}redraw\ncall writefile([string({STATE}),string({CELLS})],'{result}')\nqa!\n")
        starter.write_text(f"vim.cmd.source('{script}')")
        start = {"-l": ["--headless", "-l", starter], "-es": ["-es", "-S", script], "--headless": ["--headless", "-S", script]}
        command = [str(editor), "--clean", "-n", "-i", "NONE", *map(str, start[mode])]
        done = subprocess.run(command, env=editor_env(editor, str(home)), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
        output = (done.stdout + done.stderr).decode(errors="replace")[-300:]
        return done.returncode, result.read_text() if result.exists() else "", output


def main() -> int:
    binary = Path(sys.argv[1]).resolve()

    def alone(case: tuple[str, list[str]]) -> str:
        got = run(binary, *case)
        return "" if got[0] == 0 and got[1] else f"{case}\n    rvim: {got}"

    def compared(case: tuple[str, list[str]]) -> str:
        got = run(binary, *case)
        # nvim writes behind its grid with 'lines' below 'cmdheight' and ends in some runs: that is no answer to compare with.
        wanted = next((answer for answer in (run(ORACLE, *case) for _ in range(8)) if answer[0] >= 0), None)
        if wanted is None:
            return alone(case)  # nvim ended by a signal in every run: there is no answer to compare with
        if wanted[:2] == got[:2]:
            return ""
        lines = zip(wanted[1].replace("'", "\n").splitlines(), got[1].replace("'", "\n").splitlines())
        pair = next((pair for pair in lines if pair[0] != pair[1]), ("", ""))
        return f"{case}\n    nvim: {wanted[0]} {pair[0][:300]} {wanted[2]}\n    rvim: {got[0]} {pair[1][:300]} {got[2]}"

    modes = ("-l", "-es", "--headless")
    with ThreadPoolExecutor(4) as pool:
        failures = list(filter(None, pool.map(compared, [(mode, case) for case in CASES for mode in modes])))
        failures += filter(None, pool.map(alone, [(mode, case) for case in ALONE for mode in modes] + [(modes[seed % 2], random_script(seed)) for seed in range(RANDOM)]))
    for failure in failures[:20]:
        print(f"[FAIL] {failure}")
    print(f"{len(failures)} failures" if failures else f"PASS ({len(CASES) * len(modes)} scripts, {RANDOM} random ones)")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
