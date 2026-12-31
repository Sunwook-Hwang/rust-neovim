#!/usr/bin/env python3
"""The cursor of an attached UI is where nvim leaves it once an event of the main loop is over.

Something moves the cursor of the grid while the editor waits in one of its modes: a redraw, a
message, an option, another window. It comes as an RPC request or notification, from a timer, a
scheduled function, a job or CursorHold. When the editor is quiet again the last cursor position,
the mode, the busy state and nvim_get_mode() are compared, on one grid and with ext_multigrid.

A run takes a sample; `--part 0/1` takes all cases, `--only` those with this text in their name.
"""

from __future__ import annotations

import argparse
import random
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Empty

from _editor_env import editor_env, oracle_path
from embed_input_flush_parity import EmbedSession

# The keys that enter the mode and the ones that leave it.
MODES = {
    "normal": ("", ""),
    "insert": ("A", "<Esc>"),
    "insert completion": ("A <C-x><C-n>", "<C-e><Esc>"),
    "insert once": ("A<C-o>", "<Esc><Esc>"),
    "replace": ("R", "<Esc>"),
    "visual": ("vl", "<Esc>"),
    "select": ("gh", "<Esc>"),
    "operator": ("d", "<Esc>"),
    "register": ('"', "<Esc>"),
    "command line": (":echo 12<Left>", "<C-c>"),
    "search": ("/lin", "<C-c>"),
    "command window": ("q:", ":q<CR>"),
    "terminal": ("<C-w>bi", "<C-\\><C-n>"),
    "terminal normal": ("<C-w>b", ""),
    "hit enter": (':echo "a\\nb"<CR>', "<CR>"),
    "more": (':echo join(range(60),"\\n")<CR>', "q"),
    "getchar": (":let g:c = getchar()<CR>", "x"),
    "input": (":let g:c = input('? ')<CR>", "<CR>"),
    "confirm": (':let g:c = confirm("sure?", "&Yes\\n&No")<CR>', "y"),
}
ACTIONS = {
    "redraw!": "vim.cmd('redraw!')",
    "redraw": "vim.cmd('redraw')",
    "redrawstatus!": "vim.cmd('redrawstatus!')",
    "redrawtabline": "vim.o.showtabline = 2 vim.cmd('redrawtabline')",
    "mode": "vim.cmd('mode')",
    "echo": "vim.cmd('echo \"said\"')",
    "echo and redraw": "vim.cmd('echo \"said\"') vim.cmd('redraw')",
    "nvim_echo": "vim.api.nvim_echo({{'said', 'Title'}}, true, {})",
    "echo two lines": "vim.api.nvim_echo({{'said\\nmore'}}, false, {})",
    "error": "vim.api.nvim_echo({{'bad'}}, true, {err = true})",
    "showmode": "vim.o.showmode = not vim.o.showmode",
    "ruler": "vim.o.ruler = not vim.o.ruler",
    "showcmd": "vim.o.showcmd = not vim.o.showcmd",
    "laststatus": "vim.o.laststatus = 3",
    "cmdheight": "vim.o.cmdheight = 2",
    "nvim__redraw cursor": "vim.api.nvim__redraw({cursor = true, flush = true})",
    "nvim__redraw flush": "vim.api.nvim__redraw({valid = false, flush = true})",
    "nvim__redraw statusline": "vim.api.nvim__redraw({statusline = true, cursor = false, flush = true})",
    "cursor here": "pcall(vim.api.nvim_win_set_cursor, 0, {2, 3})",
    "cursor there": "vim.api.nvim_win_set_cursor(vim.fn.win_getid(2), {3, 5})",
    "text there": "vim.api.nvim_buf_set_lines(vim.fn.winbufnr(2), 0, 1, false, {'x', 'y'})",
    "text here": "pcall(vim.api.nvim_buf_set_lines, 0, 0, 0, false, {'above'})",
    "window there": "pcall(vim.api.nvim_set_current_win, vim.fn.win_getid(2))",
    "win_call": "vim.api.nvim_win_call(vim.fn.win_getid(2), function() vim.cmd('redraw') end)",
    "float": "vim.api.nvim_open_win(vim.api.nvim_create_buf(false, true), false, {relative = 'editor', row = 0, col = 0, width = 20, height = 4})",
    "mouse move": "vim.api.nvim_input_mouse('move', '', '', 0, 1, 1)",
    "mouse wheel": "vim.api.nvim_input_mouse('wheel', 'down', '', 0, 1, 1)",
    "resize": "vim.o.columns = 44",
    "resize lines": "vim.o.lines = 14",
    "extmark": "vim.api.nvim_buf_set_extmark(0, vim.api.nvim_create_namespace('t'), 0, 0, {virt_text = {{'in'}}, virt_text_pos = 'inline'})",
    "nothing": "",
}
WAYS = {
    "request": None,
    "notification": None,
    "timer": "vim.fn.timer_start(200, function() _G.act() end)",
    "schedule": "vim.defer_fn(function() _G.act() end, 200)",
    "job": "vim.fn.jobstart({'sleep', '0.2'}, {on_exit = function() _G.act() end})",
    "CursorHold": "vim.o.updatetime = 200 vim.api.nvim_create_autocmd({'CursorHold', 'CursorHoldI'}, {group = 'hold', once = true, callback = function() _G.act() end})",
}
RESET = """
local code = ...
vim.api.nvim_create_augroup('hold', {})
vim.cmd('silent! only! | set showmode noruler showcmd laststatus=2 cmdheight=1 showtabline=1 updatetime=60000 columns=50 lines=16 shortmess+=I')
vim.cmd('enew!')
vim.api.nvim_buf_set_lines(0, 0, -1, true, {'line one', 'line two of the text', 'line three', 'line four'})
vim.cmd('split | wincmd j | enew!')
vim.api.nvim_buf_set_lines(0, 0, -1, true, {'other', 'second window', 'and its third line'})
vim.cmd('botright split | enew')
vim.api.nvim_open_term(0, {})
vim.cmd('1wincmd w')
vim.api.nvim_win_set_cursor(0, {1, 2})
_G.act = assert(loadstring(code))
vim.g.acted = 0
vim.cmd('redraw! | echo')
"""


class Ui:
    def __init__(self, binary: str, home: Path, multigrid: bool):
        self.session = EmbedSession([binary, "--clean", "-n", "-i", "NONE", "--embed"], editor_env(binary, home), capture_redraw=True)
        self.session.attach_ui(50, 16, {"rgb": True, "ext_linegrid": True, "ext_multigrid": multigrid})
        self.cursor, self.mode, self.busy = None, None, False

    def quiet(self, least: float) -> None:
        """Until `least` seconds are over and nothing came for a while; the events change the state."""
        end = time.monotonic() + least
        last = time.monotonic()
        while time.monotonic() < max(end, last + 0.12):
            time.sleep(0.02)
            with self.session.flush_cond:
                batches, self.session.redraw_events[:] = list(self.session.redraw_events), []
            if batches:
                last = time.monotonic()
            for name, *calls in (event for batch in batches for event in batch):
                if name == "grid_cursor_goto":
                    self.cursor = tuple(calls[-1])
                elif name == "mode_change":
                    self.mode = calls[-1][0]
                elif name in ("busy_start", "busy_stop"):
                    self.busy = name == "busy_start"

    def run(self, mode: str, action: str, way: str) -> list:
        enter, leave = MODES[mode]
        code = ACTIONS[action] + " vim.g.acted = vim.g.acted + 1"
        self.session.request("nvim_exec_lua", [RESET, [code]])
        self.quiet(0.05)
        if WAYS[way]:
            self.session.request("nvim_exec_lua", [WAYS[way], []])
        if enter:
            self.session.request("nvim_input", [enter])
        if WAYS[way]:
            self.quiet(0.5)
        else:
            self.quiet(0.1)
            call = ["nvim_exec_lua", ["_G.act()", []]]
            self.session.notify(*call) if way == "notification" else self.session.request_later(*call)
            self.quiet(0.15)
        # nvim_get_mode() is answered in every mode, and without a turn of the main loop.
        seen = [self.cursor, self.mode, self.busy, self.session.request("nvim_get_mode", [])]
        if leave:
            self.session.request("nvim_input", [leave])
        # An event that had to wait for a key runs now.
        self.quiet(0.05)
        acted = self.session.request("nvim_get_var", ["acted"])
        self.quiet(0.05)
        return [*seen, "then", acted, self.cursor, self.mode, self.busy]


def outcomes(binary: str, multigrid: bool, cases: list[tuple]) -> list:
    seen: list = []
    ui = None
    with tempfile.TemporaryDirectory(prefix="ui-cursor-") as top:
        for number, case in enumerate(cases):
            if ui is None:
                home = Path(top) / str(number)
                home.mkdir()
                ui = Ui(binary, home, multigrid)
            try:
                seen.append(ui.run(*case))
            except (Empty, OSError, RuntimeError, TimeoutError) as error:
                seen.append([f"{type(error).__name__} {error}"])
                ui.session.close()
                ui = None
    if ui is not None:
        ui.session.close()
    return seen


def compare(binary: str, multigrid: bool, cases: list[tuple]) -> list[tuple]:
    with ThreadPoolExecutor(2) as pool:
        got, want = pool.map(lambda editor: outcomes(editor, multigrid, cases), (binary, str(oracle_path())))
    return [(case, g, w) for case, g, w in zip(cases, got, want) if g != w]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", nargs="?", default="build/reovim/bin/nvim")
    parser.add_argument("--part", default="0/60")
    parser.add_argument("--only", default="")
    args = parser.parse_args()
    binary = str(Path(args.binary).resolve())
    every = [(m, a, w) for m in MODES for a in ACTIONS for w in WAYS if not (w == "CursorHold" and m not in ("normal", "insert", "replace", "visual"))]
    random.Random(1).shuffle(every)
    part, parts = map(int, args.part.split("/"))
    cases = [c for c in every if args.only in " | ".join(c)][part::parts]
    failed = 0
    for multigrid in (False, True):
        bad = compare(binary, multigrid, cases)
        # A machine under load may end the wait too early: what differs is looked at once more, alone.
        for case, _, _ in bad:
            for again, got, want in compare(binary, multigrid, [case]):
                failed += 1
                print(f"{'multigrid' if multigrid else 'one grid'}: {' | '.join(again)}\n  rvim {got}\n  nvim {want}", flush=True)
    print(f"ui_cursor_after_event_parity: {2 * len(cases)} cases, {failed} differ")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
