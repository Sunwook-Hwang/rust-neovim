#!/usr/bin/env python3
"""nvim_ui_try_resize_grid() makes a window any size, also one larger than the screen, as in nvim 0.12.6.

Without multigrid all windows are drawn into the global grid, and a window that a UI made wider or higher
hangs over the edge. nvim writes past its row buffer and grid then: rows keep old text, it can end, and
it can lose its UI ("UI not attached to channel") or anything else that lies behind them. So the oracle
always has multigrid, where the window gets a grid of the size that is asked for, and rvim has to show
the part of it that is on the screen. Sizes, cursor and errors are compared as well, and only they when
there are several windows: those hang over each other. A float is no larger than the screen without
multigrid; what it does comes from an nvim without multigrid that resizes the float alone, which stays
inside the grid. For the largest integer nvim has no answer, and rvim only has to go on.

Every case is a layout and a size in an editor of its own, with moves and edits after the resize.

Usage: ui_resize_window_grid_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Empty

from _editor_env import pinned_nvim
from _ui_screen import DIED, Screen, report

ROOT = Path(__file__).resolve().parents[1]
SCREEN = (80, 24)

SETUP = r"""
vim.g.clipboard = {name = 'fake', copy = {['+'] = function() end, ['*'] = function() end},
  paste = {['+'] = function() return {} end, ['*'] = function() return {} end}, cache_enabled = 0}
vim.o.swapfile = false
vim.o.shortmess = vim.o.shortmess .. 'I'
local lines = {}
for i = 1, 60 do
  lines[i] = ('line %d '):format(i) .. (i % 4 == 0 and ('0123456789'):rep(30) or i % 4 == 1 and ('넓은 글자\tab '):rep(12) or 'short')
end
vim.api.nvim_buf_set_lines(0, 0, -1, true, lines)
"""
LAYOUTS = {
    "plain": "",
    "nowrap": "set nowrap list sidescroll=1",
    "margins": "set number relativenumber signcolumn=yes foldcolumn=2 colorcolumn=30,90,150 cursorline cursorcolumn",
    "linebreak": "set linebreak breakindent showbreak=>> smoothscroll numberwidth=3 number",
    "rightleft": "set rightleft number",
    "rightleft nowrap": "set rightleft nowrap list",
    "statuscolumn": "set statuscolumn=%l│%s%= winbar=%f%=%l laststatus=2",
    "folds": "5,20fold | set fillchars=fold:- foldtext=getline(v:foldstart)",
}
SEVERAL = {
    "vsplit": "vsplit",
    "split": "split | set laststatus=2",
    "right window": "vsplit | wincmd l",
    "diff": "diffthis | vnew | call setline(1, ['line 1', 'x', 'short']) | diffthis | wincmd l",
    "visual": "normal! 2GV3j",
    "float": "call nvim_open_win(0, 1, #{relative: 'editor', row: 3, col: 5, width: 30, height: 6, border: 'single', title: 'float'})",
    "float beside": "call nvim_open_win(0, 0, #{relative: 'editor', row: 3, col: 5, width: 30, height: 6})",
}
MARKS = r"""
local ns = vim.api.nvim_create_namespace('')
for i, how in ipairs({'eol', 'right_align', 'overlay', 'inline', 'eol_right_align'}) do
  for _, row in ipairs({i - 1, i + 7}) do
    vim.api.nvim_buf_set_extmark(0, ns, row, 0, {virt_text = {{'virtual ' .. how, 'Error'}}, virt_text_pos = how})
  end
end
vim.api.nvim_buf_set_extmark(0, ns, 1, 0, {virt_text = {{'column', 'Error'}}, virt_text_win_col = 100})
vim.api.nvim_buf_set_extmark(0, ns, 2, 0, {virt_lines = {{{('virtual line '):rep(20), 'Error'}}}})
vim.api.nvim_buf_set_extmark(0, ns, 3, 0, {end_row = 5, hl_group = 'Search', hl_eol = true, line_hl_group = 'Visual'})
"""
SIZES = [(81, 20), (85, 22), (200, 23), (400, 5), (81, 24), (80, 30), (120, 100), (79, 10), (41, 60), (3, 3), (1, 1), (0, 0), (-4, -9)]
HUGE = (2**31 - 1, 2**31 - 1)
GRIDS = range(2, 7)
# The grids after the one of the first window.
FLOATS = GRIDS[1:]
# A step that starts with "+" is drawn with what the screen shows kept.
STEPS = ["", "+normal! 3\x05", "+normal! 2\x19", "+normal! 3Gdd", "normal! G$", "+normal! 3\x19", "normal! gg0", "+normal! 4G$",
         "normal! zt40zl", "+normal! \x06",
         "call setline(4, repeat('x', 500))", "wincmd ="]
DRAW = r"""
local keep, step = (...):match('^(%+?)(.*)')
local ok, err = pcall(vim.cmd, step)
vim.cmd(keep == '+' and 'redraw' or 'redraw!')
local wins = {}
for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
  local i = vim.fn.getwininfo(win)[1]
  wins[#wins + 1] = {i.width, i.height, i.wincol, i.winrow, i.topline, i.botline, i.leftcol, i.textoff, vim.fn.screenpos(win, i.botline > 4 and 4 or 1, 120),
    vim.api.nvim_win_call(win, function() return {vim.fn.winline(), vim.fn.wincol(), vim.fn.getpos('.')} end)}
end
return {ok, err or '', wins, vim.v.errmsg}
"""


def draw(binary: Path, layout: str, size: tuple[int, int], *, multigrid: bool = False, grids: range = GRIDS) -> list:
    """`[reply, rows]` after every step, up to the one that ended the editor."""
    results: list = []
    with tempfile.TemporaryDirectory() as home:
        screen = Screen(binary, Path(home), *SCREEN, SETUP, multigrid=multigrid)
        try:
            screen.draw(DRAW, [{**LAYOUTS, **SEVERAL}.get(layout, "")])
            if layout == "marks":
                screen.editor.request("nvim_exec_lua", [MARKS, []])
            replies = []
            for grid in grids:
                try:
                    replies.append(screen.editor.request("nvim_ui_try_resize_grid", [grid, *size]))
                except RuntimeError as error:
                    replies.append(str(error))
            for step in STEPS:
                # A window that covers the status line or command line scrolls their rows into its text.
                reply, _ = screen.draw(DRAW, [step.lstrip("+") if size[1] > 20 else step])
                results.append([[replies, reply], cut(screen)])
        except (Empty, OSError, KeyError):
            # A highlight that was never defined comes from memory outside the grid.
            results.append([DIED, []])
        finally:
            screen.editor.close()
    return results


def oracle(layout: str, size: tuple[int, int]) -> list:
    """What nvim does, from editors that never draw outside their grids."""
    if size == HUGE:
        return [[DIED, []]]
    results = draw(Path(pinned_nvim()), layout, size, multigrid=True)
    if layout.startswith("float"):
        alone = draw(Path(pinned_nvim()), layout, size, grids=FLOATS)
        assert len(alone) == len(results) == len(STEPS), ("nvim itself ended", layout, size)
        for ((_, reply), _), ((_, small), _) in zip(results, alone):
            reply[2][1] = small[2][1]
    assert DIED not in [reply for reply, _ in results], ("nvim itself ended", layout, size)
    return results


def cut(screen: Screen) -> list:
    """What is on the screen, without the rows of status line and command line."""
    return [screen.row(cells[:SCREEN[0]]) for cells in screen.cells[:SCREEN[1] - 3]]


def main() -> None:
    rvi = (Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    cases = [(layout, size) for layout in [*LAYOUTS, "marks", *SEVERAL] for size in SIZES]
    cases += [(layout, HUGE) for layout in ["vsplit", "float beside"]]
    bad = []
    with ThreadPoolExecutor(4) as pool:
        nvim = [pool.submit(oracle, *case) for case in cases]
        rvim = [pool.submit(draw, rvi, *case) for case in cases]
        for case, want, got in zip(cases, (f.result() for f in nvim), (f.result() for f in rvim)):
            got += [[DIED, []]] * (len(want) - len(got))
            for step, (reply, rows), w in zip(STEPS, got, want):
                if w[0] == DIED:
                    bad += [((*case, "the last steps"), g, g) for g in got if g[0] == DIED]
                    break
                # Windows that hang over each other are drawn in any order.
                shown = [] if case[0] in SEVERAL else w[1]
                g = [reply, [clip(row, like) for row, like in zip(rows, shown)]]
                if g != [w[0], shown]:
                    bad.append(((*case, step), g, [w[0], shown]))
    report(bad, len(cases) * len(STEPS))


def clip(row: list, like: list) -> list:
    """The cells of `row` as far as `like` goes."""
    room, runs = sum(count for *_, count in like), []
    for text, colour, count in row:
        if room > 0:
            runs.append([text, colour, min(count, room)])
        room -= count
    return runs


if __name__ == "__main__":
    main()
