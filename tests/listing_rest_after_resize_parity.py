#!/usr/bin/env python3
"""What a listing prints after the more prompt goes by the screen and the tables of that moment, as in nvim 0.12.6.

A match of `:tselect` or `:tjump` that waits at the prompt in the middle of its fields or of its command
goes on in lines of the new width (#714). `:chistory` ends with the lists that are left when an
autocommand made a new list from an older one (#715).
usage: listing_rest_after_resize_parity.py <binary>
"""

import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim
from embed_input_flush_parity import EmbedSession
from listing_prompt_event_parity import wait_for_mode

WIDTH = 80
MORE_PROMPT = "rm"
TAGS = """
let words = join(map(range(70), '"w" .. v:val'))
let fields = join(map(range(50), '"key" .. v:val .. ":val" .. v:val'), "\\t")
let Match = {file, text, fields -> "foo\\t" .. file .. "\\t/^" .. text .. "$/;\\"\\tf\\t" .. fields}
call writefile([Match('f0', words, fields), Match('f1', words, 'a:b'), Match('f2', 'x', fields)], g:home .. '/tags')
let &tags = g:home .. '/tags'
"""
LISTS = "for i in range(1, 8) | call setqflist([], ' ', {'title': 'l' .. i}) | endfor\n"
LOCATIONS = LISTS.replace("setqflist(", "setloclist(0, ")
# name: (setup, listing, lines of the screen, new width)
CASES = {
    **{
        f"{command}-{lines}-{width}": (TAGS, f"{command} foo", lines, width)
        for command in ("tselect", "tjump")
        for lines in (6, 8, 13)
        for width in (50, 120)
    },
    "chistory": (LISTS + "1chistory\n5chistory\nau VimResized * ++once call setqflist([], ' ', {'title': 'new'})", "chistory", 6, 70),
    "chistory-newest": (LISTS + "au VimResized * ++once call setqflist([], ' ', {'title': 'new'})", "chistory", 6, 70),
    "chistory-free": (LISTS + "au VimResized * ++once call setqflist([], 'f')", "chistory", 6, 70),
    "chistory-older": (LISTS + "au VimResized * ++once silent 6chistory", "chistory", 6, 30),
    "lhistory": (LOCATIONS + "5lhistory\nau VimResized * ++once call setloclist(0, [], ' ', {'title': 'new'})", "lhistory", 6, 70),
}


def run(binary: Path, name: str) -> list:
    setup, listing, lines, width = CASES[name]
    with tempfile.TemporaryDirectory(prefix="listing-rest-") as home:
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--embed"]
        editor = EmbedSession(command, editor_env(binary, Path(home)), capture_redraw=False)
        try:
            editor.attach_ui(WIDTH, lines, {"ext_linegrid": True})
            editor.request("nvim_set_var", ["home", home])
            editor.request("nvim_exec2", [f"set more\nlet g:text = ''\n{setup}", {}])
            editor.request("nvim_input", [f":redir => g:text | {listing}\r"])
            prompt = wait_for_mode(editor, lambda mode: mode["mode"] == MORE_PROMPT)
            editor.request("nvim_ui_try_resize", [width, lines])
            for _ in range(200):
                mode = editor.request("nvim_get_mode", [])
                if not mode["blocking"]:
                    break
                # <CR> leaves the question for a number, a space goes on at the more prompt.
                editor.request("nvim_input", ["<Space>" if mode["mode"] == MORE_PROMPT else "<CR>"])
            editor.request("nvim_input", ["<Esc>:redir END<CR>"])
            # The names of the two directories have the same length.
            return [prompt, *editor.request("nvim_eval", ["g:text"]).replace(home, "HOME").splitlines()]
        except Exception as error:  # the editor ended, or gave an error
            return [f"{type(error).__name__}: {error}"]
        finally:
            editor.close()


def main() -> int:
    oracle, binary, failed = pinned_nvim(), Path(sys.argv[1]).resolve(), 0
    for name in CASES:
        expected, actual = run(oracle, name), run(binary, name)
        if expected[0] != MORE_PROMPT or len(expected) < 5:
            print(f"{name}: no listing in nvim: {expected}")
            failed += 1
        elif expected != actual:
            failed += 1
            wrong = next((pair for pair in zip(expected, actual) if pair[0] != pair[1]), (len(expected), len(actual)))
            print(f"{name}\n  nvim: {wrong[0]!r}\n  rvim: {wrong[1]!r}")
    print(f"FAIL: {failed} of {len(CASES)} listings differ" if failed else f"ok: {len(CASES)} listings")
    return int(failed != 0)


if __name__ == "__main__":
    sys.exit(main())
