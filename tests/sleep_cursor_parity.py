#!/usr/bin/env python3
"""`:sleep` puts the cursor in the window only when its row and its column on the screen are both
known, like nvim 0.12.6. The test of the two flags read the row only, so that after a move within
the line the cursor was shown at its new place for the time of the sleep; nvim leaves it alone.
Each command moves the cursor away after the sleep: what the sleep showed is left in the events.

    sleep_cursor_parity.py <editor binary>
"""
from __future__ import annotations

import itertools
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from embed_input_flush_parity import EmbedSession

SETUP = """
vim.o.showmode, vim.o.shortmess = false, vim.o.shortmess .. 'I'
local lines = {}
for i = 1, 40 do lines[i] = ('line %d\\tsome text 한글 '):format(i):rep(i % 3 + 1) end
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
"""
RESET = "silent! only | set splitkeep=cursor statuscolumn= nowrap sidescroll=1 scrolloff=0 nonumber winwidth=1 | call cursor(3, 2) | redraw!"
MOVES = [
    "",
    "call cursor(3, 9)",
    "call cursor(5, 2)",
    "call cursor(5, 9)",
    "call cursor(30, 4)",
    "normal! l",
    "normal! $",
    "normal! zt",
    "normal! 5zl",
    "normal! \\<C-e>",
    "normal! \\<C-d>",
    "normal! ix\\<Esc>",
    "normal! x",
    "call setline(3, 'short')",
    "call append(0, 'above')",
    "set number",
    "set wrap",
    "vsplit",
    "split | call cursor(4, 5)",
    "vsplit | vertical resize 9",
    "call winrestview({'leftcol': 4})",
    "set splitkeep=screen | split",
    "set splitkeep=screen | call cursor(9, 3) | split",
    "set splitkeep=screen | aboveleft split | wincmd p",
    "set splitkeep=screen | split | wincmd p | resize 3",
    "set splitkeep=screen | split | wincmd p | wincmd k | close",
    "set splitkeep=topline | split | wincmd p",
    "let g:width = 1 | set statuscolumn=%{repeat('x',g:width)} | redraw | let g:width = 6 | redraw!",
    "let g:width = 6 | set statuscolumn=%{repeat('x',g:width)} | redraw | let g:width = 2 | redraw!",
]
BETWEEN = ["", "redraw", "call wincol()", "call winline()", "call virtcol('.')", "call line('w0')"]


def run(binary: Path, commands: list[str]) -> list:
    result = []
    with tempfile.TemporaryDirectory() as home:
        editor = EmbedSession([str(binary), "--clean", "-n", "-i", "NONE", "--embed"], editor_env(binary, home), True)
        try:
            editor.attach_ui(40, 12, {"rgb": True, "ext_linegrid": True})
            editor.request("nvim_exec_lua", [SETUP, []])
            for command in commands:
                positions = []
                for step in (RESET, command):
                    editor.request("nvim_command", [step])
                    editor.request("nvim_eval", ["0"])
                    # A request that is answered at once comes after all drawing of the one before it.
                    editor.request("nvim_get_mode", [])
                    with editor.flush_cond:
                        batches, editor.redraw_events = editor.redraw_events, []
                    drawn = [call[1:] for batch in batches for event in batch if event[0] == "grid_cursor_goto"
                             for call in event[1:]]  # fmt: skip
                    positions.append([position for position, _ in itertools.groupby(drawn)])
                result.append(positions[1])
                editor.request("nvim_command", ["silent! undo 1"])
        finally:
            editor.close()
    return result


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    commands = [
        " | ".join(part for part in (f'execute "{move}"' if move else "", between, "sleep 1m", "call cursor(1, 1)") if part)
        for move in MOVES
        for between in BETWEEN
    ]
    with ThreadPoolExecutor(2) as pool:
        actual, expected = pool.map(run, (Path(sys.argv[1]).resolve(), Path(oracle_path())), (commands,) * 2)
    failures = [f"{c}\n  editor {a}\n  oracle {e}" for c, a, e in zip(commands, actual, expected) if a != e]
    print("\n".join(failures[:8]))
    print(f"{'FAIL' if failures else 'PASS'} {len(commands)} commands, {len(failures)} differ")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
