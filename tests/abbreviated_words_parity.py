#!/usr/bin/env python3
"""Words in command arguments are cut short, written in capitals or made longer as in nvim 0.12.6.

nvim compares many of them only over the length that was typed, so `:his a 2` is `:his all 2`, and
others need the whole word. Every word below is tried in every length, in both cases and with a tail;
each case records what the command says and what it changed.

Usage: abbreviated_words_parity.py [rvi-binary]
"""

from __future__ import annotations

import sys
from pathlib import Path

from _autocmd_cases import run_cases
from _nvim_oracle import pinned_nvim

ROOT = Path(__file__).resolve().parents[1]

SCRIPT = r"""
set wildoptions=
func! List(lead, line, pos) abort
  return ['one', 'two']
endfunc
func! Reset2() abort
  silent! comclear
  silent! breakdel *
  silent! sign undefine s
  silent! highlight clear Mine
  silent! highlight clear Other
  silent! syntax clear
  silent! syntax case match
  silent! aunmenu Mine
  silent! autocmd! T
  set eventignore= guicursor& diffopt& signcolumn& cursorlineopt& wildmode& switchbuf& virtualedit& fileformat=unix
  match none
  for i in range(3)
    for kind in [':', '/', '=', '@', '>']
      call histdel(kind, 'v' .. i)
      call histadd(kind, 'v' .. i)
    endfor
  endfor
endfunc
func! Case(case) abort
  let [setup, command, probe] = a:case
  call Reset2()
  silent! exe setup
  let result = 0
  try
    let said = execute(command, '')
  catch
    let said = v:exception
  endtry
  " The numbers of the history go on from case to case.
  let said = substitute(said, '\n\zs[> ]\s*\d\+\ze  v', 'N', 'g')
  try
    let result = eval(probe)
  catch
    let result = v:exception
  endtry
  return [said, substitute(string(result), '\n\zs[> ]\s*\d\+\ze  v', 'N', 'g')]
endfunc
"""
HISTORIES = ["cmd", "search", "expr", "input", "debug", "all"]
# (words, setup, command with @ for the word, what to look at afterwards)
TABLE = [
    (["gettext", "fork", "iconv", "unix", "linux", "mac", "nvim", "vim_starting"], "", "echo has('@')", "0"),
    (HISTORIES, "", "history @", "0"),
    (HISTORIES, "", "history @ -1", "0"),
    (HISTORIES, "", "history @-2,", "0"),
    (HISTORIES, "", "history @ ,-1", "0"),
    (HISTORIES, "", "history @ -2,-1", "0"),
    (HISTORIES, "", "history @ x", "0"),
    (HISTORIES, "", "history @|echo 'next'", "0"),
    (HISTORIES, "", "echo histadd('@', 'new')", "[histget(':'), histget('/'), histget('='), histget('@'), histget('>')]"),
    (HISTORIES, "", "echo histget('@')", "histnr('@') < 0"),
    (HISTORIES, "", "echo histdel('@')", "[histget(':'), histget('/'), histget('='), histget('@'), histget('>')]"),
    (["bang", "buffer", "register", "keepscript", "bar"], "", "command -@ Mine echo 1", "execute('command Mine') .. string(nvim_get_commands({}))"),
    (["nargs=1", "nargs=*", "range", "range=3", "range=%", "count", "count=2", "addr=lines", "addr=tabs", "addr=other",
      "complete=file", "complete=buffer", "complete=customlist,List"], "",
     "command -nargs=* -@ Mine echo 1", "execute('command Mine')"),
    (["nargs", "range", "count", "complete", "addr", "bang", "buffer", "bar", "register"], "", "echo 1",
     "getcompletion('command -@', 'cmdline')"),
    (["nargs", "complete", "addr"], "", "echo 1", "getcompletion('command -@=', 'cmdline')"),
    (["args>", "f-args>", "q-args>", "bang>", "count>", "line1>", "line2>", "range>", "lt>", "reg>", "register>", "mods>"],
     "command -nargs=* -range -bang -register Mine echo '<@'", "silent 1Mine! x yy", "execute('1Mine! x yy')"),
    (["on", "off", "enable", "reset", "manual", "clear", "case", "list", "sync", "spell", "conceal", "iskeyword", "cluster", "keyword",
      "match", "region", "foldlevel", "include"], "syntax keyword Mine foo", "syntax @", "get(g:, 'syntax_on', 2)"),
    (["match", "ignore"], "", "syntax case @", "execute('syntax case')"),
    (["on", "off"], "", "syntax conceal @", "execute('syntax conceal')"),
    (["toplevel", "notoplevel", "default"], "", "syntax spell @", "execute('syntax spell')"),
    (["start", "minimum"], "", "syntax foldlevel @", "execute('syntax foldlevel')"),
    (["clear"], "", "syntax iskeyword @", "execute('syntax iskeyword')"),
    (["clear", "ccomment", "fromstart", "linecont", "match", "region", "lines=3", "minlines=3", "maxlines=4", "linebreaks=1"], "",
     "syntax sync @", "execute('syntax sync')"),
    (["add=Mine", "remove=Mine", "contains=Mine"], "", "syntax cluster Clu @", "execute('syntax list @Clu')"),
    (["contained", "transparent", "skipwhite", "skipnl", "skipempty", "conceal", "concealends", "display", "extend", "fold",
      "nextgroup=Mine", "contains=ALL", "containedin=ALL", "cchar=x"], "", "syntax match Mine /foo/ @",
     "execute('syntax list Mine')"),
    (["contained", "transparent", "oneline", "keepend", "excludenl", "matchgroup=Other"], "",
     "syntax region Mine @ start=/a/ end=/b/", "execute('syntax list Mine')"),
    (["start=/a/", "end=/b/", "skip=/c/"], "", "syntax region Mine start=/x/ @ end=/y/", "execute('syntax list Mine')"),
    (["ALL", "ALLBUT", "TOP", "CONTAINED"], "", "syntax match Mine /foo/ contains=@,Other", "execute('syntax list Mine')"),
    (["case", "spell", "sync", "list", "keyword", "region", "match", "clear", "cluster"], "", "echo 1",
     "getcompletion('syntax @ ', 'cmdline')[:20]"),
    (["default", "clear", "link"], "highlight Mine gui=bold", "highlight @ Mine", "execute('highlight Mine')"),
    (["default", "clear", "link"], "highlight Mine gui=bold", "highlight @ Mine Other", "execute('highlight Mine')"),
    (["default", "clear", "link"], "highlight Mine gui=bold", "highlight @ Mine gui=italic", "execute('highlight Mine')"),
    (["link"], "highlight Mine gui=bold", "highlight default @ Other Mine", "execute('highlight Other')"),
    (["bold", "italic", "underline", "undercurl", "underdouble", "reverse", "inverse", "standout", "strikethrough",
      "nocombine", "altfont", "none", "bold,italic"], "", "highlight Mine gui=@ cterm=@", "execute('highlight Mine')"),
    (["term=bold", "cterm=bold", "ctermfg=red", "ctermbg=1", "gui=bold", "guifg=red", "guibg=NONE", "guisp=bg", "font=x",
      "blend=3", "start=x", "stop=x", "ctermul=2"], "", "highlight Mine @", "execute('highlight Mine')"),
    (["red", "darkblue", "none", "bg", "fg", "lightgrey", "#a0b0c0"], "", "highlight Mine guifg=@", "execute('highlight Mine')"),
    (["red", "darkblue", "none", "bg", "fg", "lightgrey"], "", "highlight Mine ctermfg=@", "execute('highlight Mine')"),
    (["none"], "", "match @", "getmatches()"),
    (["none"], "", "match @ /x/", "getmatches()"),
    (["define", "undefine", "list", "place", "unplace", "jump"], "sign define s text=>>", "sign @ s", "sign_getdefined()"),
    (["icon=x", "linehl=Mine", "texthl=Mine", "culhl=Mine", "numhl=Mine", "priority=3"], "", "sign define s @",
     "sign_getdefined()"),
    # A text of more than two cells makes nvim write into the next field, so only the text is compared.
    (["ab", "\u754c", "a\u754c", "\\ a", "a\t", "\t"], "sign define s text=>>", "sign define s text=@",
     "map(sign_getdefined(), {_, s -> get(s, 'text')})"),
    (["text=ab"], "", "sign define s @", "map(sign_getdefined(), {_, s -> get(s, 'text')})"),
    (["line=1", "name=s", "group=g", "priority=3", "buffer=1", "file=x"], "sign define s text=>>", "sign place 5 line=1 name=s @",
     "map(sign_getplaced('%', {'group': '*'}), 'v:val.signs')"),
    (["*", "group=*", "buffer=1", "group=g"], "sign define s text=>>", "sign unplace @", "0"),
    (["func", "file", "here", "expr"], "", "breakadd @ 1 foo", "execute('breaklist')"),
    (["func", "file", "here", "expr"], "", "breakadd @", "execute('breaklist')"),
    (["func", "file", "here", "*"], "breakadd func 1 foo", "breakdel @ 1 foo", "execute('breaklist')"),
    (["messages", "ctype", "time", "collate"], "", "language @", "0"),
    (["messages", "ctype", "time", "collate"], "", "language @ C", "0"),
    (["messages", "ctype", "time", "collate"], "", "echo 1", "len(getcompletion('language @ ', 'cmdline')) > 0"),
    (["START", "OPT", "PACK", "ALL"], "", "runtime @ none.vim", "0"),
    (["START", "OPT", "PACK", "ALL"], "", "echo 1", "getcompletion('runtime @ syntax/viminfo', 'cmdline')"),
    (["plugin", "indent", "on", "off", "detect", "plugin indent on", "indent off"], "", "filetype @", "execute('filetype')"),
    (["clear"], "", "messages @", "0"),
    (["END"], "", "redir @", "0"),
    (["on", "off", "clear", "report"], "", "syntime @", "0"),
    (["start", "pause", "continue", "func", "file", "stop", "dump"], "", "profile @", "0"),
    (["<nomodeline>"], "autocmd T User X let g:hit = 1", "doautocmd @ User X", "get(g:, 'hit')"),
    (["all", "BufEnter", "-BufEnter", "all,-BufEnter"], "", "set eventignore=@", "&eventignore"),
    (["<buffer>", "<buffer=1>", "<buffer=abuf>"], "", "autocmd T BufEnter @ echo 1", "execute('autocmd T')"),
    (["++once", "++nested", "nested"], "", "autocmd T BufEnter * @ echo 1", "execute('autocmd T')"),
    (["<script>", "<silent>", "<special>", "icon=x.png"], "", "nmenu @ Mine.x :echo<CR>", "execute('nmenu Mine')"),
    (["enable", "disable"], "nmenu Mine.x :echo<CR>", "nmenu @ Mine.x", "execute('nmenu Mine')"),
    (["clear"], "", "menutranslate @", "0"),
    (["ver25", "hor10", "block", "blinkwait10", "blinkon10", "blinkoff10", "Mine", "Mine/Other"], "", "set guicursor=n:@",
     "&guicursor"),
    (["a", "n", "v", "ve", "o", "i", "r", "c", "ci", "cr", "sm", "t", "n-v-c"], "", "set guicursor=@:block", "&guicursor"),
    (["filler", "anchor", "context:3", "iblank", "icase", "iwhite", "iwhiteall", "iwhiteeol", "horizontal", "vertical",
      "foldcolumn:2", "hiddenoff", "closeoff", "followwrap", "indent-heuristic", "internal", "algorithm:myers",
      "algorithm:minimal", "algorithm:patience", "algorithm:histogram", "inline:none", "inline:simple", "inline:char",
      "inline:word", "linematch:4"], "", "set diffopt=@", "&diffopt"),
    (["no", "number", "yes", "yes:2", "auto", "auto:3", "auto:1-3"], "", "set signcolumn=@", "&signcolumn"),
    (["line", "both", "number", "screenline"], "", "set cursorlineopt=@", "&cursorlineopt"),
    (["longest", "full", "list", "lastused", "noselect", "longest:full", "list:lastused"], "", "set wildmode=@", "&wildmode"),
    (["useopen", "usetab", "split", "vsplit", "newtab", "uselast"], "", "set switchbuf=@", "&switchbuf"),
    (["block", "insert", "all", "onemore", "none"], "", "set virtualedit=@", "&virtualedit"),
    (["termcap", "nowrap", "invwrap", "wrap&vi", "wrap&vim", "wrap<"], "", "silent set @", "&wrap"),
    (["ff=dos", "fileformat=mac", "enc=latin1", "encoding=latin1", "bad=keep", "bad=drop", "bin", "nobin", "edit", "p"], "",
     "edit ++@ none.txt", "[&fileformat, &fileencoding, &binary]"),
    (["ff", "fileformat", "enc", "encoding", "bad", "bin", "nobin"], "", "echo 1", "getcompletion('edit ++@', 'cmdline')"),
    (["ff", "fileformat", "enc", "encoding", "bad"], "", "echo 1", "getcompletion('edit ++@=', 'cmdline')"),
    (["-buffer"], "command -buffer Mine echo 1", "delcommand @ Mine", "exists(':Mine')"),
    (["Next", "previous", "substitute", "print"], "", "command @ echo 1", "exists(':@')"),
    (["inf", "-inf", "nan", "+inf"], "", "echo str2float('@')", "str2float('@x')"),
    (["patch-8.1.1", "nvim-0.10", "vim_starting", "ttyin", "gui_running", "clipboard_working", "wsl"], "", "echo has('@')", "0"),
    (["FALLBACK"], "", "checkhealth_none @", "0"),
    (["<cword>", "<cWORD>", "<cfile>", "<sfile>", "<afile>", "<abuf>", "<amatch>", "<slnum>", "<stack>", "<cexpr>"], "",
     "silent echo '@'", "expand('@')"),
    (["<buffer>", "<nowait>", "<silent>", "<special>", "<script>", "<expr>", "<unique>"], "", "nmap @ gx9 1", "maparg('gx9', 'n')"),
    (["clear"], "", "@jumps", "0"),
]


def lengths(word: str) -> list[str]:
    """The word cut to every length, in capitals, in lower case and with something after it."""
    made = [word[:size] for size in range(len(word) + 1)]
    made += [cut.upper() for cut in made] + [cut.lower() for cut in made] + [word.capitalize(), word + "x", word + "=", word + "!"]
    return list(dict.fromkeys(made))


def main() -> int:
    rvi = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    if not rvi.is_file():
        print(f"abbreviated_words_parity: missing binary {rvi}")
        return 1
    cases = [[setup.replace("@", cut) if "'<@'" in setup else setup, command.replace("@", cut), probe.replace("@", cut)]
             for words, setup, command, probe in TABLE for word in words for cut in lengths(word)]
    want = run_cases(pinned_nvim(), SCRIPT, cases)
    got = run_cases(rvi, SCRIPT, cases)
    failed = 0
    for case, right, seen in zip(cases, want, got, strict=True):
        if right == seen:
            continue
        failed += 1
        if failed <= 20:
            print(f"FAIL {case}\n  nvim {right[:300]}\n  rvim {seen[:300]}")
    ended = sum(text.startswith("ENDED") for text in want)
    print(f"abbreviated_words_parity: {len(cases) - failed} of {len(cases)} cases as nvim 0.12.6 ({ended} end nvim)")
    return 1 if failed or ended else 0


if __name__ == "__main__":
    raise SystemExit(main())
