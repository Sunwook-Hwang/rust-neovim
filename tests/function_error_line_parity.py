#!/usr/bin/env python3
"""The call stack of an uncaught error names the line of the function it left from, as in nvim (#583).

An exception that passes a `:finally` is thrown again at `:endtry`; a function run from its compiled
form reported the last line with a statement in it instead. Each body below raises an error in one
place of a block structure and nothing catches it; the messages (call stack, line, text) must be the
ones of nvim.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

RAISE = ["call Undefined()", "throw 'x'", "let x = undefined", "return undefined", "echoerr 'e'"]
# What the function does around the error; %s is the raising line.
BODIES = {
    "plain": ["let g:n = 1", "%s", "let g:n = 2"],
    "empty finally": ["try", "%s", "finally", "endtry"],
    "finally": ["try", "%s", "finally", "let g:n = 1", "endtry"],
    "finally, tail": ["try", "%s", "finally", "let g:n = 1", "let g:n = 2", "endtry", "let g:n = 3"],
    "blank lines": ["try", "", "%s", "finally", "", '" comment', "", "endtry", ""],
    "in if": ["if 1", "try", "%s", "finally", "let g:n = 1", "endtry", "endif"],
    "if in finally": ["try", "%s", "finally", "if 1", "let g:n = 1", "endif", "endtry"],
    "in while": ["while 1", "try", "%s", "finally", "let g:n = 1", "endtry", "endwhile"],
    "while in finally": ["let i = 0", "try", "%s", "finally", "while i < 3", "let i += 1", "endwhile", "endtry"],
    "nested": ["try", "try", "%s", "finally", "let g:n = 1", "endtry", "finally", "let g:n = 2", "endtry"],
    "nested empty": ["try", "try", "%s", "finally", "endtry", "finally", "endtry", "let g:n = 1"],
    "error in finally": ["try", "let g:n = 1", "finally", "%s", "endtry"],
    "both": ["try", "%s", "finally", "%s", "endtry"],
    "called": ["try", "call Inner()", "finally", "let g:n = 1", "endtry"],
    "for loop": ["for i in [1]", "try", "%s", "finally", "let g:n = 1", "endtry", "endfor"],
    "catch other": ["try", "%s", "catch /never/", "let g:n = 1", "finally", "let g:n = 2", "endtry"],
    "bars": ["try | %s", "finally | let g:n = 1", "endtry"],
    "condition": ["try", "if undefined", "let g:n = 1", "endif", "finally", "let g:n = 2", "endtry"],
    "loop condition": ["try", "while undefined", "let g:n = 1", "endwhile", "finally", "endtry"],
}
FLAGS = ["", "abort"]

SCRIPT = r"""
vim.cmd([[
set nomore lines=60 cmdheight=40
func Inner()
  try
    call Undefined()
  finally
    let g:n = 5
  endtry
endfunc
func Caught()
  try
    call call(g:f, [])
  catch /.*/
    return [v:exception, v:throwpoint]
  endtry
  return []
endfunc
]])
local cases, out = vim.json.decode(io.open('cases.json'):read('*a')), {}
local function step(i)
  local case = cases[i]
  if not case then
    vim.fn.writefile(out, 'out')
    return vim.cmd('qa!')
  end
  local name, raise, flags, lines = unpack(case)
  -- A name of its own: a message leaves out the call stack when it is the one of the message before.
  vim.g.f = 'F' .. i
  vim.api.nvim_exec2('func ' .. vim.g.f .. '(...) ' .. flags .. '\n' .. table.concat(lines, '\n') .. '\nendfunc', {})
  vim.cmd('messages clear | let g:n = 0')
  local _, thrown = pcall(vim.fn.Caught)
  -- Uncaught: called from the main loop, where the error becomes a message.
  vim.fn.timer_start(0, vim.g.f)
  vim.defer_fn(function()
    out[#out + 1] = vim.json.encode({ name, raise, flags, vim.g.n, thrown, vim.fn.execute('messages') })
    step(i + 1)
  end, 1)
end
step(1)
"""


def run(binary: str) -> list[str]:
    cases = [
        [name, line, flags, [text.replace("%s", line) for text in body]]
        for name, body in BODIES.items() for line in RAISE for flags in FLAGS
    ]  # fmt: skip
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        (home / "cases.json").write_text(json.dumps(cases))
        (home / "s.lua").write_text(SCRIPT)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "s.lua"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=20,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        return out.read_text().replace(str(home), "<home>").splitlines()


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    want, got = run(str(oracle_path())), run(rvim)
    assert len(got) == len(want), f"{len(got)} rows, nvim has {len(want)}"
    bad = [(ours, theirs) for ours, theirs in zip(got, want) if ours != theirs]
    for ours, theirs in bad[:10]:
        print(f"FAIL\n  rvim {ours}\n  nvim {theirs}")
    print(f"lines of uncaught errors: {len(want)} rows, {len(bad)} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
