#!/usr/bin/env python3
"""`:if`, `:while`, `:for`, `:try`, their parts and ends, `:break`, `:continue`, `:throw` and `:eval` do what nvim does.

Written cases for every error text and generated scripts, most of them not well formed. Each script runs as a
sourced file, under `:silent!`, inside `:try`, as the lines of `execute()`, as the body of a function with and without "abort", and with
'verbose' at 14, which reports each exception and what is made pending. Compared: the messages, the commands that
ran, `v:exception`, `v:throwpoint`, and that the next script starts clean."""

from __future__ import annotations

import argparse
import json
import random
import subprocess
import tempfile
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

DRIVER = r"""
set nomore noswapfile
function! T()
  " The next answer of the script; 0 when it has no more, so that every loop ends.
  return empty(g:bits) ? 0 : remove(g:bits, 0)
endfunction
function! L(what)
  call add(g:log, a:what . '/' . v:exception . '/' . v:throwpoint)
  return 1
endfunction
function! Fails()
  call L('in')
  call nosuch()
  call L('still in')
endfunction
function! Throws()
  try
    throw 'inner'
  finally
    call L('clause')
  endtry
endfunction
let s:cases = json_decode(readfile('cases.json')[0])
let [s:all, s:next] = [[], 0]
" Each case has a timer of its own: from a script, an exception that nothing catches ends that script.
function! Run(timer)
  if s:next
    call add(s:all, [g:text, g:log, v:exception, v:throwpoint, v:errmsg])
  endif
  let v:errmsg = ''
  if s:next == len(s:cases)
    call writefile([json_encode(s:all + [g:api])], 'out')
    qall!
  endif
  let [mode, bits, lines] = s:cases[s:next]
  let s:next += 1
  call timer_start(0, 'Run')
  let [g:log, g:bits, g:text] = [[], bits, 'stopped']
  if mode == 'function' || mode == 'abort'
    call execute(['function! P()' . (mode == 'abort' ? ' abort' : '')] + lines + ['endfunction'])
    let g:text = execute('call P()', 'silent')
  elseif mode == 'lines'
    let g:text = execute(lines, 'silent')
  else
    call writefile(lines, 'p.vim', 'S')
    if mode == 'try'
      let g:text = execute("try | source p.vim | catch | call L('caught') | endtry", 'silent')
    else
      let g:text = execute({'source': '', 'silent': 'silent! ', 'verbose': '14verbose '}[mode] . 'source p.vim', 'silent')
    endif
  endif
endfunction
"""

START = r"""
vim.cmd.source 'driver.vim'
local cmds = { { 'if', '1' }, { 'if', 'nope' }, { 'else' }, { 'elseif', '1' }, { 'endif' }, { 'while', '1' }, { 'for', 'x in [1]' }, { 'for', 'x' }, { 'continue' }, { 'break' },
  { 'endwhile' }, { 'endfor' }, { 'try' }, { 'catch' }, { 'catch', '/x/' }, { 'finally' }, { 'endtry' }, { 'throw', '1' }, { 'throw' }, { 'eval', '1' }, { 'eval', 'nope' }, { 'eval' }, { 'finish' }, { 'return' } }
local got = {}
for _, c in ipairs(cmds) do
  got[#got + 1] = { c[1], tostring(select(2, pcall(vim.api.nvim_cmd, { cmd = c[1], args = { c[2] } }, {}))), vim.v.exception }
end
vim.g.api = got
vim.fn.timer_start(0, 'Run')
-- Waiting here: Normal mode sleeps to show each error, and an Ex command would be around every script.
vim.wait(200000, function() return false end, 1)
"""

SIMPLE = [
    "call L('%d')", "call L('%d')", "call L('%d')", "call nosuch()", "call Fails()", "call Throws()", "throw 'e%d'", "echo 'm%d'", "let g:x = nope", "eval nope",
    "eval L('v%d')", "break", "continue", "return", "finish", "silent! call nosuch()", "nosuchcommand", "throw", "throw 'Vim:x'", "throw nope", "unlet g:nosuch",
]
OPEN = ["if T()", "if T()", "while T()", "for x%d in [1, 2]", "for x%d in 'ab'", "for [a, b] in [[1, 2], [3]]", "try", "try", "silent! try", "if nope", "while nope", "for y in nope", "if T() junk", "for z in", "for z"]
PARTS = {
    "if": ["else", "elseif T()", "elseif T()", "elseif nope", "elseif"],
    "try": ["catch", "catch", "catch /e/", "catch /inner/", "catch /E117/", "catch /^Vim/", "finally", "finally", "catch /x", "catch /\\(/", "catch /e/ junk", "catch /x/ | call L('same line')"],
}
ENDS = {"if": "endif", "while": "endwhile", "for": "endfor", "try": "endtry"}
STRAY = ["else", "elseif T()", "endif", "endwhile", "endfor", "catch", "finally", "endtry", "endfunction junk", "else junk", "endif junk", "break junk", "endtry | call L('t')"]


def block(rand: random.Random, depth: int, broken: float) -> list[str]:
    lines: list[str] = []
    for _ in range(rand.randint(1, 3)):
        number = rand.randint(1, 9)
        if rand.random() < broken:
            lines.append(rand.choice(STRAY))
        if depth and rand.random() < 0.6:
            head = rand.choice(OPEN)
            lines.append(head.replace("%d", str(number)))
            lines += block(rand, depth - 1, broken)
            kind = head.replace("silent! ", "").split()[0]
            for part in rand.sample(PARTS.get(kind, []), k=min(len(PARTS.get(kind, [])), rand.randint(0, 2))):
                lines += [part, *block(rand, depth - 1, broken)]
            if rand.random() >= broken:
                lines.append(ENDS[kind])
        else:
            lines.append(rand.choice(SIMPLE).replace("%d", str(number)))
    return lines


def nested(head: str, end: str, depth: int) -> list[str]:
    return [head] * depth + ["call L('deep')"] + [end] * depth


def cases() -> list[list[object]]:
    texts: list[list[str]] = [
        ["else"], ["elseif 1"], ["endif"], ["if 1", "else", "else", "endif"], ["if 0", "else", "elseif 1", "endif"], ["continue"], ["break"], ["endwhile"], ["endfor"], ["finally"], ["catch"], ["endtry"],
        ["while T()", "endfor"], ["for i in [1]", "endwhile"], ["while T()", "if 1", "endwhile"], ["while T()", "try", "finally", "endwhile"], ["while T()", "try", "endwhile", "endtry", "endwhile"],
        ["try", "finally", "finally", "endtry"], ["try", "finally", "catch", "endtry"], ["throw"], ["throw | call L('next')"], ["eval"], ["eval 1 | call L('next')"], ["eval 1 2"], ["if"], ["while"], ["for"], ["if 1 2", "endif"],
        ["try", "if 1", "catch", "endtry"], ["try", "while 1", "finally", "call L('f')", "endtry"], ["try", "for i in [1]", "endtry"], ["if 1"], ["while T()"], ["for i in [1]"], ["try"], ["try", "finally"],
        ["if 0", "elseif", "endif"], ["if 1", "elseif", "endif"], ["if 0 | call L('a') | else | call L('b') | endif | call L('c')"], ["for i in range(3) | if i == 1 | continue | endif | call L(i) | endfor"],
        ["let i = 0 | while i < 3 | let i += 1 | call L(i) | endwhile | call L('end')"], ["for i in [1, 2] | for j in [3, 4] | call L(i . j) | break | endfor | endfor"],
        ["for i in [1, 2]", "try", "continue", "finally", "call L('f' . i)", "endtry", "endfor"], ["for i in [1, 2]", "try", "finally", "break", "endtry", "endfor"], ["for i in [1, 2]", "try", "break", "finally", "throw 'new'", "endtry", "endfor"],
        ["silent! try", "call nosuch()", "call L('no')", "catch", "call L('yes')", "endtry", "call nosuch()"], ["try", "silent! try", "call nosuch()", "endtry", "catch", "call L('c')", "endtry"],
        ["for i in [1, 2]", "silent! try", "continue", "finally", "call nosuch()", "endtry", "endfor", "call nosuch()"], ["try", "throw 'a|b'", "catch /a|b/", "call L('bar')", "endtry"], ["try", "throw 'ab'", "catch !b$! | call L('d')", "endtry"],
        ["try", "throw 'x'", "catch /X/", "call L('case')", "catch /\\cX/", "call L('c')", "endtry"], ["try", "throw 'x'", "catch x", "call L('letter')", "endtry"], ["try", "throw 'x'", "catch \"comment", "call L('comment')", "endtry"],
        ["try", "try", "throw 'one'", "catch", "throw 'two'", "finally", "call L('f')", "endtry", "catch", "call L('c')", "endtry", "call L('e')"], ["for [a, b; c] in [[1, 2, 3], [4, 5]]", "call L(string(c))", "endfor"], ["for i in 0z0102", "call L(i)", "endfor"],
        ["let l = [1, 2, 3]", "for i in l", "call remove(l, 0)", "call L(i)", "endfor"], ["for g:v in [1, 2]", "call L(g:v)", "endfor", "for nosuch#x.y in [1]", "endfor"], ["for i in [1]", "for i in 1", "endfor", "endfor"], ["while T() | call L('w')", "endwhile"],
    ]
    for depth in (49, 50, 51, 52):
        texts += [nested("if 1", "endif", depth), nested("for i in []", "endfor", depth), nested("while 0", "endwhile", depth), nested("try", "endtry", depth), nested("if 0", "endif", depth)]
    texts += [nested("while T()", "endwhile", 49), nested("for i in [1]", "endfor", 49)]
    rand = random.Random(1225)
    texts += [block(rand, rand.randint(1, 4), rand.choice([0.0, 0.0, 0.1, 0.25])) for _ in range(1100)]
    modes = ["lines", "function", "abort", "source", "silent", "try", "verbose"]
    result: list[list[object]] = []
    for at, lines in enumerate(texts):
        bits = [1] * 49 if "while T()" in lines[0] and len(lines) > 90 else [rand.randint(0, 1) for _ in range(rand.randint(2, 12))]
        for mode in modes if at < 100 else rand.sample(modes, k=2):
            result.append([mode, bits, lines])
    return result


def run(binary: Path, home: Path, scripts: list[list[object]]) -> list[object]:
    home.mkdir()
    (home / "cases.json").write_text(json.dumps(scripts), encoding="utf-8")
    (home / "driver.vim").write_text(DRIVER, encoding="utf-8")
    (home / "start.lua").write_text(START, encoding="utf-8")
    done = subprocess.run(
        [str(binary), "-u", "start.lua", "-i", "NONE", "-n", "--headless", "-c", "cquit"],
        env=editor_env(binary, home), cwd=home, stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=240,
    )
    if done.returncode or not (home / "out").exists():
        raise SystemExit(f"FAIL {binary} ended with {done.returncode}: {done.stderr[-1500:]}")
    return json.loads((home / "out").read_text(encoding="utf-8", errors="replace").replace(str(home), "HOME"))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve()
    scripts = cases()
    with tempfile.TemporaryDirectory(prefix="ex-conditionals-") as name:
        work = Path(name).resolve()
        got, want = run(binary, work / "side-a", scripts), run(pinned_nvim(), work / "side-b", scripts)
    named = [*scripts, "nvim_cmd()"]
    failures = [(case, g, w) for case, g, w in zip(named, got, want, strict=True) if g != w]
    if failures:
        failures.sort(key=lambda failure: len(str(failure[0])))
        shown = "\n".join(f"case {case}\n  got:  {str(g)[:900]}\n  nvim: {str(w)[:900]}" for case, g, w in failures[:6])
        raise SystemExit(f"FAIL ex_conditionals_parity\n{shown}\n{len(failures)} of {len(got)} failures")
    print(f"PASS ex_conditionals_parity ({len(got)} results)")


if __name__ == "__main__":
    main()
