#!/usr/bin/env python3
"""What the arguments of every Ex command complete to, against nvim 0.12.6.

Every command name gets the same set of argument tails (empty, blank, words, escaped blanks,
delimited patterns, chained commands, a bang, ranges, modifiers); `getcompletiontype()` names the
context and `getcompletion()` shows the pattern that was cut out of the line. A second set asks for
the forms that `:filetype`, `:breakadd`, `:language`, `:unlet`, `:scriptnames`, `:filter`,
`:match`, `:s`, `:isearch`, `:command`, `:set` and user commands parse themselves.

`getcompletion('scriptnames 1', 'cmdline')` crashes nvim (a NULL pattern): rvim alone is asked and
must find nothing. Typed on the command line, both are compared.

A third set compares the whole lists of the names that completion asks for one after the other.

Usage: cmdline_context_matrix_parity.py [RVI_BINARY]
"""
# mode: Lua startup (--clean, an isolated home)
import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
from _editor_env import editor_env, oracle_path  # noqa: E402

TAILS = [
    "", " ", "  ", " a", " a b", " a\\ b", " a\\", " a\tb ", "!", "!a", "! a", " /x/", " /x/ ", " /x",
    " /x/ | ", " /x/|se", " x | s", " x \" c", " +x a", " ++ff=u", " ++ff", " ++enc=x a", " >", " >> a",
    " $H", " e\u0301a \u65e5\u672c", " \x16| a", " @\"x", " 1 /x/ | s", " *", " <c",
]
FORMS = [
    "w >a", "w>>a", "w >> /us", "w!a", "w !ls /us", "w ++ff=dos !ls /us", "w! >>a", "up >>a", "up !a", "r!ls /us", "r! a", "r !ls /us", "r!",
    "<<< a", "< < a", "<<<<", ">> > a", "><> a", "> 3", "e ++ff=unix ++enc=latin1 /us", "e ++ff=unix\t/us", "e ++ff=unix", "e ++ ++ff=",
    "e +se\\ nu /us", "e +se\\ nu", "e +se\\", "e +/a\\ b/\t/us", "e +", "e + /us", "vert sp +se\\ n", "redir @\"a|se n", "redir @a\"x|se",
    "redir >> /us", "\\/a", "\\/se n", "\\xse", "\\?,\\&se n", "'", "'a", "/a\\", "/a\\/b", "?", "1;/x\\/y/+3 se n", "#! x", "* se n", "*",
    "normal a|se n", "exe \"a|se n", "let a=\"b|se n", "se nu \\| x", "se nu \\\" x", "se nu \x16\" x", "se nu \x16\x16| se n",
    "se nu \x16\u65e5| se n", "se nu \x16", "se a\u0301| se n", "e a\u0301\\ b /us", "e a\u00a0b /us", "e a\x0bb /us", "e ++ff=a\x0b/us",
    "se nu\nse n", "|", "||se n", "\n", " \t:|\"", "1|se n", "1\"a", "1,\"", "echo 1|2|se n", "bar | \"x", "w|\"",
    "filetype plugin ", "filetype plugin indent o", "filetype indent  ", "filetype  pl", "filetype off x",
    "breakadd func ", "breakadd func 3 s:a", "breakadd func 3x", "breakadd file 12", "breakadd file 12 ru",
    "breakadd expr v:a", "breakadd here ", "breakdel ", "breakdel f", "breakdel file 1 a", "profile start a",
    "profile func ", "profdel func ", "profdel ", "language m", "language messages  C", "language ctype ",
    "language x y", "language collate", "unlet v:se", "unlet! a $PAT", "unlet $", "unlet a b c",
    "scriptnames  a", "scriptnames ", "filter /a/ se", "filter /a/", "filter a se nu",
    "filter! /a\\/b/ map", "filter a", "filter /a", "match Sea", "match Search /a/ | se", "match Search /a\\/b/",
    "match none", "match | se", "match", "2match Search #a# | se nu", "s/a/b/ | se", "s/a\\/b/c/g | se",
    "s/a/b\" se", "s", "s/", "s/a", "s#a#b# # se", "s/[/]/x/|se", "%s/\u65e5/x/|se", "sno/a/b/|se",
    "&& | se", "g/a/s/b/c/ | se", "g/a\\/b/se n", "g!/a/", "v/a", "g", "g/", "isearch /a/ | se",
    "isearch 3 /a/ x", "isearch /a", "dlist 2 /a\\/b/ | se", "command -nargs=", "command -n", "command -nargs=* Fo",
    "command -complete=fi", "command -complete=custom,", "command -bang -range -complete=file Foo e", "command Foo",
    "command Foo se", "command! -addr=l", "command -buffer Foo se nu", "command -bar -x", "delcommand C",
    "set", "set ", "set no", "set noic", "set inv", "set invnu", "set nu=", "set noic=", "set ts=", "set ts:",
    "set dir=", "set dir+=/t", "set dir-=", "set path=/usr,/b", "set path=a\\ b", "set tags=/us", "set cdpath=/u",
    "set ft=lu", "set syntax=lu", "set keymap=", "set sps=file:/u", "set sps=b", "set wop-=", "set fo-=", "set ww^=",
    "set all", "set all&", "set ts?", "set ts&", "set ts!", "set t_xx=a", "set <F1>=a", "set <F1", "set <M-x>=", "set xyz=",
    "set ic nu", "set ic no", "set ts=4 ", "set ts=4\\ ", "setlocal ft=vi", "setglobal nobu", "set bg=l", "set guicursor=",
    "One a\\ b c", "One e\u0301 \\\\ x", "OneX /us", "OneMenu Fi", "OneMap <", "OneCmd se", "OneBuf X", "OneBar a|se",
    "OneBar a", "OneNone a", "OneCust a", "OneL a", "loc a b", "Loc a b", "On", "OneB", "Ambi", "AmbiX", "one a",
    "silent! 3verbose vert sp a", "keepjumps lockmarks se", "1,$s/a/b/|se", "'a,'bd | se", ":::  se n", "\"a", "|se",
    "k", "ka", "ke", "kee", "sil", "sgn", "sIc", "dl", "dp", "Xx", "X", "3", "3,", "/a/s", "?a?,/b/s/x/y/|se", "tab 3sp a",
    "botright 3 sp", "windo se", "bufdo! e", "argdo %s/a/b/|se", "cdo s/a/b/|se nu", "autocmd BufRead *.c se", "autocmd ",
    "autocmd grp BufE", "augroup g", "doautocmd BufR", "hi def link Se", "hi Search guifg", "hi clear S", "sign define",
    "sign place 1 line=2 na", "sign unplace ", "syn clear", "syn keyword a", "syn on", "echohl Se", "nmap <bu", "nmap <buffer> <l",
    "unmap ", "iabbrev <e", "menu Fi", "amenu ", "emenu ", "unmenu ", "runtime START sy", "runtime sy", "echo v:se", "echo a.v:se",
    "let a", "let a = v:se", "let g:", "let &t", "let &l:t", "let $H", "if a && v:se", "call str", "for i in ran", "exe 'a'.str", "lua vim.a",
    "=vim.fn.str", "checkhealth vim", "packadd ", "retab -", "argadd a b", "argdelete a b", "bdelete a b", "buffer a", "history a",
    "syntime ", "messages c", "mapclear <", "compiler ", "colorscheme def", "ownsyntax lu", "tag a", "tjump a", "find ", "cd /u",
    "edit ++ff=d /u", "edit +se /u", "edit +/a\\ b /u", "write >> /u", "write !ec", "read !ec a", "read! /u", "!ec", "!ec /u", "terminal ec",
    "trust ++de", "trust ++x ", "lsp ", "lsp res", "wincmd ", "diffget ", "diffput a", "helpgrep a", "normal! a|b", "lockvar a", "delfunction s",
]

# One line for every list of names that completion goes through by its index. Each is asked for whole,
# with a pattern, and with 'wildoptions' "fuzzy".
NAMES = [
    "filetype ", "filetype plugin ", "filetype indent ", "filetype plugin indent ", "mapclear ", "messages ", "retab ",
    "delcommand ", "command -addr=", "command -", "command -nargs=", "command -complete=", "profile ", "language ",
    "language messages ", "echo $HO", "e ~", "breakadd ", "breakdel ", "profdel ", "checkhealth ",
    "history ", "let ", "let g:", "call ", "call g:", "delfunction ", "echo ", "echo b:", "emenu ", "emenu Top.", "emenu Top.Sub.",
    "menu ", "menu Top.", "syntax ", "syntax case ", "syntax spell ", "syntax sync ", "syntax list @", "syntime ", "highlight ", "highlight link ",
    "autocmd ", "autocmd Grp", "augroup ", "doautocmd ", "sign ", "sign define One ", "sign place 1 ", "sign unplace ", "sign jump ",
    "sign undefine ", "sign place 1 name=", "sign place 1 group=", "sign list ", "argdelete ", "Late", "", "e ++", "e ++ff=", "e ++enc=",
    "e ++bad=", "set ff=", "set fencs=", "set fcs=", "set lcs=", "set ei=", "set ei=-", "set winhl=", "setlocal eiw=", "set eiw=-",
]
NAME_PATTERNS = ["", "a", "S", "e", "Gr", "Top", "b:", "On"]

PROBE = r"""
local spec = vim.json.decode(io.open(os.getenv('SPEC')):read('*a'))
vim.cmd([[
fun! Cust(a, l, p)
  return [a:a . '|' . a:l . '|' . a:p]
endfun
com! -nargs=* -complete=customlist,Cust One
com! -nargs=* -complete=file OneX
com! -nargs=* -complete=menu OneMenu
com! -nargs=* -complete=mapping OneMap
com! -nargs=* -complete=command OneCmd
com! -nargs=* -complete=buffer OneBuf
com! -nargs=* -bar -complete=option OneBar
com! -nargs=* OneNone
com! -nargs=* -complete=custom,Nope OneCust
com! -buffer -nargs=* -complete=customlist,Cust Loc
com! -buffer -nargs=* -complete=event Ambi1
com! -nargs=* -complete=option Ambi2
let g:abc = 1
let $PATHX = 'x'
nmap <leader>zz x
]])
local function one(line)
  local kind = { pcall(vim.fn.getcompletiontype, line) }
  local ok, list = pcall(vim.fn.getcompletion, line, 'cmdline')
  local shown = list
  if ok then
    shown = { #list, list[1] or '', list[#list] or '' }
  end
  return { kind = kind, ok = ok, list = shown, error = vim.v.errmsg }
end
local result = {}
for _, line in ipairs(spec.forms) do result[line] = one(line) end
for _, name in ipairs(vim.fn.getcompletion('', 'command')) do
  if name:find('^%l') then
    for _, tail in ipairs(spec.tails) do
      local ok, kind = pcall(vim.fn.getcompletiontype, name .. tail)
      result[name .. tail] = { ok, kind }
    end
  end
end
for _, line in ipairs({ 'scriptnames 1', 'scriptnames 12 ', 'scriptnames x', 'filetype pl', 'language m' }) do
  vim.api.nvim_feedkeys(vim.keycode(':' .. line .. '<Tab><Home>"<CR>'), 'tx', false)
  result['typed ' .. line] = vim.fn.getreg(':')
end
if spec.null_pattern then
  result.null_pattern = { vim.fn.getcompletion('scriptnames 1', 'cmdline'), vim.fn.getcompletiontype('scriptnames 1') }
end
vim.cmd([[
args aa.txt bb\\ file.txt x.lua
fun! Later(...)
endfun
fun! Lone()
endfun
fun! g:Glob(a)
endfun
let g:dict = {}
fun! g:dict.inner()
endfun
let g:Ref = {-> 1}
let b:one = 1
let w:two = 1
let t:three = 1
com! Later echo
com! -buffer Later echo 1
com! -buffer LateLocal echo 1
augroup GrpOne
  au!
  au BufRead *.zz echo
augroup END
augroup GrpTwo
augroup END
augroup! GrpTwo
sign define One text=>> texthl=Search
sign define Other text=xx
sign place 3 line=1 name=One group=GrpSigns buffer=1
sign place 4 line=1 name=Other buffer=1
menu Top.Run :echo<CR>
menu Top.-Sep- :
menu Top.Sub.Deep\\.dot :echo<CR>
nmenu Top.Normal\ only.x :echo<CR>
syn cluster OneCluster contains=NONE
syn cluster Second contains=NONE
hi GrpColor guifg=red
hi GrpEmpty guifg=red
hi clear GrpEmpty
]])
for _, wildoptions in ipairs({ '', 'fuzzy' }) do
  vim.o.wildoptions = wildoptions
  for _, line in ipairs(spec.names) do
    for _, pattern in ipairs(spec.patterns) do
      local key = 'names ' .. wildoptions .. ':' .. line .. pattern
      result[key] = { pcall(vim.fn.getcompletion, line .. pattern, 'cmdline') }
    end
  end
end
io.open(os.getenv('OUT'), 'w'):write(vim.json.encode(result))
"""


def run(binary: str, null_pattern: bool = False) -> dict:
    with tempfile.TemporaryDirectory(prefix="cmdline_context_") as tmp:
        home = Path(tmp).resolve()
        work = home / "w"
        work.mkdir()
        for name in ("aa.txt", "bb file.txt", "x.lua"):
            (work / name).write_text("a\n")
        (home / "probe.lua").write_text(PROBE)
        (home / "spec.json").write_text(json.dumps({"forms": FORMS, "tails": TAILS, "null_pattern": null_pattern, "names": NAMES, "patterns": NAME_PATTERNS}))
        out = home / "out.json"
        env = editor_env(binary, home, SPEC=str(home / "spec.json"), OUT=str(out))
        proc = subprocess.run(
            [str(Path(binary).absolute()), "--clean", "--headless", "-n", "-S", str(home / "probe.lua"), "+qa!"],
            cwd=work, env=env, capture_output=True, text=True, errors="replace", timeout=240,
        )
        if not out.exists():
            raise SystemExit(f"FAIL: {binary}: no result\n{proc.stderr[-2000:]}")
        return json.loads(out.read_text().replace(str(home), "HOME"))


def main() -> int:
    binary = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rvi")
    want, got = run(str(oracle_path())), run(binary, null_pattern=True)
    want["null_pattern"] = [[], ""]
    lines = [line for line in want if want[line] != got.get(line)]
    lines += [line for line in got if line not in want]
    for line in lines[:25]:
        print(f"  {line!r}\n    nvim {want.get(line)}\n    rvim {got.get(line)}", file=sys.stderr)
    if lines:
        print(f"FAIL: cmdline_context_matrix_parity ({len(lines)} of {len(want)} lines differ)", file=sys.stderr)
        return 1
    print(f"PASS: cmdline_context_matrix_parity ({len(want)} lines)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
