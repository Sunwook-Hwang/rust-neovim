#!/usr/bin/env python3
"""What runs, as in nvim: expand('<stack>'), <sfile>, <script>, <slnum>, getstacktrace() and v:throwpoint.

The names in the execution stack belong to what runs, and what runs can delete itself: an autocommand
that clears its group, a function that is deleted or replaced while it runs, a sourced buffer that is
wiped. Each probe is a script that both editors source; what it leaves in g:r and its messages must be
equal.
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

PLACE = "[expand('<stack>'), expand('<sfile>'), expand('<script>'), expand('<slnum>'), getstacktrace()->map({_, v -> [get(v, 'funcref', '')->string()->strtrans(), get(v, 'event', ''), v.lnum, v.filepath]})]"
PROBES = {
    "script": "let g:r = PLACE",
    "function": "func F()\n\n  return PLACE\nendfunc\nlet g:r = F()",
    "script function": "func s:F()\n  return PLACE\nendfunc\nlet g:r = s:F()",
    "nested functions": "func G()\n  let x = 1\n  return PLACE\nendfunc\nfunc F()\n  let x = 1\n  let x = 2\n  return G()\nendfunc\nlet g:r = [F(), expand('<stack>')]",
    "dict function and lambda": "let d = {}\nfunc d.f()\n  return PLACE\nendfunc\nlet g:r = [d.f(), {-> expand('<stack>')}()]",
    "line continuation": "let g:r = [1,\n  \\ expand('<slnum>'),\n  \\ expand('<stack>')]",
    "while loop": "let g:r = []\nlet i = 0\nwhile i < 3\n  let i += 1\n  call add(g:r, expand('<slnum>'))\nendwhile\ncall add(g:r, expand('<slnum>'))",
    "nested source": "call writefile(['let g:r += [QUOTED]', '', 'let g:r += [expand(\"<slnum>\")]'], 'in.vim')\nlet g:r = []\nsource in.vim\nlet g:r += [expand('<stack>')]",
    "source with an error": "call writefile(['let x = 1', 'nosuch', 'call F()', 'finish', 'let x = 2'], 'in.vim')\nfunc F()\n  throw 'x'\nendfunc\nsource! nofile\nlet g:r = []\ntry\n  source in.vim\ncatch\n  let g:r += [v:exception, v:throwpoint]\nendtry\nlet g:r += [expand('<stack>')]",
    "autocommand": "let g:r = []\nau User X let g:r += [PLACE]\nau User * let g:r += [expand('<stack>')]\ndoau User X\nlet g:r += [expand('<stack>')]",
    "autocommand from two scripts": "call writefile(['au User X let g:r += [QUOTED]'], 'in.vim')\nlet g:r = []\nau User X let g:r += [PLACE]\nsource in.vim\ndoau User X",
    "autocommand clears its group": "let g:r = []\naug A\nau User X au! A | let g:r += [PLACE]\nau User X let g:r += ['second']\naug END\ndoau User X\nlet g:r += [expand('<stack>')]",
    "autocommand defines itself again": "let g:r = []\nfunc D()\n  au! User X\n  au User X call D()\n  let g:r += [PLACE]\nendfunc\nau User X call D()\ndoau User X\ndoau User X",
    "nested autocommands": "let g:r = []\nau User X ++nested doau User Y\nau User Y let g:r += [PLACE]\ndoau User X",
    "once": "let g:r = []\nau User X ++once let g:r += [PLACE]\ndoau User X\nsilent! doau User X",
    "buffer-local autocommand wipes its buffer": "let g:r = []\nnew\nau User X let g:r += ['all']\nau BufLeave <buffer> let g:r += [PLACE]\nbwipe!\nlet g:r += [expand('<stack>')]",
    "autocommand with an error": "let g:r = []\nau User X nosuch\nau User X throw 'oops'\ntry\n  doau User X\ncatch\n  let g:r += [v:exception, v:throwpoint]\nendtry",
    "Lua autocommand": "let g:r = []\nlua vim.api.nvim_create_autocmd('User', { pattern = 'X', callback = function() vim.cmd([=[let g:r += [PLACE]]=]) end })\ndoau User X",
    "function deletes itself": "func F()\n  try\n    delfunc F\n  catch\n    return [v:exception, v:throwpoint, PLACE]\n  endtry\nendfunc\nlet g:r = F()",
    "function replaces itself": "func F()\n  try\n    exe \"func! F()\\nendfunc\"\n  catch\n    return [v:exception, v:throwpoint, PLACE]\n  endtry\nendfunc\nlet g:r = F()\ndelfunc F\nlet g:r += [exists('*F')]",
    "a deleted reference that runs": "let g:D = {}\nfunc g:D.f()\n  unlet g:D\n  call garbagecollect()\n  return PLACE\nendfunc\nlet g:r = g:D.f()",
    "function defined in a function": "func F()\n  let x = 1\n  func! G()\n    return PLACE\n  endfunc\n  return G()\nendfunc\nlet g:r = [F(), execute('verbose func G')]",
    "deep recursion": "func F(n)\n  return a:n == 0 ? expand('<stack>') : F(a:n - 1)\nendfunc\nlet g:r = [F(60)]\ncall garbagecollect()\nlet g:r += [F(2)]",
    "uncaught in a function": "func F()\n  let x = 1\n  throw 'mine'\nendfunc\ntry\n  call F()\nfinally\n  let g:r = [expand('<stack>')]\nendtry",
    "uncaught at the end": "let g:r = 1\nfunc F()\n  throw 'mine'\nendfunc\ncall F()",
    "error text": "let g:r = 1\nfunc F()\n  let x = 1\n  nosuch\n  call nosuch()\nendfunc\ncall F()",
    "assert": "func F()\n  call assert_equal(1, 2)\n  call assert_true(0)\nendfunc\ncall F()\ncall assert_equal(1, 3)\nlet g:r = v:errors",
    "execute()": "let g:r = [execute('echo expand(\"<stack>\")'), eval('expand(\"<slnum>\")')]\nexe 'let g:r +=' string([expand('<stack>')])",
    "nvim_exec2": "let g:r = []\ncall nvim_exec2(\"let g:r += [expand('<slnum>'), expand('<stack>'), expand('<sfile>'), expand('<script>')]\\nfunc F()\\nreturn PLACE\\nendfunc\\nlet g:r += [F()]\", {})",
    "sourced buffer": "let g:r = []\nnew\ncall setline(1, ['let x = 1', 'let g:r += [expand(\"<slnum>\"), expand(\"<sfile>\")]', 'let g:r += [expand(\"<stack>\")]'])\nsource\n2source",
    "sourced buffer that is wiped": "let g:r = []\nnew\ncall setline(1, ['bwipe!', 'let g:r += [expand(\"<slnum>\"), expand(\"<stack>\")]'])\nsource",
    "modeline": "call writefile(['x', 'vim: set nosuch:'], 'm.txt')\nset modeline modelines=5\nlet g:r = 1\nedit m.txt",
    "verbose places": "func F()\nendfunc\nnnoremap ;x y\nset scrolloff=3\nhi MyGroup guifg=red\ncommand MyCommand echo\nau User X echo\nlet g:r = [execute('verbose func F'), execute('verbose nmap ;x'), execute('verbose set scrolloff?'), execute('verbose hi MyGroup'), execute('verbose com MyCommand'), execute('verbose au User X')]",
    "verbose function calls": "func F(x)\n  return a:x\nendfunc\nset verbose=12 verbosefile=v.txt\ncall F(1)\nset verbose=0 verbosefile=\nlet g:r = readfile('v.txt')->filter({_, l -> l =~ 'F'})",
    "autoload function in the wrong script": "try\n  func nosuch#F()\n  endfunc\ncatch\n  let g:r = v:exception\nendtry",
    "timer": "let g:r = []\nfunc T(t)\n  let g:r += [PLACE]\nendfunc\ncall timer_start(0, 'T')\nsleep 50m",
    "provider call": "let g:r = []\nfunc P(m, a)\n  let g:r += [PLACE]\n  return 0\nendfunc\nlet g:r += [exists('*provider#python3#Call')]\nlet g:r += [P(1, 2)]",
}


def run(binary: str) -> dict[str, object]:
    found: dict[str, object] = {}
    for name, probe in PROBES.items():
        with same_directory() as home:
            script = home / "probe.vim"
            script.write_text(probe.replace("QUOTED", PLACE.replace("'", "''")).replace("PLACE", PLACE) + "\n")
            env = editor_env(binary, home, NVIM_LOG_FILE="")
            args = ["--clean", "--headless", "-n", "-i", "NONE", "-S", str(script)]
            args += ["+verbose echo json_encode(get(g:, 'r', 'nothing'))", "+echo expand('<stack>')", "+qa!"]
            done = subprocess.run([binary, *args], cwd=home, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=60)
            found[name] = [done.returncode, (done.stdout + done.stderr).replace(str(home), "HOME")]
    return found


def main() -> int:
    binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    ours, theirs = run(binary), run(str(oracle_path()))
    failed = [name for name in theirs if ours[name] != theirs[name]]
    for name in failed:
        print(f"FAIL {name}\n  nvim: {theirs[name]}\n  rvim: {ours[name]}")
    print(f"{'FAIL' if failed else 'PASS'} execution_stack_parity: {len(theirs) - len(failed)} of {len(theirs)} equal")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
