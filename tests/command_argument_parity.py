#!/usr/bin/env python3
"""The parts of an Ex command (range, modifiers, bang, ++opt, +cmd, argument, next command) as in nvim.

One record holds what the parser found in a command line, and every command reads its parts from there.
Each probe below is one command line that runs in both editors: what it logs, its messages, its errors
with their exact texts, the lines of the buffer and the cursor must be the same.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

# User commands that log every part they were given.
PARTS = "<q-args>, [<f-args>], <q-mods>, <q-bang>, <q-reg>, <line1>, <line2>, <range>, <count>"
SETUP = f"""
func! Log(...)
  let g:log += [copy(a:000)]
endfunc
command -nargs=* -bang -range -register Star call Log({PARTS})
command -nargs=? -bang -range=% Opt call Log({PARTS})
command -nargs=1 -bang -count=7 One call Log({PARTS})
command -nargs=+ -bang -bar -count Plus call Log({PARTS})
command -nargs=0 -bang -bar -range=3 Zero call Log({PARTS})
command -nargs=* -bar -range -addr=buffers Bufs call Log({PARTS})
command -nargs=* -bar -range=% -addr=tabs Tabs call Log({PARTS})
command -nargs=* Raw call Log('<args>', '<lt>args>', "<mods>")
command -nargs=* -complete=file File call Log(<q-args>, [<f-args>])
command -nargs=* Nest execute 'Star' <q-args> | call Log('nested')
command -nargs=* -bang -range LuaStar lua Parts(<q-args>, <f-args>)
nnoremap Q :call Log('Q')<CR>
"""
LUA = """
function _G.Parts(...) vim.fn.Log({ ... }) end
vim.api.nvim_create_user_command('Api', function(o)
  vim.fn.Log(o.args, o.fargs, o.bang, o.line1, o.line2, o.range, o.count, o.reg, o.mods, o.nargs, o.name)
end, { nargs = '*', bang = true, range = true, register = true })
vim.api.nvim_create_user_command('ApiBar', function(o)
  vim.fn.Log(o.args, o.fargs, o.bang, o.line1, o.line2, o.range, o.count, o.smods)
end, { nargs = '?', bang = true, count = 2, bar = true })
"""

ARGUMENTS = [
    "", " ", "a", "  a  b  ", "a\\ b", "a\\\\ b", "a\\", "a\\\\", "\\", "a|b", "a\\|b", "a | call Log(2)", '"c', 'a "c', 'a \\"c',
    "é ü", "日本 語", "e\u0301 x", "a\tb", "\\\ta", "'q'", '"a" b', "<args>", "<q-args> <lt>", "x" * 5000, "x " * 2500, "é" * 1700,
    "a\\ \\ b c\\", "\x16|a", "\x01b", "x y", '"', "#", "%", "+a", "++ff=dos a", "!", "=", "5", "@a",
]  # fmt: skip
ONE_LINERS = [
    # `|` and `"` by the flags of the command
    "let g:x = 1 | call Log(g:x)", 'let g:x = "a|b" | call Log(g:x)', "let g:x = 'a\"b' \" c | call Log(1)", "echo 'a|b' | echo 'c' \" d",
    "normal! x|call Log(1)", "normal! ix\"y|z", "set nowrap | call Log(&wrap) \" c", "set tw=5\"c", "set fo=a\\|b", "syntax on | call Log(1)",
    "map ,a b|c", "map ,a b\\|c|call Log(maparg(',a'))", "map ,a x \" y", "execute 'call Log(maparg(\",a\"))'", "abbreviate zz a|call Log(1)", "autocmd User A call Log(1)|call Log(2)",
    "doautocmd User A | call Log(3)", "global/a/call Log(1)|call Log(2)", "global/a/s/a/b/|s/b/c/", "bufdo call Log(1)|call Log(2)", "s/a/x\\|y/|call Log(getline('.'))", "s/a/\"/ \" c",
    "s/a\\|b/&&/g|call Log(1)", "/b/|call Log(line('.'))", "sign list | call Log(1)", "undo | call Log(1)", "redir => g:r | echo 1 | redir END | call Log(g:r)", "lua vim.fn.Log('a|b') -- c",
    "lua vim.fn.Log(1) | call Log(2)", "!echo a \\| cat", "delete | call Log(1)", "delete x | call Log(@x)", 'delete x "c', "marks a|call Log(1)", "2|3", "2|call Log(line('.'))", "|", "||", ":::", ": | call Log(1)", '"only', '2"c', "call Log(1) \" c",
    "call Log(1) x", "echo 1 x", "echo", "execute", "execute 'call Log(1)' '| call Log(2)'", "execute 'execute \"execute ''call Log(1)''\"'", "execute 'Star a|b'", "execute 'Plus a|call Log(5)'",
    "execute \"call Log(1)\\ncall Log(2)\"", "execute \"Star a\\nb\"", "execute 'normal! ix|y' | call Log(getline('.'))", "execute 'echo ''a' ", "execute 'let g:x = [' ", "execute repeat('execute ', 30) .. string('call Log(1)')", "for i in [1,2] | call Log(i) | endfor", "if 1 | call Log(1) | else | call Log(2) | endif",
    "if 0 | Star a|b | endif", "if 0 | call Log(1) | endif | call Log(2)", "try | throw 'x|y' | catch /x|/ | call Log(v:exception) | endtry", "try | Star | finally | call Log(2) | endtry",
    # ++opt and +cmd
    "edit ++ff=dos f1 | call Log(&ff, expand('%:t'))", "edit ++fileformat=mac f1", "edit ++ff=nope f1", "edit ++enc=latin1 f1 | call Log(&fenc)", "edit ++enc= f1", "edit ++bad=? f1", "edit ++bad=drop f1", "edit ++bad=keep f1",
    "edit ++bad=xx f1", "edit ++nope f1", "edit ++bin f1 | call Log(&bin)", "edit ++nobin f1 | call Log(&bin)", "edit ++binary ++ff=unix ++edit f1", "edit ++edit f1", "read ++edit f1 | call Log(line('$'))", "edit ++p f1", "write ++p sub/dir/f", "write! ++ff=dos f3 | call Log(readblob('f3'))",
    "write! ++enc=utf-16le f3 | call Log(readblob('f3'))", "write! ++bin f3", "edit ++ff f1", "edit ++ff=dos", "edit ++ f1", "edit +2 f1 | call Log(line('.'))", "edit + f1 | call Log(line('.'))", "edit +/two f1 | call Log(line('.'))", "edit +/no\\ such f1", "edit +call\\ Log(1) f1", "edit +call\\ Log(1)|call\\ Log(2) f1",
    "edit +call\\ Log('a\\\\ b') f1", "edit +set\\ nu ++ff=dos f1", "edit ++ff=dos +2 f1 | call Log(line('.'), &ff)", "split +2 f1 | call Log(line('.'), winnr('$'))", "new +2", "tabedit +2 f1 | call Log(tabpagenr())", "vsplit ++ff=dos f1 | call Log(&ff)", "sview +2 f1|call Log(&ro)", "edit +2", "buffer +2 1 | call Log(line('.'))", "sbuffer +call\\ Log(3) 1",
    "args ++ff=dos f1 f2 | call Log(argv(), &ff)", "next +2 f1 f2 | call Log(argv(), line('.'))", "argadd f2 | call Log(argv())", "edit f1\\|x", "edit a\\ b | call Log(expand('%'))", "edit a b", "edit `='f' .. 1` | call Log(expand('%'))", "edit f* ", "edit nosuch*", "edit # ", "edit %x | call Log(expand('%:t'))", "edit \\%x | call Log(expand('%'))", "write \\#y", "read f1 | call Log(line('$'))", "read !echo a\\|b", "0read f1|call Log(getline(1))", "find f1 | call Log(1)", "find nosuch", "cd sub/none", "write !cat", "write!cat", "write", "write f1", "write >>f2 | call Log(readfile('f2'))", "write >> nosuch", "2,3write! f4 | call Log(readfile('f4'))", "wnext", "xit nosuch/f",
    # ranges and their errors
    "2,4Star", "4,2Star", "4,2delete", "silent 4,2Star", "silent! 4,2delete", "0Star", "99Star", "$Star", "%Star", "*Star", "'<,'>Star", "'aStar", "'a,'bdelete", "'!Star", "/two/Star", "?one?Star", "/nosuch/Star", "?nosuch?delete", "\\/Star", "\\?delete", "\\&Star", "\\xStar", ".,+2Star", "+Star", "++Star", "-Star", "2;+1Star", "2,,4Star", ",3Star", "3,Star", ";Star", "2,3,4,5Star", ".+1,$-1Star", "1+1-1+2Star", "2 3Star", "99999999999Star", "2147483647Star", "2147483648delete", "$+1delete", "0delete", "5,99delete", "1,2,99delete", "-9delete", "0Zero", "9Zero", "Zero", "Zero!", "Zero a", "Zero | call Log(1)", "Zero \" c", "Zero! | Zero", "3Raw", "3Zero 4",
    "One", "One a b", "5One a", "One 5", "One 5 a", "2,5One a", "0One a", "5Plus a", "Plus 5 a", "Plus", "Plus a | Plus b", "Plus a \" c", "Star x a", "Star \"x a", "2Star! x", "Star!", "Star!a", "Star!!", "3,4Star a", "Starx", "Sta a", "star", "Nosuch", "Nosuch! a", "2Nosuch", "%Bufs", "1Bufs", "9Bufs", "1,9Bufs", "$Bufs", ".Bufs", "Bufs 1", "%Tabs", "2Tabs", "+1Tabs", "$Tabs", "Opt a b", "Opt a\\ b", "2Opt", "delete 3", "2delete 2", "delete 0", "delete x 2", "delete -1", "delete a b", "yank 99", "2yank x 2 | call Log(getreg('x'))", "join 2", "join! | call Log(getline('.'))", "2join 9", "> | call Log(getline('.'))", ">>> 2|call Log(getline(1,2))", "3copy 1", "3move 99", "move", "copy x", "2,3move 2", "1,3move 2", "k", "ka | call Log(line(\"'a\"))", "mark", "mark ab", "2mark b | call Log(line(\"'b\"))", "buffer 99", "99buffer", "2buffer 1", "wincmd", "wincmd xy", "3wincmd w", "resize +", "undo 99", "later x", "earlier 5q", "sleep x", "tabnext 9", "9tabnext", "tabmove 9", "tabnext -9", "-tabnext", "+9tabnext", "cc 5", "copen x", "4#", "2=|call Log(1)", "= x", "&&", "~", "@", "@x", "*", "<", "2,3!sort", "!", "k1", "s", "s/", "s/a", "s/a/b/zz", "s/a/b/ 9", "s/a/b/0", "s/a/b/-1", "smagic/a/b", "sno/a/b/", "s#a#b#", "sa/b/c/", "g", "g/", "g//", "g/a", "g!/a/p", "v/a/p", "g/a/g/b/p", "global x", "2global!/a/",
    # nesting
    "global/a/normal! Ax", "g/a/normal! x|y", "g/a/execute 'normal! Az' | call Log(line('.'))", "g/a/Star x|y", "g/a/Plus x|call Log(7)", "g/a/delete|call Log(1)", "g/a/move 0", "g/a/t.", "g/a/silent! foo | call Log(1)", "g/nosuch/d", "g/a/undo", "silent! foo | call Log(1)", "silent! execute 'foo' | call Log(1)", "silent! throw 'x'", "silent Star a", "silent! Star a|b", "sil!Star", "silent!", "silent", "silent 2", "2silent", "2verbose Star", "verbose 3Star", "0verbose echo 1", "3,4silent delete", "vertical", "vertical belowright 3Star", "tab Star", "0tab Star", "2tab Star a", "$tab Star", "9tab Star", "-9tab Star", "keepalt keepjumps lockmarks noautocmd Star", "confirm browse hide Star", "horizontal topleft Star", "keepmarks keeppatterns sandbox Star", "unsilent botright aboveleft leftabove rightbelow Star", "noswapfile Star x", "filter /a/ Star", "filter! /a|b/ Star", "filter /a", "filter a Star", "filter", "silent silent! verbose 2 Star", "vert sil 3,4Star! x y", "Api", "Api! a b", "2,3Api x y", "silent! vertical 2Api a\\ b", "ApiBar a | call Log(1)", "5ApiBar", "ApiBar 5", "ApiBar a b", "keepalt tab ApiBar", "LuaStar", "LuaStar a\\ b c", "Raw", "Raw a'b", "vertical Raw a", "Nest a b", "Nest a|b", "File ~/x $HOME *", "File f\\ 1 %", "normal", "normal!", "normal! ", "normal Q", "normal! 2|x", "normal :call Log(1)\r", "2,3normal! Ax", "2,3normal! Ax|y", "normal! \x16|", "normal! :Star a|b\r", "execute \"normal! :Star a\\x16|b\\<CR>\"", "execute \"normal! ia\\<Esc>:call Log(line('.'))\\<CR>\"", "undojoin | Star", "command B", "command Star", "command -nargs=9 X y", "command -range -count X y", "command x y", "command X", "command! -nargs=* Y Star <args> | call Log(1)|Y 1 2", "command -nope X y", "command -bar", "command -addr=x X y", "command -complete=file X y", "command -count=x X y", "delcommand Nosuch", "delcommand", "comclear x", "delcommand Star | Star",
]  # fmt: skip
NAMES = ["Star", "2,3Star!", "Opt", "One", "Plus", "Raw", "File", "Nest", "Api", "ApiBar", "LuaStar", "verbose Star", "echo", "edit", "normal!", "let g:x ="]
PROBES = [f"{name} {argument}" for name in NAMES for argument in ARGUMENTS] + ONE_LINERS

RUNNER = r"""
vim.o.more, vim.o.lines, vim.o.columns, vim.o.cmdheight = false, 60, 200, 20
vim.cmd('source setup.vim')
vim.cmd('luafile setup.lua')
local setup = vim.o.eventignore
local out = {}
for i, probe in ipairs(vim.json.decode(io.open('probes'):read('*a'))) do
  vim.cmd('silent! tabonly! | silent! only! | silent! %argdelete')
  vim.cmd('silent! enew! | silent! source setup.vim | silent! luafile setup.lua')
  for _, b in ipairs(vim.api.nvim_list_bufs()) do
    if b ~= vim.api.nvim_get_current_buf() then vim.cmd('silent! bwipeout! ' .. b) end
  end
  vim.cmd('silent! mapclear | silent! abclear | silent! autocmd! User | set all& | set nomore shada= cmdheight=20 noswapfile fencs=utf-8')
  vim.cmd('nnoremap Q :call Log("Q")<CR>')
  vim.api.nvim_buf_set_lines(0, 0, -1, true, { 'one a', 'two b a', 'three', 'a four', 'five' })
  vim.api.nvim_win_set_cursor(0, { 2, 1 })
  for _, r in ipairs({ 'x', 'a', '"', '/' }) do vim.fn.setreg(r, '') end
  vim.g.log, vim.v.errmsg = {}, ''
  vim.cmd('messages clear')
  local ok, err = pcall(vim.api.nvim_exec2, probe, { output = true })
  local first = { ok, ok and err.output or tostring(err), vim.g.log }
  -- The same line typed, where an error does not throw.
  vim.g.log = {}
  local _, typed = pcall(vim.fn.execute, 'call feedkeys(":" .. ' .. vim.fn.string((probe:gsub('[%c]', '\22%0'))) .. ' .. "\\r", "xt")', 'silent!')
  out[i] = { probe:sub(1, 80), first, typed, vim.g.log, vim.v.errmsg, vim.api.nvim_buf_get_lines(0, 0, -1, true),
    vim.api.nvim_win_get_cursor(0), vim.fn.mode(1), vim.fn.execute('messages') }
end
vim.fn.writefile({ vim.json.encode(out) }, 'out', 'b')
vim.cmd('qa!')
"""


def run(binary: str, probes: list[str]) -> list:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve() / "w"
        (home / "sub").mkdir(parents=True)
        files = {"setup.vim": SETUP.replace("\ncommand ", "\ncommand! "), "setup.lua": LUA, "r.lua": RUNNER, "probes": json.dumps(probes), "f1": "f one\nf two\nf three\n", "f2": "second\n"}
        for name, text in files.items():
            (home / name).write_text(text)
        done = subprocess.run(
            [binary, "--clean", "-n", "-i", "NONE", "--headless", "-S", "r.lua", "-c", "cquit 9"],
            cwd=home, env=editor_env(binary, home), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        text = out.read_text(errors="surrogateescape").replace(str(home), "<home>")
        # The number of a Lua function counts the references each editor made before.
        return json.loads(re.sub(r"<Lua \d+:", "<Lua N:", text))


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    bad = 0
    for at in range(0, len(PROBES), 100):
        part = PROBES[at : at + 100]
        for want, got in zip(run(str(oracle_path()), part), run(rvim, part), strict=True):
            if "-v" in sys.argv:
                print(want)
            if want != got:
                bad += 1
                print(f"FAIL {want[0]!r}")
                for a, b in zip(want[1:], got[1:], strict=True):
                    if a != b:
                        print(f"  rvim {str(b)[:300]}\n  nvim {str(a)[:300]}")
    print(f"parts of Ex commands: {len(PROBES)} command lines, {bad} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
