#!/usr/bin/env python3
"""Messages built from a format string: their text must equal nvim 0.12.6.

Yank reports, warnings, statusline keymap names, id() and errors with several parts, including
arguments that are empty, too long for the message buffer, or not valid UTF-8.
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
PROBE = r"""
let s:out = []
function! s:run(cmd) abort
  let v:errmsg = ''
  let l:got = execute(a:cmd, 'silent!')
  call add(s:out, a:cmd[:60] .. "\t" .. string(l:got) .. "\t" .. v:errmsg)
endfunction
function! s:try(cmd) abort
  let l:caught = ''
  try
    execute a:cmd
  catch
    let l:caught = v:exception
  endtry
  call add(s:out, a:cmd[:60] .. "\t" .. l:caught)
endfunction

set report=0 nomore lines=200 cmdheight=150
call setline(1, ['one', 'two', 'three', 'four'])
for s:cmd in ['normal! yy', 'normal! 3yy', 'normal! "ayy', 'normal! "A2yy', "normal! \<C-V>jly", "normal! \"b\<C-V>2jy", "normal! \"_yy", "normal! yl"]
  call cursor(1, 1)
  call s:run(s:cmd)
endfor

call writefile(['function! T() abort', 'endfunction trailing text', 'function! T2() abort', 'endfunction | echo 1',
      \ 'function! T3() abort', 'endfunction ' .. repeat('x', 1100)], 'func.vim')
call s:run('verbose source func.vim')
call s:run('messages')

let s:long = repeat('n', 1100)
for s:cmd in ['call getchar(0, {"cursor": "bad"})', 'call getchar(0, {"number": "bad"})', 'call getchar(0, {"cursor": ""})',
      \ 'source missing.vim', 'edit +/nope func.vim | bdelete', 'echo Nope()', 'echo nope', 'call T(1)', "echo printf('%d', [])",
      \ "echo printf('%s')", "echo printf('%1$s %3$s', 1, 2, 3)", 'echo ' .. s:long, 'call ' .. s:long .. '()', "echo \"\xff\" .. nope",
      \ "throw \"bad \xff byte\"", 'throw ' .. string(s:long), 'set nope', 'set tabstop=x', 'set ambiwidth=' .. s:long, 'highlight link A B C',
      \ 'sign place 1 name=nope line=1 buffer=1', 'command! X', 'unlet nope', 'let x = function("nope")', 'call matchadd("nope", "[")', 'nope',
      \ 'substitute/nope/x/', 'buffer 99', 'buffer nope', 'colorscheme nope', 'runtime! nope | verbose runtime nope', '99yank | 100000copy .']
  call s:try(s:cmd)
endfor

for s:value in [0, 1, 255, -1, 1.0, v:null, v:_null_string, v:_null_list, v:_null_dict]
  call add(s:out, string(s:value) .. ' ' .. id(s:value))
endfor
let s:list = []
call add(s:out, id(s:list) =~# '^0x\x\+$' && id(s:list) ==# printf('%p', s:list) && id(s:list) !=# id([]))

call writefile(['let b:keymap_name = "greek"', 'loadkeymap', 'a b'], 'name.vim')
for s:name in ['', 'greek', repeat('k', 200), "\u3b1\u3b2"]
  let b:keymap_name = s:name
  setlocal iminsert=0
  call add(s:out, string(nvim_eval_statusline('[%k]', {'maxwidth': 400}).str))
  silent! setlocal keymap=greek_utf-8 iminsert=1
  let b:keymap_name = s:name
  call add(s:out, string(nvim_eval_statusline('[%k]', {'maxwidth': 400}).str))
endfor

lua << EOF
local ns = vim.api.nvim_create_namespace('fmt_test')
vim.ui_attach(ns, { ext_messages = true }, function() error('from \xff handler', 0) end)
vim.api.nvim_echo({ { 'hi' } }, true, {})
vim.wait(50)
vim.ui_detach(ns)
EOF
call s:run('messages')
call writefile(s:out, $OUT, 'b')
"""


def run(binary: str) -> list[bytes]:
    with tempfile.TemporaryDirectory(prefix="message_format_") as tmp:
        home = Path(tmp).resolve()
        (home / "probe.vim").write_text(PROBE)
        out = home / "out.txt"
        proc = subprocess.run(
            [str(Path(binary).absolute()), "--clean", "--headless", "-n", "-S", str(home / "probe.vim"), "+qa!"],
            cwd=home, env=editor_env(binary, home, OUT=str(out)), capture_output=True, text=True,
            errors="replace", timeout=60,
        )
        if not out.exists():
            raise SystemExit(f"FAIL: {binary}: no result\n{proc.stderr[-2000:]}")
        return out.read_bytes().replace(str(home).encode(), b"HOME").split(b"\n")


def main() -> int:
    binary = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi")
    want, got = run(str(oracle_path())), run(binary)
    differ = [(a, b) for a, b in zip(want, got) if a != b]
    for a, b in differ[:15]:
        print(f"  nvim {a[:400]!r}\n  rvim {b[:400]!r}", file=sys.stderr)
    if differ or len(want) != len(got) or len(want) < 60:
        print(f"FAIL: message_format_parity ({len(differ)} of {len(want)} lines differ, rvim has {len(got)})", file=sys.stderr)
        return 1
    print(f"PASS: message_format_parity ({len(want)} lines)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
