#!/usr/bin/env python3
"""A change by --cmd, before the file is read, does what it does in nvim 0.12.6.

The buffer has no lines yet and shows an empty one, with the cursor in line 0. The first change reads the
file, and puts what it made of the empty line in place of the first line of the file. The text, the
cursor, the state of undo and what undo and redo give then must be the same, for typed text, registers,
line commands and the API. nvim ends when nvim_put() puts a block, or lines before the cursor: rvim puts
them at line 1.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

TYPED = r"""iab Aab Iab oab Oab Rab gRab x X dd yyp yyP D C\<Esc> Sab cwab J gJ rx grx ~ >> gqq gUU 3iab\<Esc>
3oab\<Esc> ia\<CR>b i\<Tab> ia\<BS>\<BS> Rab\<BS>\<BS> ia\<C-w> ia\<C-u> i\<C-t> i\<C-d> \<C-a> vd Vd vcab Vr-
\<C-v>Iab\<Esc> \<C-v>Aab\<Esc> \<C-v>d iab\<Esc>u iab\<Esc>uu iab\<Esc>. iab\<Esc>yyp xu ddu G U gi
a\<C-v>u00e9 i\<C-r>=1\<CR> i\<C-k>a: dG dw i\<Del> i\<C-e> i\<Up>x i\<Down>x 0ix $ax""".split()
COMMANDS = r"""call setline(1, "ab")
call setline(1, ["a", "b", "c"])
call append(0, "ab")
call append("$", "ab")
call deletebufline("", 1)
1d
s/^/x/
s/one/x/
%s/o/x/
g/o/s//x/
m0
t.
t0
co 1
1,1t0
j
>
sort
r!echo x
retab!
undo
earlier 1
left 2
center
call feedkeys("iab\<Esc>", "xt")
call cursor(2, 1) | exe "normal! iab"
let g:c = 1 | exe "normal! iab"
undojoin | exe "normal! iab"
let &ul = -1 | exe "normal! iab"
let &ul = 0 | exe "normal! iab"
new | exe "normal! iab"
enew | exe "normal! iab"
setlocal noma | exe "normal! iab"
0read f.txt
set tw=3 | exe "normal! ia b c d"
set ve=all | exe "normal! 5|iab"
set noswapfile | exe "normal! iab"
set ff=dos | exe "normal! iab"
lua vim.api.nvim_put({"x"}, "l", true, false)
lua vim.api.nvim_put({"x"}, "c", false, false)
lua vim.api.nvim_put({"x"}, "c", true, true)
lua vim.api.nvim_put({"x", "y"}, "l", true, true)
lua vim.api.nvim_put({"x", "y"}, "c", false, true)
lua vim.api.nvim_put({"x"}, "", false, false)
lua vim.api.nvim_paste("x\ny", true, -1)
lua vim.api.nvim_paste("x", true, -1)
lua vim.api.nvim_input("iab<Esc>")
lua vim.api.nvim_feedkeys("iab", "xt", false)
lua vim.api.nvim_buf_set_lines(0, 0, -1, false, {"a"})
lua vim.api.nvim_buf_set_lines(0, 0, 0, false, {"a"})
lua vim.api.nvim_buf_set_text(0, 0, 0, 0, 0, {"a"})
lua vim.api.nvim_set_current_line("a")
lua vim.api.nvim_del_current_line()""".split("\n")
# What rvim gives where nvim ends: the lines and the line of the cursor. -c starts in line 0 again when the
# cursor is in line 1, so that a search finds that one; so AFTER sees 0 there, and a put by -c ends nvim too.
NVIM_ENDS = {
    'lua vim.api.nvim_put({"x"}, "l", false, false)': (["x", "one", "two"], 0),
    'lua vim.api.nvim_put({"x", "y"}, "l", false, true)': (["x", "y", "one", "two"], 3),
    'lua vim.api.nvim_put({"x"}, "b3", false, false)': (["x", "two"], 0),
    'lua vim.api.nvim_put({"x"}, "b", true, true)': (["x", "two"], 0),
}
AFTER = """lua local function lines() return vim.api.nvim_buf_get_lines(0, 0, -1, false) end
local t = vim.fn.undotree()
local o = { lines(), vim.fn.getcurpos(), vim.bo.modified, vim.v.errmsg, t.seq_last, t.seq_cur, vim.fn.winnr('$') }
for _, c in ipairs({ 'undo', 'undo', 'redo' }) do vim.cmd('silent! ' .. c) o[#o + 1] = lines() end
vim.fn.writefile({ vim.json.encode(o) }, 'out')"""


def answer(binary: str, directory: Path, commands: list[str], name: str, when: str = "--cmd") -> list | str:
    directory.mkdir(exist_ok=True)
    (directory / "f.txt").write_text("one\ntwo\n")
    out = directory / "out"
    out.unlink(missing_ok=True)
    early = [word for command in commands for word in (when, command)]
    done = subprocess.run([binary, "--clean", "--headless", "-n", "-i", "NONE", *early,
                           "-c", AFTER.replace("\n", " "), "-c", "qa!", name],
                          cwd=directory, env=editor_env(binary, directory), stdin=subprocess.DEVNULL,
                          capture_output=True, text=True, errors="replace", timeout=30, check=False)
    if not out.exists():
        return f"exit {done.returncode}: {done.stderr[-300:]}"
    return [*json.loads(out.read_text()), done.stderr.replace(str(directory), "")]


def main() -> int:
    rvim, nvim = str(Path(sys.argv[1]).resolve()), str(oracle_path())
    cases = [([f'exe "normal! {keys}"'], "f.txt") for keys in TYPED] + [([command], "f.txt") for command in COMMANDS]
    for kind, text in (("c", "reg"), ("l", "reg"), ("b", "reg"), ("c", r"r1\nr2")):
        fill = f'let @_ = "" | call setreg("a", "{text}", "{kind}")'
        cases += [([f'{fill} | exe "normal! {keys}"'], "f.txt")
                  for keys in ('\\"ap', '\\"aP', '\\"agP', '3\\"aP', '\\"a]p', r"i\<C-r>a")]
        cases += [([f"{fill} | put a"], "f.txt"), ([f"{fill} | 0put a"], "f.txt"), ([fill, 'normal! "aP'], "f.txt")]
    cases += [(commands, "new.txt") for commands, _ in cases[::9]]
    wrong = []
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory).resolve()
        for commands, name in cases:
            theirs, ours = answer(nvim, root / "nvim", commands, name), answer(rvim, root / "rvim", commands, name)
            if theirs != ours or isinstance(theirs, str):
                wrong.append((commands, name, theirs, ours))
        for command, (lines, line) in NVIM_ENDS.items():
            ours = answer(rvim, root / "rvim", [command], "f.txt")
            if isinstance(ours, str) or (ours[0], ours[1][1]) != (lines, line):
                wrong.append(([command], "f.txt", (lines, line), ours))
            if isinstance(ours := answer(rvim, root / "rvim", [command], "f.txt", "-c"), str):
                wrong.append(([command], "-c", "text", ours))
    for commands, name, theirs, ours in wrong[:6]:
        print(f"{commands} {name}\n  nvim {str(theirs)[:300]}\n  rvim {str(ours)[:300]}")
    if wrong:
        print(f"FAIL: {len(wrong)} of {len(cases) + len(NVIM_ENDS)} early changes differ")
        return 1
    print(f"PASS: {len(cases)} changes before the file is read, and {len(NVIM_ENDS)} at which nvim ends")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
