#!/usr/bin/env python3
"""A buffer has a line, or none, as in nvim, whatever it came from (#253).

nvim shows `0,0-1`, writes 0 bytes and counts no byte for a buffer without lines. A blank terminal
of one row is not such a buffer: its screen is a line. rvim did not write a screen row that had not
changed, so the row never became a line. This compares what a buffer counts, shows and writes for
every way to start the editor on an empty text, for terminals, for each kind of buffer, and for
buffers that are loaded, unloaded, reloaded and undone; empty_buffer_line_parity.py does the same
for the commands that change the text.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

# Arguments and standard input of an editor that starts on an empty text.
STARTS = {
    **{f"{rows} rows": (["--headless", "--cmd", f"set lines={rows}"], None) for rows in (1, 2, 3, 24)},
    "silent": (["-es"], None),
    "silent stdin": (["-es", "-"], b""),
    "silent stdin newline": (["-es", "-"], b"\n"),
    "stdin": (["--headless", "-"], b""),
    "stdin newline": (["--headless", "-"], b"\n"),
    "stdin no line end": (["--headless", "-"], b"a"),
    "missing file": (["--headless", "missing.txt"], None),
    "empty file": (["--headless", "empty.txt"], None),
    "one line end": (["--headless", "newline.txt"], None),
    "binary": (["--headless", "-b", "empty.txt"], None),
    "read-only": (["--headless", "-R", "empty.txt"], None),
    "not modifiable": (["--headless", "-M", "empty.txt"], None),
    "diff": (["--headless", "-d", "empty.txt", "newline.txt"], None),
    "windows": (["--headless", "-o2"], None),
    "tabs": (["--headless", "-p", "empty.txt", "missing.txt"], None),
    "read command": (["--headless", "+r empty.txt"], None),
    "read newline": (["--headless", "+r newline.txt"], None),
    "swap file": (["--headless", "--cmd", "set swapfile dir=. updatecount=1", "swapped.txt"], None),
}


def terminal(height: int, sent: list[str], *then: str) -> list[str]:
    send = [f"lua vim.api.nvim_chan_send(vim.g.chan, {json.dumps(text)}); vim.wait(30)" for text in sent]
    return [f"split|resize {height}|enew", "let chan = nvim_open_term(0, {})", "lua vim.wait(30)", *send, *then]


FLOAT = "call nvim_open_win(nvim_create_buf(v:false, v:true), v:true, {{'relative':'editor','row':0,'col':0,'width':5,'height':{}}})"
SENT = {
    "blank": [],
    "line end": ["\r\n"],
    "text": ["a"],
    "erased": ["a", "\x1b[2J\x1b[H"],
    "rubbed out": ["a", "\b \b"],
    "reset": ["a\r\nb", "\x1bc"],
    "color": ["\x1b[41m\x1b[K"],
}
ATTACH = "lua vim.api.nvim_buf_attach(0, false, {on_lines = function() end, on_bytes = function() end})"

# Commands that make the current buffer.
BUFFERS = {
    **{f"terminal {height} {name}": terminal(height, sent) for height in (1, 2, 3) for name, sent in SENT.items()},
    "terminal closed": terminal(1, [], "call chanclose(chan)", "lua vim.wait(30)"),
    "terminal grows": terminal(1, [], "resize 3", "lua vim.wait(30)"),
    "terminal shrinks": terminal(3, [], "resize 1", "lua vim.wait(30)"),
    "terminal no scrollback": terminal(1, ["a\r\nb\r\n"], "setlocal scrollback=1", "lua vim.wait(30)"),
    "terminal watched": terminal(1, [], ATTACH, "lua vim.api.nvim_chan_send(vim.g.chan, '\x1b[1m'); vim.wait(30)"),
    "terminal over lines": ["split|resize 1|enew|call setline(1, ['a', 'b'])|setlocal nomodified",
                            "call nvim_open_term(0, {})", "lua vim.wait(30)"],
    "terminal over a line": ["split|resize 1|enew|call setline(1, '')|setlocal nomodified",
                             "call nvim_open_term(0, {})", "lua vim.wait(30)"],
    "terminal float": [FLOAT.format(1), "call nvim_open_term(0, {})", "lua vim.wait(30)"],
    "terminal job": ["split|resize 1|enew", "let job = jobstart(['true'], {'term': v:true})",
                     "call jobwait([job])", "lua vim.wait(30)"],
    "terminal modifiable": terminal(1, [], "setlocal modifiable", "%d _"),
    "enew": ["enew!"],
    "new": ["new"],
    "tabnew": ["tabnew"],
    "edit missing": ["edit missing.txt"],
    "edit empty": ["edit empty.txt"],
    "edit newline": ["edit newline.txt"],
    "edit marked": ["edit bom.txt"],
    "edit dos": ["edit ++ff=dos newline.txt"],
    "edit binary": ["edit ++bin newline.txt"],
    "scratch": ["enew|setlocal buftype=nofile bufhidden=hide noswapfile"],
    "acwrite": ["enew|setlocal buftype=acwrite"],
    "prompt": ["enew|setlocal buftype=prompt"],
    "prompt insert": ["enew|setlocal buftype=prompt", "call feedkeys('i', 'tx')"],
    "help": ["enew|setlocal buftype=help"],
    "create_buf": ["exe 'buffer' nvim_create_buf(v:true, v:false)"],
    "create_buf scratch": ["exe 'buffer' nvim_create_buf(v:false, v:true)"],
    "create_buf set empty": ["let b = nvim_create_buf(v:true, v:false)", "call nvim_buf_set_lines(b, 0, -1, v:true, [])",
                             "exe 'buffer' b"],
    "create_buf set line": ["let b = nvim_create_buf(v:true, v:false)", "call nvim_buf_set_lines(b, 0, -1, v:true, [''])",
                            "exe 'buffer' b"],
    "create_buf set and take": ["let b = nvim_create_buf(v:true, v:false)", "call nvim_buf_set_lines(b, 0, -1, v:true, ['a', 'b'])",
                                "call nvim_buf_set_lines(b, 0, -1, v:true, [])", "exe 'buffer' b"],
    "create_buf set_text": ["let b = nvim_create_buf(v:true, v:false)", "call nvim_buf_set_text(b, 0, 0, 0, 0, ['a', ''])",
                            "call nvim_buf_set_text(b, 0, 0, 1, 0, [''])", "exe 'buffer' b"],
    "bufadd": ["let b = bufadd('')", "call bufload(b)", "exe 'buffer' b"],
    "bufload empty": ["let b = bufadd('empty.txt')", "call bufload(b)", "exe 'buffer' b"],
    "setbufline other": ["let b = bufadd('other')", "call bufload(b)", "call setbufline(b, 1, '')", "exe 'buffer' b"],
    "deletebufline other": ["let b = bufadd('three.txt')", "call bufload(b)", "call deletebufline(b, 1, '$')", "exe 'buffer' b"],
    "deletebufline then set": ["let b = bufadd('three.txt')", "call bufload(b)", "call deletebufline(b, 1, '$')",
                               "call setbufline(b, 1, '')", "exe 'buffer' b"],
    "quickfix": ["call setqflist([])", "copen"],
    "quickfix emptied": ["call setqflist([{'text': 'a'}])", "copen", "call setqflist([], 'r')"],
    "location list": ["call setloclist(0, [{'text': 'a'}])", "lopen", "call setloclist(0, [], 'r')"],
    "read command event": ["au BufReadCmd virtual:* let x = 1", "edit virtual:a"],
    "read command event sets": ["au BufReadCmd virtual:* call setline(1, '')", "edit virtual:a"],
    "read command event empties": ["au BufReadCmd virtual:* call setline(1, 'a') | 1d _", "edit virtual:a"],
    "new file event": ["au BufNewFile *.nw s/^//", "edit a.nw"],
    "read event": ["au BufReadPost * %s/\\s*$//e", "edit empty.txt"],
    "template": ["au BufNewFile *.nw 0r empty.txt", "edit a.nw"],
    "reload": ["edit three.txt", "%d _", "edit!"],
    "reload to empty": ["edit other.txt", "call writefile([], 'other.txt')", "edit!"],
    "reload from empty": ["edit empty.txt", "call setline(1, 'a')", "edit!"],
    "reload undone": ["edit other.txt", "call writefile([], 'other.txt')", "edit!", "undo"],
    "reload redone": ["edit other.txt", "call writefile([], 'other.txt')", "edit!", "undo", "redo"],
    "file emptied": ["set autoread", "edit other.txt", "call writefile([], 'other.txt')",
                     "lua vim.uv.fs_utime('other.txt', 1, 1)", "checktime"],
    "unloaded and back": ["edit empty.txt", "let b = bufnr()", "enew", "exe 'bunload' b", "exe 'buffer' b"],
    "deleted and back": ["edit empty.txt", "let b = bufnr()", "enew", "exe 'bdelete' b", "exe 'buffer' b"],
    "hidden and back": ["set hidden", "edit three.txt", "%d _", "let b = bufnr()", "enew", "exe 'buffer' b"],
    "saved as": ["enew", "silent saveas! saved.txt"],
    "written and read": ["enew", "silent w! saved.txt", "edit saved.txt"],
    "undo file": ["set undofile undodir=.", "edit three.txt", "%d _", "silent w! saved.txt", "edit other.txt", "edit three.txt"],
    "undo of a filter": ["edit three.txt", "silent %!true", "undo", "redo"],
    "global": ["edit three.txt", "g/^/d _"],
    "global undone": ["edit three.txt", "g/^/d _", "undo", "redo"],
    "undo 0 from typed text": ["enew", "call feedkeys(\"ia\\<CR>b\\<Esc>\", 'tx')", "undo 0"],
    "undone twice": ["enew", "call setline(1, '')", "let &ul = &ul", "call setline(1, 'a')", "undo", "undo"],
    "undone once": ["enew", "call setline(1, '')", "let &ul = &ul", "call setline(1, 'a')", "undo"],
    "earlier": ["enew", "call setline(1, 'a')", "let &ul = &ul", "%d _", "earlier 1", "later 1"],
    "typed and erased": ["enew", "call feedkeys(\"ia\\<BS>\\<Esc>\", 'tx')"],
    "diff put empty": ["edit empty.txt", "diffthis", "vsplit three.txt", "diffthis", "%diffget"],
    "diff get lines": ["edit three.txt", "diffthis", "vsplit empty.txt", "diffthis", "%diffget"],
    "command preview": ["set inccommand=split", "enew", "call feedkeys(\":s/^//\\<Esc>\", 'tx')"],
    "swap file": ["set swapfile dir=. updatecount=1", "edit three.txt", "%d _", "preserve"],
    "command window": ["call feedkeys(\"q::let g:in = [line('$'), wordcount().bytes, line2byte(2)]\\<CR>\", 'tx')", "enew"],
}  # fmt: skip

SCRIPT = r"""
set nofsync nomore report=0 laststatus=2 ruler
func State()
  call delete('w.txt')
  let l:msg = substitute(execute('silent! noautocmd keepalt w! w.txt'), '\n', '', 'g')
  let l:size = getfsize('w.txt')
  let l:count = substitute(execute("normal! g\<C-G>"), '\n', '', 'g')
  redraw
  return [getline(1, '$'), line('$'), line('.'), line2byte(1), line2byte(line('$') + 1), l:size, l:msg, l:count,
        \ wordcount().bytes, nvim_buf_get_offset(0, nvim_buf_line_count(0)), &modified, undotree().seq_cur,
        \ nvim_eval_statusline('%l/%L/%c%V/%p/%P/%o', {}).str, nvim_eval_statusline(' ', {}).str,
        \ &buftype == 'terminal' ? '' : execute('silent! file')]
endfunc
func Try(cmd)
  try
    return substitute(execute(a:cmd), '\d\+ seconds\? ago', 'T', 'g')
  catch
    return v:exception
  endtry
endfunc
func Row()
  let l:row = [State()]
  for l:change in ['undo', 'redo', 'setlocal modifiable|s/^//', 'undo', '%d _', 'undo']
    let l:row += [[l:change, Try(l:change), State()]]
  endfor
  return l:row
endfunc
"""

START = """
source common.vim
call writefile([json_encode(Row())], 'out')
qa!
"""

INSIDE = """
source common.vim
set noswapfile hidden
let s:out = []
for [s:name, s:commands] in json_decode(readfile('buffers.json')[0])
  call writefile(['x'], 'other.txt')
  call writefile(['one', 'two', 'three'], 'three.txt')
  let s:said = []
  for s:command in s:commands
    let s:said += [Try('silent ' .. s:command)]
  endfor
  let s:said += [get(g:, 'in', 0)]
  call add(s:out, json_encode([s:name, s:said, Row()]))
  au! BufReadCmd,BufNewFile,BufReadPost
  set noundofile inccommand= noswapfile noautoread
  silent! tabonly!
  silent! only!
  enew!
  for s:buffer in range(1, bufnr('$'))
    if s:buffer != bufnr() && bufexists(s:buffer)
      exe 'silent! bwipe!' s:buffer
    endif
  endfor
endfor
call writefile(s:out, 'out')
qa!
"""


def fill(home: Path) -> None:
    (home / "empty.txt").write_bytes(b"")
    (home / "newline.txt").write_bytes(b"\n")
    (home / "bom.txt").write_bytes(b"\xef\xbb\xbf")
    (home / "common.vim").write_text(SCRIPT)
    (home / "buffers.json").write_text(json.dumps(list(BUFFERS.items())))


def rows(binary: str, large_file: bool, args: list[str], stdin: bytes | None, script: str) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        fill(home)
        (home / "s.vim").write_text(script)
        # rvim keeps a file above this size in its own store; nvim ignores the variable.
        extra = {"RVIM_LARGE_FILE_THRESHOLD": "1"} if large_file else {}
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", *args, "-S", "s.vim"],
            cwd=home, env=editor_env(binary, home, **extra), input=stdin or b"",
            capture_output=True, timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary} {args}: no result, exit {done.returncode}: {done.stderr[-600:]!r}"
        return out.read_text().replace(str(home), "").splitlines()


def run(binary: str, large_file: bool) -> list[tuple[str, str]]:
    with ThreadPoolExecutor(3) as pool:
        inside = pool.submit(rows, binary, large_file, ["--headless"], None, INSIDE)
        starts = {
            name: pool.submit(rows, binary, large_file, args, stdin, START)
            for name, (args, stdin) in STARTS.items()
        }
        found = [(name, done.result()[0]) for name, done in starts.items()]
        found += zip(BUFFERS, inside.result(), strict=True)
        return found


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want = run(str(oracle_path()), False)
    failures = 0
    for large_file in (False, True):
        for (name, ours), (_, theirs) in zip(run(rvim, large_file), want, strict=True):
            if ours != theirs:
                failures += 1
                if failures <= 40:
                    print(f"FAIL {name}, large_file={large_file}\n  rvim {ours}\n  nvim {theirs}")
    print(f"empty buffer origin parity: {2 * len(want)} buffers, {failures} differ")
    return failures != 0


if __name__ == "__main__":
    sys.exit(main())
