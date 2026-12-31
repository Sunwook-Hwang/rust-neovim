#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity for menus and floating windows that are wider than the screen.

nvim places a popup menu of 20 columns on a screen of 16 at column -4 and sends `grid_line` events that
start there. An attached UI must get the same cells from rvim and from nvim, and rvim's own terminal
must show those that are on the screen. No editor may end, except where nvim ends too.

usage: window_outside_narrow_screen_parity.py <binary> [case ...]
"""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import sys
import tempfile
import time

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim
from _ui_screen import Screen
import prompt_split_keys_parity as terminal

HEIGHT = 24
WIDTHS = (12, 14, 16, 18, 19, 20, 24)
# How long a screen must stay the same to be compared, in seconds; the second is for a retry.
SETTLE = (0.15, 1.0)
DIED = "the editor ended"


def click(button: str, row: int, column: int) -> list:
    return [("mouse", button, "press", row, column), ("mouse", button, "release", row, column)]


def window(config: str, *more: str) -> str:
    """Opens a floating window with some text as `w`."""
    lines = "vim.tbl_map(function(n) return n .. ' ' .. ('abcdefghi '):rep(5) end, vim.fn.range(40))"
    return (f":lua b = vim.api.nvim_create_buf(false, true); vim.api.nvim_buf_set_lines(b, 0, -1, false, {lines});"
            f" w = vim.api.nvim_open_win(b, true, {{ {config} }}) {' '.join(more)}\r")


FIXED = "relative = 'editor', width = 26, height = 6, fixed = true, style = 'minimal'"
MENU = [["<Down>"], ["<Down>"], ["<Up>"], ["<Esc>"]]
SCROLL = [["<C-e>"], ["<C-e>"], ["<C-y>"], ["gg"], [":q\r"]]
# Steps: keys for nvim_input() and mouse events, after which the screen is compared.
CASES = {
    "menu": [click("right", 0, 0), *MENU],
    "menu-at-the-edge": [click("right", 0, -1), *MENU],
    "menu-at-the-bottom": [click("right", 20, 5), *MENU],
    "menu-drag": [[("mouse", "right", "press", 1, 1)], [("mouse", "right", "drag", 3, 3)],
                  [("mouse", "right", "drag", 4, 5)], [("mouse", "right", "release", 4, 5)], ["<Esc>"]],
    "menu-command": [[":popup PopUp\r"], *MENU],
    "menu-blend": [[":set pumblend=30\r"], click("right", 0, 0), *MENU],
    "menu-border": [[":set pumborder=rounded\r"], click("right", 0, 0), *MENU],
    "menu-right-to-left": [[":set rightleft\r"], click("right", 0, 3), *MENU],
    "menu-double-width": [[":nmenu PopUp.한글한글한글한글한글한글 x\r"], click("right", 0, 0), ["<Up>"], ["<Up>"], ["<Esc>"]],
    "menu-over-window": [[window("relative = 'editor', row = 1, col = 1, width = 9, height = 4, zindex = 300")],
                         click("right", 0, 0), *MENU],
    "completion": [["ocomplet<C-n>"], ["<C-n>"], ["<C-n>"], ["<C-p>"], ["<C-e>"], ["<Esc>"]],
    "completion-at-the-edge": [["oab complet<C-n>"], ["<C-n>"], ["<C-n>"], ["<Esc>"]],
    "completion-kinds": [[":set completeopt=menuone,popup pumwidth=30\r"],
                         ["A<C-r>=complete(1, [#{word: 'one', kind: 'function', menu: 'a long menu text', info: 'more about it'},"
                          " #{word: 'two', menu: 'x'}])<CR>"], ["<C-n>"], ["<C-n>"], ["<C-e><Esc>"]],
    "wildmenu": [[":set wildoptions=pum wildmode=full\r"], [":edit complet<Tab>"], ["<Tab>"], ["<S-Tab>"], ["<C-e>"], ["<Esc>"]],
    "wildmenu-commands": [[":set wildoptions=pum\r"], [":set complete<Tab>"], ["<Tab>"], ["<Tab>"], ["<Esc>"]],
    "float-cursor": [[window("relative = 'cursor', row = 1, col = 0, width = 30, height = 5, border = 'single', title = 'a title'")], *SCROLL],
    "float-cursor-fixed": [["$"], [window("relative = 'cursor', row = 1, col = -25, width = 30, height = 5, fixed = true")], *SCROLL],
    "float-mouse": [click("left", 3, 3), [window("relative = 'mouse', row = 0, col = 0, width = 30, height = 5")], *SCROLL],
    "float-left": [[window(FIXED + ", row = 2, col = -4")], *SCROLL],
    "float-left-anchor": [[window(FIXED + ", row = 9, col = 5, anchor = 'SE', border = 'rounded'")], *SCROLL],
    "float-left-blend": [[window(FIXED + ", row = 2, col = -4", "vim.wo[w].winblend = 40")], *SCROLL],
    "float-left-covered": [[window(FIXED + ", row = 2, col = -4", "vim.api.nvim_open_win(b, false, { relative = 'editor',"
                                   " row = 3, col = 2, width = 5, height = 2, zindex = 90 })")], *SCROLL],
    "float-left-moved": [[window(FIXED + ", row = 2, col = 3")], *[
        [f":lua vim.api.nvim_win_set_config(w, {{ relative = 'editor', row = 3, col = {column} }})\r"] for column in (-4, -9, 2, -20)
    ], *SCROLL],
    "float-outside": [[window(FIXED + ", row = 2, col = -40")], *SCROLL],
    "float-outside-blend": [[window(FIXED + ", row = 2, col = -40", "vim.wo[w].winblend = 40")], *SCROLL],
    "float-right": [[window(FIXED + ", row = 2, col = 9")], *SCROLL],
    "float-bottom": [[window(FIXED + ", row = 21, col = 0")], *SCROLL],
    "messages": [[":echo repeat('one two ', 30)\r"], ["\r"], [":messages\r"], ["\r"]],
    "tabline": [[":set tabline=%@F@abc%X%=%3Tdefghijklmnopqrstuvwxyz%T showtabline=2 winbar=%#Error#winbar%=right\r"],
                click("left", 0, 5), click("left", 1, 3), click("right", 1, 3), ["<Down>"], ["<Esc>"]],
}
SETUP = """
local n = 0
for _, name in ipairs({ 'completion_of_a_long_word', 'completely_other', 'complete' }) do
  vim.api.nvim_buf_set_lines(0, n, n, false, { name .. ' 한글 text and more text' })
  vim.fn.writefile({}, name)
  n = n + 1
end
vim.cmd('set mouse=a noswapfile nomodified | normal! gg0')
-- The copy of the menu asks a terminal for the clipboard where there is no program for it, but never a UI.
vim.g.termfeatures = { osc52 = false }
"""


def number(value: int) -> int:
    """An event has the column -4 as the unsigned 4294967292."""
    return value - (1 << 32) if value >= 1 << 31 else value


class ClippedScreen(Screen):
    """A UI that leaves out what an event has outside of the screen."""

    def apply(self, name: str, call: list) -> None:
        if name == "grid_line":
            _, row, column, cells = call[0], number(call[1]), number(call[2]), call[3]
            colour, width = 0, self.size[0]
            for text, *rest in cells:
                colour = rest[0] if rest else colour
                for _ in range(rest[1] if len(rest) > 1 else 1):
                    if 0 <= row < len(self.cells) and 0 <= column < width:
                        self.cells[row][column] = (text, colour)
                    column += 1
        elif name == "grid_scroll":
            grid, top, bottom, left, right, rows, _ = map(number, call)
            super().apply(name, [grid, max(top, 0), min(bottom, len(self.cells)), max(left, 0), min(right, self.size[0]), rows, 0])
        else:
            super().apply(name, call)

    def settle(self, seconds: float) -> None:
        """Applies the events until none has come for this long."""
        seen, since = -1, time.monotonic()
        while time.monotonic() - since < seconds:
            with self.editor.flush_cond:
                count = len(self.editor.redraw_events)
            if count != seen:
                seen, since = count, time.monotonic()
            time.sleep(0.01)
        with self.editor.flush_cond:
            batches, self.editor.redraw_events = self.editor.redraw_events, []
        for name, *calls in (event for batch in batches for event in batch):
            for call in calls:
                self.apply(name, call)

    def text(self) -> list[str]:
        """What a terminal shows; the second cell of a character is empty."""
        return ["".join(text or "" for text, _ in cells).rstrip() for cells in self.cells]


def draw(binary: Path, name: str, width: int, home: Path, settle: float) -> list:
    """The rows and the text of the screen after every step, or up to the one that ended the editor."""
    home.mkdir(parents=True)
    results: list = []
    screen = ClippedScreen(binary, home, 80, HEIGHT, f"vim.fn.chdir({str(home)!r})\n{SETUP}")
    try:
        screen.settle(settle)
        screen.editor.request("nvim_ui_try_resize", [width, HEIGHT])
        screen.settle(settle)
        for step in CASES[name]:
            for action in step:
                if isinstance(action, str):
                    screen.editor.request("nvim_input", [action.replace("\r", "<CR>")])
                else:
                    _, button, what, row, column = action
                    screen.editor.request("nvim_input_mouse", [button, what, "", 0, row, column % width])
            screen.settle(settle)
            # Answered while the editor waits for a key, but not by one that has ended.
            screen.editor.request("nvim_get_mode", [], 20.0)
            results.append([[screen.row(cells) for cells in screen.cells], screen.text()])
    except Exception:  # noqa: BLE001 - the pipe is closed or no reply comes
        results.append(DIED)
    finally:
        screen.editor.proc.kill()
        screen.editor.proc.wait()
    return results


def play_terminal(binary: Path, name: str, start: int, width: int, home: Path, settle: float) -> list[str]:
    """The text that the editor's own terminal shows after every step."""
    steps: list = [] if start == width else [{"width": width, "height": HEIGHT}]
    for step in CASES[name]:
        keys = ""
        for action in step:
            if isinstance(action, str):
                for key, sent in KEYS.items():
                    action = action.replace(key, sent)
                keys += action
            else:
                _, button, what, row, column = action
                code = {"left": 0, "right": 2}[button] + (32 if what == "drag" else 0)
                keys += f"\x1b[<{code};{column % width + 1};{row + 1}{'m' if what == 'release' else 'M'}"
        steps.append({"keys": keys})
    home.mkdir(parents=True)
    (home / "setup.lua").write_text(SETUP, encoding="utf-8")
    command = [str(binary), "--clean", "-n", "-i", "NONE", "-c", "luafile setup.lua"]
    screens = terminal.drive(binary, command, steps, home, int(settle * 2000), size=(start, HEIGHT))
    return screens[len(steps) - len(CASES[name]):]


KEYS = {"<Down>": "\x1b[B", "<Up>": "\x1b[A", "<Esc>": "\x1b", "<CR>": "\r", "<Tab>": "\t", "<S-Tab>": "\x1b[Z",
        **{f"<C-{key}>": chr(ord(key) - 96) for key in "enpry"}}
# What the terminal of rvim must show is what a UI attached to nvim gets.
IN_TERMINAL = ["menu", "menu-at-the-bottom", "menu-drag", "menu-blend", "menu-over-window", "menu-double-width", "completion",
               "float-left", "float-left-anchor", "float-left-covered", "float-left-moved", "float-outside", "float-right"]


def compare(binary: Path, case: tuple[str, str, int], directory: Path, settle: float) -> str:
    """What differs, or nothing."""
    kind, name, width = case
    oracle = pinned_nvim()
    if kind == "started-narrow":
        want, got = (play_terminal(editor, name, width, width, directory / who / "home", settle)
                     for who, editor in (("a", oracle), ("b", binary)))
    elif kind == "terminal":
        want = draw(oracle, name, width, directory / "a" / "home", settle)
        want = [step if step == DIED else "\n".join(step[1]) for step in want]
        got = play_terminal(binary, name, 80, width, directory / "b" / "home", settle)
    else:
        want, got = (draw(editor, name, width, directory / who / "home", settle)
                     for who, editor in (("a", oracle), ("b", binary)))
    if got[-1] == DIED or (kind == "terminal" and any(step.startswith("ENDED") for step in got)):
        return f"{DIED} after step {len(got)}: {str(got[-1])[:400]}"
    # Where nvim's own memory is damaged by such a window, only the steps before that can be compared.
    for at, (step, w, g) in enumerate(zip(CASES[name], want, got)):
        if w == DIED:
            break
        if w != g:
            shown = [side if isinstance(side, str) else "\n".join(side[1]) for side in (w, g)]
            return f"after step {at} {step}\n--- nvim\n{shown[0]}\n--- {binary.name}\n{shown[1]}"
    return ""


def main() -> None:
    binary = Path(sys.argv[1]).resolve()
    cases = [("attached", name, width) for name in CASES for width in WIDTHS]
    cases += [("terminal", name, width) for name in IN_TERMINAL for width in (12, 16, 18, 24)]
    # Started on such a screen, both editors end at the first `grid_line` that is wider than it.
    cases += [("started-narrow", "menu", width) for width in (12, 16, 19, 20, 24)]
    if sys.argv[2:]:
        cases = [case for case in cases if case[1] in sys.argv[2:]]
    failed, results = cases, {}
    ended: set = set()
    with tempfile.TemporaryDirectory(prefix="narrow-screen-") as scratch, ThreadPoolExecutor(min(8, os.cpu_count() or 8)) as pool:
        for settle in SETTLE:
            places = [Path(scratch) / str(settle) / str(at) for at in range(len(failed))]
            results = dict(zip(failed, pool.map(lambda job: compare(binary, job[0], job[1], settle), zip(failed, places))))
            ended |= {case for case, report in results.items() if report.startswith(DIED)}
            failed = [case for case, report in results.items() if report]
            if not failed:
                break
    for case in failed:
        print(f"{'/'.join(map(str, case))}: {results[case]}")
    failed = sorted({*failed, *ended})
    if failed:
        raise SystemExit(f"{len(failed)} of {len(cases)} cases differ, {len(ended)} ended the editor: "
                         + " ".join("/".join(map(str, case)) for case in failed))
    print(f"window_outside_narrow_screen_parity: ok ({len(cases)} cases)")


if __name__ == "__main__":
    main()
