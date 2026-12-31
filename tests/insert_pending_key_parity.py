#!/usr/bin/env python3
"""What the screen shows while insert mode waits for another key is as in nvim 0.12.6: the `^`, `?`
and `"` of CTRL-V, CTRL-K and CTRL-R, on and next to double-wide characters, in 'rightleft' windows
and at the end of a screen line; the cursor after an <Esc> that starts a mapping; the `$` of a
change with 'cpoptions' `$`; and that everything is gone once the next key came.

    insert_pending_key_parity.py <editor binary>
"""
from __future__ import annotations

import itertools
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from cmdline_typeahead_redraw_parity import COLUMNS, LINES, Screen
from embed_input_flush_parity import EmbedSession

SETUP = """
vim.o.showmode, vim.o.shortmess = false, vim.o.shortmess .. 'I'
vim.o.timeout, vim.o.ttimeout, vim.o.ruler = false, false, false
vim.fn.setreg('a', 'reg')
vim.keymap.set('i', '<Esc>zz', 'never')
"""
TEXT = ["", "ab cd", "ab한글cd 한", "\\tx\\ty  ", "    ", "e\u0301a\u0301 b\u200bc", "0123456789 " * 6, "한글 " * 9]
OPTIONS = ["", "rightleft", "nowrap number", "list", "autoindent cpoptions+=$", "autoindent cpoptions+=$ rightleft",
           "virtualedit=all", "cpoptions+=L list"]  # fmt: skip
# The keys that wait, and the ones that end the wait.
KEYS = [
    ("i<C-v>", "x"),
    ("A<C-v>", "065"),
    ("5lR<C-v>", "u0301"),
    ("3li<C-k>", "e:"),
    ("3li<C-k>e", ":"),
    ("4li<C-r>", "a"),
    ("A<C-r><C-r>", "a"),
    ("5li<Esc>", "l"),
    ("A<Esc>", "l"),
    ("40li<Esc>", "l"),
    ("40l<Esc>i<C-v>", "y"),
    ("A<CR><Esc>", "l"),
    ("A<CR>  <C-v>", "x"),
    ("0cw", "n<C-v>1<Esc>"),
    ("0c4l", "한"),
    ("$cb", "ab<Left>"),
    ("0r<C-v>", "x"),
    ("$r<C-k>", "a:"),
]


def run(binary: Path, cases: list[tuple[str, str, tuple[str, str]]]) -> list:
    result = []
    with tempfile.TemporaryDirectory() as home:
        editor = EmbedSession([str(binary), "--clean", "-n", "-i", "NONE", "--embed"], editor_env(binary, home), True)
        screen = Screen()

        def shown() -> tuple:
            # The first request is answered when the keys are used up, the second after all drawing.
            for _ in range(3):
                mode = editor.request("nvim_get_mode", [])
                time.sleep(0.002)
            with editor.flush_cond:
                batches, editor.redraw_events = editor.redraw_events, []
            for name, *calls in (event for batch in batches for event in batch):
                for args in calls:
                    screen.apply(name, args)
            return mode, ["".join(line).rstrip() for line in screen.cells], list(screen.cursor)

        try:
            editor.attach_ui(COLUMNS, LINES, {"rgb": True, "ext_linegrid": True})
            editor.request("nvim_exec_lua", [SETUP, []])
            for text, options, (keys, rest) in cases:
                reset = f"enew! | set norightleft nonumber wrap nolist noautoindent cpoptions& virtualedit= {options}"
                editor.request("nvim_command", [reset])
                editor.request("nvim_buf_set_lines", [0, 0, -1, False, [text, "second", text]])
                editor.request("nvim_command", ["redraw!"])
                steps = []
                for part in (keys, rest, "<Esc>q<BS><C-c>"):
                    editor.request("nvim_input", [part])
                    steps.append(shown())
                editor.request("nvim_input", ["<C-c><C-\\><C-n>"])
                steps.append(editor.request("nvim_buf_get_lines", [0, 0, -1, False]))
                result.append(steps)
        finally:
            editor.close()
    return result


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    cases = list(itertools.product(TEXT, OPTIONS, KEYS))
    with ThreadPoolExecutor(2) as pool:
        actual, expected = pool.map(run, (Path(sys.argv[1]).resolve(), Path(oracle_path())), (cases,) * 2)
    failures = [(case, a, e) for case, a, e in zip(cases, actual, expected) if a != e]
    for case, a, e in failures[:4]:
        step = next(i for i, (x, y) in enumerate(zip(a, e)) if x != y)
        print(f"{case} step {step}\n  editor {a[step]}\n  oracle {e[step]}")
    print(f"{'FAIL' if failures else 'PASS'} {len(cases)} cases, {len(failures)} differ")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
