#!/usr/bin/env python3
"""Which word of 'belloff' silences which bell, as in nvim 0.12.6 (#730: an operator on nothing with 'cpoptions' E).

The bells are counted where an attached UI gets them. Each action runs with its own word in the option, with all
other words, with "all" and with none.

usage: belloff_kinds_parity.py <binary>
"""

import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim
from embed_input_flush_parity import EmbedSession

WORDS = "backspace cursor complete copy ctrlg error esc ex hangul lang mess showmatch operator register shell spell term wildmode".split()
ACTIONS = [
    *(("operator", keys) for keys in ("y0", "d0", "c0", "g~0", "gU0", "gu0", "g?0", "1|v\x1b0d0")),
    ("register", "i\x12@\x1b"), ("backspace", "i\x08\x1b"), ("backspace", "i\x17\x1b"), ("cursor", "i<Up>\x1b"),
    ("cursor", "i<Left>\x1b"), ("copy", "i\x19\x1b"), ("ctrlg", "i\x07\x07\x1b"), ("esc", "\x1b"), ("error", "J"), ("error", "f?"),
    ("spell", ":set spell\r0z=\x1b"), ("wildmode", ":zzzz\x09\x1b"),
]
RUN = """
local keys, off = ...
vim.o.belloff = off
vim.cmd('silent! %d | set nospell sm mat=1 cpo+=E wcm=9')
vim.api.nvim_feedkeys(vim.api.nvim_replace_termcodes(keys, true, false, true), 'xt', false)
vim.cmd('stopinsert | redraw')
return vim.v.errmsg
"""


def bells(binary: Path) -> list:
    result = []
    with tempfile.TemporaryDirectory() as home:
        editor = EmbedSession([str(binary), "--clean", "-n", "-i", "NONE", "--embed"], editor_env(binary, home), capture_redraw=True)
        try:
            editor.attach_ui(60, 9, {"rgb": True})
            for word, keys in ACTIONS:
                for off in (word, ",".join(other for other in WORDS if other != word), "all", ""):
                    # The editor rings three times in half a second at most.
                    time.sleep(0.18)
                    with editor.flush_cond:
                        editor.redraw_events.clear()
                    said = editor.request("nvim_exec_lua", [RUN, [keys, off]])
                    editor.request("nvim_eval", ["1"])
                    with editor.flush_cond:
                        rung = sum(len(event) - 1 for batch in editor.redraw_events for event in batch if event[0] == "bell")
                    result.append((keys, off, rung, said))
        finally:
            editor.close()
    return result


def main() -> int:
    with ThreadPoolExecutor(2) as pool:
        ours, nvim = pool.map(bells, (Path(sys.argv[1]).resolve(), Path(pinned_nvim())))
    different = [(a, b) for a, b in zip(ours, nvim) if a != b]
    for a, b in different[:12]:
        print(f"rvim: {a}\nnvim: {b}")
    print(f"FAIL: {len(different)} of {len(nvim)} differ" if different else f"PASS: {len(nvim)} cases, {sum(row[2] for row in nvim)} bells")
    return bool(different)


if __name__ == "__main__":
    sys.exit(main())
