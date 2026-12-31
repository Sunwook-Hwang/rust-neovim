#!/usr/bin/env python3
"""What a command keeps while it runs user code is still right after that code changed it, as in nvim 0.12.6.

User code runs in the middle of a command: a callback of a walk over w:, t: or b:, a watcher of b:changedtick
(the buffer has no line at that moment), a completion function, the {skip} of searchpair(), a Progress
autocommand, 'statusline', 'foldexpr'. It closes the window or tab, wipes, empties or changes the buffer, or
puts another command line in place. Every case runs in an editor of its own; one that dies or hangs fails.
Where nvim itself dies or hangs, rvim only has to go on.
Usage: state_across_user_code_parity.py [rvi-binary] [--only text] [--all]
Without --all or --only it runs one case in seven, always the same ones (all take 8 minutes).
"""
from __future__ import annotations

import argparse
import concurrent.futures
import random
import subprocess
import sys
import tempfile
from pathlib import Path

from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]
FILES = {
    "a.txt": "".join(f"{n} (a [b)\n" for n in range(1, 10)),
    "b.txt": "x\ny\nz\n",
    "c.txt": "c1\nc2\n",
    "empty.txt": "",
}
# The first line of a case that nvim does not survive: its command line ends before the text that a match replaces.
ALONE = '" rvim alone\n'
START = r"""
set nocompatible nomore hidden noswapfile shortmess+=A laststatus=2 encoding=utf-8 foldlevel=0
let g:o = []
let g:struck = 0
func Note(what)
  call add(g:o, substitute(string(a:what), '[^ '']*/\ze[^/ '']*', '', 'g'))
endfunc
func Try(command)
  try
    exe a:command
  catch
    call Note(v:exception)
  endtry
endfunc
func Strike(...)
  let g:struck += 1
  if g:struck <= get(g:, 'most', 1)
    call Try(g:body)
  endif
  return get(g:, 'answer', 0)
endfunc
edit c.txt
edit b.txt
edit a.txt
let g:held = bufnr()
"""
END = r"""
if exists('#Held')
  autocmd! Held
endif
set statusline= laststatus=1 winbar= statuscolumn=
call Note([winnr('$'), tabpagenr('$'), winnr(), bufname(), line('$'), getpos('.'), line("'["), line("']"), &modified, b:changedtick, v:errmsg])
for s:buf in getbufinfo()
  call Note([s:buf.bufnr, s:buf.listed, s:buf.loaded, s:buf.changed, len(s:buf.windows), getbufline(s:buf.bufnr, 1, '$')])
endfor
call Note(execute('messages'))
call Try('normal! ihello')
call Note([getline('.'), g:struck])
call writefile(g:o, $OUT)
qa!
"""


def walks() -> dict[str, str]:
    """A walk over the variables of a window, tab or buffer whose callback ends that scope."""
    cases = {}
    scopes = {
        "w:": ("split", {"close": "close!", "only": "wincmd w | only!", "tabonly": "tabnew | tabonly!"}),
        "t:": ("tabnew", {"tabclose": "tabclose!", "quit": "quit!", "tabonly": "tabnew | tabonly!"}),
        "b:": ("", {"wipe": "exe 'bwipeout!' g:held", "wipe all": "%bwipeout!", "unload": "exe 'bunload!' g:held",
                    "reload": "edit!", "delete": "exe 'bdelete!' g:held"}),
    }
    calls = {
        "foreach": "call foreach({s}, function('Strike'))",
        "foreach text": "call foreach({s}, 'call Strike()')",
        "filter": "call filter({s}, function('Strike'))",
        "mapnew": "call Note(sort(keys(mapnew({s}, function('Strike')))))",
        "map": "call map({s}, function('Strike'))",
        "nested": "call foreach({s}, {{k, v -> foreach({s}, function('Strike'))}})",
        "kept": "let g:kept = {s} | call foreach({s}, function('Strike')) | call Note(sort(keys(g:kept))) | let g:kept.more = 1"
                " | call Note(len(g:kept)) | unlet g:kept",
        "watched let": "call dictwatcheradd({s}, '*', 'Strike') | let {s}one = 5",
        "watched new": "call dictwatcheradd({s}, '*', 'Strike') | let {s}new = 5",
        "watched many": "call dictwatcheradd({s}, '*', 'Strike') | exe 'let {s}new = 5 | let {s}more = 6'",
        "watched unlet": "call dictwatcheradd({s}, '*', 'Strike') | unlet {s}one",
        "watched extend": "call dictwatcheradd({s}, '*', 'Strike') | call extend({s}, {{'one': 7, 'new': 8}})",
        "watched remove": "call dictwatcheradd({s}, '*', 'Strike') | call remove({s}, 'one')",
        "value": "let {s}new = Strike()",
        "value of an item": "let {s}list = [1, 2] | let {s}list[Strike()] = 5",
        "operator": "let {s}one += Strike()",
        "for": "for g:i in items({s}) | call Strike() | endfor",
    }
    for scope, (setup, bodies) in scopes.items():
        for body, command in bodies.items():
            for name, call in calls.items():
                for answer in (0, 1) if name in ("filter", "map", "foreach") else (1,):
                    # nvim writes into the list it has freed, and hands a last item that is no value to the callback.
                    alone = ALONE if name == "value of an item" and command != "edit!" else ""
                    cases[f"walk {scope} {name} {answer}, {body}"] = (
                        f"{alone}{setup}\nfor s:n in ['one', 'two', 'three']\n  let {scope}[s:n] = 1\nendfor\nlet g:answer = {answer}\n"
                        f"let g:body = \"{command}\"\ncall Try(\"{call.format(s=scope)}\")\n"
                        "let g:o = map(g:o, 'substitute(v:val, \"E685: Internal error\\\\zs.*\", \"\", \"\")')\nlet g:struck = 0\n")
    return cases


def reloads() -> dict[str, str]:
    """User code that asks for places in a buffer while the buffer has no line."""
    statusline = {name: f"set {option}={value} | redrawstatus! | redraw!" for name, (option, value) in {
        "percent": ("statusline", "%p%%"), "position": ("statusline", "%P"), "lines": ("statusline", "%l/%L,%c%V,%o"),
        "expression": ("statusline", "%{line('$')}%{line('.')}%{line2byte(line('$')+1)}"), "ruler": ("rulerformat", "%p%P%L"),
        "winbar": ("winbar", "%p%P%L"), "tabline": ("tabline", "%p%P%L"), "statuscolumn": ("statuscolumn", "%l%r%p"),
    }.items()}
    asks = {
        "file": "file", "ctrl-g": "exe \"normal! \\<C-g>\"", "2 ctrl-g": "exe \"normal! 2\\<C-g>\"", "g ctrl-g": "exe \"normal! g\\<C-g>\"",
        "percent jump": "normal! 50%", "goto": "goto 5", "last line": "$", "G": "normal! G", "gg": "normal! gg", "j": "normal! j",
        "k": "normal! k", "paragraph": "normal! }", "sentence": "normal! )", "word": "normal! w", "word back": "normal! b", "screen H": "normal! H",
        "screen L": "normal! L", "screen M": "normal! M", "half page": "exe \"normal! \\<C-d>\"", "page": "exe \"normal! \\<C-f>\"",
        "page back": "exe \"normal! \\<C-b>\"", "scroll": "exe \"normal! \\<C-e>\"", "z.": "normal! z.", "zb": "normal! zb",
        "match": "normal! %", "search": "call search('a')", "search back": "call search('a', 'b')", "searchpair": "call searchpair('(', '', ')')",
        "searchcount": "call Note(searchcount({'pattern': 'a'}))", "slash": "silent! normal! /a\\n",
        "line2byte": "call Note([line2byte(1), line2byte(2), byte2line(1), line2byte('$')])",
        "line functions": "call Note([line('$'), line('.'), line('w0'), line('w$'), col('$'), virtcol('$'), winline(), wincol()])",
        "getwininfo": "call Note(map(getwininfo(), {k, v -> [v.topline, v.botline, v.height, v.leftcol]}))",
        "getbufinfo": "call Note(map(getbufinfo(), {k, v -> [v.lnum, v.linecount, v.loaded]}))",
        "getline": "call Note([getline(1), getline(1, '$'), getbufline('%', 1, '$')])", "setline": "call Note(setline(1, 'new'))",
        "append": "call Note(append(0, 'new'))", "append last": "call Note(append('$', 'new'))", "delete": "silent! 1delete _",
        "deletebufline": "call Note(deletebufline('%', 1))", "insert": "normal! ix", "open": "normal! ox", "undo": "silent! undo",
        "put": "put ='new'", "join": "silent! join", "substitute": "silent! %s/a/b/", "global": "silent! global/a/p", "sort": "silent! sort",
        "write": "silent! write! out.txt", "read": "silent! read c.txt", "screenpos": "call Note(screenpos(0, 1, 1))",
        "cursor": "call Note(cursor(1, 1))", "winrestview": "call winrestview({'topline': 3, 'lnum': 4})", "winsaveview": "call Note(winsaveview())",
        "foldlevel": "call Note([foldlevel(1), foldclosed(1)])", "fold": "silent! 1fold", "indent": "call Note([indent(1), cindent(1), lispindent(1)])",
        "synID": "call Note(synID(1, 1, 1))", "matchadd": "call matchadd('Error', 'a') | redraw!", "print": "silent! 1print",
        "nvim lines": "call Note([nvim_buf_line_count(0), nvim_buf_get_lines(0, 0, -1, v:false)])",
        "nvim offset": "call Note([nvim_buf_get_offset(0, 0), nvim_buf_get_offset(0, 1)])",
        "nvim set": "call nvim_buf_set_lines(0, 0, -1, v:false, ['new'])", "nvim text": "call nvim_buf_set_text(0, 0, 0, 0, 0, ['new'])",
        "nvim cursor": "call Note(nvim_win_get_cursor(0)) | call nvim_win_set_cursor(0, [1, 0])",
        "nvim height": "call Note(nvim_win_text_height(0, {}))", "nvim extmark": "call nvim_buf_set_extmark(0, nvim_create_namespace('x'), 0, 0, {})",
        "nvim statusline": "call Note(nvim_eval_statusline('%p %P %L %l %o', {}).str)", "visual": "normal! VGd", "visual count": "exe \"normal! Vg\\<C-g>\\<Esc>\"",
        "increment": "exe \"normal! \\<C-a>\"", "marks": "call Note(getmarklist('%')) | mark a", "jumps": "silent! normal! ''",
        "undotree": "call Note(undotree().seq_last)", "diff": "diffthis | diffoff", "split": "split", "new": "new", "only": "only!",
        "list": "silent! 1list | silent! 1z", "retab": "silent! retab", "spell": "call Note(spellbadword())", "tag": "silent! tag x",
        "complete": "exe \"normal! ia\\<C-n>\\<Esc>\"", "format": "normal! gqG", "reindent": "normal! =G", "redraw": "redraw!",
    }
    steps = {"edit!": "edit!", "wipe all": "%bwipeout!", "wipe": "bwipeout!", "unload": "bunload!", "enew": "set nohidden | enew!"}
    cases = {}
    for step, command in steps.items():
        for name, ask in {**{f"{k} drawn": v for k, v in statusline.items()}, **asks}.items():
            if step in ("edit!", "wipe all") or name.endswith("drawn") or name in ("file", "ctrl-g", "getline", "nvim lines"):
                ask = ask.replace("'", "''")
                cases[f"reload {step}, {name}"] = (
                    f"let g:body = '{ask}'\nlet g:most = 3\ncall dictwatcheradd(b:, 'changedtick', 'Strike')\ncall Try('{command}')\n")
    return cases


def completions() -> dict[str, str]:
    """A completion function that puts another command line in place.

    The line is left, not executed: nvim runs bytes behind the end of the line that it shows.
    """
    lines = ["ab", "", "Foo", "Foo ", "Foo a", "Foo aa", "Foo aab", "Foo b", "Foo abcdef", "Foo a b c", "Bar abcdefgh", "Foo 가나", "가나다라"]
    keys = {"longest": r"\<C-l>", "tab": r"\<Tab>", "all": r"\<C-a>", "list": r"\<C-d>", "two tabs": r"\<Tab>\<Tab>", "tab, back": r"\<Tab>\<C-p>",
            "tab, left": r"\<Tab>\<Left>", "tab, up": r"\<Tab>\<Up>", "tab, down": r"\<Tab>\<Down>", "tab, cancel": r"\<Tab>\<C-e>",
            "tab, take": r"\<Tab>\<C-y>"}
    cases = {}
    for line in lines:
        for name, key in keys.items():
            for at in ("", ", 1", ", 4"):
                if at and name not in ("longest", "tab"):
                    continue
                for found in ("['aa', 'ab']", "['abc']", "[]", "['aaaa', 'aaab']"):
                    if found != "['aa', 'ab']" and name not in ("longest", "tab", "all"):
                        continue
                    cases[f"complete {name} {found}, {line!r}{at}"] = (
                        (ALONE if len(line.encode()) < 4 and name != "longest" else "") + f"func C(a, l, p)\n  call Strike()\n  return {found}\nendfunc\n"
                        "com! -nargs=* -complete=customlist,C Foo call Note(<q-args>)\ncom! -nargs=* Bar call Note(<q-args>)\n"
                        f"let g:body = \"call setcmdline('{line}'{at})\"\n"
                        f"call feedkeys(\":Foo a{key}\\<Cmd>call Note([getcmdline(), min([getcmdpos(), len(getcmdline()) + 1])])\\<CR>\\<C-\\\\>\\<C-n>\", 'xt')\n")
    others = {
        "wildmode longest:full": ("set wildmode=longest:full,full", r"\<Tab>\<Tab>"),
        "wildmode list:longest": ("set wildmode=list:longest", r"\<Tab>\<Tab>"),
        "wildmode noselect": ("set wildmode=noselect:lastused,full", r"\<Tab>\<Tab>"),
        "wildmode list": ("set wildmode=longest,list", r"\<Tab>\<Tab>"),
        "no menu": ("set nowildmenu wildmode=full", r"\<Tab>\<Tab>\<Tab>"), "no popup": ("set wildoptions=", r"\<Tab>\<Tab>\<Left>\<Up>"),
        "fuzzy": ("set wildoptions=pum,fuzzy", r"\<Tab>\<Tab>"),
    }
    for name, (setup, key) in others.items():
        for line in ("ab", "Foo", "Foo ", "Foo aa", "Bar abcdefgh"):
            for hook in ("in the function", "after each change", "in a mapping"):
                strike, more = "call Strike()", ""
                if hook != "in the function":
                    strike = ""
                    more = ("au CmdlineChanged : call Strike()" if hook == "after each change"
                            else "set wildcharm=9\ncnoremap <F2> <Cmd>call Strike()<CR><C-i><C-i>")
                    key = key if hook == "after each change" else r"\<Tab>\<F2>"
                cases[f"complete {name} {hook}, {line!r}"] = (
                    f"{setup}\n{more}\nfunc C(a, l, p)\n  {strike}\n  return ['aa', 'ab']\nendfunc\nlet g:most = 1\n"
                    "com! -nargs=* -complete=customlist,C Foo call Note(<q-args>)\ncom! -nargs=* Bar call Note(<q-args>)\n"
                    f"let g:body = \"call setcmdline('{line}')\"\n"
                    f"call feedkeys(\":Foo a{key}\\<Cmd>call Note([getcmdline(), min([getcmdpos(), len(getcmdline()) + 1])])\\<CR>\\<C-\\\\>\\<C-n>\", 'xt')\n")
    return cases


def command_lines() -> dict[str, str]:
    """Other user code that runs while a command line is typed and puts another one in place."""
    # The last key is no `x`: that may leave `:x`, which ends the editor.
    lines = ["", "a", "ab", "Foo a", "Foo abcdefgh", "Foo a b c", "s/a/b/", "가나"]
    show = r"\<Cmd>call Note([getcmdline(), min([getcmdpos(), len(getcmdline()) + 1])])\<CR>\<CR>"
    hooks = {
        "Lua function": ("lua vim.api.nvim_create_user_command('Bar', function(o) vim.fn.Note(o.args) end, {nargs = '*', "
                         "complete = function() vim.fn.Strike() return {'aa', 'ab'} end})", r":Bar a\<C-l>"),
        "changed": ("au CmdlineChanged * call Strike()", r":Foo abc"), "changed, search": ("set incsearch\nau CmdlineChanged * call Strike()", r"/a [b"),
        "changed, preview": ("set inccommand=split\nau CmdlineChanged * call Strike()", r":%s/a/bcd"),
        "changed, deleted": ("au CmdlineChanged * let g:most = 9 | call Strike()", r":Foo abc\<BS>\<C-w>\<Left>\<Del>x\<C-u>y"),
        "cursor moved": ("au CursorMovedC * call Strike()", r":Foo abc\<Left>\<Left>\<Right>_"),
        "expression mapping": ("cnoremap <expr> <F3> Strike()", r":Foo abc\<Left>\<F3>_"), "command mapping": ("cnoremap <F3> <Cmd>call Strike()<CR>", r":Foo abc\<Left>\<F3>_"),
        "abbreviation": ("cnoreabbrev <expr> abc Strike()", r":Foo abc _"), "expression register": ("", r":Foo abc\<Left>\<C-r>=Strike()\<CR>_"),
        "whole line": ("", r":Foo abc\<Left>\<C-\\>eStrike()\<CR>_"), "history": ("call histadd('cmd', 'Foo old')\nau CmdlineChanged * call Strike()", r":Foo\<Up>\<Down>_"),
        "getcompletion": ("com! -nargs=* -complete=customlist,D Baz :\nfunc D(a, l, p)\ncall Strike()\nreturn ['aa', a:l]\nendfunc\n"
                          "cnoremap <F3> <Cmd>call Note(getcompletion('Baz a', 'cmdline'))<CR>", r":Foo abc\<F3>_"),
        "wildtrigger": ("com! -nargs=* -complete=customlist,D Baz call Note(<q-args>)\nfunc D(a, l, p)\ncall Strike()\nreturn ['aa', 'ab']\nendfunc\n"
                        "cnoremap <F3> <Cmd>call wildtrigger()<CR>", r":Baz a\<F3>_"),
        "color": ("func H(line)\ncall Strike()\nreturn [[0, len(a:line), 'Error']]\nendfunc\nlet g:Nvim_color_cmdline = 'H'", r":Foo abc"),
        "pattern": ("set wildmode=longest:full\nau CmdlineChanged * call Strike()", r"/a\<Tab>_"),
        "input": ("func D(a, l, p)\ncall Strike()\nreturn ['aa', 'ab']\nendfunc\nnnoremap <F3> <Cmd>call Note(input('? ', 'a', 'customlist,D'))<CR>", r"\<F3>\<C-l>_"),
        "leave": ("au CmdlineLeave * call Strike()", r":Foo abc"), "leave before": ("au CmdlineLeavePre * call Strike()", r":Foo abc"),
        "enter": ("au CmdlineEnter * call Strike()", r":Foo abc"),
    }
    cases = {}
    for hook, (setup, keys) in hooks.items():
        for line in lines:
            for at in ("", ", 2"):
                cases[f"typed {hook}, {line!r}{at}"] = (
                    f"com! -nargs=* Foo call Note(<q-args>)\n{setup}\nlet g:body = \"call setcmdline('{line}'{at})\"\nlet g:answer = 'z'\n"
                    f"call feedkeys(\"{keys}{show}\", 'xt')\n")
    return cases


SHAPES = {
    "delete after": "silent! 2,$delete _", "delete all": "silent! %delete _", "delete before": "silent! 1,4delete _",
    "add": "call append(0, ['( new', ') new'])", "add last": "call append('$', [')', ')'])", "shorten": "call setline('.', 'x')",
    "switch": "buffer c.txt", "switch to empty": "enew!", "wipe": "bwipeout!", "wipe all": "%bwipeout!", "close": "split | wincmd w | close!",
    "tab": "tabnew", "cursor": "call cursor(1, 1)",
}


def searches() -> dict[str, str]:
    """{skip} that changes the buffer that is searched."""
    calls = {
        "forward": "searchpair('(', '', ')', 'nW', {s})", "back": "searchpair('(', '', ')', 'bnW', {s})", "outer": "searchpair('(', '', ')', 'rW', {s})",
        "many": "searchpair('(', '', ')', 'rmW', {s})", "wraps": "searchpair('(', '', ')', 'w', {s})", "words": "searchpair('a', 'b', 'c', 'W', {s})",
        "words back": "searchpair('a', 'b', 'c', 'bW', {s})", "position": "searchpairpos('(', '', ')', 'W', {s})",
        "until": "searchpair('(', '', ')', 'W', {s}, 7)", "until back": "searchpair('(', '', ')', 'bW', {s}, 2)",
        "search": "search('b', 'W', 0, 0, {s})", "search back": "search('b', 'bW', 0, 0, {s})", "searchpos": "searchpos('b', 'w', 0, 0, {s})",
    }
    cases = {}
    for name, call in calls.items():
        for shape, body in SHAPES.items():
            # A search that goes round and skips every match does not end.
            for answer in (0,) if name in ("wraps", "searchpos") else (0, 1):
                expression = call.format(s="{-> Strike()}").replace("'", "''")
                cases[f"search {name} {answer}, {shape}"] = (
                    "call setline(1, ['a (b (a', '(c)', 'd b', ' ( b', '(', ')', ') b', 'a b c', '))'])\ncall cursor(5, 1)\n"
                    f"let g:answer = {answer}\nlet g:body = \"{body}\"\ncall Try('call Note({expression})')\n")
    return cases


def reads() -> dict[str, str]:
    """An autocommand in the middle of reading or writing a file."""
    steps = {"read": "read b.txt", "read last": "$read b.txt", "read first": "0read b.txt", "read empty": "read empty.txt", "edit": "edit b.txt",
             "reload": "edit!", "split": "split b.txt", "write": "write", "write part": "1,2write! d.txt", "append": "1write! >> b.txt",
             "read command": "read !echo x", "filter": "1!cat"}
    events = {"Progress": "Progress *", "FileReadPre": "FileReadPre *", "FileReadPost": "FileReadPost *", "BufReadPre": "BufReadPre *",
              "BufReadPost": "BufReadPost *", "FilterReadPre": "FilterReadPre *", "FileWritePre": "FileWritePre *"}
    bodies = {**SHAPES, "edit": "edit c.txt"}
    cases = {}
    for event, pattern in events.items():
        for name, step in steps.items():
            reading = name in ("read", "read last", "read first", "read empty")
            if event != "Progress" and not (reading and event.startswith("FileRead") or name in ("edit", "reload", "split") and event.startswith("BufRead")
                                            or name == "filter" and event.startswith("Filter") or name == "write part" and event == "FileWritePre"):
                continue
            for shape, body in bodies.items():
                # nvim goes on to write the buffer it has freed.
                alone = ALONE if event == "Progress" and name in ("write", "write part") and shape.startswith("wipe") else ""
                cases[f"file {event}, {name}, {shape}"] = (
                    f"{alone}let g:body = \"{body}\"\naugroup Held\nautocmd {pattern} ++nested call Strike()\naugroup END\ncall cursor(5, 1)\ncall Try('{step}')\n")
    return cases


def layouts() -> dict[str, str]:
    """A window that is split, moved or closed while it is drawn or its buffer changes."""
    bodies = {"split": "split", "vsplit": "vsplit", "wincmd T": "wincmd T", "close": "close!", "only": "only!", "new": "new", "tabnew": "tabnew",
              "wipe": "exe 'bwipeout!' g:held", "switch": "buffer c.txt", "wipe all": "%bwipeout!", "exchange": "wincmd x", "rotate": "wincmd r", "resize": "resize 3",
              **{f"wincmd {key}": f"wincmd {key}" for key in "snvcoqzHJKLP^]=_+"}, "goto tab": "tabnext", "API split": "call nvim_open_win(0, v:false, {'split': 'left'})",
              "API close": "call nvim_win_close(0, v:true)", "execute close": "call win_execute(win_getid(), 'close!')",
              "execute T": "call win_execute(win_getid(2), 'wincmd T')", "hidden variable": "call setbufvar(1, 'x', 1)",
              "float": "call nvim_open_win(0, v:true, {'relative': 'editor', 'row': 1, 'col': 1, 'width': 5, 'height': 2})"}
    hooks = {
        "new variable": "call dictwatcheradd(b:, '*', 'Strike')\ncall Try('let b:new = 1')",
        "first variable": "call dictwatcheradd(b:, 'new', 'Strike')\ncall Try('call setbufvar(g:held, \"new\", 1)')",
        "variable of another": "call dictwatcheradd(getbufvar(1, ''), 'new', 'Strike')\ncall Try('call setbufvar(1, \"new\", 1)')",
        "foldexpr": "set foldexpr=Strike()\ncall Try('set foldmethod=expr')\ncall Try('normal! zM')\ncall Note(foldlevel(2))\nredraw!",
        "foldtext": "set foldtext=Strike()\ncall Try('2,4fold')\ncall Try('redraw!')\ncall Note(foldtextresult(2))",
        "statusline": "set statusline=%{Strike()}\ncall Try('redrawstatus!')\nredraw!",
        "winbar": "call Try('set winbar=%{Strike()}')\ncall Try('redraw!')",
        "statuscolumn": "call Try('set statuscolumn=%{Strike()}')\ncall Try('redraw!')",
        "tabline": "call Try('set showtabline=2 tabline=%{Strike()}')\ncall Try('redraw!')",
        "WinClosed": "autocmd Held WinClosed * call Strike()\ncall Try('close')",
        "BufWipeout": "autocmd Held BufWipeout * call Strike()\ncall Try('bwipeout!')",
        "WinResized": "autocmd Held WinResized * call Strike()\ncall Try('resize 4')\nredraw!",
    }
    cases = {}
    for hook, setup in hooks.items():
        for name, body in bodies.items():
            cases[f"window {hook}, {name}"] = f"augroup Held\naugroup END\nsplit\nlet g:body = \"{body}\"\n{setup}\n"
    return cases


def outcome(binary: str, case: str, limit: float) -> str:
    with tempfile.TemporaryDirectory(prefix="user-code-") as directory:
        work = Path(directory).resolve() / "w"
        work.mkdir()
        for name, text in FILES.items():
            (work / name).write_text(text)
        (work.parent / "t.vim").write_text(f"{START}{case}{END}", encoding="utf-8")
        env = editor_env(binary, work.parent, OUT=str(work.parent / "out"), LANG="en_US.UTF-8", LC_ALL="en_US.UTF-8")
        command = [binary, "--clean", "--headless", "-n", "-c", "source ../t.vim"]
        try:
            done = subprocess.run(command, cwd=work, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=limit, check=False)
        except subprocess.TimeoutExpired:
            return "hangs"
        out = work.parent / "out"
        if done.returncode or not out.exists():
            said = [line for line in done.stderr.decode(errors="replace").splitlines() if line.strip()]
            return f"dies: exit {done.returncode}: {' '.join(said[-6:])[:400] if done.returncode > 0 else ' '.join(said[:3])[:400]}"
        return out.read_text(encoding="utf-8", errors="replace")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", nargs="?", default=str(ROOT / "build/reovim/bin/nvim"))
    parser.add_argument("--only", default="", help="run only the cases with this text in their name")
    parser.add_argument("--all", action="store_true", help="run every case")
    options = parser.parse_args()
    oracle = oracle_path()
    if not oracle:
        print("SKIP: no nvim 0.12.6 to compare with")
        return 0
    binary = str(Path(options.binary).resolve())
    every = {**walks(), **reloads(), **completions(), **command_lines(), **searches(), **reads(), **layouts()}
    chosen = {name: case for name, case in every.items() if options.only in name}
    if not options.all and not options.only:
        chosen = dict(random.Random(679).sample(list(chosen.items()), len(chosen) // 7))
    failures, alone = 0, 0
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        expected = pool.map(lambda case: ALONE if case.startswith(ALONE) else outcome(str(oracle), case, 5), chosen.values())
        actual = pool.map(lambda case: outcome(binary, case, 30), chosen.values())
        for name, want, got in zip(chosen, expected, actual):
            gone = got == "hangs" or got.startswith("dies:")
            if want == ALONE or want == "hangs" or want.startswith("dies:"):
                alone += 1
                want = want if gone else got
            if gone or want != got:
                failures += 1
                pairs = [(a, b) for a, b in zip(want.splitlines(), got.splitlines()) if a != b][:3]
                print(f"FAIL {name}")
                for a, b in pairs:
                    print(f"  nvim: {a[:300]}\n  rvim: {b[:300]}")
    print(f"{len(chosen) - failures}/{len(chosen)} cases right ({alone} where nvim itself dies or hangs)")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
