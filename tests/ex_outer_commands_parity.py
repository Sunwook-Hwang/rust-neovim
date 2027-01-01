#!/usr/bin/env python3
"""The Ex commands whose functions live above the command crate run the right function, as nvim does.

`OuterHandlers` in crates/command/src/command/handlers.rs names them and crates/core/src/outer_commands.rs
holds the function of each. All of these functions have one type, so the compiler does not notice two
that are swapped: every command and every alias of it runs here with the same arguments in both editors.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from _editor_env import ROOT, editor_env, pinned_nvim

# What each command does with arguments that mean something to it.
OWN = {
    "Abbreviate": ["{} foo bar", "{} foo", "{} <buffer> fob baz", "{} <expr> fo2 1+1"],
    "Abclear": ["iabbrev one two\n{}\niabbrev", "{} <buffer>"],
    "Changes": ["call setline(1, 'changed')\n{}"],
    "Clearjumps": ["normal! G\nnormal! gg\n{}\njumps"],
    "Delmarks": ["2mark a\n{} a\nmarks a", "2mark b\n{} b-a", "{}!", "{}! a", "{} a-", "{} ?"],
    "Display": ["let @a = 'text'\n{} a", "{} ab", "let @b = \"two\\nlines\"\n{} b"],
    "Doautoall": ["autocmd User Many let g:n += 1\n{} User Many", "{} Nope", "{} <nomodeline> User Many", "{} User None"],
    "Emenu": ["amenu Top.Item :let g:n += 1<CR>\n{} Top.Item", "{} Top", "{} Top.None", "{} n Top.Item"],
    "Finish": ["let g:n += 1\n{}\nlet g:n += 100"],
    "History": ["call histadd(':', 'one')\n{} :", "{} /", "{} all", "{} : -1", "{} : 1,2", "{} nope", "{} : x"],
    "Intro": [],
    "Jumps": ["normal! G\nnormal! gg\n{}"],
    "Loadkeymap": ["{}\na b\nc d"],
    "Loadview": ["{} 1", "{} 1 2"],
    "Lua": ["{} print(1 + 1)", "{} =1 + 1", "{} error('no')", "{} x =", "{} << E\nprint(3)\nE", "1,2{}", "2{} print(4)"],
    "Luado": ["{} return line .. linenr", "1,2{} return 'x'", "{} return +", "{} error('no')", "9{} return 'x'"],
    "Luafile": ["call writefile(['print(5)'], 'five.lua')\n{} five.lua", "{} none.lua", "call writefile(['x ='], 'bad.lua')\n{} bad.lua"],
    "Map": ["{} gz zz", "{} gz", "{} <buffer> gz yy", "{} <expr> <silent> gy 1+1", "{} <unique> gz z", "{}! gz zz"],
    "Mapclear": ["nmap gz zz\n{}\nmap gz", "{} <buffer>", "{}!\nmap! gz"],
    "Marks": ["2mark c\n{} c", "{} cd", "{} Z"],
    "Match": ["{} Error /two/", "2{} Error /two/", "3{} none", "{} none", "{} Nope /two/", "{} Error two", "{} Error /two", "4{} Error /a/"],
    "Menu": ["{} Top.Other x", "{} Top.Other", "{} 10.20 A.B x", "{} <silent> C.D y", "{} disable Top.Other", "{}! Top.Other"],
    "Menutranslate": ["{} File Datei", "{} clear", "{} File"],
    "Mkrc": ["{} out.vim\nlet g:n += filereadable('out.vim')\ncall delete('out.vim')", "call writefile([], 'is.vim')\n{} is.vim", "{}! is.vim"],
    "Options": ["{}\nlet g:name = bufname()\nclose"],
    "Ownsyntax": ["{} vim\nlet g:name = w:current_syntax", "{} off"],
    "Packadd": ["{} matchit\nlet g:n += exists('g:loaded_matchit')", "{} none", "{}! none"],
    "Packloadall": ["{}!"],
    "Retab": ["call setline(1, \"\\ta\")\n{}", "{} 4", "{}! 3", "{} 0", "{} -1", "{} 4,x"],
    "Runtime": ["{} none.vim", "{}! none.vim", "{} START none.vim", "{} syntax/hitest.none"],
    "Scriptencoding": ["{} utf-8", "{} latin1", "{} nope"],
    "Scriptnames": ["{} 9999"],
    "Set": ["{} ts=3\nlet g:n += &ts", "{} ts?", "{} nope", "{} ts=x", "{} invlist list?", "{} ts& ts?"],
    "Sign": ["{} define One text=>>", "{} list", "{} place 1 line=1 name=One", "{} unplace *", "{} undefine One", "{} jump 1", "{} place 1 line=1 name=No"],
    "Source": ["call writefile(['let g:n += 1'], 's.vim')\n{} s.vim", "{} none.vim", "2{}", "{}! s.vim"],
    "Syntax": ["{} keyword One two\n{} list One", "{} clear One", "{} match Two /x", "{} case", "{} sync", "{} iskeyword", "{} on", "{} off"],
    "Syntime": ["{} on\n{} report", "{} clear", "{} off"],
    "Trust": ["{} ++deny s.vim", "{} ++remove s.vim", "{} ++nope", "{} ++allow s.vim"],
    "Unmap": ["nmap gz zz\nmap! gz zz\n{} gz", "{} none", "{} <buffer> gz", "{}! gz"],
    "Version": [],
}
# Every command also runs with these.
COMMON = ["{}", "{}!", "{} x", "{} x y", "1{}", "1,2{} x", "9{}", "{} | let g:n += 1", "silent! {} x | let g:n += 1", '{} " c']

LUA = r"""
local fn, api = vim.fn, vim.api
vim.o.more, vim.o.swapfile = false, false
local out = {}
for _, text in ipairs(vim.json.decode(io.open('cases.json'):read('a'))) do
  vim.cmd 'silent! %bwipeout!'
  vim.cmd 'silent! only!'
  api.nvim_buf_set_lines(0, 0, -1, true, { 'one', 'two', 'three' })
  vim.g.n, vim.g.name = 0, ''
  vim.cmd 'messages clear'
  fn.writefile(vim.split(text, '\n'), 'case.vim', 'S')
  api.nvim_feedkeys('\r', 'n', false) -- for :intro, which waits for a key
  local ok, got = pcall(api.nvim_exec2, 'source case.vim', { output = true })
  while fn.getchar(0) ~= 0 do end
  local signs, menus = fn.sign_getdefined(), fn.menu_get('')
  out[#out + 1] = {
    text, ok, ok and got.output or tostring(got), fn.execute 'messages', vim.g.n, vim.g.name,
    api.nvim_buf_get_lines(0, 0, 20, false), fn.winnr '$', fn.bufname(), fn.getcurpos(), fn.getmatches(),
    { #fn.maplist(), #fn.maplist(true), #signs, #menus }, fn.getmarklist(api.nvim_get_current_buf()),
  }
end
io.open('out.json', 'w'):write(vim.json.encode(out))
vim.cmd 'qa!'
"""


def cases() -> list[str]:
    """The lines to run: every name of the commands of `OuterHandlers`, from the table both are made of."""
    handlers = (ROOT / "crates/command/src/command/handlers.rs").read_text(encoding="utf-8")
    outer = re.findall(r"^    pub (?:r#)?(\w+): ", re.search(r"pub struct OuterHandlers \{\n(.*?)\n\}", handlers, re.S)[1], re.M)
    outer = [name.capitalize() for name in outer]
    if set(outer) != set(OWN):
        raise SystemExit(f"FAIL ex_outer_commands_parity: OuterHandlers and the cases differ: {set(outer) ^ set(OWN)}")
    names: dict[str, list[str]] = {}
    spec = (ROOT / "spec/ex_cmds.lua").read_text(encoding="utf-8")
    for name, function in re.findall(r"command\s*=\s*'([^']+)'.*?func\s*=\s*'ex_([^']+)'", spec, re.S):
        names.setdefault(function.capitalize(), []).append(name)
    # What the command that ran before left behind is part of the comparison: the order is fixed.
    # An alias differs from the first name in its table entry only, so it runs without most of COMMON.
    return [
        form.replace("{}", name)
        for command in outer
        for i, name in enumerate(names[command])
        for form in OWN[command] + (COMMON[:3] if i else COMMON)
    ]


def run(binary: Path, home: Path, lines: list[str]) -> list:
    # Both editors run in one directory, because a Lua traceback cuts long paths, and with one runtime,
    # because an installed one holds generated files that the repository's has not.
    shutil.rmtree(home, ignore_errors=True)
    home.mkdir()
    (home / "cases.json").write_text(json.dumps(lines), encoding="utf-8")
    (home / "t.lua").write_text(LUA, encoding="utf-8")
    done = subprocess.run(
        [str(binary), "--clean", "-n", "--headless", "-S", "t.lua", "-c", "cquit"],
        env=editor_env(binary, home, VIMRUNTIME=str(ROOT / "runtime")), cwd=home,
        stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=150,
    )
    out = home / "out.json"
    if done.returncode or not out.exists():
        raise SystemExit(f"FAIL {binary} ended with {done.returncode}: {done.stderr[-1500:]}")
    text = out.read_text(encoding="utf-8").replace("\\/", "/")
    for path, name in ((home, "<home>"), (binary.parent.parent / "lib/nvim", "<lib>")):
        text = text.replace(str(path), name)
    # The line of `:version` that names rust-neovim, and the command in its last line.
    text = re.sub(r"RVIM [^\\n]+ \(rust-neovim\)\\n", "", text)
    text = text.replace('Run \\"rvim -V1 -v\\"', 'Run \\"nvim -V1 -v\\"')
    # The number of a Lua function, the address of a C one and the build of LuaJIT.
    return json.loads(re.sub(r"<Lua \d+: |at 0x[0-9a-f]+|LuaJIT 2\.1\.\d+", "<Lua>", text))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    binary = parser.parse_args().binary.resolve()
    lines = cases()
    with tempfile.TemporaryDirectory(prefix="outer-commands-") as name:
        work = Path(name).resolve() / "home"
        got, want = run(binary, work, lines), run(pinned_nvim(), work, lines)
    failures = [f"{g}\n  nvim: {w}" for g, w in zip(got, want, strict=True) if g != w]
    if failures:
        raise SystemExit("FAIL ex_outer_commands_parity\n" + "\n".join(failures[:12]) + f"\n{len(failures)} failures")
    print(f"PASS ex_outer_commands_parity ({len(OWN)} commands, {len(lines)} lines)")


if __name__ == "__main__":
    main()
