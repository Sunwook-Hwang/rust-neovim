#!/usr/bin/env python3
"""What every grid shows, where it lies and what is composed from it, as in nvim 0.12.6.

Windows, floats, the popup menu and the messages draw into grids of their own (ext_multigrid) or into the
global one. The cases resize the screen while a popup menu, floats with a border or a shadow and
`-- More --` are open, draw double-width and composing characters at the last column, blend, scroll below
floats, and close, hide and open windows again, whose grids are used anew. After every step the cells of
all grids and their places are compared, and what the editor answers about its screen and its mouse.

Usage: screen_grid_owner_parity.py [rvi-binary] [case]
"""

from __future__ import annotations

import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env, pinned_nvim
from embed_input_flush_parity import EmbedSession

ROOT = Path(__file__).resolve().parents[1]
SETUP = r"""
vim.g.clipboard = {name = 'fake', copy = {['+'] = function() end, ['*'] = function() end},
  paste = {['+'] = function() return {} end, ['*'] = function() return {} end}, cache_enabled = 0}
vim.o.swapfile, vim.o.ruler, vim.o.showcmd, vim.o.mouse = false, false, false, 'a'
vim.o.shortmess = vim.o.shortmess .. 'I'
local lines = {}
for i = 1, 60 do
  lines[i] = i % 3 == 0 and ('넓'):rep(70) or i % 3 == 1 and 'x' .. ('é̂'):rep(39) .. ('글'):rep(30) or ('line %d '):format(i):rep(12)
end
vim.api.nvim_buf_set_lines(0, 0, -1, true, lines)
function _G.float(row, col, width, height, more)
  local buf = vim.api.nvim_create_buf(false, true)
  vim.api.nvim_buf_set_lines(buf, 0, -1, true, {'float 넓은 창', ('é'):rep(30), ('글'):rep(20), 'four'})
  return vim.api.nvim_open_win(buf, false, vim.tbl_extend('force',
    {relative = 'editor', row = row, col = col, width = width, height = height}, more or {}))
end
function _G.items(n)
  local all = {}
  for i = 1, n do all[i] = {word = ('word%d'):format(i), menu = i % 2 == 0 and '넓은' or 'menu', kind = 'k'} end
  return all
end
"""
ASK = r"""
vim.cmd('redraw')
local cells = {}
for row = 1, vim.o.lines - 1, 3 do
  for _, col in ipairs({1, 2, vim.o.columns - 1, vim.o.columns, vim.o.columns + 1}) do
    cells[#cells + 1] = {vim.fn.screenstring(row, col), vim.fn.screenchar(row, col), vim.fn.screenchars(row, col)}
  end
end
local mouse = vim.fn.getmousepos()
return {cells, mouse, vim.fn.win_getid(), vim.api.nvim_win_get_cursor(0), vim.fn.screenpos(0, vim.fn.line('w$'), 1)}
"""
LUA, KEYS, SIZE, MOUSE = "lua", "keys", "size", "mouse"
SHRINK = ((SIZE, 41, 14), (SIZE, 17, 7), (SIZE, 73, 21))
PUM = r"vim.cmd('inoremap <F2> <Cmd>call complete(col(\'.\'), v:lua.items(40))<CR>')"
CASES = {
    "windows": ((LUA, "vim.cmd('vsplit | split | wincmd l | set nowrap number')"), *SHRINK, (KEYS, "3<C-e>"), (KEYS, "zL"), (KEYS, "<C-y>")),
    "last column": ((LUA, "vim.wo.list = true"), (SIZE, 74, 20), (SIZE, 75, 20), (KEYS, "Gzt"), (KEYS, "ix<C-v>u0301<Esc>"), (KEYS, "gg5<C-e>")),
    "right to left": ((LUA, "vim.cmd('vsplit | set rightleft')"), (SIZE, 63, 20), (KEYS, "G"), (KEYS, "ggj$")),
    "popup menu": ((LUA, PUM), (KEYS, "Go<F2>"), (KEYS, "<C-n><C-n>"), *SHRINK, (KEYS, "<C-p>"), (KEYS, "<PageDown>"), (KEYS, "<C-e><Esc>")),
    "popup menu look": (
        (LUA, PUM + " vim.o.pumblend, vim.o.pumheight, vim.o.pumborder = 30, 5, 'rounded' float(3, 2, 30, 5, {border = 'single'})"),
        (KEYS, "ggo<F2>"), (KEYS, "<C-n>"), (SIZE, 40, 12), (KEYS, "<C-n><C-n><C-n><C-n><C-n><C-n>"),
        (LUA, "vim.o.pumborder = 'shadow'"), (KEYS, "<Esc>o<F2>"), (SIZE, 70, 20), (KEYS, "<Esc>"),
    ),
    "command line menu": ((LUA, "vim.o.wildoptions, vim.o.pumblend = 'pum', 20"), (KEYS, ":set no<Tab>"), (KEYS, "<Tab>"), (SIZE, 50, 12), (KEYS, "<C-e><Esc>")),
    "menu of the mouse": ((LUA, "vim.cmd('menu T.One 1 | menu T.Two 2 | menu T.-s- : | menu T.Three 3')"), (KEYS, ":popup T<CR>"), (KEYS, "<Down>"), (SIZE, 50, 12), (KEYS, "<Down>"), (KEYS, "<Esc>")),
    "floats": (
        (LUA, "a = float(2, 5, 30, 6, {border = 'double', title = '제목', footer = 'end'}) b = float(5, 40, 60, 9, {border = 'shadow'}) c = float(4, 20, 25, 4, {zindex = 90}) vim.wo[c].winblend = 40 vim.wo[a].winblend = 100"),
        *SHRINK, (KEYS, "5<C-e>"), (KEYS, "<C-w>wzL"), (LUA, "vim.cmd('wincmd p') vim.api.nvim_win_set_config(a, {hide = true})"),
        (LUA, "vim.api.nvim_win_set_config(a, {hide = false, relative = 'win', win = c, row = 1, col = 1})"), (LUA, "vim.api.nvim_win_close(b, true) b = float(0, 0, 9, 2, {border = 'single'})"),
        (LUA, "vim.cmd('tabnew')"), (LUA, "float(1, 1, 12, 3)"), (LUA, "vim.cmd('tabprevious')"), (LUA, "vim.cmd('fclose! | tabonly')"), (LUA, "vim.cmd('redraw!')"),
    ),
    "many floats": ((LUA, "for i = 1, 20 do vim.wo[float(i % 9, i * 3, 14, 3, {border = i % 2 == 0 and 'shadow' or 'none'})].winblend = i * 4 end"), (KEYS, "<C-e>"), (SIZE, 50, 15), (KEYS, "<C-d>"), (LUA, "vim.cmd('fclose!')")),
    "more prompt": ((LUA, "float(3, 3, 30, 5, {border = 'single'})"), (KEYS, ":for i in range(70) | echo i repeat('글', i) | endfor<CR>"), (KEYS, "j"), (SIZE, 41, 14), (KEYS, "<Space>"), (SIZE, 71, 20), (KEYS, "k"), (KEYS, "q"), (KEYS, "<CR>")),
    "messages": ((LUA, "float(16, 3, 30, 5, {zindex = 250}) vim.cmd('split')"), (KEYS, ":echo repeat('넓은 ', 90)<CR>"), (SIZE, 60, 18), (KEYS, "<CR>"), (LUA, "vim.o.cmdheight = 4"), (LUA, "vim.o.cmdheight = 0"), (SIZE, 70, 20)),
    "mouse": (
        (LUA, "vim.cmd('vsplit | split') a = float(3, 5, 30, 5, {border = 'single'}) b = float(6, 9, 20, 5, {mouse = false})"),
        *((MOUSE, button, action, grid, row, col) for grid in (0, 1) for row, col in ((0, 0), (4, 8), (7, 12), (9, 60), (19, 3)) for button, action in (("left", "press"), ("left", "release"), ("wheel", "down"))),
        (MOUSE, "left", "press", 0, 12, 30), (MOUSE, "left", "drag", 0, 9, 50), (MOUSE, "left", "release", 0, 9, 50),
        (LUA, "vim.o.wrap = true"), (MOUSE, "left", "press", 0, 2, 63), (MOUSE, "move", "", 0, 5, 9),
    ),
}
FORMS = {"one grid": {}, "multigrid": {"ext_multigrid": True}, "external": {"ext_multigrid": True, "ext_popupmenu": True, "ext_messages": True}}
PLACES = ("win_pos", "win_float_pos", "win_external_pos", "msg_set_pos")


class Grids:
    """An attached UI that keeps all grids."""

    def __init__(self, binary: Path, home: Path, form: dict):
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--embed"]
        self.editor = EmbedSession(command, editor_env(binary, home), capture_redraw=True)
        self.cells: dict[int, list] = {}
        self.places: dict[int, list] = {}
        self.shown: dict[str, list] = {}
        self.colours = {0: ""}
        self.editor.attach_ui(80, 24, {"rgb": True, "ext_linegrid": True, **form})
        self.editor.request("nvim_exec_lua", [SETUP, []])

    def apply(self, name: str, call: list) -> None:
        if name == "hl_attr_define":
            shown = sorted((k, v) for k, v in call[1].items() if v is not False)
            self.colours[call[0]] = str(shown) if shown else ""
        elif name == "grid_resize":
            grid, width, height = call
            old = self.cells.get(grid, [])
            self.cells[grid] = [(row[:width] + [(" ", 0)] * width)[:width] for row in (old + [[]] * height)[:height]]
        elif name == "grid_clear":
            self.cells[call[0]] = [[(" ", 0)] * len(row) for row in self.cells[call[0]]]
        elif name == "grid_destroy":
            self.cells.pop(call[0], None)
            self.places.pop(call[0], None)
        elif name == "grid_line":
            grid, row, column, cells = call[:4]
            colour = 0
            for text, *rest in cells:
                colour = rest[0] if rest else colour
                for _ in range(rest[1] if len(rest) > 1 else 1):
                    self.cells[grid][row][column] = (text, colour)
                    column += 1
        elif name == "grid_scroll":
            grid, top, bottom, left, right, rows, _ = call
            old = [list(row) for row in self.cells[grid]]
            for row in range(max(top, top - rows), min(bottom, bottom - rows)):
                self.cells[grid][row][left:right] = old[row + rows][left:right]
        elif name in PLACES:
            self.places[call[0]] = [name, *call[1:]]
        elif name in ("win_hide", "win_close"):
            self.places.pop(call[0], None)
        elif name in ("popupmenu_show", "msg_show"):
            self.shown[name] = call
        elif name in ("popupmenu_select", "popupmenu_hide", "grid_cursor_goto"):
            self.shown[name] = call

    def state(self) -> dict:
        with self.editor.flush_cond:
            batches, self.editor.redraw_events = self.editor.redraw_events, []
        for name, *calls in (event for batch in batches for event in batch):
            for call in calls:
                self.apply(name, call)
        grids = {
            f"grid {grid} row {number}": [[text, self.colours[colour]] for text, colour in row]
            for grid, rows in self.cells.items() for number, row in enumerate(rows)
        }
        return {**grids, "places": self.places, "events": self.shown}

    def step(self, kind: str, *what) -> None:
        if kind == LUA:
            self.editor.request("nvim_exec_lua", [what[0], []], 30.0)
        elif kind == KEYS:
            self.editor.request("nvim_input", [what[0]])
        elif kind == SIZE:
            # No answer comes while the editor waits for <CR>: it resizes when it gets the next key.
            self.editor.notify("nvim_ui_try_resize", list(what))
        else:
            self.editor.request("nvim_input_mouse", [what[0], what[1], "", *what[2:]])

    def answer(self) -> list:
        """Its mode and, unless it waits for a key, what it says about its screen."""
        mode = self.editor.request("nvim_get_mode", [])
        if mode["blocking"] or mode["mode"][0] in "rc":
            return [mode]
        return [mode, self.editor.request("nvim_exec_lua", [ASK, []], 30.0)]

    def quiet(self, pause: float) -> tuple:
        """The state after nothing came for `pause` seconds."""
        answer = self.answer()
        count = -1
        while count != self.editor.flush_count:
            count = self.editor.flush_count
            time.sleep(pause)
        return self.state(), answer


def differences(got: dict, want: dict) -> list[str]:
    lines = []
    for name in sorted(got.keys() | want.keys()):
        g, w = got.get(name), want.get(name)
        if g != w and isinstance(g, list) and isinstance(w, list):
            cells = [(i, a, b) for i, (a, b) in enumerate(zip(g, w)) if a != b][:3]
            lines.append(f"{name}: (column, rvim, nvim) {cells} widths {len(g)} {len(w)}")
        elif g != w:
            lines.append(f"{name}: rvim {g}\n      nvim {w}")
    return lines


def run(binary: Path, steps: tuple, form: dict, pause: float) -> list[str]:
    with tempfile.TemporaryDirectory() as ours, tempfile.TemporaryDirectory() as theirs:
        rvim = Grids(binary, Path(ours), form)
        nvim = Grids(Path(pinned_nvim()), Path(theirs), form)
        try:
            for number, step in enumerate(steps):
                nvim.step(*step)
                rvim.step(*step)
                want, expected = nvim.quiet(pause)
                got, reply = rvim.quiet(0.0)
                deadline = time.monotonic() + 20 * pause
                while (got, reply) != (want, expected) and time.monotonic() < deadline:
                    got, reply = rvim.quiet(pause)
                if (got, reply) != (want, expected):
                    wrong = differences(got, want)[:6]
                    if reply != expected:
                        wrong.append(f"answer: rvim {reply}\n      nvim {expected}")
                    return [f"step {number} {step}", *wrong]
        except Exception as error:  # an editor that is gone answers no request
            return [f"step {number} {step}: {type(error).__name__} {error}"]
        finally:
            rvim.editor.close()
            nvim.editor.close()
    return []


def main() -> None:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/reovim/bin/nvim").resolve()
    only = sys.argv[2] if len(sys.argv) > 2 else ""
    failed = total = 0
    for name, steps in CASES.items():
        for form, options in FORMS.items():
            if only not in f"{name}, {form}":
                continue
            total += len(steps)
            # A loaded machine can cut a pause short: a difference counts when it stays with a longer one.
            wrong = run(binary, steps, options, 0.03) and run(binary, steps, options, 0.25)
            if wrong:
                failed += 1
                print(f"{name}, {form}:", *wrong, sep="\n    ")
    if failed:
        raise SystemExit(f"FAIL: {failed} cases differ from nvim")
    print(f"PASS: {total} steps show the same grids as nvim")


if __name__ == "__main__":
    main()
