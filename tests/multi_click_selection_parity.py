#!/usr/bin/env python3
"""Double, triple and quadruple clicks and their drags select what they select in nvim 0.12.6 (#757).

Every 'selection', on each kind of character: words, blanks, wide and composing characters, brackets, line ends and
an empty line. With 'selection' exclusive a double click on the first character of a word selected nothing.
usage: multi_click_selection_parity.py <binary>
"""

import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env, pinned_nvim
from embed_input_flush_parity import EmbedSession

LINES = ["ab  cd ef", "(x + [y]) z", "한글 e\u0301te\u0301 漢", "", "a", "int f() { /* c */ }", "tab\there"]
SETUP = """
local lines = ...
vim.o.mousetime = 60000
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
vim.g.said, vim.g.keys = {}, 0
vim.on_key(function() vim.g.keys = vim.g.keys + 1 end)
vim.cmd([=[
func Said()
  let shown = [mode(1), getpos('v')[1:], getpos('.')[1:], getcurpos()[4]]
  if mode(1) =~? "[v\\<C-v>]" | exe "normal! y" | else | let @" = '' | endif
  let g:said += [shown + [@", getregtype('"')]]
endfunc
nnoremap <F5> <Cmd>call Said()<CR>
xnoremap <F5> <Cmd>call Said()<CR>
snoremap <F5> <Cmd>call Said()<CR>
]=])
"""


def answers(binary: Path) -> dict:
    """What each click selected, by 'selection', clicks, place and end of the drag."""
    with tempfile.TemporaryDirectory(prefix="multi-click-") as home:
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--embed"]
        editor = EmbedSession(command, editor_env(binary, Path(home)), capture_redraw=False)
        try:
            editor.attach_ui(40, 12, {"ext_linegrid": True})
            editor.request("nvim_exec_lua", [SETUP, [LINES]])
            names = []
            for selection in ("inclusive", "old", "exclusive"):
                editor.request("nvim_command", [f"set selection={selection}"])
                for row, line in enumerate(LINES):
                    width = len(line) + 3
                    clicks = [(count, column, None) for count in (2, 3, 4) for column in range(width)]
                    drags = [(2, start, end) for start in range(0, width, 3) for end in range(0, width, 2)]
                    for count, column, end in clicks + drags:
                        # A click somewhere else first, so that the count begins anew.
                        mouse(editor, "press", 9, 30)
                        mouse(editor, "release", 9, 30)
                        for _ in range(count):
                            mouse(editor, "press", row, column)
                            if end is None:
                                mouse(editor, "release", row, column)
                        if end is not None:
                            mouse(editor, "drag", row, end)
                            mouse(editor, "release", row, end)
                        send(editor, "nvim_input", ["<F5>"])
                        names.append((selection, count, row, column, end))
            return dict(zip(names, editor.request("nvim_get_var", ["said"])))
        finally:
            editor.close()


def mouse(editor: EmbedSession, action: str, row: int, column: int) -> None:
    send(editor, "nvim_input_mouse", ["left", action, "", 0, row, column])


def send(editor: EmbedSession, method: str, arguments: list) -> None:
    """Sends a key and waits until it is done: where the mouse is counts when the key is, not when it came."""
    before = editor.request("nvim_get_var", ["keys"])
    editor.request(method, arguments)
    end = time.monotonic() + 10
    while editor.request("nvim_get_var", ["keys"]) == before:
        if time.monotonic() > end:
            raise RuntimeError(f"{method} {arguments} was not handled")


def main() -> int:
    expected, actual = answers(pinned_nvim()), answers(Path(sys.argv[1]).resolve())
    wrong = [name for name in expected if expected[name] != actual[name]]
    for name in wrong[:8]:
        print(f"{name}\n  nvim: {expected[name]}\n  rvim: {actual[name]}")
    selected = sum(1 for shown in expected.values() if shown[4])
    if selected < len(expected) / 2:
        print(f"FAIL: only {selected} of {len(expected)} clicks select something in nvim")
        return 1
    print(f"FAIL: {len(wrong)} of {len(expected)} clicks differ" if wrong else f"ok: {len(expected)} clicks")
    return int(bool(wrong))


if __name__ == "__main__":
    sys.exit(main())
