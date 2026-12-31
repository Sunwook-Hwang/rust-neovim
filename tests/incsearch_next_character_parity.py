#!/usr/bin/env python3
"""CTRL-L in the command line of an incremental search adds the next character of the match, with its
composing characters, as in nvim 0.12.6. For a broken character at the end of a line nvim goes on in the
memory behind the line; here the end of the line ends it.

    incsearch_next_character_parity.py <editor binary>
"""
from __future__ import annotations

import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path
from embed_input_flush_parity import EmbedSession

# The line as the inside of a Vim string, the pattern, and how often CTRL-L is typed.
AS_NVIM = [
    ("ax bc", "x", 1),
    ("ax", "x", 1),
    ("ax.*[b]", "x", 5),
    ("axé한글", "x", 3),
    ("axe\\u0301z", "x", 1),
    ("axe\\u0301z", "x", 2),
    ("axe\\u0301\\u0302z", "x", 2),
    ("ax/b", "x", 2),
    ("ax\\<Tab>b", "x", 2),
    ("ax\\xe4bcdef", "x", 1),
    ("aXBC", "x", 2),
]
# A match that ends behind the last line ends at its last column: the keys, then the command line and the cursor.
BEHIND_THE_END = [["/", "foo\\n", "<C-g>"], ["/", "foo\\n", "<C-g>", "<C-g>"], ["/", "foo\\n", "<C-t>"], ["/", "foo\\n", "<C-l>"], ["?", "foo\\n", "<C-t>"], ["/", "o\\n", "<C-l>", "<C-g>"]]
OF_ITS_OWN = [("ax\\xe4", b"x\xc3\xa4"), ("ax\\xe4\\xe4", b"x\xc3\xa4"), ("ax\\xe2\\x82", b"x\xc3\xa2")]


def run(binary: Path, cases: list[tuple[str, str, int]]) -> list:
    result = []
    with tempfile.TemporaryDirectory() as home:
        editor = EmbedSession([str(binary), "--clean", "-n", "-i", "NONE", "--embed"], editor_env(binary, home))
        try:
            editor.request("nvim_ui_attach", [60, 10, {}])
            editor.request("nvim_command", ["set incsearch ignorecase smartcase"])
            for line, pattern, count in cases:
                editor.request("nvim_command", [f'call setline(1, ["top", "{line}", "last {pattern}"]) | 1'])
                for key in ["/", pattern, *["<C-l>"] * count]:
                    editor.request("nvim_input", [key])
                    # The answer to an evaluation comes when the key is done.
                    text = editor.request("nvim_eval", ["getcmdline()"])
                result.append(text)
                editor.request("nvim_input", ["<C-c>"])
            for keys in BEHIND_THE_END if cases is AS_NVIM else []:
                editor.request("nvim_command", ['%delete | call setline(1, ["x foo", "y", "x foo"]) | 2'])
                for key in keys:
                    editor.request("nvim_input", [key])
                    text = editor.request("nvim_eval", ["getcmdline()"])
                editor.request("nvim_input", ["<CR>"])
                result.append([text, editor.request("nvim_eval", ["getcurpos()"])])
                editor.request("nvim_input", ["<Esc>"])
        finally:
            editor.close()
    return result


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    binary = Path(sys.argv[1]).resolve()
    with ThreadPoolExecutor(2) as pool:
        actual, expected = pool.map(run, (binary, Path(oracle_path())), (AS_NVIM,) * 2)
    failures = [f"{case}: editor {a!r}, oracle {e!r}" for case, a, e in zip(AS_NVIM + BEHIND_THE_END, actual, expected, strict=True) if a != e]
    texts = run(binary, [(line, "x", 1) for line, _ in OF_ITS_OWN])
    for (line, wanted), text in zip(OF_ITS_OWN, texts):
        text = text.encode("utf-8", "surrogateescape") if isinstance(text, str) else text
        if text != wanted:
            failures.append(f"{line}: {text!r} instead of {wanted!r}")
    print("\n".join(failures))
    print(f"{'FAIL' if failures else 'PASS'} {len(AS_NVIM) + len(BEHIND_THE_END) + len(OF_ITS_OWN)} searches, {len(failures)} wrong")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
