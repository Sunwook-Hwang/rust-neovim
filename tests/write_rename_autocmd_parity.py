#!/usr/bin/env python3
"""Writing and renaming a buffer go on as in nvim 0.12.6 when an autocommand renames, unnames or wipes it.

A table of event x what its autocommand does x command. Each case edits a.txt with b.txt in another
buffer, runs the command, and records the messages, the buffers, the '[ '] marks and all files.
nvim reads the name of the buffer again after the autocommands that run before the write, so the file
with the new name is written.

nvim itself crashes in some cases (`:saveas ++p` when the name is removed); rvim only has to live there.

Usage: write_rename_autocmd_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
from pathlib import Path

from _autocmd_cases import run_cases
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]

SCRIPT = r"""
func! Case(case) abort
  let [event, nested, body, command] = a:case
  call writefile(['a1', 'a2', 'a3', 'a4', 'a5'], 'a.txt')
  call writefile(['b1', 'b2'], 'b.txt')
  silent edit b.txt
  call setline(1, 'changed')
  silent edit a.txt
  call setline(2, 'changed')
  let g:ran = 0
  exe 'autocmd T' event '* ++once' nested 'let g:ran += 1 |' body
  let said = execute(command, 'silent!')
  autocmd! T
  let files = map(sort(readdir('.')), {_, f -> [f, isdirectory(f) ? readdir(f) : readfile(f)]})
  let buffers = map(getbufinfo(), {_, b -> [b.name, bufname(b.bufnr), b.changed, b.loaded, b.listed, b.linecount]})
  return [g:ran, said, bufname('%'), bufname('#'), buffers, getpos("'["), getpos("']"), files, v:errmsg]
endfunc
"""
EVENTS = ["BufWritePre", "FileWritePre", "FileAppendPre", "BufWriteCmd", "FileWriteCmd", "BufWritePost", "FileWritePost",
          "FileAppendPost", "BufFilePre", "BufFilePost", "BufNew", "BufAdd", "BufEnter", "BufLeave", "BufUnload",
          "BufWipeout", "BufModifiedSet"]
BODIES = ["file new.txt", "0file", "file none/new.txt", "file new.txt | 0file", "0file | file new.txt", "bwipeout!",
          "bwipeout! #", "bwipeout! b.txt", "buffer b.txt", "enew!", "saveas! z.txt", "write! z.txt", "1,2delete",
          "call nvim_buf_set_name(0, 'api.txt')", "call nvim_buf_set_name(bufnr('b.txt'), 'api.txt')", "set readonly"]
COMMANDS = ["write", "write!", "update", "write y.txt", "write! b.txt", "saveas y.txt", "saveas! b.txt", "saveas! a.txt",
            "saveas ++p d/y.txt", "wall", "file f.txt", "file! b.txt", "0file", "1,3write!", "1,3write! y.txt", "write >>",
            "write! >> y.txt", "call nvim_buf_set_name(0, 'f.txt')", "call nvim_buf_set_name(bufnr('b.txt'), 'f.txt')"]


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"write_rename_autocmd_parity: missing binary {rvi}")
        return 1
    cases = [[event, nested, body, command] for event in EVENTS for nested in ("", "++nested") for body in BODIES
             for command in COMMANDS]
    want = run_cases(pinned_nvim(), SCRIPT, cases)
    got = run_cases(rvi, SCRIPT, cases)
    died = sum(text.startswith("ENDED") for text in want)
    bad = [(case, a, b) for case, a, b in zip(cases, want, got, strict=True)
           if (b.startswith("ENDED") if a.startswith("ENDED") else a != b)]
    for case, a, b in bad[:20]:
        print(f"{case}\n  nvim {a}\n  rvim {b}")
    print(f"write_rename_autocmd_parity: {len(cases) - len(bad)}/{len(cases)} match ({died} end nvim)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
