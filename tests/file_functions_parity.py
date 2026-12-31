"""The file functions answer, fail and leave the disk as nvim 0.12.6 does.

fnamemodify() and the modifiers of expand() and `%`, mkdir(), delete(), rename(), filecopy(), readfile(),
writefile(), readdir(), glob(), findfile(), resolve() and their neighbours, with the error cases: wrong
types and counts, names with a NUL or invalid UTF-8, no permission, a file in the way, a path that loops.

A case is an expression, or a tuple of Ex commands and an expression. It runs twice: in a :try, for the
result or v:exception, and under :silent!, for every message and what the function returns after it. Both
editors run in a directory with the same path. A case of WRITES gets a fresh tree for each of its two runs,
and what it changed on disk is part of its answer.

Usage: file_functions_parity.py [rvi-binary]
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

from _editor_env import editor_env, pinned_nvim, same_directory

ROOT = Path(__file__).resolve().parents[1]
ORACLE = pinned_nvim()

# No row, because nvim itself gives no steady answer: the text of tempname() (random), the value of getftime()
# (a clock), `**` from the root or upwards from the tree (it walks the disk of the machine) and `**` over a link
# to its own directory (2^100 paths; findfile(), which sees such a loop, has its rows).

# What stands in the place of an answer when the editor went away in that case.
ENDED = "<the editor ended here> "


def vim(text: str) -> str:
    """`text` as a Vim string."""
    return "'" + text.replace("'", "''") + "'"


MODIFIERS = [
    ":p", ":~", ":.", ":h", ":t", ":r", ":e", ":S", ":8", ":h:h", ":h:h:h:h:h:h:h:h:h", ":r:r", ":r:r:r", ":e:e", ":e:e:e",
    ":e:r", ":r:e", ":t:r", ":t:e", ":t:r:r", ":p:h", ":p:h:h", ":p:t", ":p:r", ":p:e", ":p:~", ":p:.", ":p:~:h", ":p:.:h", ":~:.", ":.:~",
    ":~:h", ":.:h", ":h:t", ":t:h", ":h:r", ":h:e", ":p:S", ":t:S", ":S:t", ":8:t", ":p:8", ":t:8", ":p:p", ":h:p", ":t:p", ":r:p",
    ":s?a?b?", ":gs?a?b?", ":s?a?b?:s?b?c?", ":gs?/?\\\\?", ":s/a/&&/", ":gs/[aeiou]/<&>/", ":gs?\\(.\\)\\.?\\1-?", ":gs?$?x?",
    ":gs?^?x?", ":gs?.?\\u&?", ":gs?x*?-?", ":p:gs?/?+?", ":t:s?a?/b/c?:h", ":s?a?b", ":s?a", ":s?", ":s", ":gs", ":g", ":gs?a?b",
    ":s?\\(?b?", ":s?a\\{?b?", ":s?[?b?", ":gs?\\(?b?:t", ":s??b?", ":s?a??", ":s?a?\\n?", ":s?a?\\=1?", ":s aXa ", ":z", ":", "", "t",
    ":h:", ":hh", ":t:z", ":p:", "::h", ":H", ":h h", ":r.x", ":e:s?.*?e?",
]
NAMES = [
    "", "/", "//", "//a", "///a//b", "/a", "/a/", "a", "a/", "a//", "a/b/", "a//b//c", ".", "..", "./", "../", "./a", "../a/b", "a/.", "a/..",
    "a/./b", "a/../b", "~", "~/", "~/a.b", "~/a/b.tar.gz", "~nosuchuser/a", "~root", ".vimrc", ".a.b", "a.", "a..", "a..b", "a.b.c.d", "a.b/c",
    "a.b/.c", "a.b/c.d/", "dir", "dir/", "dir/sub/deep.c", "dlink", "dlink/sub", "a b/c d.e f", "it's/a\"b", "a$b/`c`", "a!b%c#d", "*?[a]{b}",
    "back\\slash.x", "C:/x/y.z", "C:\\x\\y.z", "http://host/a.b/c.d?e=f", "file:///a/b.c", "한글/파일.이름.txt", "e\u0301/o\u0308.x\u0308", "-a.b", "+x", "\tx",
]
# Names that only a string with escapes can give.
RAW_NAMES = [
    r'"a\nb/c\nd.e\nf"', r'"\n"', r'"a/\xff\xfe.\x80b"', r'"\xe3\x81"', r'"dir/\xc3.\xc3"', r'"a\x01b.c\x7f"', r'"\r\n.x"', r'"/\xff/"',
    r'repeat("a/", 600)', r'repeat("a", 5000) .. ".b"', r'$HOME', r'$HOME .. "/"', r'$HOME .. "/x/y.z"', r'$HOME .. "x/y"', r'getcwd()',
    r'getcwd() .. "/"', r'getcwd() .. "/a/b.c"', r'getcwd() .. "x"', r'getcwd() .. "/../r/a"',
]

NAMED = [
    *[f"fnamemodify({name}, {vim(mods)})" for name in [*map(vim, NAMES), *RAW_NAMES] for mods in MODIFIERS],
    *[
        f"luaeval({vim(call)})"
        for function in ("fnamemodify('a\\0b.c', ':r')", "fnamemodify('a.b', ':r\\0:t')", "simplify('a\\0/../b')", "glob('a\\0*')",
                         "expand('a\\0b')", "resolve('a\\0b')", "filereadable('a.txt\\0b')", "isdirectory('dir\\0')", "readfile('a.txt\\0')",
                         "findfile('a.txt\\0')", "getfsize('a.txt\\0')", "pathshorten('ab\\0c/d')", "executable('sh\\0')", "glob2regpat('a\\0*')")
        for call in (f"vim.fn.{function}",)
    ],
]

# Options that the regexp of `:s`, the quotes of `:S` and `<cfile>` must see, or not see.
OPTIONED = [
    *[(f"set {option}", f"fnamemodify('aAbB/a.c', {vim(mods)})") for option in ("ignorecase", "ignorecase smartcase", "nomagic", "gdefault", "cpoptions+=/", "cpoptions+=&", "cpoptions+=l", "regexpengine=1", "regexpengine=2", "encoding=utf-8")
      for mods in (":s?a?x?", ":gs?a?x?", ":gs?B?[&]?", ":gs?.?x?", ":s?A?%?", ":gs?[\\\\]?x?", ":gs?\\ca?x?", ":gs?\\Ca?x?", ":s?a?~?")],
    *[(f"set shell={shell}", f"fnamemodify({name}, ':S')") for shell in ("/bin/csh", "/bin/tcsh", "/usr/bin/fish", "/bin/sh", "/bin/zsh") for name in ("'a!b'", "'it''s'", "'a\\b'", r'"a\nb!"', "''", "'%#'")],
    *[(f"set isfname{value}", "call setline(1, 'a=b,c:d e@f 한/x.y')", f"call cursor(1, {column})", "expand('<cfile>')") for value in ("=a-z", "=@,=", "-=:", "+=32", "=@-@", "+=,", "=1-255") for column in (1, 5, 9, 14)],
    *[("edit dir/a.txt", "set autochdir", f"expand({vim(what)})") for what in ("%", "%:p:h:t", "%:.", "%:h")],
    *[("edit dir/a.txt", "lcd dir", f"expand({vim(what)})") for what in ("%", "%:h", "%:p:h:t", "%:.", "%:~", "%:r")],
    ("edit dir/a.txt", "lcd dir", "edit %:h/x", "bufname('%')"), ("edit dir/a.txt", "cd ..", "[expand('%'), expand('%:h'), bufname('%')]"),
    ("let $HOME = getcwd()", "[fnamemodify(getcwd() .. '/a', ':~'), fnamemodify('~/a', ':p') ==# getcwd() .. '/a', fnamemodify('a', ':p:~')]"),
    *[(f"let $HOME = {home}", "[fnamemodify('/x/y', ':~'), fnamemodify('/', ':~'), fnamemodify('~/a', ':p'), expand('~/a'), fnamemodify('a', ':p:~:h:t')]") for home in ("''", "'/'", "'/x'", "'/x/'", "'x'", "'//x'")],
]

FILES = ["dir/a.b.c", "/", "/x/y.tar.gz", "a b/c d.e", "한글/파일.x", "~/q/r.s", "new/", "dir/../a.txt", "a#b.c", "star*", "a.txt"]
SHORT = [
    "", ":p", ":~", ":.", ":h", ":t", ":r", ":e", ":p:h", ":p:h:h:t", ":r:r", ":e:e", ":t:r", ":p:~", ":s?a?b?", ":gs?a?b?", ":gs?/?+?", ":S", ":8", ":h:h",
    ":z", ":s?a", ":s?\\(?b?", ":p:.:h", "<", "<:t",
]
CFILES = [
    "see dir/sub/deep.c:12 now", "~/a/b.c", "$HOME/x.y", "./a.txt,", "http://host/a.b?c=d#e", "file:///a/b.c", "a\\ b/c", "<dir/x.h>",
    '"q r/s.t"', "한글/파일.x 끝", "   ", "", "()", "a=b/c.d", "x:y:z", "{a}/[b]", "../../q", "a.txt.", "$NOSUCH/x", "@#%/x",
]
EXPANDED = [
    *[(f"execute 'file ' .. fnameescape({vim(name)})", f"expand({vim('%' + mods)})") for name in FILES for mods in SHORT],
    *[
        ("let g:A = 0", f"execute {vim(f'autocmd parity BufReadPost * let g:A = expand({vim(what + mods)})')}",
         f"doautocmd parity BufReadPost {name}", "g:A")
        for name in ("dir/a.b.c", "/x/y.z", "a\\ b/c", "a.txt") for mods in ("", ":p", ":h", ":t", ":r", ":e", ":p:h:t", ":~", ":s?a?b?", ":z")
        for what in ("<afile>", "<amatch>")
    ],
    *[
        (f"call setline(1, {vim(line)})", f"call cursor(1, {column})", f"expand({vim('<cfile>' + mods)})")
        for line in CFILES for column in (1, 6) for mods in ("", ":p", ":h", ":t", ":r", ":e", ":s?a?b?")
    ],
    *[(f"edit {name}", f"edit {arg}", "bufname('%')") for name in ("dir/a.b.c", "/x/y.z", "a.txt")
      for arg in ("%:h/x", "%:r.h", "%<.h", "%:t", "%:e", "%:p:h/z", "%:s?a?b?", "\\%:h", "%:h:h:h/x", "%:gs?/?+?", "%%", "#", "%:s?\\(?b?", "%:z", "%:S")],
    *[("edit dir/one.x", "edit dir/two.y", f"expand({vim(what)})") for what in
      ("#", "#:t", "#<", "#:p:h:t", "%", "%<", "##", "##:t", "#999", "#0", "#<1", "#x", "%x", "%%", "% #", "\\%", "%.bak", "#.bak", "x%", "<cword>", "<cWORD>",
       "<cexpr>", "<afile>", "<abuf>", "<amatch>", "<sfile>", "<sfile>:t", "<slnum>", "<sflnum>", "<client>", "<nosuch>", "<cfile", "<CFILE>", "<script>:t", "<stack>")],
    *[("args dir/a.txt a.txt no\\ such", f"expand({vim(what)}{more})") for what in ("##", "##:t", "##:p:h:t", "##<", "#", "#1", "#2") for more in ("", ", 0, 1", ", 1", ", 1, 1")],
    *[f"expand({vim(what)}{more})" for what in ("%", "%:h", "%:p", "#", "##", "<cfile>", "<afile>", "%<", "~", "~/x", "$HOME", "$NOSUCH", "$HOME/x:t", "~nosuchuser/x", "a\nb", "=1+1")
      for more in ("", ", 0, 1", ", 1, 0")],
    *[f"{call}" for what in ("%", "%:h", "#", "##", "<afile>", "<cfile>", "<nosuch>", "%:s?\\(?b?", "$HOME", "x %", "\\%", "!ls", "$NOSUCH/a", "a.*")
      for call in (f"expandcmd({vim(what)})", f"expandcmd({vim(what)}, {{'errmsg': v:true}})")],
    "expandcmd('a', 5)", "expandcmd('a', {'errmsg': []})", "expandcmd([])", "expandcmd()",
]

PATHS = [
    "a.txt", "dir", "dir/", "link", "link/", "dlink", "dlink/", "broken", "loop1", "chain1", "fifo", "noread", "nodir", "nodir/x", "ro.txt", "exe", "exe/x",
    "empty", ".hidden", "none", "", " ", "/dev/null", "/dev/tty", "a.txt/", "a.txt/x", "~", "~/home.txt", "$HOME", "$HOME/home.txt", "bin/tool", "./exe",
    "./a.txt", "sh", "tool", "plain", "/bin/sh", "bin", "./bin", "한글.txt", "sp ace", "br[ack]et", "star*", "*", "rofolder", "rofolder/new",
]
FACTS = [
    *[f"{name}({arg})" for name in ("getfsize", "getftype", "getfperm", "isdirectory", "filereadable", "filewritable", "executable", "exepath")
      for arg in [*map(vim, PATHS), r'"new\nline"', r'"a\xff"', r'repeat("a", 5000)', r'repeat("a/", 2000)']],
    *[f"getftime({vim(path)}) > 0" for path in ("a.txt", "dir", "none", "", "broken", "dlink", "loop1")], "getftime('none')",
    ("lcd bin", "[executable('tool'), executable('./tool'), exepath('./tool'), exepath('tool')]"),
    ("let $PATH = ''", "[executable('sh'), exepath('sh'), executable('./exe')]"),
    ("let $PATH = '.:bin::nodir'", "[executable('exe'), exepath('exe'), exepath('tool'), executable('plain')]"),
    "tempname() =~ '^/.*/\\d\\+$'", "tempname() !=# tempname()", "fnamemodify(tempname(), ':h') ==# fnamemodify(tempname(), ':h')", "tempname(1)",
    "isdirectory(fnamemodify(tempname(), ':h'))",
]

CONTENT = ["a.txt", "nonl", "crlf", "bom", "bomonly", "nul", "bytes", "empty", "onenl", "cr", "none", "dir", "", "noread", "broken", "link", "/dev/null", "~/home.txt"]
READ = [
    *[f"readfile({vim(name)}{more})" for name in CONTENT for more in
      ("", ", 'b'", ", 'B'", ", '', 1", ", '', 2", ", '', 0", ", '', -1", ", '', -2", ", '', -99", ", 'b', 1", ", 'b', 2", ", 'b', -1", ", 'b', -2", ", 'B', 1", ", 'bB'")],
    *[f"readfile('a.txt', {more})" for more in ("'x'", "'bx'", "5", "[]", "'', 'x'", "'', '2'", "'', []", "'', 1.5", "'', 1, 1", "'', 99999999999", "'', -99999999999", "{}", "v:null")],
    *[f"readblob({vim(name)}{more})" for name in CONTENT for more in
      ("", ", 0, 3", ", 2", ", 2, 3", ", -2", ", -3, 2", ", 999", ", 0, 999", ", -999", ", 1, 0", ", 0, -1", ", 2, -5", ", -1, 5", ", 3, 99")],
    *[f"readblob('a.txt', {more})" for more in ("'x'", "[]", "0, []", "0, 1, 2", "1.5", "0, 1.5", "v:null", "99999999999999", "0, 99999999999999", "-9223372036854775807", "0, '3'")],
    *[f"readdir({vim(name)}{more})" for name in ("dir", "dir/", "none", "a.txt", "", "nodir", "dlink", ".", "~", "broken", "emptydir")
      for more in ("", ", {n -> n !~ '^a'}", ", 'v:val !~ \"^a\"'", ", {-> -1}", ", {-> 0}", ", '1'", ", '-1'")],
    *[f"readdir('dir', {more})" for more in (
        "{-> execute('throw \"mine\"')}", "{n -> nosuch}", "'nosuch'", "'v:val +'", "{-> []}", "{-> 'x'}", "'\"1\"'", "{-> 2}", "{-> -2}", "{-> v:null}", "{-> 1.0}",
        "{n -> n ==# 'a.txt' ? -1 : 1}", "{n -> n ==# 'sub' ? -1 : 1}", "'v:val ==# \"sub\" ? -1 : 1'", "{a, b -> 1}", "{-> 1}", "5", "[]", "{}", "''", "v:null", "'NoSuchFunc'",
        "function('len')", "function('NoSuchFunc')", "{n -> n ==# 'sub' ? execute('throw \"two\"') : 1}", "{n -> len(readdir('dir/sub')) > 1}", "1, 2")],
    ("let v:val = 5", "readdir('dir', 'v:val =~ \"a\"')"),
]

PATTERNS = [
    "*", "*.txt", "**", "dir/**", "**/*.c", "**/a*", "dir/**1/*", "dir/*/*", "[ab]*", "[^a]*.txt", "s.{o,c}", "{a,nonl}*", "{a.txt,none}", "a.txt", "none", "no*ne", ".*",
    ".h*", "dir/.*", "?.txt", "s?*", "broken", "brok*", "loop*", "link*", "dlink/*", "dlink/**", "dir/", "*/", "d*/sub/*.h", "~/*", "$HOME/*", "$HOME/h*.txt", "~", "", " ", "/", "//",
    "/dev/nul*", "br[ack]et", "br\\[ack]et", "br[[]*", "star\\*", "star[*]", "sp*", "sp\\ ace/*", "sp ace/*", "com,ma/*", "new*", "한*", "[한a]*", "?글*", "\\a.txt", "a.txt/*", "nodir/*",
    "[", "[a", "a[", "{", "{a", "a}", "{a.txt", "**/", "***", "**/**/deep.c", "a**", "dir**", "**.c", "dir/**/sub", "./*.txt", "../r/a*", "dir/../a*", "dir/./a*", ".//a*", "A*", "s*", "s.*",
    "`echo a.txt`", "`=['a.txt', 'none']`", "`=nosuch`", "$NOSUCH/*", "a.txt nonl", "a.txt\nnonl", "\n", "S~", "%", "x\\*", "'a.txt'", "*.{c,txt}", "{b,a}*",
]
WILD = [
    *[call.replace("@", vim(pattern)) for pattern in PATTERNS for call in ("glob(@)", "glob(@, 1, 1)", "glob(@, 0, 1, 1)", "expand(@)", "expand(@, 1, 1)")],
    r'glob("a\xff*")', r'glob("a\xff", 0, 1)', r'expand("a\xff*")', r'expand("\xff")', r'glob(repeat("a", 5000))', r'glob(repeat("a", 5000) .. "*")', r'glob(repeat("a/", 2500) .. "*")',
    *[(option, f"{function}{more})") for option in ("set wildignore=*.o,*~", "set wildignore=*.txt,dir", "set wildignore=*/sub/*", "set wildignore=*", "set wildignore=[", "set suffixes=.c",
                                                    "set suffixes=.o,.txt", "set suffixes=,", "set suffixes=", "set wildignorecase", "set fileignorecase", "set nofileignorecase")
      for function in ("glob('s*'", "expand('s*'", "glob('dir/**'", "expand('a.txt'", "glob('S*'", "glob('a.txt'", "globpath('dir,.', '*.*'", "expand('**/*.c'") for more in ("", ", 1", ", 0, 1", ", 1, 1")],
    *[f"globpath({vim(path)}, {vim(pattern)}{more})" for path in ("dir", "dir,.", "", ",", "none", "dir/sub/,dir", "com\\,ma", "sp ace", "sp\\ ace", "dir/**", "{dir,.}", "$HOME", "~", "nodir,dir", "d*,.", ".,.")
      for pattern in ("*.txt", "a.txt", "**/*.c", "", "none", "brok*", "../a.txt") for more in ("", ", 0, 1", ", 1", ", 0, 1, 1")],
    r'globpath("dir\xff,dir", "*")', r'globpath(repeat("a", 5000), "*")', r'globpath("dir", repeat("a", 5000))',
    *[f"glob2regpat({arg})" for arg in [*map(vim, (
        "", "*", "**", "*.txt", "a?b", "[ab]", "[^ab]", "[!ab]", "[a", "[", "]", "{a,b}", "{a,{b,c}}", "{a", "a}", "a,b", "{a,b", "\\*", "\\?", "\\[", "\\", "a\\", "\\,", "\\{a,b\\}", "\\\\{", "\\\\\\{3\\}",
        "~x", "a.b", "^a$", "*a*", "a*b*", "/x/**/y", "a b", "한*", "\\%", "\\(", "\\&", "a/b", "$HOME/*", "***", "**a", "[]a]", "[a-z]*", "{}", "{,}", "\\]", "[[:alpha:]]")),
        r'"a\nb"', r'"\xff*"', r'"*\xe3"']],
]

FIND_PATHS = [
    "", ".", "find", "find/**", "find/**1", "find/**2", "find/**3", "find/**0", "find/**99", "find/**256", "find/**x", "find/*/b", "find/a/b;", "find/a/b;find", "find/a/b;find/a", ";", ".;", "./find/a;", "find/a/b/c;,dir",
    "dir,find", "com\\,ma", "com\\\\,ma", "sp\\ ace", "sp\\\\\\ ace", "sp ace", "none", "none,find", ",,", ",", "find/", "find//a", "/", "~", "$HOME", "nodir", "nodir/**", "a.txt", "dlink", "dlink/**", "../links/**", "../links/**;",
    "find/**;", "**", "**/b", "dir/**/sub", "find/a/**2/d;", "br\\[ack]et", "[", "../r/find", "./find", "find/a/..", "find/**/", "find/**2/", "한글",
]
FIND = [
    *[f"{function}({vim(name)}, {vim(path)}{count})" for path in FIND_PATHS for function, names in (("findfile", ("f.txt",)), ("finddir", ("b", "sub"))) for name in names for count in ("", ", 2", ", -1")],
    *[f"{function}({vim(name)}{more})" for function in ("findfile", "finddir")
      for name in ("f.txt", "a.txt", "dir", "", "none", "./a.txt", "../r/a.txt", "/", "/dev/null", "dir/sub", "dir/sub/deep.c", "link", "dlink", "broken", "loop1", ".", "..", "~", "~/home.txt", "$HOME", "a*", "sp ace", "f ile.txt",
                   "f,ile.txt", "fifo", "a.txt/", "dir/", "file:///x", "한글.txt", "a.txt\n", "**/deep.c", "a?txt", ".hidden")
      for more in ("", ", '.'", ", 'find/**,.,sp\\ ace,com\\,ma', 1", ", '.', 0", ", '.', -2", ", '.', 999", ", '', -1", ", '.,.', -1")],
    *[(f"cd {where}", f"[findfile('f.txt', {vim(path)}, {count}), finddir('b', {vim(path)}, {count}), finddir('a', {vim(path)}, {count})]")
      for where in ("find/a/b/c/d", "find/a", "dlink/sub") for path in (".;", ";", ".;find", ".;a", "./;", ".;..", ".;../..;", "..", "../**1", ".;/") for count in (1, 2, -1)],
    *[(option, f"[findfile({vim(name)}), findfile({vim(name)}, '.'), finddir({vim(name)}), findfile({vim(name)}, &path, -1)]")
      for option in ("set path=", "set path=find/**", "set path=.,,find/a", "set path=dir,find/a/b", "set suffixesadd=.txt,.c", "set suffixesadd=.txt path=find,dir/sub", "set path=com\\\\,ma", "set path=sp\\\\\\ ace", "set path=**",
                     "set cdpath=find", "set path=;", "set path=./dir", "edit dir/x|set path=.,", "edit dir/x|set path=./sub", "edit find/a/b/c/x|set path=.;")
      for name in ("f.txt", "f", "deep", "a.txt", "deep.c", "b", "f,ile.txt", "fi le.txt")],
    r'findfile("a\xff")', r'findfile("a", "\xff")', r'findfile(repeat("a", 5000))', r'findfile("a", repeat("a", 5000))', r'finddir("a", repeat("a/", 2500) .. ";")', r'findfile("a", "a/" .. repeat("**/", 50))',
]

LINKS = [
    "a.txt", "link", "link/", "dlink", "dlink/", "dlink//", "dlink/sub", "dlink/sub/", "./link", "./dlink/sub", "../r/link", "broken", "broken/", "broken/x", "loop1", "loop1/", "loop1/x", "loopself", "chain1", "chain1/", "../links/up",
    "../links/up/", "../links/dir/a.txt", "../links/dir/..", "../links/abs", "../links/dot", "../links/dot/a.txt", "../links/dotdot/x", "../links/deep/x.h", "none", "none/", "", ".", "..", "/", "//", "./", "../", "./.", "a//b", "./a//b/", "/tmp/../x", "dir/../link",
    "~", "~/x", "/dev/null", "a.txt/", "../links/slash", "../links/slash/", "../links/empty", "/none/../a", "./none/", "한글.txt",
]
SIMPLE = [
    "", "/", "//", "///", "////a", ".", "..", "./", "../", "./.", "./..", "../.", "../..", "a", "a/", "a//", "a/.", "a/..", "a/./", "a/../", "a/../b", "./a", "././a", "./../a", "a/b/../c", "a/b/../../c", "a/b/../../../c", "dir/../a.txt",
    "dlink/../x", "../links/dir/../x", "none/../x", "a.txt/../x", "/..", "/../a", "/../../a/", "/./a", "//a/../b", "//../a", "///a/../b", "a//../b", "a/...", ".../a", "a/..b", "a/.b/../c", "../a/../b", "../../a/../..", "dir/sub/..", "dir/sub/../",
    "dir/sub/../..", "dir/sub/../../", "broken/../x", "a/ ../b", "~/../x", "한/../글", "$HOME/../x", "loop1/../x", "./dir/..", "dir/./.././a",
]
STRINGS = [
    *[f"resolve({arg})" for arg in [*map(vim, LINKS), "getcwd() .. '/link'", "getcwd() .. '/../links/dir/'", "getcwd() .. '/dlink/../a.txt'", r'"a\xff"', r'"new\nline"', r'repeat("a", 5000)', r'repeat("a/", 2500)', r'repeat("./", 2500)']],
    *[f"simplify({arg})" for arg in [*map(vim, SIMPLE), r'"a\xff/../b"', r'"a\n/../b\n"', r'repeat("a/", 2500)', r'repeat("a/../", 1500)', r'repeat("../", 1500)']],
    *[f"isabsolutepath({arg})" for arg in [*map(vim, ("", "/", "//", "a", "~", "~/a", "~root/a", "./a", "../a", "$HOME", "C:/a", "C:\\a", "\\a", "\\\\a", "http://a", "a:/b", " /a", "~nosuch")), r'"\n/"', r'"\xff"']],
    *[f"pathshorten({arg}{more})" for arg in [*map(vim, ("", "/", "a", "/a/b", "abc/def/ghi", "/abc/def/ghi/", "~/abc/def", ".abc/.def/x", "~abc/def", ".~abc/d", "..abc/def", "...a/b", "../abc/d", "한글/파일/이름", "e\u0301e\u0301/x", ".한글/x", "a//bcd//e", "/", "abc/")), r'"ab\xff/cd"', r'"\xe3\x81/x"', r'"ab\ncd/x"']
      for more in ("", ", 1", ", 2", ", 3", ", 0", ", -1", ", 99")],
]

DIRECTORY = ["", "0", "1", "2", "-1", "-2", "0, 0", "0, 1", "1, 1", "-1, 0", "-1, -1", "-1, 1", "0, -1", "1, -1", "2, 1", "0, 2", "99", "99, 99", "-2, 0", "0, -2", "-1, 99", "1000, 0", "99, -1", "win_getid()", "win_getid(), 0", "1, 2, 3", "'x'", "'1'", "[]", "{}", "1.5", "v:null", "0, []", "0, 1.5",
             "v:true", "0, 'x'", "'', ''"]
DIRECTORIES = [
    (*setup, f"{function}({args})") for setup in ((), ("lcd dir",), ("tcd dir",), ("tcd dir", "lcd sub"), ("lcd dir", "split", "cd .."), ("tcd dir", "tabnew"), ("lcd dir", "tabnew", "split", "lcd find"), ("tcd dir", "tabnew", "tcd find", "lcd a"))
    for function in ("getcwd", "haslocaldir") for args in DIRECTORY
]
DIRECTORIES += [
    (*setup, "[getcwd(), haslocaldir(), haslocaldir(-1), haslocaldir(-1, -1)]") for setup in (
        ("cd none",), ("cd a.txt",), ("cd nodir",), ("cd dlink",), ("cd dlink/..",), ("cd dir", "cd -"), ("cd ''",), ("lcd none",), ("tcd none",), ("cd",), ("lcd dir", "cd ..",), ("lcd ~",), ("cd sp ace",), ("cd sp\\ ace",), ("cd br[ack]et",), ("cd d*",), ("cd *",),
        ("cd dir/sub/..",), ("cd /",), ("cd //",), ("cd ///",), ("cd .",), ("set cdpath=dir", "cd sub"), ("set cdpath=dir", "cd ./sub"), ("cd $HOME",), ("cd $NOSUCH",))
]
DIRECTORIES += [f"chdir({arg})" for arg in ("'dir'", "'none'", "''", "'a.txt'", "5", "[]", "'dir', 'x'", "'dir', 'global'", "'dir', 'window'", "'dir', 'tabpage'", "'dir', 1", "")]
DIRECTORIES += [("call chdir('dir', 'window')", "[getcwd(), haslocaldir()]"), ("call chdir('dir', 'tabpage')", "[getcwd(), haslocaldir()]"), ("lcd dir", "call chdir('sub')", "[getcwd(), haslocaldir()]")]

# A valid call of each function; every argument is replaced by each wrong value, and the count goes wrong too.
CALLS = {
    "fnamemodify": ["'a/b.c'", "':t'"], "expand": ["'a.txt'", "0", "1"], "getfsize": ["'f'"], "getftype": ["'f'"], "getftime": ["'none'"], "getfperm": ["'f'"], "isdirectory": ["'d'"],
    "filereadable": ["'f'"], "filewritable": ["'f'"], "executable": ["'sh'"], "exepath": ["'sh'"], "readfile": ["'f'", "''", "1"], "readblob": ["'f'", "0", "1"], "readdir": ["'d'", "'1'"],
    "glob": ["'f*'", "0", "1", "0"], "globpath": ["'d'", "'*'", "0", "1", "0"], "glob2regpat": ["'*'"], "findfile": ["'f'", "'.'", "1"], "finddir": ["'d'", "'.'", "1"], "resolve": ["'l'"],
    "simplify": ["'a/../b'"], "isabsolutepath": ["'a'"], "pathshorten": ["'ab/cd'", "1"], "mkdir": ["'made'", "'p'", "0o700"], "delete": ["'f'", "''"], "rename": ["'f'", "'g'"], "filecopy": ["'f'", "'g'"],
    "setfperm": ["'f'", "'rw-------'"], "writefile": ["['x']", "'g'", "''"],
}
WRONG = ["[]", "{}", "1.5", "v:null", "v:true", "0z01", "-1", "''", "'x'", "function('len')", "['a', 'b']"]
WRITES = [
    *[f"{name}({', '.join([*args[:at], wrong, *args[at + 1:]])})" for name, args in CALLS.items() for at in range(len(args)) for wrong in WRONG],
    *[f"{name}({', '.join(args)})" for name, valid in CALLS.items() for args in ([], valid[:1], [*valid, "1"], [*valid, "1", "2"])],
    *[f"mkdir({args})" for args in (
        "'n'", "'n/'", "'n//'", "'n/m'", "'n/m', 'p'", "'n/m/', 'p'", "'n//m//', 'p'", "'n/./m', 'p'", "'n/../m', 'p'", "'d'", "'d', 'p'", "'d/', 'p'", "'d', ''", "'f'", "'f', 'p'", "'f/x'", "'f/x', 'p'", "'f/x/y', 'p'", "'', 'p'", "'/', 'p'", "'/'", "'.'", "'.', 'p'",
        "'ro/x'", "'ro/x/y', 'p'", "'l'", "'l', 'p'", "'dl', 'p'", "'dl/n', 'p'", "'broken'", "'broken', 'p'", "'broken/x', 'p'", "'n', '', 0o700", "'n/m', 'p', 0o700", "'n', '', 0", "'n', '', 0o1777", "'n', '', -1", "'n', '', 0o555", "'n/m', 'p', 0o300", "'n', 'x'", "'n', 'pp'", "'n', 'P'",
        "'n', 'D'", "'n', 'R'", "'n', 'pD'", "'n/m', 'pR'", "'n', '', '0700'", "'n m/o', 'p'", "'한/글', 'p'", "'~/w_n', 'p'", "'n*'", r'"n\xff"', r'"n\nm"', r'repeat("n", 5000)', r'repeat("n", 300)', r'"n/" .. repeat("m", 300) .. "/o", "p"', r'repeat(repeat("n", 250) .. "/", 2) .. repeat("m", 256), "p"', "'loop/x', 'p'")],
    *[f"g:Within({vim(call)}, {vim(after)})" for call, after in (
        ("call mkdir('n', 'D')", "isdirectory('n')"), ("call mkdir('n/m', 'pD')", "isdirectory('n/m')"), ("call mkdir('n', 'R')", "[isdirectory('n'), writefile(['x'], 'n/f')]"), ("call mkdir('n/m', 'pR')", "[isdirectory('n/m'), writefile(['x'], 'n/m/f')]"),
        ("call mkdir('n', 'D')", "writefile(['x'], 'n/f')"), ("call mkdir('d', 'pR')", "1"), ("call mkdir('d', 'pD')", "1"), ("call mkdir('d', 'D')", "1"), ("call mkdir('d/n/m', 'pR')", "1"), ("call mkdir('n', 'DR')", "writefile(['x'], 'n/f')"),
        ("call mkdir('n', 'D')", "nosuch"), ("call mkdir('n', 'D')", "delete('n', 'd')"), ("call mkdir('n', 'D', 0o500)", "getfperm('n')"), ("call mkdir('ro/n', 'D')", "1"), ("call mkdir('ro/n/m', 'pR')", "1"), ("call mkdir('n', 'D') | cd d", "getcwd() =~ 'd$'"),
        ("call writefile(['x'], 'n', 'D')", "readfile('n')"), ("call writefile(['x'], 'f', 'D')", "readfile('f')"), ("call writefile(['x'], 'f', 'aD')", "readfile('f')"), ("call writefile(['x'], 'ro/n', 'D')", "1"), ("call writefile(['x'], 'n', 'D')", "nosuch"),
        ("call writefile(0z6162, 'n', 'DS')", "readfile('n')"), ("call writefile(['x'], 'n', 'D')", "delete('n')"), ("call writefile([[]], 'n', 'D')", "filereadable('n')"), ("call writefile(['x'], 'n', 'D') | cd d", "readfile('../n')"))],
    *[f"delete({args})" for args in (
        "'f'", "'f', ''", "'f', 'd'", "'f', 'rf'", "'f', 'r'", "'f', 'f'", "'f', 'x'", "'d'", "'d', 'd'", "'d', 'rf'", "'e'", "'e', 'd'", "'e/', 'd'", "'e', 'rf'", "'none'", "'none', 'd'", "'none', 'rf'", "'', 'd'", "'', 'rf'", "'l'", "'l', 'd'", "'l', 'rf'", "'dl'", "'dl', 'd'", "'dl', 'rf'",
        "'dl/', 'rf'", "'dl/g'", "'broken'", "'broken', 'rf'", "'loop'", "'loop', 'rf'", "'ro/in'", "'ro', 'rf'", "'ro', 'd'", "'locked'", "'f/'", "'f/x'", "'f/x', 'rf'", "'*'", "'d/*', 'rf'", "'d/', 'rf'", "'./f'", "'fifo'", "'closed', 'rf'", "'closed', 'd'", r'"f\n"', r'"\xff"', r'repeat("f", 5000)', "'~/w_none'")],
    *[f"{name}({args})" for name in ("rename", "filecopy") for args in (
        "'f', 'n'", "'f', 'g'", "'f', 'f'", "'f', './f'", "'f', 'd'", "'f', 'd/n'", "'f', 'd/'", "'f', 'none/n'", "'f', 'ro/n'", "'f', ''", "'', 'n'", "'', ''", "'none', 'n'", "'none', 'none'", "'d', 'n'", "'d', 'e'", "'d', 'f'", "'d', 'd/n'", "'e', 'd'", "'l', 'n'", "'l', 'f'", "'f', 'l'", "'dl', 'n'",
        "'broken', 'n'", "'f', 'broken'", "'loop', 'n'", "'f', 'loop'", "'locked', 'n'", "'f', 'locked'", "'exe', 'n'", "'ro/in', 'n'", "'fifo', 'fifo2'" if name == "rename" else "'empty', 'n'", "'f', 'F'", "'f', 'n/'", "'f/', 'n'", "'한', '글'", "'f', '한'", r'"f", "n\xff"', r'"f", "n\nm"', r'"f", repeat("n", 5000)',
        r'"f", repeat("n", 300)', "'f', '*'", "'~/w_none', 'n'")],
    *[f"[setfperm({args}), getfperm('f')]" for args in (
        "'f', 'rwxrwxrwx'", "'f', '---------'", "'f', 'r--r--r--'", "'f', 'rw-r--r-'", "'f', 'rw-r--r---'", "'f', ''", "'f', 'xxxxxxxxx'", "'f', 'abcdefghi'", "'f', 'RWXRWXRWX'", "'f', '644'", "'none', 'rw-------'", "'', 'rw-------'", "'l', 'rw-------'", "'broken', 'rw-------'", "'d', 'rwx------'", "'f', 'rwsrwsrwt'", "'f', '한글한'")],
    *[f"writefile({args})" for args in (
        "['a', 'b'], 'n'", "[], 'n'", "[''], 'n'", "['', ''], 'n'", "['a', 'b'], 'n', 'b'", "['a', ''], 'n', 'b'", "[''], 'n', 'b'", "[], 'n', 'b'", "['a'], 'f', 'a'", "['a'], 'f', 'ab'", "['a'], 'n', 'a'", "['a'], 'n', 's'", "['a'], 'n', 'S'", "['a'], 'n', 'sS'", "['a'], 'n', 'x'", "['a'], 'n', 'bx'", "['a'], 'n', 'B'",
        "['a'], 'n', 'D'", "[1, -2], 'n'", "[1.5], 'n'", "['a', 1.5, 'b'], 'n'", "['a', [], 'b'], 'n'", "['a', {}], 'n'", "[v:null], 'n'", "[v:true], 'n'", "['a', 0z01], 'n'", "[function('len')], 'n'", "[[]], 'f'", "[1.5], 'f', 'a'", "0z, 'n'", "0z00ff0a0d, 'n'", "0z6162, 'f', 'a'", "0z6162, 'n', 'b'", "0z6162, 'n', 'S'",
        "0z6162, 'ro/n'", "'a', 'n'", "5, 'n'", "{}, 'n'", "v:null, 'n'", "['a'], ''", "[], ''", "0z, ''", "['a'], 'd'", "['a'], 'ro/n'", "['a'], 'none/n'", "['a'], 'locked'", "['a'], 'locked', 'a'", "['a'], 'l'", "['a'], 'broken'", "['a'], 'loop'", "['a'], 'f/x'", "['a'], '~/w_n'", "['a'], 'n*'", "['a'], '/dev/null'",
        r'''["a\nb", "\n", "c\r"], "n"''', r'''["\xff\xfe", "한"], "n"''', r'''["a"], "n\nm"''', r'''["a"], "n\xff"''', r'''["a"], repeat("n", 5000)''', r'''["a"], repeat("n", 300)''', "repeat(['line'], 5000), 'n'", "[repeat('x', 100000)], 'n'")],
    *[(f"call setfperm('f', {vim(mode)})", "[getfperm('f'), executable('./f'), filereadable('f'), filewritable('f')]") for mode in ("rwx------", "-w-------", "r-x------", "--x------")],
    ("call mkdir('n/m', 'p')", "call writefile(['x'], 'n/m/f')", "[delete('n', 'd'), delete('n', 'rf'), isdirectory('n')]"),
    ("edit f", "call rename('f', 'n')", "[bufname('%'), filereadable('f')]"),
]

READS = [*NAMED, *OPTIONED, *EXPANDED, *FACTS, *READ, *WILD, *FIND, *STRINGS, *DIRECTORIES]

PROBE = r"""
set shell=/bin/sh noswapfile
function! g:Within(command, after)
  execute a:command
  return eval(a:after)
endfunction
lua << END
local uv = vim.uv
local function remove(path)
  local stat = uv.fs_lstat(path)
  if not stat then return end
  if stat.type == 'directory' then
    uv.fs_chmod(path, 448)
    local scan = uv.fs_scandir(path)
    while scan do
      local name = uv.fs_scandir_next(scan)
      if not name then break end
      remove(path .. '/' .. name)
    end
    assert(uv.fs_rmdir(path))
  else
    assert(uv.fs_unlink(path))
  end
end
local function put(path, text, mode)
  local file = assert(io.open(path, 'wb'))
  file:write(text)
  file:close()
  assert(uv.fs_chmod(path, mode or 420))
end
local root = uv.cwd()
local fresh -- the lines of Tree() for a tree that no case changed
local changed = true
local function build()
  remove('w')
  for _, name in ipairs({ 'w', 'w/d', 'w/d/sub', 'w/e', 'w/ro', 'w/closed' }) do
    assert(uv.fs_mkdir(name, 493))
  end
  put('w/f', 'one\ntwo\n')
  put('w/g', 'old g\n', 384)
  put('w/d/g', 'inner\n')
  put('w/d/sub/h', 'deep\n')
  put('w/exe', '#!/bin/sh\n', 493)
  put('w/empty', '')
  put('w/한', 'k\n')
  put('w/ro/in', 'in\n')
  put('w/closed/in', 'in\n')
  put('w/locked', 'secret\n', 0)
  for name, target in pairs({ l = 'f', dl = 'd', broken = 'nowhere', loop = 'loop' }) do
    assert(uv.fs_symlink(target, 'w/' .. name))
  end
  assert(uv.fs_chmod('w/ro', 365))
  assert(uv.fs_chmod('w/closed', 0))
end
-- What is on disk, read without the functions under test.
local function Tree()
  local lines = {}
  local function walk(path)
    local scan = uv.fs_scandir(root .. '/' .. path)
    local names = {}
    while scan do
      local name = uv.fs_scandir_next(scan)
      if not name then break end
      names[#names + 1] = name
    end
    table.sort(names)
    for _, name in ipairs(names) do
      if path == 'home' and name:sub(1, 1) == '.' then goto next end -- the editor's own state
      local own = path .. '/' .. name
      local full = root .. '/' .. own
      local stat = uv.fs_lstat(full)
      local text = ''
      if stat.type == 'link' then
        text = uv.fs_readlink(full)
      elseif stat.type == 'file' then
        local file = io.open(full, 'rb')
        text = file and file:read('*a') or '-'
        if file then file:close() end
        text = #text .. ':' .. text:sub(1, 200)
      end
      lines[#lines + 1] = ('%s %s %o %s'):format(own, stat.type, stat.mode % 4096, text)
      if stat.type == 'directory' then walk(own) end
      ::next::
    end
  end
  walk('w')
  walk('home')
  return lines
end
function Fresh()
  assert(uv.chdir(root))
  if changed then
    build()
    fresh = fresh or Tree()
    changed = false
  end
end
-- What a case took from the fresh tree and what it added.
function Changes()
  local before, answer = {}, {}
  for _, line in ipairs(fresh) do
    before[line] = true
  end
  for _, line in ipairs(Tree()) do
    if not before[line] then answer[#answer + 1] = '+' .. line end
    before[line] = nil
  end
  for _, line in ipairs(fresh) do
    if before[line] then answer[#answer + 1] = '-' .. line end
  end
  changed = #answer > 0
  return table.concat(answer, '\n')
end
local out = assert(io.open('out', 'ab'))
function Emit(text)
  out:write((text:gsub('[\\\n\r]', { ['\\'] = '\\\\', ['\n'] = '\\n', ['\r'] = '\\r' })), '\n')
  out:flush()
end
END
let s:root = getcwd()
function! s:Reset(writes)
  silent! tabonly!
  silent! only!
  autocmd! parity
  if bufnr('$') > 1 || bufname('%') !=# '' || &modified
    silent! %bwipeout!
  endif
  silent! argdelete *
  set noautochdir wildignore& suffixes& path& suffixesadd& cdpath& wildignorecase& fileignorecase&
  set ignorecase& smartcase& magic& gdefault& cpoptions& regexpengine& isfname& shell=/bin/sh
  let [$PATH, $HOME] = s:environment
  if a:writes
    lua Fresh()
  endif
  execute 'cd' s:root .. (a:writes ? '/w' : '/r')
endfunction
augroup parity
augroup END
let s:environment = [$PATH, $HOME]
let s:start = str2nr($PARITY_START)
let s:clean = 0
for [s:writes, s:commands] in json_decode(join(readfile('cases.json')))[s:start :]
  let s:answer = []
  for s:mode in ['', 'silent!']
    if s:writes || !s:clean
      call s:Reset(s:writes)
    endif
    let s:clean = !s:writes && len(s:commands) == 1
    let g:R = 'unset'
    try
      call add(s:answer, execute(s:commands, s:mode ==# '' ? 'silent' : s:mode))
    catch
      call add(s:answer, v:exception)
    endtry
    call add(s:answer, g:R)
    if s:writes
      call add(s:answer, v:lua.Changes())
    endif
  endfor
  call v:lua.Emit(string(s:answer))
endfor
qa!
"""


def build(top: Path) -> None:
    """The tree that the cases that only read look at, with a home and a place for the ones that write."""
    r = top / "r"
    for name in ("home", "r/dir/sub", "r/dir/.hid", "r/bin", "r/emptydir", "r/nodir", "r/rofolder", "r/com,ma", "r/sp ace", "r/br[ack]et", "r/한글", "r/find/a/b/c/d", "links/real"):
        (top / name).mkdir(parents=True)
    files = {
        "a.txt": b"one\ntwo\nthree\n", "nonl": b"one\ntwo", "crlf": b"one\r\ntwo\r\n\r\nx\ry\r\n", "bom": b"\xef\xbb\xbfone\n\xef\xbb\xbftwo\n", "bomonly": b"\xef\xbb\xbf", "nul": b"a\0b\n\0\n\0\0",
        "bytes": bytes(range(256)), "empty": b"", "onenl": b"\n", "cr": b"\r", "s.o": b"", "s.c": b"", "s.h": b"", "s.bak": b"", "s~": b"", "ss": b"", ".hidden": b"h\n", "star*": b"", "starx": b"", "new\nline": b"nl\n", "한글.txt": b"k\n",
        "noread": b"no\n", "ro.txt": b"ro\n", "exe": b"#!/bin/sh\n", "bin/tool": b"#!/bin/sh\n", "bin/plain": b"", "dir/a.txt": b"in dir\n", "dir/sub/deep.c": b"", "dir/sub/x.h": b"", "dir/.hid/f": b"", "com,ma/f,ile.txt": b"", "com,ma/f.txt": b"",
        "sp ace/fi le.txt": b"", "sp ace/f.txt": b"", "br[ack]et/f.txt": b"", "한글/f.txt": b"", "../links/real/a.txt": b"", "../home/home.txt": b"home\n",
        **{f"find/{sub}f.txt": b"" for sub in ("", "a/b/", "a/b/c/d/")},
    }
    for name, text in files.items():
        (r / name).write_bytes(text)
        (r / name).chmod(0o644)
    links = {
        "link": "a.txt", "dlink": "dir", "broken": "nowhere", "loop1": "loop2", "loop2": "loop1", "loopself": "loopself", "chain1": "chain2", "chain2": "./chain3", "chain3": "dir/../a.txt", "../links/up": "../r/a.txt", "../links/dir": "real/",
        "../links/abs": "/dev/null", "../links/dot": ".", "../links/dotdot": "..", "../links/deep": "../r/dlink/sub", "../links/slash": "../r/dir//sub/",
    }
    for name, target in links.items():
        (r / name).symlink_to(target)
    os.mkfifo(r / "fifo")
    for name, mode in {"exe": 0o755, "bin/tool": 0o755, "ro.txt": 0o444, "noread": 0, "nodir": 0, "rofolder": 0o555}.items():
        (r / name).chmod(mode)


def open_up(top: Path) -> None:
    """Give the directories without permission back to their owner, so that the tree can be removed."""
    for name in ("r/nodir", "r/rofolder", "w/ro", "w/closed"):
        if (top / name).is_dir():
            (top / name).chmod(0o755)


def probe(binary: Path, cases: list[tuple[bool, list[str]]]) -> list[str]:
    """One line for each case. The editor starts again after a case that ends it."""
    with same_directory() as top:
        build(top)
        (top / "cases.json").write_text(json.dumps(cases))
        (top / "probe.vim").write_text(PROBE)
        out = top / "out"
        out.touch()
        env = editor_env(binary, top / "home", TMPDIR=str(top))
        env["PATH"] = f"{top}/r/bin:/usr/bin:/bin"
        lines: list[str] = []
        try:
            while len(lines) < len(cases) and sum(line.startswith(ENDED) for line in lines) < 5:
                try:
                    run = subprocess.run(
                        [str(binary), "--clean", "--headless", "-n", "-i", "NONE", "-S", "probe.vim"],
                        check=False, cwd=top, env=env | {"PARITY_START": str(len(lines))}, stdin=subprocess.DEVNULL, capture_output=True, timeout=240,
                    )
                    end = f"exit {run.returncode}: {run.stderr.decode(errors='replace')[-600:]}"
                except subprocess.TimeoutExpired:
                    end = "no end after 240 s"
                lines = out.read_bytes().decode(errors="backslashreplace").replace(str(top), "<top>").split("\n")[:-1]
                if len(lines) < len(cases):
                    lines.append(f"{ENDED}{end}")
                    with out.open("ab") as file:
                        file.write(lines[-1].replace("\n", " ").encode() + b"\n")
        finally:
            open_up(top)
        return lines


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not ORACLE.is_file():
        print("file_functions_parity: skipped, no nvim 0.12.6")
        return 0
    rows = [(writes, (case,) if isinstance(case, str) else case) for writes, table in ((False, READS), (True, WRITES)) for case in table]
    cases = [(writes, [*row[:-1], f"let g:R = {row[-1]}"]) for writes, row in rows]
    failures = [
        f"{' | '.join(row)}\n  got  {got}\n  nvim {want}"
        for (_, row), got, want in zip(rows, probe(binary, cases), probe(ORACLE, cases))
        if got != want
    ]
    for failure in failures[:50]:
        print(f"FAIL {failure}")
    if failures:
        print(f"file_functions_parity: {len(failures)} of {len(rows)} cases differ from nvim 0.12.6")
    else:
        print(f"file_functions_parity: {len(rows)} cases match nvim 0.12.6")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
