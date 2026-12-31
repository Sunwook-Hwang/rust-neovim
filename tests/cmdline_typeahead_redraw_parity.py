#!/usr/bin/env python3
"""Command line keys that arrive in one go (a mapping, a paste, a slow terminal) leave the same
screen as in nvim 0.12.6. After CTRL-R had inserted text, each <Left> and <S-Left> drew the rest of
the line once more at the old cursor position, because the one-byte `special_char` was read
together with the `special_shift` flag behind it.

    cmdline_typeahead_redraw_parity.py <editor binary> [<number of generated key sequences>]
"""
from __future__ import annotations

import random
import re
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from embed_input_flush_parity import EmbedSession

COLUMNS, LINES = 30, 10
HIT_ENTER = ":echo <C-r><C-a>o<S-Left><Home><C-r>:<CR>"
FIXED = [
    HIT_ENTER,
    ":ec <C-r><C-a>o<S-Left>",
    ":ec <C-r><C-a><Left>",
    ":ec <C-r><C-w>o<Left><Left>",
    ":ec <C-r>=5<CR>o<S-Left>",
    "/<C-r><C-a><Left><C-r>:",
    ":ec <C-v>o<Left><C-k>e:<Left><C-r>:",
]
# No key that leaves the command line when it is empty, or that waits for another one.
KEYS = [
    "o", "ab", "<Space>", "é", "한", "<C-r><C-a>", "<C-r><C-w>", "<C-r>a", "<C-r>b", "<C-r>:", "<C-r><C-r>a",
    "<C-r>=1+1<CR>", "<C-v>z", "<C-v>065", "<C-v>u0301", "<C-k>e:", "<C-k>zz", "<Left>", "<Left>", "<Right>",
    "<S-Left>", "<S-Left>", "<S-Right>", "<Home>", "<End>", "o<BS>", "o<Left><Del>", "<C-w>", "<Insert>",
]  # fmt: skip
SETUP = """
vim.o.showmode, vim.o.shortmess = false, vim.o.shortmess .. 'I'
vim.api.nvim_buf_set_lines(0, 0, -1, false, {'bar.'})
vim.fn.setreg('a', 'reg 한')
"""
STATE = "[mode(), getcmdtype(), getcmdline(), getcmdpos()]"


class Screen:
    """The global grid, as the UI events draw it."""

    def __init__(self) -> None:
        self.cells = [[" "] * COLUMNS for _ in range(LINES)]
        self.cursor = [0, 0]

    def apply(self, name: str, args: list) -> None:
        if name == "grid_clear":
            self.cells = [[" "] * COLUMNS for _ in range(LINES)]
        elif name == "grid_cursor_goto":
            self.cursor = args[1:3]
        elif name == "grid_line":
            _, row, column, cells = args[:4]
            text = [cell[0] for cell in cells for _ in range(cell[2] if len(cell) > 2 else 1)]
            self.cells[row][column : column + len(text)] = text
        elif name == "grid_scroll":
            _, top, bottom, left, right, rows, _ = args
            old = [line[:] for line in self.cells]
            for row in range(max(top, top - rows), min(bottom, bottom - rows)):
                self.cells[row][left:right] = old[row + rows][left:right]


def run(binary: Path, sequences: list[str]) -> list:
    result = []
    with tempfile.TemporaryDirectory() as home:
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--embed"]
        editor = EmbedSession(command, editor_env(binary, home), capture_redraw=True)
        try:
            editor.request("nvim_ui_attach", [COLUMNS, LINES, {"rgb": True, "ext_linegrid": True}])
            editor.request("nvim_exec_lua", [SETUP, []])
            screen = Screen()
            for keys in sequences:
                editor.request("nvim_input", ["<C-c><C-c><C-\\><C-n>"])
                editor.request("nvim_command", ["redraw!"])
                editor.request("nvim_input", [keys])
                if keys == HIT_ENTER:  # the prompt answers nothing but this request
                    while not (state := editor.request("nvim_get_mode", []))["blocking"]:
                        time.sleep(0.01)
                else:
                    state = editor.request("nvim_eval", [STATE])
                # A request that is answered at once comes after all drawing of the one before it.
                editor.request("nvim_get_mode", [])
                with editor.flush_cond:
                    batches, editor.redraw_events = editor.redraw_events, []
                for name, *calls in (event for batch in batches for event in batch):
                    for args in calls:
                        screen.apply(name, args)
                result.append((state, ["".join(line).rstrip() for line in screen.cells], screen.cursor))
        finally:
            editor.close()
    return result


def generated(count: int) -> list[str]:
    pick = random.Random(207)
    return [pick.choice(":::/") + "".join(pick.choices(KEYS, k=pick.randint(2, 14))) for _ in range(count)]


def wrong_widths() -> list[str]:
    """Accesses of the one-byte fields of the command line with a wider type."""
    features = Path(__file__).resolve().parent.parent / "crates/features/src"
    sources = [features / "completion.rs", features / "completion/boundary.rs"]
    text = "".join(source.read_text(encoding="utf-8") for source in sources if source.exists())
    found = re.finditer(r"command_(?:load|field)::<([^<>]+)>\([^,;]+, ?(9|14|20|21|23)\)", text)
    return [match[0] for match in found if match[1] not in ("bool", "u8", "i8")]


def main() -> int:
    if len(sys.argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    sequences = FIXED + generated(int(sys.argv[2]) if len(sys.argv) > 2 else 300)
    with ThreadPoolExecutor(2) as pool:
        actual, expected = pool.map(run, (Path(sys.argv[1]).resolve(), Path(oracle_path())), (sequences,) * 2)
    failures = [f"{keys}\n  editor {a}\n  oracle {e}" for keys, a, e in zip(sequences, actual, expected) if a != e]
    failures += wrong_widths()
    print("\n".join(failures[:8]))
    print(f"{'FAIL' if failures else 'PASS'} {len(sequences)} key sequences, {len(failures)} differ")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
