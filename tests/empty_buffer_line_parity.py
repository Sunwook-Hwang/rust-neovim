#!/usr/bin/env python3
"""A buffer keeps at least one line, and counts it, after every way to change its last line (#244).

An empty buffer has one line that no byte count includes until something puts a line there: `:w`
of an untouched one writes 0 bytes, `:w` after `:s/^//` or `setline(1, '')` writes the line end.
rvim kept the "no lines" flag when a `:s` replaced the empty text by an empty text. This runs every
line-changing command on empty and one-line buffers of several origins, undoes and redoes it, and
compares what each editor counts, writes and reports with nvim.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

# How the buffer became empty (or holds one line).
ORIGINS = {
    "new": [],
    "deleted": ["call setline(1, ['a', 'b', 'c'])", "%d _"],
    "deleted one": ["call setline(1, 'a')", "d _"],
    "read empty": ["edit! empty.txt"],
    "read lines": ["edit! three.txt", "%d _"],
    "one empty line": ["edit! newline.txt"],
    "one line": ["call setline(1, '  x  ')"],
    "undone": ["call setline(1, 'a')", "let &ul = &ul", "undo"],
    "api empty": ["call setline(1, 'a')", "call nvim_buf_set_lines(0, 0, -1, v:true, [])"],
    "watched": ["lua vim.api.nvim_buf_attach(0, false, {on_bytes = function() end})"],
}

CHANGES = [
    r"%s/\s*$//", "s/^//", "s/$//", "s/^/x/", r"s/^/\r/", "s/.*//", "s/x//e", "s/^//n", r"%s/\n//e",
    r"s/^/\=''/", r"s/^/\=setline(1, '')/", "s/^//|s/^//", "s/^//|d", "s/^//|undo",
    r"call feedkeys(\":s/^//c\<CR>y\", 'tx')", r"call feedkeys(\":s/^//c\<CR>a\", 'tx')",
    r"call feedkeys(\":s/^//c\<CR>n\", 'tx')", r"call feedkeys(\":s/^/x/c\<CR>y\", 'tx')",
    "g/^/s/^//", "g/^/d", "v/x/d", "v/x/s/$//", "g/^/normal! x", "g/^/m0", "g/^/t.",
    "d", "%d", "1,1d|1,1d", "normal! dd", "normal! x", "normal! cc", "normal! Vc", "normal! S",
    "normal! D", "normal! J", "normal! dG", "normal! ggVGd", "normal! ggVGp", "normal! g??", "normal! guu",
    "normal! >>", "normal! ==", "normal! gqq", "normal! gww", "normal! ~", "normal! r ", "normal! o",
    "normal! O", "normal! ox", "normal! i\r", "exe \"normal! ix\\<BS>\"", "exe \"normal! i\\<Esc>\"",
    "call setreg('a', '', 'l')|normal! \"ap", "call setreg('a', '', 'l')|normal! \"aP",
    "call setreg('a', '', 'c')|normal! \"ap", "call setreg('a', [''], 'b')|normal! \"aP",
    "call setreg('a', '', 'l')|put a", "call setreg('a', '', 'l')|put! a", "call setreg('a', '', 'l')|%d|0put a",
    "%!true", "%!cat", ".!printf ''", "%!printf '\\n'", "r !true", "0r !true", "r empty.txt", "0r empty.txt",
    "r newline.txt", "0r newline.txt", "t.", "t0", "m0", "m$", "co0|1d", ">", "<", "left", "center", "right",
    "sort", "sort u", "retab", "retab!", "%norm! x", "%norm! i", "j", "%j", "uniq",
    "a\n\n.", "i\n\n.", "c\n\n.", "a\n.", "c\n.",
    "call setline(1, '')", "call setline(1, [])", "call setline(1, [''])", "call setline(2, '')",
    "call append(0, '')", "call append(0, [])", "call append('$', [])", "call appendbufline('%', 0, '')",
    "call deletebufline('%', 1)", "call deletebufline('%', 1, '$')", "call setbufline('%', 1, '')",
    "call nvim_buf_set_lines(0, 0, -1, v:true, [])", "call nvim_buf_set_lines(0, 0, -1, v:true, [''])",
    "call nvim_buf_set_lines(0, 0, 0, v:true, [''])", "call nvim_buf_set_lines(0, 0, 1, v:true, [])",
    "call nvim_buf_set_lines(0, 0, 0, v:true, [])", "call nvim_buf_set_lines(0, 1, 1, v:true, [''])",
    "call nvim_buf_set_text(0, 0, 0, 0, 0, [''])", "call nvim_buf_set_text(0, 0, 0, 0, 0, ['', ''])",
    "call nvim_buf_set_text(0, 0, 0, 0, 0, [])", "call nvim_buf_set_text(0, 0, 0, 0, -1, [''])",
    "call nvim_set_current_line('')", "call nvim_del_current_line()", "call nvim_put([''], 'l', v:true, v:true)",
    "call nvim_put([''], 'c', v:true, v:true)", "call nvim_put([], 'l', v:true, v:true)",
    "call nvim_paste('', v:true, -1)", "call nvim_paste(\"\\n\", v:true, -1)",
    "lua vim.lsp.util.apply_text_edits({{range={start={line=0,character=0},['end']={line=0,character=0}},newText=''}}, vim.api.nvim_get_current_buf(), 'utf-8')",
    "lua vim.lsp.util.apply_text_edits({{range={start={line=0,character=0},['end']={line=1,character=0}},newText=''}}, vim.api.nvim_get_current_buf(), 'utf-8')",
    "undo", "redo", "earlier 1f", "undo 0",
]

SCRIPT = r"""
set nofsync nomore noswapfile report=0 undolevels=1000
let s:out = []
func s:State()
  call writefile([], 'w.txt')
  let l:msg = substitute(execute('silent! noautocmd keepalt w! w.txt'), '\n', '', 'g')
  let l:size = getfsize('w.txt')
  let l:count = substitute(execute("normal! g\<C-G>"), '\n', '', 'g')
  let l:wc = wordcount()
  return [getline(1, '$'), line('$'), line2byte(1), line2byte(line('$') + 1), l:size, l:msg, l:count,
        \ l:wc.bytes, nvim_buf_get_offset(0, nvim_buf_line_count(0)), undotree().seq_cur, &modified,
        \ nvim_eval_statusline('%l/%L/%p/%P/%o', {}).str, col('.')]
endfunc
func s:Try(cmd)
  try
    return substitute(execute(a:cmd), '\d\+ seconds\? ago', 'T', 'g')
  catch
    return v:exception
  endtry
endfunc
for [s:name, s:origin] in items(json_decode(readfile('origins.json')[0]))
  for s:change in json_decode(readfile('changes.json')[0])
    enew!
    for s:cmd in s:origin
      silent exe s:cmd
    endfor
    let s:row = [s:name, s:change]
    call add(s:row, s:Try(s:change))
    call add(s:row, s:State())
    call add(s:row, s:Try('undo'))
    call add(s:row, s:State())
    call add(s:row, s:Try('redo'))
    call add(s:row, s:State())
    call add(s:out, json_encode(s:row))
    bwipe!
  endfor
endfor
call writefile(s:out, 'out')
qa!
"""


def run(binary: str, large_file: bool) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "empty.txt").write_bytes(b"")
        (home / "newline.txt").write_bytes(b"\n")
        (home / "three.txt").write_bytes(b"one\ntwo\nthree\n")
        (home / "origins.json").write_text(json.dumps(ORIGINS))
        (home / "changes.json").write_text(json.dumps(CHANGES))
        (home / "s.vim").write_text(SCRIPT)
        # rvim keeps a file above this size in its own store; nvim ignores the variable.
        extra = {"RVIM_LARGE_FILE_THRESHOLD": "1"} if large_file else {}
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.vim"],
            cwd=home, env=editor_env(binary, home, **extra), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text().splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want = run(str(oracle_path()), False)
    failures = 0
    for large_file in (False, True):
        got = run(rvim, large_file)
        assert len(got) == len(want), f"{len(got)} rows, nvim has {len(want)}"
        for ours, theirs in zip(got, want):
            if ours != theirs:
                failures += 1
                if failures <= 40:
                    print(f"FAIL large_file={large_file}\n  rvim {ours}\n  nvim {theirs}")
    print(f"empty buffer line parity: {2 * len(want)} rows, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
