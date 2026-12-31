"""The screen as an attached UI gets it: the cells and highlights of the global grid.

`compare` draws the same cases in rvim and in the pinned nvim and returns the ones that differ.
"""
# make-test: skip import-only helper exercised by the screen parity tests

from __future__ import annotations

import tempfile
from collections.abc import Sequence
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Empty

from _editor_env import editor_env, pinned_nvim
from embed_input_flush_parity import EmbedSession

DIED = "the editor ended"


class Screen:
    def __init__(self, binary: Path, home: Path, width: int, height: int, setup: str, *, multigrid: bool = False):
        """With `multigrid` the cells are those of the first window's own grid."""
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--embed"]
        self.editor = EmbedSession(command, editor_env(binary, home), capture_redraw=True)
        self.size, self.cells, self.colours = (width, height), [], {0: ""}
        self.grid = 2 if multigrid else 1
        self.editor.attach_ui(width, height, {"rgb": True, "ext_linegrid": True, "ext_multigrid": multigrid})
        self.editor.request("nvim_exec_lua", [setup, []])

    def draw(self, lua: str, arguments: list) -> list:
        """The rows, each a list of [text, highlight, cells it repeats for], after `lua` has run.

        `lua` ends with `:redraw!`; what the editor draws later, when it is idle, is not looked
        at. The last row is left out: messages and the mode are drawn there at any time."""
        reply = self.editor.request("nvim_exec_lua", [lua, arguments], 30.0)
        with self.editor.flush_cond:
            events, count = self.editor.redraw_events, self.editor.events_at_reply
            batches, self.editor.redraw_events = events[:count], events[count:]
        for name, *calls in (event for batch in batches for event in batch):
            for call in calls:
                self.apply(name, call)
        return [reply, [self.row(cells) for cells in self.cells[:-1]]]

    def apply(self, name: str, call: list) -> None:
        if name == "hl_attr_define":
            shown = sorted((k, v) for k, v in call[1].items() if v is not False)
            self.colours[call[0]] = str(shown) if shown else ""
        elif name.startswith("grid_") and call[0] != self.grid:
            return
        elif name in ("grid_resize", "grid_clear"):
            # A resized grid keeps what it shows, as far as it still fits.
            old = self.cells if name == "grid_resize" else []
            if name == "grid_resize":
                self.size = (call[1], call[2])
            width, height = self.size
            self.cells = [(cells[:width] + [(" ", 0)] * width)[:width] for cells in (old + [[]] * height)[:height]]
        elif name == "grid_line":
            _, row, column, cells = call[:4]
            colour = 0
            for text, *rest in cells:
                colour = rest[0] if rest else colour
                for _ in range(rest[1] if len(rest) > 1 else 1):
                    self.cells[row][column] = (text, colour)
                    column += 1
        elif name == "grid_scroll":
            _, top, bottom, left, right, rows, _ = call
            old = [list(cells) for cells in self.cells]
            for row in range(max(top, top - rows), min(bottom, bottom - rows)):
                self.cells[row][left:right] = old[row + rows][left:right]

    def row(self, cells: list) -> list:
        runs: list = []
        for text, colour in cells:
            shown = self.colours[colour]
            if runs and runs[-1][0] == text and runs[-1][1] == shown:
                runs[-1][2] += 1
            else:
                runs.append([text, shown, 1])
        return runs


def draw_all(binary: Path, size: tuple[int, int], setup: str, lua: str, cases: Sequence) -> list:
    """A result for every case, or up to and with the one that ended the editor."""
    results: list = []
    with tempfile.TemporaryDirectory() as home:
        screen = Screen(binary, Path(home), *size, setup)
        try:
            for case in cases:
                results.append(screen.draw(lua, [case]))
        except (Empty, OSError):
            results.append(DIED)
        finally:
            screen.editor.close()
    return results


def compare(binary: Path, size: tuple[int, int], setup: str, lua: str, cases: Sequence) -> list:
    """The cases drawn differently: `(case, rvim, nvim)`."""
    with ThreadPoolExecutor(2) as pool:
        got, want = pool.map(
            lambda editor: draw_all(editor, size, setup, lua, cases), (binary, Path(pinned_nvim()))
        )
    assert DIED not in want, ("nvim itself ended", cases[want.index(DIED)])
    assert len(want) == len(cases) and (len(got) == len(cases) or got[-1] == DIED)
    return [(case, g, w) for case, g, w in zip(cases, got, want) if g != w]


def report(bad: list, total: int) -> None:
    for case, got, want in bad[:8]:
        print(case)
        if got == DIED:
            print(f"  rvim: {DIED}")
            continue
        if got[0] != want[0]:
            print(f"  reply: rvim {got[0]}, nvim {want[0]}")
        for number, (g, w) in enumerate(zip(got[1], want[1])):
            if g != w:
                print(f"  row {number}\n    rvim {g}\n    nvim {w}")
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} of {total} screens differ from nvim")
    print(f"PASS: {total} screens equal nvim")
