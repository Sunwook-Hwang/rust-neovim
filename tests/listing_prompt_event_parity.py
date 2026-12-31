#!/usr/bin/env python3
"""A command that lists something waits at the more prompt, and an event changes what it lists.

A resize of the screen is handled while the prompt waits, and with it the autocommands for VimResized. So
the table that a command prints from can grow, shrink or go away between two lines. nvim 0.12.6 takes some
of its texts from freed memory then, and ends at some of them. So the lines after the prompt are not
compared: rvim must live on, and the table must be what it is in nvim where that lives on too.

usage: listing_prompt_event_parity.py <binary> [case ...]
"""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import sys
import tempfile
import time

from _editor_env import editor_env, pinned_nvim
from embed_input_flush_parity import EmbedSession

WIDTH, HEIGHT = 60, 8
FILL = "for i in range(1, 60) | exe {} | endfor"
MARKS = "call setline(1, range(1, 99))\nfor i in range(26) | exe (i + 1) .. 'mark ' .. nr2char(97 + i) | endfor"
QUICKFIX = "for i in range(1, 60) | call setqflist([{'text': 'text ' .. i, 'filename': 'f' .. i, 'lnum': i}], 'a') | endfor"
# name: (setup, listing, what the event does, the state to compare)
CASES = {
    "args-add": ("exe 'args' join(map(range(200), '\"name\" .. v:val'))", "args", "argadd zz", "argc()"),
    "args-replace": ("exe 'args' join(map(range(200), '\"name\" .. v:val'))", "args", "args one two", "argv()"),
    "ls-add": (FILL.format("'badd f' .. i"), "ls", "badd other", "len(getbufinfo())"),
    "ls-wipe": (FILL.format("'badd f' .. i"), "ls", "2,60bwipe", "len(getbufinfo())"),
    "marks-delete": (MARKS, "marks", "delmarks!", "len(getmarklist('%'))"),
    "marks-wipe": (MARKS, "marks", "bwipe!", "len(getmarklist('%'))"),
    "jumps-clear": (MARKS + "\nfor i in range(1, 60) | exe 'normal!' i .. 'G' | endfor", "jumps", "clearjumps", "len(getjumplist()[0])"),
    "changes-wipe": (MARKS + "\nfor i in range(1, 99, 3) | exe 'normal!' i .. 'Gax' | let &ul = &ul | endfor", "changes", "bwipe!", "len(getchangelist()[0])"),
    "registers-set": ("for i in range(26) | call setreg(nr2char(97 + i), repeat(['text ' .. i], 9)) | endfor", "registers",
                      "for i in range(26) | call setreg(nr2char(97 + i), 'x') | endfor", "getreg('c')"),
    "history-delete": (FILL.format("'call histadd(\":\", \"echo ' .. i .. '\")'"), "history", "call histdel(':')", "histnr(':')"),
    "history-size": (FILL.format("'call histadd(\":\", \"echo ' .. i .. '\")'"), "history", "set history=3", "histnr(':')"),
    "map-clear": (FILL.format("'map x' .. i .. ' y' .. i"), "map", "mapclear", "maparg('x3')"),
    "map-add": (FILL.format("'map x' .. i .. ' y' .. i"), "map", FILL.format("'map z' .. i .. ' y'"), "maparg('z3')"),
    "map-buffer": (FILL.format("'map <buffer> x' .. i .. ' y' .. i"), "map <buffer>", "mapclear <buffer>", "maparg('x3')"),
    "abbreviate-clear": (FILL.format("'abbrev x' .. i .. ' y' .. i"), "abbreviate", "abclear", "maparg('x3', 'i', 1)"),
    "highlight-add": ("", "highlight", FILL.format("'hi New' .. i .. ' ctermfg=1'"), "hlexists('New9')"),
    "highlight-clear": (FILL.format("'hi New' .. i .. ' ctermfg=1 guifg=red gui=bold'"), "highlight", "hi clear", "hlexists('New9')"),
    "autocmd-delete": (FILL.format("'au User X' .. i .. ' echo ' .. i"), "autocmd User", "au! User", "exists('#User#X9')"),
    "autocmd-add": (FILL.format("'au User X' .. i .. ' echo ' .. i"), "autocmd User", FILL.format("'au User Y' .. i .. ' echo'"), "exists('#User#Y9')"),
    "augroup-delete": (FILL.format("'augroup G' .. i .. ' | augroup END'"), "augroup", FILL.format("'augroup! G' .. i"), "exists('#G9')"),
    "clist-replace": (QUICKFIX, "clist", "call setqflist([], 'r')", "len(getqflist())"),
    "clist-free": (QUICKFIX, "clist", "call setqflist([], 'f')", "len(getqflist())"),
    "llist-close": (QUICKFIX.replace("setqflist([", "setloclist(0, [") + "\nsplit", "llist", "call setloclist(0, [], 'f') | only", "len(getloclist(0))"),
    "chistory-free": ("for i in range(10) | call setqflist([], ' ', {'title': 'list ' .. i}) | endfor", "chistory", "call setqflist([], 'f')", "getqflist({'nr': '$'}).nr"),
    "tags-change": ("call settagstack(1, {'items': map(range(20), {i -> {'tagname': 'tag' .. i, 'from': [1, 1, 1, 0]}})})", "tags",
                    "call settagstack(1, {'items': []})", "gettagstack(1).length"),
    "sign-undefine": (FILL.format("'sign define s' .. i .. ' text=x'"), "sign list", "call sign_undefine()", "len(sign_getdefined())"),
    "sign-unplace": (FILL.format("'sign define s' .. i .. ' text=x'") + "\ncall setline(1, range(99))\n" + FILL.format("'sign place ' .. i .. ' line=' .. i .. ' name=s' .. i"),
                     "sign place", "call sign_unplace('*') | call sign_undefine()", "len(sign_getdefined())"),
    "digraphs-add": ("", "digraphs", FILL.format("'digraph ' .. nr2char(64 + i % 26) .. nr2char(97 + i % 7) .. ' ' .. (900 + i)"), "digraph_get('Aa')"),
    "undolist-change": ("set ul=1000\nfor i in range(20) | call setline(1, i) | let &ul = &ul | silent undo | endfor", "undolist", "bwipe!", "undotree().seq_last"),
    "scriptnames-add": (FILL.format("'call Script(\"s' .. i .. '\")'"), "scriptnames", FILL.format("'call Script(\"t' .. i .. '\")'"),
                        "len(getscriptinfo({'name': '/t9.vim'}))"),
    "command-clear": (FILL.format("'command X' .. i .. ' echo ' .. i"), "command", "comclear", "exists(':X9')"),
    "command-buffer": (FILL.format("'command -buffer X' .. i .. ' echo ' .. i"), "command", "comclear", "exists(':X9')"),
    "command-add": (FILL.format("'command X' .. i .. ' echo ' .. i"), "command", FILL.format("'command Y' .. i .. ' echo ' .. i"), "exists(':Y9')"),
    "function-delete": (FILL.format("\"func X\" .. i .. \"()\\nendfunc\""), "function", FILL.format("'delfunc X' .. i"), "exists('*X9')"),
    "function-body": ("exe \"func X()\\n\" .. repeat(\"echo 1\\n\", 60) .. 'endfunc'", "function X", "delfunc X", "exists('*X')"),
    "function-redefine": ("exe \"func X()\\n\" .. repeat(\"echo 1\\n\", 60) .. 'endfunc'", "function X", "exe \"func! X()\\nendfunc\"", "exists('*X')"),
    "let-remove": (FILL.format("'let g:x' .. i .. ' = ' .. i"), "let g:", FILL.format("'unlet g:x' .. i"), "exists('g:x9')"),
    "let-add": (FILL.format("'let g:x' .. i .. ' = ' .. i"), "let", FILL.format("'let g:y' .. i .. ' = [' .. i .. ']'"), "g:y9"),
    "let-buffer": (FILL.format("'let b:x' .. i .. ' = ' .. i"), "let b:", "bwipe!", "exists('b:x9')"),
    "let-values": (FILL.format("'let g:x' .. i .. ' = [' .. i .. ']'"), "let g:", FILL.format("'let g:x' .. i .. ' = 1'"), "g:x9"),
    "menu-remove": (FILL.format("'menu X.y' .. i .. ' z' .. i"), "menu X", "unmenu X", "len(menu_get('X'))"),
    "menu-add": (FILL.format("'menu X.y' .. i .. ' z' .. i"), "menu X", FILL.format("'menu X.n' .. i .. ' z'"), "len(menu_get('X')[0].submenus)"),
    "menu-disable": (FILL.format("'menu X.y' .. i .. ' z' .. i"), "menu X", "menu disable X.*", "menu_get('X')[0].submenus[9].mappings.n.enabled"),
    "messages-add": (FILL.format("'echom ' .. i"), "messages", "for i in range(300) | silent echom i | endfor", "len(split(execute('messages'), \"\\n\")) > 200"),
    "messages-clear": (FILL.format("'echom ' .. i"), "messages", "messages clear", "len(split(execute('messages'), \"\\n\")) < 9"),
    "messages-size": (FILL.format("'echom ' .. i"), "messages", "set messagesopt=hit-enter,history:3", "len(split(execute('messages'), \"\\n\")) < 9"),
    "breaklist-delete": (FILL.format("'breakadd func ' .. i .. ' F' .. i"), "breaklist", "breakdel *", "len(split(execute('breaklist'), \"\\n\"))"),
    "breaklist-add": (FILL.format("'breakadd func ' .. i .. ' F' .. i"), "breaklist", FILL.format("'breakadd func ' .. i .. ' G' .. i"), "len(split(execute('breaklist'), \"\\n\"))"),
    "syntax-clear": (FILL.format("'syn keyword X' .. i .. ' word' .. i .. ' other' .. i"), "syntax list", "syntax clear", "hlexists('X9')"),
    "syntax-wipe": (FILL.format("'syn match X' .. i .. ' /word' .. i .. '/ contains=X1'"), "syntax list", "bwipe!", "hlexists('X9')"),
    "syntax-keyword": ("for i in range(1, 600) | exe 'syn keyword X word' .. i | endfor", "syntax list X", "syntax clear", "hlexists('X')"),
    "syntime-clear": ("syntime on\n" + FILL.format("'syn match X' .. i .. ' /word' .. i .. '/'") + "\ncall setline(1, map(range(60), '\"word\" .. v:val'))\nredraw", "syntime report", "syntax clear", "hlexists('X9')"),
    "set-all": ("", "set all", "set sw=3 path=a,b", "&path"),
    "tabs-close": (FILL.format("'tabnew f' .. i"), "tabs", "tabonly", "tabpagenr('$')"),
    "oldfiles": ("let v:oldfiles = map(range(60), '\"file\" .. v:val')", "oldfiles", "let v:oldfiles = []", "len(v:oldfiles)"),
    "oldfiles-remove": ("let v:oldfiles = map(range(60), '\"file\" .. v:val')", "oldfiles", "call remove(v:oldfiles, 0, 50)", "len(v:oldfiles)"),
    "echo-list": ("let g:l = map(range(200), '\"item\" .. v:val')", "echo g:l", "call remove(g:l, 0, -1)", "len(g:l)"),
    "for-echo": ("let g:l = map(range(60), '\"item\" .. v:val')", "for i in g:l | echo i | endfor", "call remove(g:l, 0, -1)", "len(g:l)"),
    "print-delete": ("call setline(1, range(1, 99))", "%print", "%delete", "line('$')"),
    "print-wipe": ("call setline(1, range(1, 99))", "%number", "bwipe!", "line('$')"),
    "global-print": ("call setline(1, range(1, 99))", "g/./p", "%delete", "line('$')"),
    "tselect": ("call writefile(map(range(60), {i -> 't' .. \"\\tf\" .. printf('%02d', i) .. \"\\t1\"}), g:home .. '/tags')\nlet &tags = g:home .. '/tags'",
                "tselect t", "set tags=", "&tags"),
    "extmarks": ("lua ns = vim.api.nvim_create_namespace('n') for i = 1, 60 do vim.api.nvim_buf_set_extmark(0, ns, 0, 0, {}) end",
                 "lua for _, m in ipairs(vim.api.nvim_buf_get_extmarks(0, ns, 0, -1, {})) do print(m[1]) end",
                 "lua vim.api.nvim_buf_clear_namespace(0, ns, 0, -1)", "luaeval('#vim.api.nvim_buf_get_extmarks(0, ns, 0, -1, {})')"),
}
SETUP = """
local setup, change, home = ...
vim.g.home = home
vim.cmd([[func Script(name)
  let file = g:home .. '/' .. a:name .. '.vim'
  call writefile([], file)
  exe 'source' file
endfunc]])
vim.cmd('set nohidden more shortmess+=F noruler laststatus=0 | let g:hits = 0')
vim.api.nvim_exec2(setup, {})
vim.v.errmsg = ''
vim.g.change = change
vim.cmd('au VimResized * ++once let g:hits += 1 | silent! exe g:change')
"""


def run(binary: Path, name: str) -> list:
    setup, listing, change, state = CASES[name]
    with tempfile.TemporaryDirectory(prefix="listing-prompt-") as home:
        command = [str(binary), "--clean", "-n", "-i", "NONE", "--embed"]
        editor = EmbedSession(command, editor_env(binary, Path(home)), capture_redraw=False)
        try:
            editor.attach_ui(WIDTH, HEIGHT, {"ext_linegrid": True})
            editor.request("nvim_exec_lua", [SETUP, [setup, change, home]])
            editor.request("nvim_input", [f":{listing}\r"])
            result = [wait_for_mode(editor, lambda mode: mode["mode"].startswith("r"))]
            editor.request("nvim_ui_try_resize", [WIDTH + 1, HEIGHT + 1])
            for _ in range(200):
                mode = editor.request("nvim_get_mode", [])
                if not mode["blocking"]:
                    break
                editor.request("nvim_input", ["<C-c>" if listing.startswith("tselect") else "d"])
            for _ in range(3):
                editor.request("nvim_input", ["<Esc>"])
            return [*result, editor.request("nvim_eval", [f"[g:hits, {state}]"])]
        except Exception as error:  # the editor ended, or gave an error
            return [f"{type(error).__name__}: {error}"]
        finally:
            editor.close()


def wait_for_mode(editor: EmbedSession, wanted) -> str:
    end = time.monotonic() + 5
    while time.monotonic() < end:
        mode = editor.request("nvim_get_mode", [])
        if wanted(mode):
            return mode["mode"]
        time.sleep(0.01)
    return "no prompt"


def main() -> None:
    binary, names = Path(sys.argv[1]).resolve(), sys.argv[2:] or list(CASES)
    pinned = pinned_nvim()
    bad = 0
    with ThreadPoolExecutor(3) as pool:
        ours = pool.map(lambda name: run(binary, name), names)
        theirs = pool.map(lambda name: run(pinned, name), names)
        for name, own, expected in zip(names, ours, theirs):
            # nvim ends at some of them.
            right = own[0] == "rm" and own[1][0] == 1 and (own == expected or len(expected) == 1)
            bad += not right
            if not right:
                print(f"{name}: rvim {str(own)[:200]}\n{' ' * len(name)}  nvim {str(expected)[:200]}")
    if bad:
        sys.exit(f"{bad} of {len(names)} listings differ")
    print(f"listing_prompt_event_parity: {len(names)} listings live through a change at the more prompt")


if __name__ == "__main__":
    main()
