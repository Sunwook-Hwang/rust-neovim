#!/usr/bin/env python3
""":silent and :silent! around code with :try: the lines that run, and what is left behind.

`:try` switches ":silent!" off for the commands inside it, so an error there is an exception that ends
the function (or script) after its `:finally`. A function made of simple statements runs compiled and
has its own `:try`; one with other commands, and a sourced file, go through the command loop.

Every shape of body, with every kind of failure, is run by every kind of caller. The lines executed,
v:errmsg, v:exception and the messages must be those of nvim 0.12.6.

Usage: silent_try_function_parity.py [rvi-binary]
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
PARTS = 2
FAIL = {
    "let": "let x = nope",
    "list": "let x = [1][5]",
    "call": "call Undefined()",
    "builtin": "call remove([], 3)",
    "nested": "call Fails()",
    "nested_silent": "silent! call Fails()",
    "command": "nosuchcommand",
    "echoerr": "echoerr 'e'",
    "throw": "throw 'thrown'",
    "lua": "call luaeval('error(1)')",
    "interrupt": "call interrupt()",
    "silent": "silent! let x = nope",
    "none": "let x = 1",
}


def log(text: str) -> str:
    return f"call add(g:log, '{text}')"


def shapes(fail: str) -> dict[str, list[str]]:
    clause = ["finally", log("finally"), "endtry", log("after")]
    caught = "call add(g:log, [v:exception, substitute(v:throwpoint, '^.*\\.\\.', '', '')])"
    return {
        "finally": ["try", fail, log("body"), *clause],
        "try": ["try", fail, log("body"), "endtry", log("after")],
        "plain": [fail, log("after")],
        "catch": ["try", fail, log("body"), "catch", caught, "endtry", log("after")],
        "catch_other": ["try", fail, "catch /zzz/", log("catch"), *clause],
        "in_finally": ["try", log("body"), "finally", fail, log("finally"), "endtry", log("after")],
        "both": ["try", "let y = other", "finally", fail, log("finally"), "endtry", log("after")],
        "in_catch": ["try", "let y = other", "catch", fail, log("catch"), *clause],
        "nested": ["try", "try", fail, log("body"), *clause, "finally", log("outer"), "endtry", log("last")],
        "after_try": ["try", log("body"), *clause, fail, log("last")],
        "while": ["let i = 0", "while i < 2", "let i += 1", "try", fail, log("body"), *clause, "endwhile", log("last")],
        "if": ["try", "if nope", log("then"), "endif", fail, log("body"), *clause],
        "return": ["try", fail, "return 1", *clause],
        "return_error": ["try", "return nope", *clause],
        "return_finally": ["try", fail, "finally", log("finally"), "return 2", "endtry", log("after")],
    }


def cases(home: Path) -> tuple[list[str], list[str]]:
    setup = [
        "function Fails()", "try", "let x = inner", "finally", log("inner finally"), "endtry", log("inner after"),
        "endfunction",
    ]
    made: list[str] = []
    for kind, fail in FAIL.items():
        for shape, body in shapes(fail).items():
            name = f"{shape}_{kind}"
            wrapped = [f"silent! call F_{name}()", log("caller")]
            setup += [f"function F_{name}()", *body, "endfunction"]
            setup += [f"function A_{name}() abort", *body, "endfunction"]
            setup += [f"function W_{name}()", *wrapped, "endfunction"]
            script = home / f"{name}.vim"
            script.write_text("\n".join(line.replace("return", "finish") if line[:6] == "return" and shape != "return_error"
                                        else line for line in body).replace("finish 1", "finish").replace("finish 2", "finish") + "\n")
            (home / f"w_{name}.vim").write_text("\n".join(wrapped) + "\n")
            for how in ("", "silent ", "silent! "):
                made += [f"{how}call F_{name}()", f"{how}call A_{name}()", f"{how}source {name}.vim",
                         f"{how}execute 'call F_{name}()'", f"{how}let z = F_{name}()"]
            made += [
                f"call W_{name}()",
                f"source w_{name}.vim",
                f"execute 'silent! call F_{name}()'",
                f"silent! call F_{name}() | {log('bar')}",
                f"silent! execute 'call F_{name}()' | {log('bar')}",
                f"try | silent! call F_{name}() | {log('bar')} | catch | call add(g:log, v:exception) | endtry",
                f"silent! try | call F_{name}() | {log('bar')} | finally | {log('last')} | endtry",
            ]
    setup += EXCEPTION_SETUP.strip().splitlines()
    (home / "thrower.vim").write_text("let g:line = 1\nthrow 'sourced'\n")
    return setup, made + [case.replace("LOG", STATE) for case in EXCEPTIONS]


# What an exception is while others come and go. LOG notes what a `:catch` clause sees.
STATE = "call add(g:log, [v:exception, v:throwpoint, type(v:stacktrace), empty(v:stacktrace) ? 0 : len(v:stacktrace)])"
EXCEPTION_SETUP = """
function Throws(what)
  throw a:what
endfunction
function Many()
  call Undefined([1, 2][5], nope)
  let x = {'a': nope}
endfunction
function CatchInside()
  try
    call Throws('inner')
  catch
    call add(g:log, [v:exception, v:throwpoint])
  endtry
  return v:exception
endfunction
function FinallyThrows()
  try
    call Throws('one')
  finally
    call Throws('two')
  endtry
endfunction
function FinallyReturns()
  try
    call Throws('one')
  finally
    return 'returned'
  endtry
endfunction
augroup Exceptions
  autocmd!
  autocmd User Throws call Throws('event')
  autocmd BufWipeout wiped.txt call Throws('wiped')
  autocmd BufReadPre refused.txt call Throws('refused')
augroup END
"""
EXCEPTIONS = [
    "try | throw 'a' | catch | LOG | try | throw 'b' | catch | LOG | endtry | LOG | endtry | LOG",
    "try | throw 'a' | catch | LOG | call add(g:log, CatchInside()) | LOG | endtry | LOG",
    "try | throw 'a' | catch /b/ | LOG | catch /a/ | LOG | throw 'c' | finally | LOG | endtry",
    "try | try | throw 'a' | catch | throw v:exception .. 'b' | endtry | catch | LOG | endtry | LOG",
    "try | call FinallyThrows() | catch | LOG | endtry",
    "try | call add(g:log, FinallyReturns()) | catch | LOG | endtry | LOG",
    "try | call Many() | catch | LOG | endtry",
    "call Many()",
    "call Throws('nobody')",
    "call FinallyThrows()",
    "try | source thrower.vim | catch | LOG | endtry",
    "source thrower.vim",
    "throw 'Vim'",
    "throw 'Vim(let):x'",
    "try | throw 'Vim:x' | catch | LOG | endtry",
    "try | throw '' | catch | LOG | endtry",
    "try | throw 12 | catch | LOG | endtry",
    "try | throw [] | catch | LOG | endtry",
    "throw",
    "try | throw \"a\\nb\" | catch /a\\nb/ | LOG | endtry",
    "try | nosuch | catch | LOG | endtry",
    "try | edit +nosuch refused.txt | catch | LOG | endtry | bwipeout! refused.txt",
    "try | echoerr 'x' | catch | LOG | endtry",
    "try | echoerr 'E12: x' 'y' | catch | LOG | endtry",
    "try | doautocmd User Throws | catch | LOG | endtry",
    "13verbose try | throw 'a' | catch | LOG | endtry",
    "14verbose try | call FinallyThrows() | catch | LOG | endtry",
    "14verbose try | call add(g:log, FinallyReturns()) | catch | LOG | endtry",
    "14verbose try | nosuch | catch | LOG | endtry",
    "14verbose call Many()",
    "try | throw 'a' | catch | call add(g:log, luaeval('{pcall(vim.api.nvim_command, \"throw 1\")}')) | LOG | endtry",
    "try | throw 'a' | catch | call add(g:log, luaeval('{pcall(vim.api.nvim_command, \"nosuch\")}')) | LOG | endtry",
    "try | throw 'a' | catch | call add(g:log, luaeval('{pcall(vim.api.nvim_eval, \"Throws(2)\")}')) | LOG | endtry",
    "try | throw 'a' | catch | call add(g:log, luaeval('{pcall(vim.api.nvim_call_function, \"Many\", {})}')) | LOG | endtry",
    "try | throw 'a' | catch | call add(g:log, luaeval('{pcall(vim.fn.Throws, \"fn\")}')) | LOG | endtry",
    "try | throw 'a' | finally | call add(g:log, luaeval('{pcall(vim.api.nvim_command, \"throw 3\")}')) | endtry",
    "new wiped.txt | setlocal bufhidden=wipe | try | throw 'a' | catch | silent! close | LOG | endtry | LOG",
    "new wiped.txt | setlocal bufhidden=wipe | try | close | catch | LOG | endtry",
]


# Each case is typed, with a command after it that looks at the result. An interrupt throws that
# command away; then the timer does it, which runs only when no typed key is left.
DRIVER = r"""
local cases = vim.json.decode(io.open('cases.json'):read('a'))
local out, at = io.open('out.json', 'w'), 0
vim.g.started = 0
function Step()
  if vim.g.started ~= at then return end
  if at > 0 then
    local messages = vim.fn.execute('messages')
    out:write(vim.json.encode({ vim.g.log, vim.v.errmsg, vim.v.exception, messages }), '\n')
    out:flush()
  end
  at = at + 1
  if not cases[at] then out:close() vim.cmd('qall!') return end
  vim.g.log, vim.v.errmsg = {}, ''
  vim.cmd('messages clear')
  vim.api.nvim_input(':let g:started = ' .. at .. '\r:' .. cases[at]:gsub('<', '<lt>') .. '\r:lua Step()\r')
end
vim.uv.new_timer():start(1, 1, vim.schedule_wrap(Step))
"""


def run(binary: str, part: int) -> list[str]:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        setup, made = cases(home)
        made = made[part::PARTS]
        (home / "setup.vim").write_text("\n".join(setup) + "\nset lines=60 cmdheight=40 | luafile driver.lua\n")
        (home / "driver.lua").write_text(DRIVER)
        (home / "cases.json").write_text(json.dumps(made))
        command = [binary, "--clean", "-n", "-i", "NONE", "--headless", "--cmd", "set nomore messagesopt=wait:0,history:500",
                   "-S", "setup.vim"]
        done = subprocess.run(command, cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=280)
        got = (home / "out.json").read_text().replace(str(home), "HOME").splitlines()
        assert len(got) == len(made), f"{binary}: stopped after {len(got)}: {made[len(got) - 1:][:2]}\n{done.stderr[-500:]}"
        return got


def main() -> None:
    binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve())
    with tempfile.TemporaryDirectory() as tmp:
        _, made = cases(Path(tmp))
    with ThreadPoolExecutor(2 * PARTS) as pool:
        jobs = [[pool.submit(run, editor, part) for part in range(PARTS)] for editor in (str(oracle_path()), binary)]
        want, got = ([job.result() for job in editor] for editor in jobs)
    bad = [f"{case}\n  nvim {a}\n  got  {b}" for part in range(PARTS)
           for case, a, b in zip(made[part::PARTS], want[part], got[part], strict=True) if a != b]
    assert not bad, f"{len(bad)} of {len(made)} cases differ:\n" + "\n".join(bad[:8])
    print(f"silent_try_function_parity: ok ({len(made)} cases match nvim 0.12.6)")


if __name__ == "__main__":
    main()
