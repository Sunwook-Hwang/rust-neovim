#!/usr/bin/env python3
"""The arguments of the command line do what they do in nvim 0.12.6.

Each case starts an editor of its own; the script at its end writes v:argv, v:argf, the options and the
buffers that the arguments set. Wrong arguments are compared by exit status and the text on stderr.

argv: rvim [nvim]
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, oracle_path, same_directory

SCRIPT = r"""
local function names()
  return vim.tbl_map(function(b) return vim.fn.fnamemodify(b.name, ':t') end, vim.fn.getbufinfo({ buflisted = 1 }))
end
local r = {
  argv = vim.list_slice(vim.v.argv, 2),
  argf = vim.tbl_map(function(n) return vim.fn.fnamemodify(n, ':t') end, vim.v.argf),
  swap = vim.v.swapcommand,
  lock = { pcall(vim.cmd, 'call add(v:argf, 1)') },
  lock_item = { pcall(vim.cmd, 'let v:argv[0] = 1') },
  seen = vim.g.seen, buffers = names(), tabs = vim.fn.tabpagenr('$'), windows = vim.fn.winnr('$'),
  layout = vim.fn.winlayout()[1],
  options = vim.fn.execute('set readonly? modifiable? write? updatecount? binary? diff? loadplugins? shadafile?')
    .. vim.fn.execute('set verbose? window? arabic? keymap? errorfile?'),
  line = vim.fn.line('.'), servername = vim.v.servername:match('named$'), args = _G.arg,
}
local f = assert(io.open(vim.env.OUT, 'wb'))
f:write(vim.inspect(r))
f:close()
vim.cmd('qa!')
"""
PRE = "let g:seen = get(g:, 'seen', []) + ['pre']"
SEE = "let g:seen = get(g:, 'seen', []) + ['c']"
GOOD = [
    [], ["a"], ["a", "b", "c"], ["-o", "a", "b"], ["-O2", "a", "b", "c"], ["-p", "a", "b"], ["-d", "a", "b"], ["-R", "a"],
    ["-M", "a"], ["-m", "a"], ["-n", "a"], ["-b", "a"], ["-A", "a"], ["-H", "a"], ["-nR", "a"], ["+", "a"], ["+2", "a"],
    ["+/two", "a"], ["--cmd", PRE, "--cmd", PRE, "-c", SEE, "+" + SEE], ["-c" + SEE, "a"], ["-V3log", "a"], ["-w12", "a"],
    ["-w", "12", "a"], ["-u", "rc.vim", "a"], ["-u", "NONE"], ["-u", "NORC"], ["--clean"], ["--noplugin"], ["--literal", "*"],
    ["--", "-a"], ["-S", "s.vim"], ["-q", "errors"], ["-t", "tagged"], ["-s", "keys", "a"], ["--listen", "./named"],
    ["-f", "a"], ["-X", "a"], ["-U", "x", "a"], ["-N", "a"], ["-W", "typed", "a"], ["-d", "a", "dir"], ["b", "-R"],
]  # fmt: skip
BAD = [
    ["-c"], ["-u"], ["--cmd"], ["--listen"], ["--nothing"], ["-y"], ["-ux"], ["-t", "a", "-q", "b"], ["-q", "errors", "a"],
    ["-t", "tagged", "-"], ["-c", "a"] * 11, ["+a"] * 11, ["--cmd", "a"] * 11, ["-S", "s.vim"] * 11, ["-s", "keys", "-s", "keys"],
    ["-w", "x", "-W", "y"], ["-s", "none"], ["--embed", "-es"], ["-ll"], ["-l"], ["-l", "script.lua", "x", "-y"],
    ["-ll", "script.lua", "x"], ["-Es", "+echo 1", "+q"], ["-es", "+q"], ["--server"],
    ["--remote-expr", "1"], ["--startuptime", "times", "+q"], ["--startuptime", "no/times", "+q"],
]  # fmt: skip
# Which option the messages about a path without plugins name.
PATHS = [["-V2", "-u", "paths.vim", "+q"], ["-V2", "-u", "packs.vim", "+q"]]
FILES = {
    "a": "one\ntwo\n", "b": "", "c": "", "dir/a": "", "s.vim": "let g:seen = ['s']", "rc.vim": "let g:seen = ['rc']",
    "keys": "j", "errors": "a:2:1: wrong\n", "tags": "tagged\ta\t2\n", "t.lua": SCRIPT,
    "script.lua": "print(#arg, arg[0], arg[1], ...)", "paths.vim": "set runtimepath=dir packpath=dir",
    "packs.vim": "set runtimepath=dir packpath=dir\npackloadall",
}  # fmt: skip


def one(binary: str, arguments: list[str], good: bool) -> str:
    with same_directory() as home:
        for name, text in FILES.items():
            (home / name).parent.mkdir(exist_ok=True)
            (home / name).write_text(text, encoding="utf-8")
        first = ["--headless", "-i", "NONE"]
        if good:
            first += ["--cmd", "autocmd VimEnter * ++nested luafile t.lua"]
        done = subprocess.run(
            [binary, *first, *arguments], cwd=home, env=editor_env(binary, home, OUT=str(home / "out")),
            stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=30,
        )  # fmt: skip
        out, times = home / "out", home / "times"
        # The steps behind "event init" have other names in rvim.
        lines = times.read_text(encoding="utf-8").split("\n")[:8] if times.exists() else []
        said = done.stderr.replace(Path(binary).name, "nvim").replace("rvim", "nvim")
        if arguments in PATHS:
            return str([line for line in said.splitlines() if "not found in '" in line])
        got = out.read_text(encoding="utf-8") if out.exists() else ""
        return f"{done.returncode} {said!r} {done.stdout!r} {[line.split(': ', 1)[-1] for line in lines]} {got}"


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    wrong = 0
    for good, cases in ((True, GOOD), (False, BAD), (False, PATHS)):
        for arguments in cases:
            ours, theirs = one(rvim, arguments, good), one(str(oracle_path()), arguments, good)
            if ours != theirs:
                wrong += 1
                print(f"FAIL {arguments}\n  rvim {ours}\n  nvim {theirs}")
    print(f"command line arguments: {len(GOOD) + len(BAD) + len(PATHS)} cases, {wrong} differ")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
