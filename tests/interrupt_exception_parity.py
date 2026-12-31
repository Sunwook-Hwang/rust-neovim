#!/usr/bin/env python3
"""CTRL-C at a prompt or during a wait is the exception Vim:Interrupt, exactly where it is one in nvim 0.12.6 (#692).

The message "Interrupted" is dropped inside :try, so that :catch gets the interrupt. A command that reported a copy
of that text raised nothing: the rest of the function, :catch and the code after :endtry were skipped.
Each command runs directly in a :try of a function, through :execute, and in a function called from the :try.
Usage: interrupt_exception_parity.py [rvi-binary] [--only text]
"""
from __future__ import annotations

import argparse
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Empty

from _editor_env import editor_env, pinned_nvim, without_time
from embed_input_flush_parity import EmbedSession

ROOT = Path(__file__).resolve().parents[1]
LONG = "for i in range(60) | echo i | endfor"
# Commands that wait for a key.
PROMPTS = {
    ":s///c": "s/line/x/c",
    ":%s///gc": "%s/o/0/gc",
    ":%s///c over lines": r"%s/foo\nline/x/c",
    ":g with :s///c": "g/foo/s//x/c",
    "confirm()": 'let g:V = confirm("q", "&Yes\\n&No")',
    "input()": 'let g:V = input("x: ")',
    "input() with cancelreturn": 'let g:V = input({"prompt": "x: ", "cancelreturn": "C"})',
    "inputsecret()": 'let g:V = inputsecret("x: ")',
    "inputlist()": 'let g:V = inputlist(["a", "b"])',
    "getchar()": "let g:V = getchar()",
    "getcharstr()": "let g:V = getcharstr()",
    "two getchar()": "let g:V = [getchar(), getchar()]",
    ":tselect": "tselect foo",
    ":tjump": "tjump foo",
    "more-prompt": LONG,
    "more-prompt of :digraphs": "digraphs",
    "more-prompt of :print": "%print",
    "more-prompt of :g": "g/foo/p",
    ":confirm edit": "confirm edit b.txt",
    ":confirm write": "confirm write b.txt",
    "vim.fn.input()": 'lua vim.g.V = vim.fn.input("x: ")',
    "vim.fn.confirm()": 'lua vim.g.V = vim.fn.confirm("q", "&Yes\\n&No")',
    "vim.cmd :s///c": 'lua vim.cmd("s/line/x/c")',
    "nvim_exec2 :s///c": 'call nvim_exec2("s/line/x/c", {})',
    "execute() :s///c": 'call execute("s/line/x/c", "")',
    "timer": 'call timer_start(0, {-> execute("let g:V = getchar()")}) | sleep 400m',
}
# Commands that wait for something else, or are interrupted from inside.
BUSY = {
    ":sleep": "sleep 5",
    "wait()": "let g:V = wait(5000, {-> 0})",
    "system()": 'let g:V = system(["sleep", "5"])',
    ":while": "while 1 | endwhile",
    "vim.wait()": "lua vim.g.V = {vim.wait(5000)}",
    "vim.system():wait()": 'lua vim.system({"sleep", "5"}):wait(5000)',
    ":g with :sleep": "g/foo/sleep 1",
}
INSIDE = {
    "interrupt()": "call interrupt()",
    ":s with nothing replaced": r"%s/\v(foo){-,1}\zsnone\=interrupt()|x/y/e",
    ":s from its expression": r"%s/foo/\=interrupt()/",
    ":g with :s from its expression": r"g/foo/s//\=interrupt()/",
    ":source": "source interrupt.vim",
    ":write": "write",
    ":read": "read b.txt",
    ":retab": "set tabstop=4 | retab 7",
    "search()": "let g:V = search('foo', '', 0, 0, {-> interrupt()})",
    "searchpair()": "let g:V = searchpair('line 1', '', 'foo', '', 'interrupt()')",
    "sort()": "let g:V = sort(range(9), {-> interrupt() + 1})",
    "map()": "let g:V = map(range(9), {-> interrupt()})",
    ":doautocmd": "doautocmd User Interrupt",
    ":normal": 'exe "normal! ixyz\\<C-c>"',
    ':echoerr "Interrupted"': 'echoerr "Interrupted"',
}
# A pattern that takes forever on every line of slow.txt.
SLOW = r"\%#=1\(a\+\)\+$"
BUSY |= {
    f"slow pattern in {command}": command.replace("PAT", SLOW)
    for command in ("/PAT", "?PAT", "%s/PAT/x/", "%s/PAT/x/n", "g/PAT/d", "v/PAT/d", "sort /PAT/", "sort /PAT/ r",
                    "uniq /PAT/", "ijump /PAT/", "ilist /PAT/", "vimgrep /PAT/ %",
                    "let g:V = search('PAT')", "let g:V = match(getline(1), 'PAT')",
                    "let g:V = substitute(getline(1), 'PAT', '', '')", "let g:V = searchcount({'pattern': 'PAT'})",
                    "let g:V = matchlist(getline(1, 9), 'PAT')",
                    "let @/ = 'PAT' | normal! n", "2,/PAT/d")
}
# Commands that change many lines, with a CTRL-C typed at the first change.
INSIDE |= {
    f"first change of {command}": f"call Hook() | {command}"
    for command in ("%s/line/x/", r"%s/line/\='y'/", "g/line/s//x/", "g/line/d", "sort! n", "%join", "retab 4", "%left",
                    "%center", "%>", "%normal x", "%move 0", "%copy 0", "%delete", "normal! gUG", "normal! gqG",
                    "normal! >G", "%!cat", "read a.txt", "put =range(99)", "undo 0", "earlier 1f", "call setline(1, range(99))",
                    "call append(0, range(99))", "exe \"normal! 50ofoo\\<Esc>\"", "normal! 50p", "uniq", "ascii")
}
FUNCTIONS = """
func! Direct()
  try
    call rpcnotify(1, 'busy')
    {command}
    let g:B = 1
  catch
    let g:Q = v:exception
    let g:T = substitute(v:throwpoint, '.*/', '', '')
  finally
    let g:F = 1
  endtry
  let g:A = 1
endfunc
func! Executed()
  try
    call rpcnotify(1, 'busy')
    execute g:command
    let g:B = 1
  catch
    let g:Q = v:exception
  endtry
  let g:A = 1
endfunc
func! Called()
  call rpcnotify(1, 'busy')
  {command}
  let g:B = 1
endfunc
func! Outer()
  try
    try
      call Called()
      let g:B = 2
    finally
      let g:F = 2
    endtry
  catch /^Vim:Interrupt$/
    let g:Q = 'caught ' .. v:exception
  catch
    let g:Q = 'other ' .. v:exception
  endtry
  let g:A = 1
endfunc
"""
RESET = """
silent! %bwipeout!
set nohidden more noswapfile shortmess+=A tabstop=8 tags=tags
let @/ = 'zzz'
execute 'edit!' g:command =~# '^call Hook' ? 'big.txt' : g:command =~# '(a.*+' ? 'slow.txt' : 'a.txt'
if g:command =~# '^call Hook'
  1000,2000s/line/undo/
endif
if g:command =~# 'edit b.txt'
  call setline(1, 'changed line foo')
endif
let g:Q = 'none' | let g:T = '' | let g:V = 'none' | let g:A = 0 | let g:B = 0 | let g:F = 0 | let v:errmsg = ''
messages clear
"""
START = """
func! Hook()
  let g:calls = 0
  lua vim.api.nvim_buf_attach(0, false, { on_bytes = function() vim.g.calls = vim.g.calls + 1; if vim.g.calls == 1 then vim.api.nvim_input('\\3') end end })
endfunc
augroup Interrupt
  autocmd!
  autocmd User Interrupt call interrupt()
  autocmd BufWritePre a.txt if g:command ==# 'write' | call interrupt() | endif
  autocmd FileReadPre b.txt call interrupt()
augroup END
"""
STOPPED = "the editor stopped"
RESULT = ("[g:Q, g:T, g:V, g:A, g:B, g:F, v:errmsg, v:exception, getline(1, 40), line('$'), sha256(join(getline(1, '$'), '|')), &modified, "
          "bufname(), execute('messages'), mode(1)]")


def answers(binary: Path, cases: list[tuple[str, str, str]]) -> list:
    """What each case leaves, or how it failed."""
    results: list = []
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory).resolve()
        (root / "a.txt").write_text("".join(f"line {n}\tfoo\n" for n in range(1, 31)))
        (root / "big.txt").write_text("".join(f"line {n}\tfoo\n" for n in range(1, 3001)))
        (root / "slow.txt").write_text(f"{'a' * 40}!\n" * 30)
        (root / "b.txt").write_text("b\n")
        (root / "interrupt.vim").write_text("let g:B = 5\ncall interrupt()\nlet g:B = 6\n")
        (root / "tags").write_text("".join(f"foo\ta.txt\t{n}\n" for n in (3, 5, 7)))
        editor = EmbedSession([str(binary), "--clean", "-n", "-i", "NONE", "--embed", "--cmd", f"cd {root}"],
                              editor_env(binary, root))
        try:
            editor.attach_ui(80, 14, {"rgb": True, "ext_linegrid": True})
            editor.request("nvim_exec2", [START, {}])
            for kind, command, way in cases:
                editor.request("nvim_set_var", ["command", command])
                editor.request("nvim_exec2", [RESET + FUNCTIONS.replace("{command}", command), {}])
                editor.notify("nvim_input", [f":call {way}()\r"])
                editor.busy.get(timeout=20)
                if kind == "prompt":
                    # The answer comes when the editor waits for the key.
                    editor.request("nvim_get_mode", [], 20)
                elif kind == "busy":
                    time.sleep(0.05)
                if kind != "inside":
                    editor.notify("nvim_input", ["\x03"])
                # A timer or a request may be served while the function still waits.
                until = time.monotonic() + 1
                while not editor.request("nvim_get_var", ["A"], 20) and time.monotonic() < until:
                    time.sleep(0.01)
                results.append(without_time(repr(editor.request("nvim_eval", [RESULT], 20))))
        except (Empty, OSError, RuntimeError) as error:
            results.append(f"{STOPPED}: {error!r}")
        finally:
            editor.close()
    return results


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", nargs="?", default=ROOT / "target/release/rvi", type=Path)
    parser.add_argument("--only", default="")
    options = parser.parse_args()
    kinds = (("prompt", PROMPTS), ("busy", BUSY), ("inside", INSIDE))
    names = [(name, way) for _, commands in kinds for name in commands for way in ("Direct", "Executed", "Outer")
             if options.only in name]
    cases = [(kind, command, way) for kind, commands in kinds for name, command in commands.items()
             for way in ("Direct", "Executed", "Outer") if options.only in name]
    with ThreadPoolExecutor(2) as pool:
        got, want = pool.map(lambda binary: answers(binary, cases), (options.binary.resolve(), Path(pinned_nvim())))
    if len(want) != len(cases) or want[-1].startswith(STOPPED):
        sys.exit(f"FAIL: nvim itself stopped at {names[len(want) - 1]}: {want[-1]}")
    bad = 0
    for name, g, w in zip(names, got, want):
        if options.only:
            print(name, w)
        if g != w:
            bad += 1
            print(f"{name}\n  rvim {g}\n  nvim {w}")
    if bad or len(got) != len(want):
        sys.exit(f"FAIL: {bad} of {len(cases)} interrupts differ from nvim")
    print(f"PASS: {len(cases)} interrupts equal nvim")


if __name__ == "__main__":
    main()
