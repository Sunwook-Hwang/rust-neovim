#!/usr/bin/env python3
"""The commands that fill or list a table, and :lua, :set and :function, as in nvim.

:map and its kin, :loadkeymap, :menu and its kin, :syntax, :match, :history, :display, :marks, :retab,
:clist, :lua, :luado, :luafile, :trust, :set, :call, :return, :function, :delfunction and expandcmd().
Each probe is a list of command lines that runs in both editors: messages, errors, the text of the
buffer, the tables and whether the command after a bar runs must be equal.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

FILES = {
    "km.vim": "loadkeymap\na\tb comment\n\" no\n  c   dd\nonly\nx <Tab>\n",
    "km_none.vim": "loadkeymap\n",
    "keymap/two.vim": "let b:keymap_name = 'two'\nloadkeymap\nq w\nw q\n",
    "code.lua": "vim.g.log = vim.list_extend(vim.g.log, { 'file' })\n",
    "bad.lua": "local x = = 1\n",
    "here.vim": "lua << EOF\nvim.g.a = 1\nvim.g.b = 'two'\nEOF\nlua << trim END\n  vim.g.c = 3\n  END\nlet g:log += [g:a, g:b, g:c]\n",
    "here_bad.vim": "lua << EOF\nvim.g.a = 9\n",
    "here_skip.vim": "if 0\nlua << EOF\nvim.g.a = 9\nEOF\nendif\nlet g:log += ['on']\n",
    "here_empty.vim": "lua << EOF\nEOF\nlet g:log += ['on']\n",
    "ruby.vim": "if 0\nruby << EOF\nputs 1\nEOF\nendif\nlet g:log += ['on']\n",
    "func.vim": "func! F(a)\n  return a:a + 1\nendfunc | let g:log += ['bar']\nlet g:log += [F(1)]\n",
    "func_no_end.vim": "func! G()\n  let x = 1\n",
    "syn_inc.vim": "syntax keyword incKw one two\nsyntax match incMatch /x\\+/ contained\n",
}
SYN = ["call setline(1, ['one two three', 'xx yy /* c */', 'end'])", "syntax clear"]
PROBES = [
    # mappings
    ["map a b", "map a"], ["nmap <silent> <buffer> a b", "nmap a", "nunmap a", "nunmap <buffer> a", "nmap"],
    ["noremap <expr> x 1+1", "vnoremap y z", "omap o p", "map"], ["map! q w", "map! q", "unmap! q", "map! q"],
    ["map <unique> a b", "map <unique> a c"], ["abbreviate <unique> ab cd", "abbreviate <unique> ab ef", "abbreviate"],
    ["unmap nosuch"], ["unabbreviate nosuch"], ["unmap"], ["map <buffer>"], ["iabbrev foo bar", "cabbrev x y", "abclear", "iabbrev"],
    ["iabbrev <buffer> foo bar", "iabclear <buffer>", "iabbrev"], ["map a b", "mapclear", "map a"], ["map a b", "mapclear x"],
    ["map a b", "nmapclear", "map a"], ["map! a b", "mapclear!", "map! a"], ["map a b", "mapclear <buffer>", "map a"],
    ["map a b | let g:log += ['bar']", "map a"], ["map a b\\|c", "map a"], ["map a <Bar>", "map a"], ["map <C-V> x"],
    ["map " + "a" * 60 + " b"], ["map a <Nop>", "map a"], ["map <script> a b", "map a"], ["nnoremap <nowait> a b", "nnoremap a"],
    ["tnoremap a b", "tmap a", "tunmap a", "tmap a"], ["lmap a b", "lmap a", "lunmap a"], ["snoremap a b", "smap", "xmap"],
    # keymaps
    ["loadkeymap"], ["source km.vim", "lmap <buffer>", "setlocal iminsert=1"], ["source km_none.vim", "lmap <buffer>"],
    ["set rtp^=.", "set keymap=two", "lmap <buffer>", "set keymap=", "lmap <buffer>"], ["set keymap=nosuch"],
    # menus
    ["menu Foo.Bar :echo 1<CR>", "menu Foo", "unmenu Foo", "menu Foo"], ["amenu 10.20 Foo.Bar<Tab>x y", "amenu Foo.Bar", "emenu Foo.Bar"],
    ["nmenu <silent> Foo.Baz ix<Esc>", "nmenu Foo.Baz", "emenu Foo.Baz", "emenu n Foo.Baz", "emenu q Foo.Baz"],
    ["emenu"], ["emenu Nosuch"], ["emenu n   Nosuch.x"], ["menu Foo"], ["menu .x"], ["menu Foo.Bar"], ["unmenu Foo.Nosuch"], ["unmenu *"],
    ["menu a.b c", "menu disable a.b", "menu a", "menu enable a.b", "menu a"], ["menu disable nosuch"], ["menu a.b c", "unmenu a.b x"],
    ["menu icon=x\\ y.png a.b c", "menu a"], ["500menu a.b c", "menu a"], ["menu PopUp.One x", "menu PopUp", "unmenu PopUp.One"],
    ["menutranslate clear"], ["menutranslate"], ["menutranslate Foo"], ["menutranslate Foo\\ x Bar", "menu Foo\\ x.y z", "menu Foo\\ x", "menutranslate clear"],
    ["menu a.b c | let g:log += ['bar']", "menu a.b"], ["menu a b"], ["menu a..b c"], ["menu -x- c"],
    # syntax
    [*SYN, "syntax keyword kw one two", "syntax list kw", "syntax"], [*SYN, "syntax keyword kw o[ne] t[", "syntax list"],
    [*SYN, "syntax keyword kw one | let g:log += ['bar']", "syntax list kw | let g:log += ['bar2']"],
    [*SYN, "syntax match m /x\\+/ contains=@NoSpell nextgroup=n skipwhite", "syntax list m"], [*SYN, "syntax match m /x"], [*SYN, "syntax match m"],
    [*SYN, "syntax match m /x/ | let g:log += ['bar']", "syntax list m"], [*SYN, "syntax match m /x/ junk"], [*SYN, "syntax match m /x/ conceal cchar=é", "syntax list m"],
    [*SYN, "syntax region r start=+/\\*+ end=+\\*/+ fold | let g:log += ['bar']", "syntax list r"], [*SYN, "syntax region r start=/a/"],
    [*SYN, "syntax region r start=/a/ skip=/b/ skip=/c/ end=/d/"], [*SYN, "syntax region r matchgroup=Q start=/a/ matchgroup=NONE end=/d/ | let g:log += [1]", "syntax list r"],
    [*SYN, "syntax region r start /a/"], [*SYN, "syntax cluster c contains=a,b", "syntax cluster c add=d", "syntax cluster c remove=a", "syntax list @c"],
    [*SYN, "syntax cluster"], [*SYN, "syntax cluster c"], [*SYN, "syntax cluster c foo=1"], [*SYN, "syntax cluster c add=x | let g:log += [1]"],
    [*SYN, "syntax sync"], [*SYN, "syntax sync minlines=5 maxlines=9 | let g:log += [1]", "syntax sync"], [*SYN, "syntax sync fromstart", "syntax sync"],
    [*SYN, "syntax sync ccomment", "syntax sync"], [*SYN, "syntax sync ccomment Foo minlines=3", "syntax sync"], [*SYN, "syntax sync junk=1"],
    [*SYN, "syntax sync match sm grouphere NONE /x/ | let g:log += [1]", "syntax sync"], [*SYN, "syntax sync match sm grouphere nosuch /x/"],
    [*SYN, "syntax sync region sr start=/x/ end=/y/ | let g:log += [1]", "syntax sync"], [*SYN, "syntax sync linecont /x$/", "syntax sync linecont /y/"],
    [*SYN, "syntax sync linecont"], [*SYN, "syntax sync linecont /x"], [*SYN, "syntax sync match sm /x/", "syntax sync clear sm | let g:log += [1]", "syntax sync"],
    [*SYN, "syntax sync clear", "syntax sync"], [*SYN, "syntax sync minlines=2 match sm /x/ | let g:log += [2]", "syntax sync"],
    [*SYN, "syntax keyword a one", "syntax keyword b two", "syntax clear a | let g:log += [1]", "syntax list"], [*SYN, "syntax clear nosuch"], [*SYN, "syntax clear @nosuch"],
    [*SYN, "syntax case ignore", "syntax case", "syntax case match", "syntax case", "syntax case junk"], [*SYN, "syntax spell toplevel", "syntax spell", "syntax spell junk | let g:log += [1]"],
    [*SYN, "syntax conceal on", "syntax conceal", "syntax conceal x"], [*SYN, "syntax foldlevel minimum", "syntax foldlevel", "syntax foldlevel x", "syntax foldlevel start x"],
    [*SYN, "syntax iskeyword", "syntax iskeyword @,48-57,-", "syntax iskeyword", "syntax iskeyword clear", "syntax iskeyword"],
    [*SYN, "syntax include syn_inc.vim", "syntax list"], [*SYN, "syntax include @inc $PWD/syn_inc.vim", "syntax list"], [*SYN, "syntax include @inc"],
    [*SYN, "syntax include @inc <sfile>:h/nosuch.vim"], [*SYN, "syntax include nosuch.vim"], [*SYN, "syntax include @inc $PWD/syn_inc.vim | let g:log += [1]", "syntax list @inc"],
    [*SYN, "syntax include <nosuch>"], [*SYN, "syntax include $PWD/syn_*.vim", "syntax list"],
    ["syntax nosuch"], ["syntax list nosuch"], ["syntax list @nosuch"], ["syntax"], ["if 0 | syntax match m /x/ | endif", "syntax list"],
    ["syntax reset | let g:log += [1]"], ["syntax on | let g:log += [1]", "let g:log += [exists('g:syntax_on')]", "syntax off"], ["syntax manual", "syntax off"],
    ["ownsyntax vim", "let g:log += [w:current_syntax]"], ["ownsyntax nosuch", "syntax"], ["syntime"], ["syntime on", "syntime clear", "syntime off"], ["syntime junk"],
    # matches
    ["match Search /a b/", "let g:log += [getmatches()]", "match none", "let g:log += [getmatches()]"], ["2match Search /a/ | let g:log += [1]", "let g:log += [getmatches()]", "2match"],
    ["4match Search /a/"], ["match Search"], ["match Search /a"], ["match Search /a/ x"], ["match NoSuch /a/", "match"], ["match Search /a\\/|b/ | let g:log += [1]", "let g:log += [getmatches()]"],
    ["if 0 | match Search /a | b/ | endif", "let g:log += [getmatches()]"], ["match none | let g:log += [1]"], ["match | let g:log += [1]"],
    # history, registers, marks, tabs, lists
    [*(f"call histadd(':', 'h{i}')" for i in range(5)), "history : 2,3", "history : -2", "history : -3,-1", "history : ,2", "history : 2,", "history cmd 1 , 2"],
    ["history nosuch"], ["history : x"], ["history : 1,x"], ["history : ,"], ["history : 99999999999"], ["history : 1,99999999999"], ["history : 1,2 x"], ["history : -"],
    ["call histadd('/', 'pat')", "history /", "history search", "history all -1"], ["history : 1 | let g:log += [1]"],
    ["call setreg('a', \"x\\ny\")", "call setreg('b', 'z', 'l')", "display ab", "registers a | let g:log += [1]", "display %:/"], ["display Z"],
    ["call setline(1, range(5))", "2mark a", "3mark B", "marks aB", "delmarks a", "marks a", "delmarks", "delmarks! x", "delmarks a-c B", "marks B", "delmarks z-a", "delmarks 0x"],
    ["call setline(1, [\"\\tx\", '        y', \"a \\t b\"])", "retab 4", "set ts=8 et", "retab! 8 | let g:log += [1]", "retab x", "retab 0", "retab 4,8", "retab -indentonly 2", "retab -indentonly"],
    ["call setqflist([#{text: 'a'}, #{text: 'b'}, #{text: 'c'}, #{text: 'd'}])", "clist 2,3", "clist! 2,3", "clist! +1", "clist! -2", "clist! 1,x", "clist! ,2", "clist! ,", "clist! 99999999999", "clist! 3 | let g:log += [1]"],
    # Lua
    ["lua vim.g.x = 1", "let g:log += [g:x]"], ["lua = 1 + 1", "lua =1, 'a'", "=2 + 3", "= 'a' | let g:log += [1]"], ["lua error('no')"], ["lua x y"], ["lua"], ["if 0 | lua x y | endif"],
    ["lua vim.g.x = 1 | let g:log += [1]"], ["source here.vim"], ["source here_bad.vim"], ["source here_skip.vim"], ["source here_empty.vim"], ["source ruby.vim"], ["lua << EOF"],
    ["call setline(1, ['a', 'b', 'c'])", "2,3luado return line .. linenr", "luado return nil", "luado return x y", "luado error('no')", "luado if linenr == 2 then return 'a\\0b' end", "$luado return 5"],
    ["luado"], ["luafile code.lua"], ["luafile bad.lua"], ["luafile nosuch.lua"], ["luafile"], ["luafile code.lua | let g:log += [1]"],
    ["trust ++nosuch x"], ["trust ++remove nosuch.txt"], ["trust ++deny"],
    # options
    ["set ts=3", "set ts?", "setlocal sw=5", "setglobal sw?", "setlocal sw?", "set nosuch", "set ts=x", "set ts=4 | let g:log += [&ts]", "set! list", "set list?", "set ts& \" note"], ["if 0 | set nosuch | endif"],
    # functions
    ["source func.vim"], ["source func_no_end.vim"], ["func! H() range\nlet g:log += [a:firstline, a:lastline]\nendfunc", "call setline(1, range(9))", "2,4call H()", "call H() | let g:log += [1]", "call H() x", "call H", "call H(", "delfunction H | let g:log += [2]", "call H()"],
    ["func", "func H", "func /^Nosuch", "func x()", "func H(", "func! H(a, a)", "func H.x()"], ["func! H()\nreturn 1 | let g:log += [9]\nendfunc", "func H", "func H | let g:log += [1]", "func H()\nendfunc", "delfunction! H", "delfunction! H", "delfunction H", "delfunction 1"],
    ["call nosuch()"], ["call len([1) | let g:log += [1]"], ["call 'len'([1])"], ["call {'a': {-> add(g:log, 5)}}.a()"], ["if 0 | call nosuch( | endif", "if 0 | call len([]) | let g:log += [1] | endif"],
    ["func! H()\nif 0 | return x y | endif\nfor i in [1]\nreturn i . 'z' | let g:log += [9]\nendfor\nendfunc", "let g:log += [H()]", "delfunction H"],
    ["func! H()\ntry\nreturn 1\nfinally\nlet g:log += ['f']\nendtry\nendfunc", "let g:log += [H()]", "delfunction H"], ["let d = {}\nfunc d.f()\nreturn 7\nendfunc", "let g:log += [d.f()]", "call d.g()", "delfunction d.f", "let g:log += [keys(d)]", "unlet d"],
    ["func! H()\ndefer nosuch(1)\ndefer add(g:log, 3)\nlet g:log += [1]\nendfunc", "call H()", "delfunction H", "defer len(1)"],
    # :for and a :return that waits for :finally
    *([f"func! H()\n{body}\nendfunc", "let g:log += [H()]", "14verbose call H()", "delfunction H"] for body in (
        "for x in [1, 2, 3]\nif x == 2 | continue | endif\nlet g:log += [x]\nendfor", "for [a, b; c] in [[1, 2], [3, 4, 5]]\nlet g:log += [a, b, c]\nendfor",
        "for [a, b] in [[1, 2], [3]]\nlet g:log += [a, b]\nendfor", "for c in 'ae\u0301z'\nlet g:log += [c]\nendfor", "for b in 0z0102\nlet g:log += [b]\nendfor",
        "for x in 5\nendfor", "for x of [1]\nendfor", "for x in\nendfor", "for x in [1\nendfor", "for x in [1] | let g:log += [x] | endfor", "for 1 in [1]\nendfor", "for [] in [1]\nendfor",
        "for x in v:_null_list\nendfor\nfor x in v:_null_blob\nendfor\nfor x in v:_null_string\nendfor", "let l = [1, 2, 3]\nfor x in l\ncall remove(l, 0)\nlet g:log += [x]\nendfor",
        "if 0\nfor x in nosuch(\nlet g:log += [1]\nendfor\nendif", "try\nreturn [1]\nfinally\nlet g:log += [1]\nendtry", "try\nreturn 'a' .. 'b'\nfinally\nreturn 2\nendtry",
        "try\nreturn\nfinally\nlet g:log += [1]\nendtry", "try\ntry\nreturn {'a': 1}\nfinally\nlet g:log += [1]\nendtry\nfinally\nlet g:log += [2]\nendtry", "try\nreturn 1\nfinally\nthrow 'x'\nendtry",
        "try\nreturn 1\nfinally\ncall nosuch()\nendtry", "for x in [1, 2]\ntry\nreturn x\nfinally\nbreak\nendtry\nendfor\nreturn 9", "for x in [1, 2]\ntry\nreturn x\nfinally\ncontinue\nendtry\nendfor\nreturn 9",
        "try\nreturn nosuch()\nfinally\nlet g:log += [1]\nendtry", "try\nthrow 'a'\ncatch\nreturn 3\nfinally\nlet g:log += [v:exception]\nendtry", "try\nreturn 1 | endtry\nreturn 2",
    )),
    # expandcmd()
    ["edit a.txt", "let g:log += [expandcmd('make %:r.o'), expandcmd('x $PWD'), expandcmd('a <cword> b'), expandcmd('nothing')]"], ["let g:log += [expandcmd('edit <cfile>', #{errmsg: 1})]"],
    ["let g:log += [expandcmd('e <nosuch> \\%')]", "let g:log += [expandcmd('e #9', #{errmsg: 1})]", "let g:log += [expandcmd('')]"],
]  # fmt: skip
DRIVER = r"""
let s:probes = json_decode(join(readfile('probes.json'), ''))
let s:out = []
func! Run()
  for s:lines in s:probes
    let [g:log, s:step] = [[], []]
    for s:line in s:lines
      let v:errmsg = ''
      try
        let s:text = execute(s:line, '')
      catch
        let s:text = v:exception
      endtry
      let s:step += [[s:text, v:errmsg, getline(1, '$')]]
    endfor
    call feedkeys('', 'x')
    let s:out += [[s:lines, g:log, s:step]]
    silent! syntax off
    silent! mapclear | silent! mapclear! | silent! abclear | silent! tmapclear | silent! lmapclear
    silent! unmenu * | silent! unmenu! *
    silent! match | silent! 2match | silent! 3match
    call histdel(':') | call histdel('/')
    set ts& sw& et& list& keymap&
    exe 'cd' g:home
    silent! only!
    silent! %bwipe!
    call setqflist([], 'f')
  endfor
  call writefile([json_encode(s:out)], g:home .. '/out')
endfunc
let g:home = getcwd()
call Run()
qall!
"""


def run(binary: str) -> list:
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        for name, text in FILES.items():
            path = home / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        (home / "probes.json").write_text(json.dumps(PROBES))
        (home / "driver.vim").write_text(DRIVER)
        done = subprocess.run(
            [binary, "--clean", "--headless", "-n", "-S", "driver.vim"],
            cwd=home, env=editor_env(binary, home, PWD=str(home)), stdin=subprocess.DEVNULL,
            capture_output=True, text=True, timeout=120,
        )  # fmt: skip
        out = home / "out"
        assert out.exists(), f"{binary}: no result, exit {done.returncode}: {done.stderr[-600:]}"
        text = out.read_text(errors="surrogateescape").replace(str(home), "<home>")
        text = re.sub(r"<Lua \d+:", "<Lua N:", text)
        return json.loads(re.sub(r"/[^ '\"]*/runtime/", "<runtime>/", text))


def main() -> int:
    rvim = str(Path(sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim").resolve())
    bad = 0
    for want, got in zip(run(str(oracle_path())), run(rvim), strict=True):
        if "-v" in sys.argv:
            print(json.dumps(want)[:900])
        if want != got:
            bad += 1
            print(f"FAIL {want[0]!r}")
            for a, b in zip([want[1], *want[2]], [got[1], *got[2]], strict=True):
                if a != b:
                    print(f"  rvim {str(b)[:400]}\n  nvim {str(a)[:400]}")
    print(f"commands of tables, Lua, options and functions: {len(PROBES)} probes, {bad} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
