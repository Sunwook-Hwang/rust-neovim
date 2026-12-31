#!/usr/bin/env python3
"""Window and grid sizes a UI or a plugin asks for, also impossible ones, do what they do in nvim 0.12.6.

nvim_ui_try_resize_grid() for every kind of grid and nvim_win_set_width/height/config() get sizes of
zero, below zero, above the screen and up to the largest integer, on a UI with and without
ext_multigrid. The replies, the window sizes and all grids as the UI knows them are compared after the
call, after redraws, a scroll, a split and a resize of the screen; the editor has to answer to the end.

nvim itself ends, or takes all memory, for some sizes. rvim only has to go on there. On one grid nvim
draws what hangs over the right edge into the next row, over the text of the window beside it; rvim
leaves it out. The text of such a screen is compared only after a `:redraw!`.

Usage: ui_grid_size_sweep_parity.py [rvi-binary]
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import threading
from concurrent.futures import ThreadPoolExecutor
from contextlib import nullcontext
from pathlib import Path
from queue import Empty

from _editor_env import editor_env, pinned_nvim
from embed_input_flush_parity import EmbedSession

ROOT = Path(__file__).resolve().parents[1]
SCREEN = (80, 24)
# nvim writes past its row buffer when a window is wider than every screen so far: start it on a large one.
LARGE = (420, 120)
MEMORY = 1 << 30
ENDED = "the editor ended"
HUGE = 2**31 - 1
# All the room there is, for a split window. nvim's sum of a larger size and the separator overflows.
ALL_ROOM = 2**30

SETUP = r"""
vim.g.clipboard = {name = 'fake', copy = {['+'] = function() end, ['*'] = function() end},
  paste = {['+'] = function() return {} end, ['*'] = function() return {} end}, cache_enabled = 0}
vim.o.swapfile = false
vim.o.shortmess = vim.o.shortmess .. 'I'
local lines = {}
for i = 1, 60 do lines[i] = ('line %d '):format(i) .. (i % 4 == 0 and ('0123456789'):rep(30) or 'short') end
vim.api.nvim_buf_set_lines(0, 0, -1, true, lines)
vim.cmd('vsplit')
wins = {main = vim.api.nvim_get_current_win()}
wins.float = vim.api.nvim_open_win(0, false, {relative = 'editor', row = 3, col = 5, width = 30, height = 6, border = 'single'})
wins.inner = vim.api.nvim_open_win(0, false, {relative = 'win', win = wins.main, row = 9, col = 2, width = 20, height = 4})
wins.closed = vim.api.nvim_open_win(0, false, {relative = 'editor', row = 1, col = 1, width = 9, height = 2})
vim.cmd('redraw!')
vim.api.nvim_win_close(wins.closed, true)
vim.cmd('redraw!')
"""
STEP = r"""
local ok, err = pcall(vim.cmd, (...))
local sizes = {}
for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
  local i = vim.fn.getwininfo(win)[1]
  sizes[#sizes + 1] = {win, i.width, i.height, i.wincol, i.winrow, i.topline, i.botline, vim.api.nvim_win_get_config(win).width or 0}
end
return {ok, err or '', sizes, vim.o.columns, vim.o.lines, vim.v.errmsg}
"""
STEPS = ["redraw", "redraw!", "exe \"normal! 3\\<C-E>\" | redraw", "split | redraw", "resize", "redraw!", "wincmd = | redraw!"]

PAIRS = [(0, 0), (0, 5), (5, 0), (1, 1), (1, 9), (9, 1), (79, 23), (80, 24), (81, 24), (80, 25), (81, 10), (200, 60), (400, 5),
         (-1, -1), (-1, 9), (9, -1), (-HUGE - 1, -HUGE - 1), (2**32 + 30, 2**32 + 7), (HUGE, 5), (5, HUGE), (HUGE, HUGE)]
# What every other window and call gets: window_size_extremes_parity.py has more for the split windows.
FEW = [(0, 0), (1, 1), (200, 60), (-1, -1), (2**32 + 30, 2**32 + 7), (HUGE, 5), (5, HUGE), (HUGE, HUGE)]
# grid 2 and 4 are the split windows; 5 and 6 the floats; 7 is closed.
GRIDS = {"main": 4, "other": 2, "float": 5, "inner float": 6}
WINDOW_CALL = r"""
local call, name, size = ...
local win = wins[name]
local ok, err = pcall(function()
  if call == 'config' then
    vim.api.nvim_win_set_config(win, {width = size[1], height = size[2]})
  else
    vim.api['nvim_win_set_' .. call](win, size[call == 'width' and 1 or 2])
  end
end)
return {ok, err or ''}
"""


class Grids:
    """An editor and all its grids, as the events build them."""

    def __init__(self, binary: Path, home: str, start: tuple[int, int], multigrid: bool, huge: bool):
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--embed"]
        self.editor = EmbedSession(command, editor_env(binary, home), capture_redraw=True)
        self.grids: dict[int, list] = {}
        self.outside: list = []
        self.places: dict[int, list] = {}
        self.stop, self.huge = threading.Event(), huge
        threading.Thread(target=self.watch, daemon=True).start()
        options = {"rgb": True, "ext_linegrid": True} | ({"ext_multigrid": True} if multigrid else {})
        self.editor.attach_ui(*start, options)

    def watch(self) -> None:
        """Ends the editor before it takes the memory of the machine."""
        while not self.stop.wait(0.05) and self.editor.proc.poll() is None:
            if not self.huge:
                continue
            size = subprocess.run(["ps", "-o", "rss=", "-p", str(self.editor.proc.pid)], capture_output=True, text=True).stdout
            if size.strip() and int(size) * 1024 > MEMORY:
                self.editor.proc.kill()
                self.editor.proc.wait()
        # The call that waits for an answer now gets none.
        for waiting in list(self.editor._pending.values()):
            waiting.put((ENDED, None))

    def call(self, method: str, *arguments: object) -> object:
        try:
            return self.editor.request(method, list(arguments))
        except RuntimeError as error:
            if self.editor.proc.poll() is not None:
                raise OSError(ENDED) from error
            return str(error)

    def state(self) -> list:
        with self.editor.flush_cond:
            events, count = self.editor.redraw_events, self.editor.events_at_reply
            batches, self.editor.redraw_events = events[:count], events[count:]
        self.outside = []
        for name, *calls in (event for batch in batches for event in batch):
            for call in calls:
                self.apply(name, call)
        # The last row of the global grid holds messages, drawn at any time.
        shown = [[grid, len(rows[0]) if rows else 0, len(rows), ["".join(row) for row in (rows[:-1] if grid == 1 else rows)]]
                 for grid, rows in sorted(self.grids.items())]
        return [shown, sorted(self.places.items()), self.outside]

    def apply(self, name: str, call: list) -> None:
        if name == "grid_resize":
            old, (grid, width, height) = self.grids.get(call[0], []), call[:3]
            self.grids[grid] = [(row + [" "] * width)[:width] for row in (old + [[] for _ in range(height)])[:height]]
        elif name == "grid_clear":
            self.grids[call[0]] = [[" "] * len(row) for row in self.grids[call[0]]]
        elif name == "grid_destroy":
            self.grids.pop(call[0], None)
        elif name in ("win_pos", "win_float_pos", "win_external_pos"):
            self.places[call[0]] = [name, *(item for item in call[2:] if isinstance(item, (int, float, str)))]
        elif name in ("win_hide", "win_close"):
            self.places.pop(call[0], None)
        elif name == "grid_line":
            grid, row, column, cells = call[:4]
            text = [cell[0] for cell in cells for _ in range(cell[2] if len(cell) > 2 else 1)]
            rows = self.grids.get(grid, [])
            if row >= len(rows) or column + len(text) > len(rows[row]):
                self.outside.append([name, grid, row, column, len(text)])
            else:
                rows[row][column:column + len(text)] = text
        elif name == "grid_scroll":
            grid, top, bottom, left, right, count = call[:6]
            rows = self.grids.get(grid, [])
            if bottom > len(rows) or right > len(rows[0]):
                self.outside.append([name, grid, top, bottom, left, right])
                return
            old = [list(row) for row in rows]
            for row in range(max(top, top - count), min(bottom, bottom - count)):
                rows[row][left:right] = old[row + count][left:right]


def without_text(case: tuple, results: list) -> list:
    """The results without the screens that nvim draws over for a window wider than its frame."""
    if case[0] != "one grid" or case[1] not in ("main", "other") or case[2][0] <= 40:
        return results
    return [[result[0], result[1][1:]] if result != ENDED and 1 <= at <= len(STEPS) and "redraw!" not in STEPS[at - 1] else result
            for at, result in enumerate(results)]


# nvim takes some gigabytes for the largest grids: one such editor at a time.
MUCH_MEMORY = threading.Lock()


def run(binary: Path, start: tuple[int, int], multigrid: bool, calls: list) -> list:
    """What the calls and every step after them did, up to the one that ended the editor."""
    much = str(ALL_ROOM) in str(calls) or str(HUGE) in str(calls)
    with MUCH_MEMORY if much else nullcontext():
        return run_now(binary, start, multigrid, calls, much)


def run_now(binary: Path, start: tuple[int, int], multigrid: bool, calls: list, much: bool) -> list:
    results: list = []
    with tempfile.TemporaryDirectory() as home:
        ui = Grids(binary, home, start, multigrid, much)
        try:
            ui.call("nvim_ui_try_resize", *SCREEN)
            ui.call("nvim_exec_lua", SETUP, [])
            ui.state()
            results.append([ui.call(*call) for call in calls])
            for step in STEPS:
                if step == "resize":
                    reply = ui.call("nvim_ui_try_resize", 100, 30), ui.call("nvim_ui_try_resize", *SCREEN)
                else:
                    reply = ui.call("nvim_exec_lua", STEP, [step])
                results.append([reply, ui.state()])
            results.append(ui.call("nvim_eval", "1"))
        except (Empty, OSError):
            results.append(ENDED)
        finally:
            ui.stop.set()
            ui.editor.proc.kill()
            ui.editor.proc.wait()
    return results


def all_cases(split_limit: int = HUGE) -> list:
    """(name, multigrid, calls); a split window is asked for `split_limit` at most."""
    cases = []
    for multigrid in (False, True):
        ui = "multigrid" if multigrid else "one grid"
        nowhere = [["nvim_ui_try_resize_grid", grid, *size] for grid in (7, 99, 0, -1, HUGE, 2**32 + 99) for size in PAIRS]
        cases.append(((ui, "no window"), multigrid, nowhere))
        for size in PAIRS:
            cases.append(((ui, "screen", size), multigrid, [["nvim_ui_try_resize_grid", 1, *size]]))
            for name, grid in GRIDS.items():
                if name == "inner float" and size not in FEW:
                    continue
                cases.append(((ui, name, size), multigrid, [["nvim_ui_try_resize_grid", grid, *size]]))
            for call, name in (("width", "main"), ("height", "main"), ("width", "float"), ("height", "float"),
                               ("config", "float"), ("config", "inner"), ("config", "main")):
                if size not in FEW:
                    continue
                asked = [min(side, split_limit) for side in size] if name == "main" else list(size)
                cases.append(((ui, f"nvim_win_set_{call}", name, size), multigrid,
                              [["nvim_exec_lua", WINDOW_CALL, [call, name, asked]]]))
    return cases


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    chosen = sys.argv[2:]
    cases, nvim_cases = ([case for case in all_cases(limit) if all(word in str(case[0]) for word in chosen)]
                         for limit in (HUGE, ALL_ROOM))
    with ThreadPoolExecutor(4) as pool:
        nvim = [pool.submit(run, Path(pinned_nvim()), LARGE, *case[1:]) for case in nvim_cases]
        rvim = [pool.submit(run, rvi, SCREEN, *case[1:]) for case in cases]
    bad = ended = 0
    names = ["reply", *STEPS, "alive"]
    for (case, *_), want, got in zip(cases, (f.result() for f in nvim), (f.result() for f in rvim)):
        want, got = without_text(case, want), without_text(case, got)
        if want[-1] == ENDED:
            ended += 1
            if chosen:
                print(f"nvim ended at {names[len(want) - 1]}: {case}")
            # with the largest size it ends in memory behind its own, now one step later and now one earlier
            kept = want[: 1 if HUGE in case[-1] else -1]
            want = kept + got[len(kept):] if got[-1] != ENDED else kept + ["rvim goes on"]
        if got == want:
            continue
        bad += 1
        step = next(i for i, (g, w) in enumerate(zip(got, want)) if g != w)
        print(f"{case} at {names[step]}\n  rvim {str(got[step])[:300]}\n  nvim {str(want[step])[:300]}")
    print(f"nvim itself ended in {ended} of {len(cases)} cases")
    if bad:
        raise SystemExit(f"FAIL: {bad} of {len(cases)} cases differ from nvim")
    print(f"PASS: {len(cases)} cases equal nvim")


if __name__ == "__main__":
    main()
